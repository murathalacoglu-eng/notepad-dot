//! All network operations run on a worker, never on the egui thread.
pub(super) mod batch;
pub(super) mod conflict;
use super::{Account, Protocol, Result, err, safe_name};
use base64::{Engine as _, engine::general_purpose::STANDARD_NO_PAD};
pub(super) use batch::windows_component;
pub(super) use conflict::Decision;
use sha2::{Digest as _, Sha256};
use std::{
    io::{Read, Write},
    net::{TcpStream, ToSocketAddrs as _},
    path::Path,
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    time::Duration,
};
use suppaftp::{NativeTlsConnector, NativeTlsFtpStream as Ftp, native_tls::TlsConnector};
pub(super) type Hash = [u8; 32];
#[derive(Default)]
struct Sockets {
    control: std::collections::HashMap<std::thread::ThreadId, TcpStream>,
    data: std::collections::HashMap<std::thread::ThreadId, TcpStream>,
    stopped: bool,
    replacing: usize,
}
impl Sockets {
    fn watch(&mut self, stream: &TcpStream, data: bool) -> std::io::Result<()> {
        if self.stopped {
            return Err(std::io::ErrorKind::Interrupted.into());
        }
        let slot = if data {
            &mut self.data
        } else {
            &mut self.control
        };
        slot.insert(std::thread::current().id(), stream.try_clone()?);
        Ok(())
    }
}
#[derive(Default)]
pub(super) struct Progress {
    pub(super) offer: Option<super::links::Offer>,
    pub(super) files: super::activity::Files,
    pub(super) source: Option<Box<Account>>,
    pub bytes: AtomicU64,
    pub preparing: AtomicBool,
    pub discovered: std::sync::atomic::AtomicUsize,
    pub completed: std::sync::atomic::AtomicUsize,
    pub total: std::sync::atomic::AtomicUsize,
    pub cancel: AtomicBool,
    pub paused: AtomicBool,
    pub(super) conflicts: conflict::Conflicts,
    sockets: std::sync::Arc<std::sync::Mutex<Sockets>>,
}
impl Progress {
    fn handles(&self) -> std::sync::MutexGuard<'_, Sockets> {
        self.sockets
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
    // A second handle wakes blocked reads, TLS handshakes and writes. Never
    // hold the mutex across I/O. Finish a two-rename replacement or rollback.
    pub(super) fn stop(&self) -> bool {
        self.cancel.store(true, Ordering::Release);
        self.paused.store(false, Ordering::Release);
        let (control, data) = {
            let mut sockets = self.handles();
            if sockets.replacing != 0 {
                return false;
            }
            sockets.stopped = true;
            (
                std::mem::take(&mut sockets.control),
                std::mem::take(&mut sockets.data),
            )
        };
        for stream in data.into_values().chain(control.into_values()) {
            let _ = stream.shutdown(std::net::Shutdown::Both);
        }
        true
    }
    pub(super) fn check(&self) -> Result<()> {
        while self.paused.load(Ordering::Relaxed) && !self.cancel.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(100));
        }
        if self.cancel.load(Ordering::Relaxed) {
            return Err(tr!("Cancelled", "İptal edildi").to_owned());
        }
        Ok(())
    }
    pub(super) fn copy(&self, mut src: impl Read, mut dst: impl Write) -> Result<Hash> {
        let mut hash = Sha256::new();
        let mut buf = vec![0; 256 * 1024];
        loop {
            self.check()?;
            let n = src.read(&mut buf).map_err(err)?;
            self.check()?;
            if n == 0 {
                break;
            }
            dst.write_all(&buf[..n]).map_err(err)?;
            hash.update(&buf[..n]);
            self.bytes.fetch_add(n as u64, Ordering::Relaxed);
        }
        dst.flush().map_err(err)?;
        Ok(hash.finalize().into())
    }
}
#[derive(Clone)]
pub(super) struct Entry {
    pub modified: Option<u64>,
    pub name: String,
    pub dir: bool,
    pub size: u64,
}
pub(super) enum Server {
    Ssh(ssh2::Sftp),
    Ftp(Box<Ftp>),
}
pub(super) enum Connection {
    Ready(Server),
    Verify(String),
}
fn socket(addr: std::net::SocketAddr, timeout: Duration) -> std::io::Result<TcpStream> {
    let stream = TcpStream::connect_timeout(&addr, timeout)?;
    stream.set_read_timeout(Some(timeout))?;
    stream.set_write_timeout(Some(timeout))?;
    Ok(stream)
}
// FTP control messages and directory entries may use a different
// character set from the binary contents of the selected document.
#[derive(Debug)]
struct FileNames(super::Encoding);
impl suppaftp::Encoding for FileNames {
    fn decode(&self, bytes: &[u8]) -> String {
        self.0
            .decode(bytes)
            .unwrap_or_else(|_| char::REPLACEMENT_CHARACTER.to_string())
    }
    fn encode(&self, text: &str) -> std::io::Result<Vec<u8>> {
        Ok(self.0.checked(text)?.into_owned())
    }
}

fn network_error(kind: std::io::ErrorKind) -> &'static str {
    use std::io::ErrorKind;
    match kind {
        ErrorKind::ConnectionRefused => tr!(
            "Connection refused. Check the server and port.",
            "Bağlantı reddedildi. Sunucuyu ve portu kontrol edin."
        ),
        ErrorKind::TimedOut | ErrorKind::WouldBlock => tr!(
            "Connection timed out. Check the network and server.",
            "Bağlantı zaman aşımına uğradı. Ağı ve sunucuyu kontrol edin."
        ),
        _ => tr!(
            "Check the server name and internet connection.",
            "Sunucu adını ve internet bağlantınızı kontrol edin."
        ),
    }
}
fn auth_error() -> String {
    tr!(
        "Check the username, password or private key.",
        "Kullanıcı adını, parolayı veya özel anahtarı kontrol edin."
    )
    .into()
}
// On Windows, shutdown on a duplicate socket need not wake a receive
// already in progress. Wait for a complete FTP greeting line without
// consuming any bytes or entering the library's blocking read.
fn await_greeting(stream: &TcpStream, progress: &Progress, timeout: Duration) -> Result<()> {
    use std::io::ErrorKind;
    let start = std::time::Instant::now();
    stream.set_nonblocking(true).map_err(err)?;
    let mut buf = [0; 4096];
    loop {
        progress.check()?;
        match stream.peek(&mut buf) {
            Ok(0) => return Err(tr!("Connection failed", "Bağlantı kurulamadı").into()),
            Ok(n) if n == buf.len() || buf[..n].contains(&b'\n') => break,
            Ok(_) => {}
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => {}
            Err(e) => return Err(network_error(e.kind()).into()),
        }
        if start.elapsed() >= timeout {
            return Err(network_error(ErrorKind::TimedOut).into());
        }
        std::thread::sleep(Duration::from_millis(35));
    }
    stream.set_nonblocking(false).map_err(err)?;
    progress.check()
}
#[cfg(windows)]
pub(super) mod shell;

pub(super) fn dial(a: &Account, progress: &Progress) -> Result<(TcpStream, Duration)> {
    progress.check()?;
    a.validate()?;
    let timeout = Duration::from_secs(u64::from(a.timeout.clamp(3, 120)));
    let addresses = (a.host.as_str(), a.port).to_socket_addrs().map_err(|_| {
        tr!(
            "Check the server name and internet connection.",
            "Sunucu adını ve internet bağlantınızı kontrol edin."
        )
        .to_owned()
    })?;
    let mut failure = std::io::ErrorKind::NotConnected;
    progress.check()?;
    let stream = addresses
        .take_while(|_| !progress.cancel.load(Ordering::Acquire))
        .find_map(|addr| match socket(addr, timeout) {
            Ok(stream) => Some(stream),
            Err(e) => {
                failure = e.kind();
                None
            }
        })
        .ok_or_else(|| network_error(failure).to_owned())?;
    progress.handles().watch(&stream, false).map_err(err)?;
    progress.check()?;
    Ok((stream, timeout))
}

// A previously unseen key is returned before any credentials are sent.
pub(super) fn authenticate(
    a: &Account,
    stream: TcpStream,
) -> Result<std::result::Result<ssh2::Session, String>> {
    let mut session = ssh2::Session::new().map_err(err)?;
    session.set_timeout(u32::from(a.timeout.clamp(3, 120)) * 1000);
    session.set_tcp_stream(stream);
    session.handshake().map_err(|e| {
        let hint = match e.code() {
            ssh2::ErrorCode::Session(-5 | -8) => tr!(
                "SSH key exchange failed before login. Check the server’s SSH algorithms.",
                "Oturum açılmadan önce SSH anahtar alışverişi başarısız oldu. Sunucunun SSH algoritmalarını kontrol edin."
            ),
            ssh2::ErrorCode::Session(-9 | -30) => tr!("Connection timed out. Check the network and server.", "Bağlantı zaman aşımına uğradı. Ağı ve sunucuyu kontrol edin."),
            _ => tr!("Check the protocol and port.", "Protokolü ve portu kontrol edin."),
        };
        format!("{hint} · {e}")
    })?;
    let (key, _) = session
        .host_key()
        .ok_or_else(|| "SSH host key".to_owned())?;
    let pin = format!("SHA256:{}", STANDARD_NO_PAD.encode(Sha256::digest(key)));
    if a.pinned.is_empty() {
        return Ok(Err(pin));
    }
    if a.pinned != pin {
        return Err(tr!("SSH host key changed", "SSH sunucu anahtarı değişti").to_owned());
    }
    if a.key.is_empty() {
        session.userauth_password(&a.user, &a.secret)
    } else {
        session.userauth_pubkey_file(
            &a.user,
            None,
            Path::new(&a.key),
            (!a.secret.is_empty()).then_some(a.secret.as_str()),
        )
    }
    .map_err(|_| auth_error())?;
    Ok(Ok(session))
}

pub(super) fn connect(a: &Account, progress: &Progress) -> Result<Connection> {
    connect_using(a, progress, || TlsConnector::new().map_err(err))
}
pub(super) fn connect_using(
    a: &Account,
    progress: &Progress,
    tls: impl FnOnce() -> Result<TlsConnector>,
) -> Result<Connection> {
    let (stream, timeout) = dial(a, progress)?;
    if a.protocol.ssh() {
        let session = match authenticate(a, stream)? {
            Ok(s) => s,
            Err(pin) => return Ok(Connection::Verify(pin)),
        };
        return Ok(Connection::Ready(Server::Ssh(session.sftp().map_err(err)?)));
    }
    await_greeting(&stream, progress, timeout)?;
    let peer = stream.peer_addr().map_err(err)?.ip();
    let mut ftp = Ftp::connect_with_stream(stream).map_err(err)?;
    if a.protocol == Protocol::Ftps {
        let tls = NativeTlsConnector::from(tls()?);
        ftp = ftp.into_secure(tls, &a.host).map_err(err)?;
    }
    let handles = progress.sockets.clone();
    ftp = ftp.passive_stream_builder(move |mut addr| {
        addr.set_ip(peer);
        let stream = socket(addr, timeout).map_err(suppaftp::FtpError::ConnectionError)?;
        handles
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .watch(&stream, true)
            .map_err(suppaftp::FtpError::ConnectionError)?;
        Ok(stream)
    });
    ftp.login(&a.user, &a.secret).map_err(|e| match e {
        suppaftp::FtpError::ConnectionError(io) => network_error(io.kind()).to_owned(),
        _ => auth_error(),
    })?;
    if let Some(codec @ super::Encoding::Other(_)) = super::Encoding::named(&a.filename_codec) {
        ftp.set_encoding(FileNames(codec));
    }
    ftp.transfer_type(suppaftp::types::FileType::Binary)
        .map_err(err)?;
    Ok(Connection::Ready(Server::Ftp(Box::new(ftp))))
}
impl Server {
    pub fn list(&mut self, path: &str) -> Result<Vec<Entry>> {
        self.entries(path, false)
    }
    fn entries(&mut self, path: &str, strict: bool) -> Result<Vec<Entry>> {
        let unsupported = || {
            tr!(
                "Unsupported directory listing",
                "Desteklenmeyen dizin listesi"
            )
            .to_owned()
        };
        let mut items = Vec::new();
        match self {
            Self::Ssh(s) => {
                if strict && !s.lstat(Path::new(path)).map_err(err)?.is_dir() {
                    return Err(unsupported());
                }
                for (p, stat) in s.readdir(Path::new(path)).map_err(err)? {
                    if !stat.is_dir() && !stat.is_file() {
                        if strict {
                            return Err(unsupported());
                        }
                        continue;
                    }
                    if let Some(name) = p
                        .file_name()
                        .and_then(|n| n.to_str())
                        .filter(|n| safe_name(n))
                    {
                        items.push(Entry {
                            modified: stat.mtime,
                            name: name.to_owned(),
                            dir: stat.is_dir(),
                            size: stat.size.unwrap_or(0),
                        });
                    } else if strict {
                        return Err(unsupported());
                    }
                }
            }
            Self::Ftp(f) => {
                let lines = if strict {
                    f.list(Some(&format!("-a {path}")))
                        .or_else(|_| f.mlsd(Some(path)))
                        .or_else(|_| f.list(Some(path)))
                } else {
                    f.mlsd(Some(path)).or_else(|_| f.list(Some(path)))
                }
                .map_err(err)?;
                for line in lines {
                    if line.contains(char::REPLACEMENT_CHARACTER) {
                        return Err(tr!(
                            "Check file name encoding",
                            "Dosya adı kodlamasını kontrol edin"
                        )
                        .to_owned());
                    }
                    if line.starts_with("total ")
                        || line.split_once(' ').is_some_and(|(facts, _)| {
                            facts.split(';').any(|fact| {
                                fact.eq_ignore_ascii_case("type=cdir")
                                    || fact.eq_ignore_ascii_case("type=pdir")
                            })
                        })
                    {
                        continue;
                    }
                    let precise = line
                        .split_once(' ')
                        .is_some_and(|(facts, _)| facts.to_ascii_lowercase().contains("modify="));
                    let item = suppaftp::list::File::try_from(line).map_err(|_| {
                        tr!(
                            "Unsupported directory listing",
                            "Desteklenmeyen dizin listesi"
                        )
                        .to_owned()
                    })?;
                    if matches!(item.name(), "." | "..") {
                        continue;
                    }
                    if strict && (item.is_symlink() || !safe_name(item.name())) {
                        return Err(unsupported());
                    }
                    if !item.is_symlink() && safe_name(item.name()) {
                        items.push(Entry {
                            modified: if precise {
                                item.modified()
                                    .duration_since(std::time::UNIX_EPOCH)
                                    .ok()
                                    .map(|d| d.as_secs())
                                    .filter(|&t| t > 0)
                            } else {
                                None
                            },
                            name: item.name().to_string(),
                            dir: item.is_directory(),
                            size: item.size() as u64,
                        });
                    }
                }
            }
        }
        // Recursive transfers do not need the explorer's natural display order.
        if strict {
            return Ok(items);
        }
        items.sort_by(|a, b| {
            b.dir
                .cmp(&a.dir)
                .then_with(|| crate::explorer_fs::natural_cmp(&a.name, &b.name))
        });
        Ok(items)
    }
    pub fn download(&mut self, path: &str, dst: impl Write, progress: &Progress) -> Result<Hash> {
        match self {
            Self::Ssh(s) => progress.copy(s.open(Path::new(path)).map_err(err)?, dst),
            Self::Ftp(f) => {
                let mut stream = f.retr_as_stream(path).map_err(err)?;
                let result = progress.copy(&mut stream, dst);
                progress.handles().data.remove(&std::thread::current().id());
                let hash = result?;
                stream.finish().map_err(err)?;
                Ok(hash)
            }
        }
    }
    pub fn mkdir(&mut self, p: &str) -> Result<()> {
        match self {
            Self::Ssh(s) => s.mkdir(Path::new(p), 0o755).map_err(err),
            Self::Ftp(f) => f.mkdir(p).map_err(err),
        }
    }
    pub fn remove(&mut self, p: &str, dir: bool) -> Result<()> {
        match self {
            Self::Ssh(s) => if dir {
                s.rmdir(Path::new(p))
            } else {
                s.unlink(Path::new(p))
            }
            .map_err(err),
            Self::Ftp(f) => if dir { f.rmdir(p) } else { f.rm(p) }.map_err(err),
        }
    }
    pub fn rename(&mut self, p: &str, to: &str, overwrite: bool) -> Result<()> {
        match self {
            Self::Ssh(s) => s
                .rename(
                    Path::new(p),
                    Path::new(to),
                    Some(if overwrite {
                        ssh2::RenameFlags::OVERWRITE | ssh2::RenameFlags::ATOMIC
                    } else {
                        ssh2::RenameFlags::empty()
                    }),
                )
                .map_err(err),
            Self::Ftp(f) => f.rename(p, to).map_err(err),
        }
    }
    fn put(&mut self, path: &str, src: impl Read, progress: &Progress) -> Result<Hash> {
        match self {
            Self::Ssh(s) => {
                let mut file = s
                    .open_mode(
                        Path::new(path),
                        ssh2::OpenFlags::WRITE
                            | ssh2::OpenFlags::CREATE
                            | ssh2::OpenFlags::EXCLUSIVE,
                        0o600,
                        ssh2::OpenType::File,
                    )
                    .map_err(err)?;
                let hash = progress.copy(src, &mut file)?;
                file.close().map_err(err)?;
                Ok(hash)
            }
            Self::Ftp(f) => {
                let mut stream = f.put_with_stream(path).map_err(err)?;
                let result = progress.copy(src, &mut stream);
                // Closing the last data handle signals EOF to the FTP server.
                progress.handles().data.remove(&std::thread::current().id());
                let hash = result?;
                stream.finish().map_err(err)?;
                Ok(hash)
            }
        }
    }
    // Some FTP and SFTP v3 servers refuse rename onto an existing path. Move the
    // verified old file aside only if the staged file still exists. Roll
    // back on failure without ever unlinking the original to make room.
    fn replace(
        &mut self,
        temp: &str,
        path: &str,
        base: Hash,
        hash: Hash,
        progress: &Progress,
    ) -> Result<()> {
        let Err(reason) = self.rename(temp, path, true) else {
            return Ok(());
        };
        if self.download(temp, std::io::sink(), progress)? != hash
            || self.download(path, std::io::sink(), progress)? != base
        {
            return Err(reason);
        }
        progress.check()?;
        let backup = format!("{temp}.bak");
        {
            let mut sockets = progress.handles();
            if sockets.stopped {
                return Err(tr!("Cancelled", "İptal edildi").into());
            }
            sockets.replacing += 1;
        }
        let result = (|| {
            self.rename(path, &backup, false)?;
            if let Err(e) = self.rename(temp, path, false) {
                if let Err(rollback) = self.rename(&backup, path, false) {
                    return Err(format!("{e} · {backup} · {rollback}"));
                }
                return Err(e);
            }
            self.remove(&backup, false)
                .map_err(|e| format!("{e} · {backup}"))
        })();
        progress.handles().replacing -= 1;
        result
    }
    // Only a deliberate transfer can request replacement. Ctrl+S always uses
    // the original hash, and creation never truncates an existing file.
    pub(super) fn publish_transfer(
        &mut self,
        path: &str,
        src: impl Read,
        source: &str,
        progress: &Progress,
    ) -> Result<Option<Hash>> {
        let entries = self.list(super::parent_dir(path))?;
        self.publish_known(path, src, source, progress, &entries)
    }
    fn publish_known(
        &mut self,
        path: &str,
        src: impl Read,
        source: &str,
        progress: &Progress,
        entries: &[Entry],
    ) -> Result<Option<Hash>> {
        let name = path.rsplit('/').next().ok_or("path")?;
        let expected = if let Some(entry) = entries.iter().find(|e| e.name == name) {
            if entry.dir {
                return Err(format!(
                    "{path} · {}",
                    tr!("Incompatible target", "Hedef türü uyumsuz")
                ));
            }
            let local = Path::new(source);
            let choice = progress.decide(
                source,
                path,
                (conflict::local_time(local), entry.modified),
                (
                    std::fs::metadata(local).ok().map(|m| m.len()),
                    Some(entry.size),
                ),
            )?;
            match choice {
                Decision::Skip => {
                    progress.transferred(source, path, true);
                    return Ok(None);
                }
                Decision::Both => {
                    let new = (2..=entries.len() + 2)
                        .map(|n| conflict::numbered(name, n))
                        .find(|s| !entries.iter().any(|e| e.name.eq_ignore_ascii_case(s)))
                        .ok_or("name")?;
                    let _ = progress
                        .conflicts
                        .renamed
                        .set(super::join(super::parent_dir(path), &new));
                    let target = super::join(super::parent_dir(path), &new);
                    let hash = self.publish(&target, src, None, progress)?;
                    progress.transferred(source, &target, false);
                    return Ok(Some(hash));
                }
                _ => (),
            }
            let base = if choice == Decision::Backup {
                use std::io::Seek as _;
                let mut cache = tempfile::tempfile().map_err(err)?;
                let hash = self.download(path, &mut cache, progress)?;
                cache.rewind().map_err(err)?;
                conflict::backup(cache, path, progress)?;
                hash
            } else {
                self.download(path, std::io::sink(), progress)?
            };
            if choice == Decision::Different {
                use std::io::Seek as _;
                let mut cache = tempfile::tempfile().map_err(err)?;
                if progress.copy(src, &mut cache)? == base {
                    progress.skip();
                    progress.transferred(source, path, true);
                    return Ok(None);
                }
                cache.rewind().map_err(err)?;
                let hash = self.publish(path, cache, Some(base), progress)?;
                progress.transferred(source, path, false);
                return Ok(Some(hash));
            }
            Some(base)
        } else {
            None
        };
        let hash = self.publish(path, src, expected, progress)?;
        progress.transferred(source, path, false);
        Ok(Some(hash))
    }

    pub fn publish(
        &mut self,
        path: &str,
        src: impl Read,
        expected: Option<Hash>,
        progress: &Progress,
    ) -> Result<Hash> {
        let (parent, name) = path.rsplit_once('/').ok_or_else(|| "path".to_owned())?;
        let temp = format!("{parent}/.notepaddot-{}.tmp", super::vault::unique());
        let result = (|| {
            let hash = self.put(&temp, src, progress)?;
            if self.download(&temp, std::io::sink(), progress)? != hash {
                return Err("SHA-256".to_owned());
            }
            let conflict = || {
                tr!(
                    "Remote file changed or exists",
                    "Uzak dosya değişti veya mevcut"
                )
                .to_owned()
            };
            if let Some(base) = expected {
                if self.download(path, std::io::sink(), progress)? != base {
                    return Err(conflict());
                }
                if let Self::Ssh(s) = self {
                    let stat = s.lstat(Path::new(path)).map_err(err)?;
                    if !stat.is_file() {
                        return Err(conflict());
                    }
                    if let Some(mode) = stat.perm {
                        s.setstat(
                            Path::new(&temp),
                            ssh2::FileStat {
                                size: None,
                                uid: None,
                                gid: None,
                                perm: Some(mode & 0o777),
                                atime: None,
                                mtime: None,
                            },
                        )
                        .map_err(err)?;
                    }
                }
            } else if self
                .list(if parent.is_empty() { "/" } else { parent })?
                .iter()
                .any(|e| e.name.eq_ignore_ascii_case(name))
            {
                return Err(conflict());
            }
            progress.check()?;
            if let Some(base) = expected {
                self.replace(&temp, path, base, hash, progress)?;
            } else {
                self.rename(&temp, path, false)?;
            }
            Ok(hash)
        })();
        if result.is_err() {
            let _ = self.remove(&temp, false);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        net::TcpListener,
        sync::{Arc, mpsc},
    };
    #[test]
    fn cancel_interrupts_an_unresponsive_ftp_greeting() -> Result<()> {
        let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(err)?;
        let mut profile = Account::new();
        profile.name = "Test".into();
        profile.host = "127.0.0.1".into();
        profile.port = listener.local_addr().map_err(err)?.port();
        profile.protocol = Protocol::Ftp;
        profile.user = "user".into();
        profile.timeout = 30;
        let progress = Arc::new(Progress::default());
        let worker = progress.clone();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(connect(&profile, &worker).is_err());
        });
        let start = std::time::Instant::now();
        while progress.handles().control.is_empty() {
            if start.elapsed() > Duration::from_secs(4) {
                return Err("Missing connection".into());
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let (_peer, _) = listener.accept().map_err(err)?;
        assert!(progress.stop());
        assert!(rx.recv_timeout(Duration::from_secs(2)).map_err(err)?);
        assert!(progress.check().is_err());
        Ok(())
    }
    #[test]
    fn cancel_closes_the_passive_socket_and_releases_pause() -> Result<()> {
        let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(err)?;
        let mut data = TcpStream::connect(listener.local_addr().map_err(err)?).map_err(err)?;
        let (_peer, _) = listener.accept().map_err(err)?;
        let progress = Progress::default();
        progress.handles().watch(&data, true).map_err(err)?;
        data.set_read_timeout(Some(Duration::from_secs(5)))
            .map_err(err)?;
        progress.paused.store(true, Ordering::Relaxed);
        assert!(progress.stop());
        assert!(progress.stop());
        assert!(progress.check().is_err());
        assert!(!progress.paused.load(Ordering::Relaxed));
        let mut buf = [0; 1];
        let start = std::time::Instant::now();
        assert!(matches!(data.read(&mut buf), Ok(0) | Err(_)));
        assert!(start.elapsed() < Duration::from_secs(2));
        assert!(progress.handles().watch(&data, false).is_err());
        Ok(())
    }
}
