//! A single outstanding request per authenticated desktop. The RFB stream
//! has no transaction identifiers, so never reuse a timed-out reply channel.
mod moves;
use super::{Entry, Job, Progress, Result, browser::Edit, conflict::Decision, err};
use std::collections::HashMap;
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::mpsc,
    time::{Duration, SystemTime},
};
use tokio::sync::mpsc::Sender;
use vnc::X11Event;

pub(super) type Reply = (u8, Vec<u8>);
pub(super) struct Link {
    pub tx: Sender<X11Event>,
    pub rx: mpsc::Receiver<Reply>,
    pub failed: bool,
}
const CHUNK: u32 = 128 * 1024;
const LIMIT: usize = 50_000;
// TightVNC sends the Windows error as plain text in a failure (25) reply.
fn remote_lock(message: &str) -> bool {
    let message = message.trim().trim_end_matches('.');
    ["Error code 32", "Error code 33"]
        .iter()
        .any(|s| message.eq_ignore_ascii_case(s))
}
fn size_changed() -> String {
    tr!(
        "Remote file size changed. Refresh and retry.",
        "Uzak dosyanın boyutu değişti. Yenileyip yeniden deneyin."
    )
    .into()
}
fn read_error(remote: &str, message: String) -> String {
    if !remote_lock(&message) {
        return message;
    }
    let name = remote.rsplit('/').next().unwrap_or(remote);
    let hint = tr!(
        "Remote file in use. Save and close it on the remote computer, then retry.",
        "Uzak dosya kullanımda. Uzak bilgisayarda dosyayı kaydedip kapatın ve yeniden deneyin."
    );
    format!("{hint} · {name} ({message})")
}
fn local_error(path: &Path, error: &std::io::Error) -> String {
    if matches!(error.raw_os_error(), Some(32 | 33)) {
        let hint = tr!(
            "Close the file on this computer and retry.",
            "Bu bilgisayardaki dosyayı kapatıp yeniden deneyin."
        );
        return format!("{hint} · {} ({error})", path.display());
    }
    error.to_string()
}
fn invalid() -> String {
    tr!(
        "Invalid VNC path or response",
        "Geçersiz VNC yolu veya yanıtı"
    )
    .into()
}
fn exists() -> String {
    tr!(
        "Already exists. No overwrite",
        "Zaten var. Üzerine yazılmadı"
    )
    .into()
}
pub(super) fn validate(name: &str) -> Result<()> {
    let upper = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    if name.is_empty()
        || name.len() > 1024
        || name.ends_with(['.', ' '])
        || name.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|'])
        || name.chars().any(char::is_control)
        || matches!(
            upper.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        )
        || (upper.starts_with("COM") || upper.starts_with("LPT"))
            && upper.chars().count() == 4
            && upper.ends_with([
                '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', '¹', '²', '³',
            ])
    {
        return Err(invalid());
    }
    Ok(())
}
fn part<'a>(src: &mut &'a [u8], n: usize) -> Result<&'a [u8]> {
    let (head, tail) = src.split_at_checked(n).ok_or_else(invalid)?;
    *src = tail;
    Ok(head)
}
fn number(src: &mut &[u8]) -> Result<u32> {
    Ok(u32::from_be_bytes(part(src, 4)?.try_into().map_err(err)?))
}
fn listing(mut bytes: &[u8], root: bool) -> Result<Vec<Entry>> {
    let count = number(&mut bytes)? as usize;
    if count > LIMIT {
        return Err(invalid());
    }
    let mut entries = Vec::new();
    for _ in 0..count {
        let size = u64::from_be_bytes(part(&mut bytes, 8)?.try_into().map_err(err)?);
        let modified = u64::from_be_bytes(part(&mut bytes, 8)?.try_into().map_err(err)?);
        let flags = part(&mut bytes, 2)?[1];
        let dir = flags & 1 != 0;
        let n = number(&mut bytes)? as usize;
        let raw = std::str::from_utf8(part(&mut bytes, n)?).map_err(err)?;
        let name = raw.strip_suffix('\0').unwrap_or(raw);
        if name == "." || name == ".." {
            continue;
        }
        let name = if root {
            name.trim_end_matches(['\\', '/'])
        } else {
            name
        };
        if !(root
            && dir
            && name.len() == 2
            && name.ends_with(':')
            && name.as_bytes()[0].is_ascii_alphabetic())
        {
            validate(name)?;
        }
        entries.push(Entry {
            name: name.into(),
            dir,
            size,
            modified,
            hidden: false,
        });
    }
    if !bytes.is_empty() {
        return Err(invalid());
    }
    entries.sort_by_cached_key(|a| (!a.dir, a.name.to_lowercase()));
    Ok(entries)
}
pub(super) fn child(dir: &str, name: &str) -> String {
    format!("{}/{name}", dir.trim_end_matches('/'))
}
fn packet(code: u8) -> Vec<u8> {
    vec![252, 0, 1, code]
}
fn string(msg: &mut Vec<u8>, s: &str) -> Result<()> {
    if s.len() > 32767 || s.contains('\0') {
        return Err(invalid());
    }
    msg.extend_from_slice(&(s.len() as u32 + 1).to_be_bytes());
    msg.extend_from_slice(s.as_bytes());
    msg.push(0);
    Ok(())
}
fn path_msg(code: u8, path: &str) -> Result<Vec<u8>> {
    let mut msg = packet(code);
    if code == 2 {
        msg.push(0);
    }
    string(&mut msg, path)?;
    Ok(msg)
}
fn file_name(path: &Path) -> Result<&str> {
    let name = path
        .file_name()
        .and_then(|v| v.to_str())
        .ok_or_else(invalid)?;
    validate(name)?;
    Ok(name)
}
pub(super) fn modified(info: &fs::Metadata) -> u64 {
    info.modified()
        .ok()
        .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as u64)
}
pub(super) fn check_local(path: &Path) -> Result<fs::Metadata> {
    let meta = path.symlink_metadata().map_err(err)?;
    use std::os::windows::fs::MetadataExt as _;
    if meta.file_attributes() & 0x400 != 0 || !(meta.is_dir() || meta.is_file()) {
        return Err(invalid());
    }
    Ok(meta)
}

impl Link {
    fn ask(&mut self, msg: Vec<u8>, expected: u8) -> Result<Reply> {
        if self.failed {
            return Err(tr!(
                "Reconnect to transfer files",
                "Dosya aktarımı için yeniden bağlanın"
            )
            .into());
        }
        self.failed = true;
        self.tx.try_send(X11Event::FileTransfer(msg)).map_err(err)?;
        let (code, data) = self.rx.recv_timeout(Duration::from_secs(25)).map_err(err)?;
        if code == 25 {
            self.failed = false;
            return Err(String::from_utf8_lossy(&data)
                .chars()
                .filter(|c| !c.is_control())
                .take(512)
                .collect());
        }
        if code != expected && !(expected == 15 && code == 16) {
            return Err(invalid());
        }
        self.failed = false;
        Ok((code, data))
    }
    pub(super) fn list(&mut self, dir: &str) -> Result<Vec<Entry>> {
        let (_, data) = self.ask(path_msg(2, dir)?, 3)?;
        listing(&data, dir == "/")
    }
    fn finish(&mut self, modified: SystemTime) -> Result<()> {
        let mut end = packet(10);
        end.extend_from_slice(&[0, 0]);
        let ms = modified
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        end.extend_from_slice(&ms.to_be_bytes());
        self.ask(end, 11)?;
        Ok(())
    }
    fn rename(&mut self, source: &str, target: &str) -> Result<()> {
        let mut msg = path_msg(21, source)?;
        string(&mut msg, target)?;
        self.ask(msg, 22)?;
        Ok(())
    }
    fn install(&mut self, temp: &str, target: &str, old: Option<&Entry>, dir: &str) -> Result<()> {
        let Some(old) = old else {
            return self.rename(temp, target);
        };
        if !self.list(dir)?.iter().any(|e| {
            e.name == old.name && !e.dir && e.size == old.size && e.modified == old.modified
        }) {
            return Err(tr!("Target changed", "Hedef değişti").into());
        }
        let backup = child(dir, &format!(".np-{}.bak", crate::remote::vault::unique()));
        self.rename(target, &backup)?;
        if let Err(problem) = self.rename(temp, target) {
            if !self.failed && self.rename(&backup, target).is_ok() {
                return Err(problem);
            }
            return Err(format!(
                "{problem} · {} {backup}",
                tr!("Original file", "Önceki dosya")
            ));
        }
        self.ask(path_msg(19, &backup)?, 20)
            .map_err(|e| format!("{e} · {backup}"))?;
        Ok(())
    }
    fn names(&mut self, dir: &str) -> Result<HashMap<String, Entry>> {
        Ok(self
            .list(dir)?
            .into_iter()
            .map(|e| (e.name.to_lowercase(), e))
            .collect())
    }
    fn upload(
        &mut self,
        path: &Path,
        dir: &str,
        progress: &Progress,
        depth: usize,
        mut old: Option<&Entry>,
    ) -> Result<Option<String>> {
        progress.check(depth)?;
        let name = file_name(path)?;
        let mut target = child(dir, name);
        let info = check_local(path)?;
        if let Some(entry) = old
            && entry.dir != info.is_dir()
        {
            return Err(format!("{name} · {}", exists()));
        }
        if info.is_dir() {
            let existing = if old.is_some() {
                if !progress.conflicts.enabled() {
                    return Err(exists());
                }
                self.names(&target)?
            } else {
                self.ask(path_msg(17, &target)?, 18)?;
                HashMap::new()
            };
            for item in fs::read_dir(path).map_err(err)? {
                let p = item.map_err(err)?.path();
                self.upload(
                    &p,
                    &target,
                    progress,
                    depth + 1,
                    existing.get(&file_name(&p)?.to_lowercase()),
                )?;
            }
            return Ok(None);
        }
        if let Some(entry) = old {
            match progress.conflicts.resolve(
                &target,
                name,
                (modified(&info), info.len()),
                (entry.modified, entry.size),
                progress,
            )? {
                Decision::Skip => return Ok(None),
                Decision::New(n) => {
                    target = child(dir, &n);
                    old = None;
                }
                Decision::Replace => {}
            }
        }
        let mut file = fs::File::open(path).map_err(err)?;
        let temp = child(dir, &format!(".np-{}.part", crate::remote::vault::unique()));
        let mut start = path_msg(6, &temp)?;
        start.push(1);
        start.extend_from_slice(&0u64.to_be_bytes());
        self.ask(start, 7)?;
        let write = (|| -> Result<()> {
            let mut buf = vec![0; CHUNK as usize];
            let mut left = info.len();
            while left != 0 {
                progress.check_cancel()?;
                let len = left.min(u64::from(CHUNK)) as usize;
                file.read_exact(&mut buf[..len]).map_err(err)?;
                let mut msg = packet(8);
                msg.push(0);
                for _ in 0..2 {
                    msg.extend_from_slice(&(len as u32).to_be_bytes());
                }
                msg.extend_from_slice(&buf[..len]);
                self.ask(msg, 9)?;
                progress.advance(len);
                left -= len as u64;
            }
            if file.metadata().map_err(err)?.len() != info.len() {
                return Err(invalid());
            }
            Ok(())
        })();
        let close = self.finish(info.modified().unwrap_or_else(|_| SystemTime::now()));
        let result = write.and(close).and_then(|()| {
            progress.check_cancel()?;
            self.install(&temp, &target, old, dir)
        });
        if result.is_err() && !self.failed {
            let _ = self.ask(path_msg(19, &temp)?, 20);
        }
        result.map(|()| Some(target))
    }
    fn open_read(&mut self, remote: &str, progress: &Progress) -> Result<()> {
        let mut start = path_msg(12, remote)?;
        start.extend_from_slice(&0u64.to_be_bytes());
        // Retry only a rejected open. Never replay a chunk, a write, or an
        // unanswered command on this unnumbered stream.
        let mut backoff = [250, 750, 1500].into_iter();
        loop {
            progress.check_cancel()?;
            let Err(e) = self.ask(start.clone(), 13) else {
                return Ok(());
            };
            if self.failed || !remote_lock(&e) {
                return Err(e);
            }
            let Some(delay) = backoff.next() else {
                return Err(read_error(remote, e));
            };
            progress.waiting_for_file.store(true, super::Relaxed);
            for _ in 0..delay / 50 {
                progress.check_cancel()?;
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    }
    fn read_file(
        &mut self,
        remote: &str,
        size: u64,
        progress: &Progress,
        mut consume: impl FnMut(&[u8]) -> Result<()>,
    ) -> Result<()> {
        let opened = self.open_read(remote, progress);
        progress.waiting_for_file.store(false, super::Relaxed);
        opened?;
        let mut left = size;
        loop {
            progress.check_cancel()?;
            let mut req = packet(14);
            req.push(0);
            req.extend_from_slice(&CHUNK.to_be_bytes());
            let (code, data) = self.ask(req, 15).map_err(|e| read_error(remote, e))?;
            if code == 16 {
                if left != 0 {
                    return Err(size_changed());
                }
                break;
            }
            if data.is_empty() || data.len() > CHUNK as usize {
                return Err(invalid());
            }
            left = left
                .checked_sub(data.len() as u64)
                .ok_or_else(size_changed)?;
            consume(&data)?;
        }
        Ok(())
    }
    fn download(
        &mut self,
        dir: &str,
        item: &Entry,
        local: &Path,
        progress: &Progress,
        depth: usize,
    ) -> Result<Option<PathBuf>> {
        progress.check(depth)?;
        validate(&item.name)?;
        let remote = child(dir, &item.name);
        let mut target = local.join(&item.name);
        let mut replace = None;
        if target.try_exists().map_err(err)? {
            let meta = check_local(&target)?;
            if item.dir != meta.is_dir() {
                return Err(exists());
            }
            if item.dir {
                for child in self.list(&remote)? {
                    self.download(&remote, &child, &target, progress, depth + 1)?;
                }
                return Ok(None);
            }
            match progress.conflicts.resolve(
                &target.display().to_string(),
                &item.name,
                (item.modified, item.size),
                (modified(&meta), meta.len()),
                progress,
            )? {
                Decision::Skip => return Ok(None),
                Decision::New(n) => target = local.join(n),
                Decision::Replace => replace = Some(meta),
            }
        }
        if item.dir {
            let staging = tempfile::tempdir_in(local).map_err(err)?;
            for child in self.list(&remote)? {
                self.download(&remote, &child, staging.path(), progress, depth + 1)?;
            }
            progress.check_cancel()?;
            fs::rename(staging.path(), target).map_err(err)?;
            return Ok(None);
        }
        let mut file = tempfile::NamedTempFile::new_in(local).map_err(err)?;
        self.read_file(&remote, item.size, progress, |bytes| {
            file.write_all(bytes).map_err(err)?;
            progress.advance(bytes.len());
            Ok(())
        })?;
        progress.check_cancel()?;
        file.flush().map_err(err)?;
        if item.modified > 0
            && let Some(t) =
                SystemTime::UNIX_EPOCH.checked_add(Duration::from_millis(item.modified))
        {
            file.as_file().set_modified(t).map_err(err)?;
        }
        if let Some(old) = replace {
            let current = check_local(&target)?;
            if current.len() != old.len() || modified(&current) != modified(&old) {
                return Err(tr!("Target changed", "Hedef değişti").into());
            }
            file.persist(&target)
                .map_err(|e| local_error(&target, &e.error))?;
        } else {
            file.persist_noclobber(&target)
                .map_err(|e| local_error(&target, &e.error))?;
        }
        Ok(Some(target))
    }
    // Saving an open spreadsheet can replace it with a different-sized file.
    // Refresh on explicit retry only, before resolving any overwrite conflict.
    pub(super) fn retry(&mut self, dir: &str, job: &Job, progress: &Progress) -> Result<Done> {
        let Job::Download(items, folder) = job else {
            return self.run(dir, job, progress);
        };
        progress.check_cancel()?;
        let mut files: HashMap<_, _> = self
            .list(dir)?
            .into_iter()
            .map(|entry| (entry.name.clone(), entry))
            .collect();
        let current = items
            .iter()
            .map(|old| {
                files
                    .remove(&old.name)
                    .filter(|e| e.dir == old.dir)
                    .ok_or_else(|| {
                        format!(
                            "{} · {}",
                            tr!(
                                "Remote item changed or missing",
                                "Uzak öğe değişti veya bulunamadı"
                            ),
                            old.name
                        )
                    })
            })
            .collect::<Result<Vec<_>>>()?;
        let total = current.iter().try_fold(
            0u64,
            |n, e| if e.dir { None } else { n.checked_add(e.size) },
        );
        progress.total.store(total.unwrap_or(0), super::Relaxed);
        self.run(dir, &Job::Download(current, folder.clone()), progress)
    }
    pub fn run(&mut self, dir: &str, job: &Job, progress: &Progress) -> Result<Done> {
        progress.check_cancel()?;
        match job {
            Job::Paste(p) => self.paste(p, progress)?,
            Job::Edit(action) => {
                if dir == "/" {
                    return Err(invalid());
                }
                match action {
                    Edit::Create(name) => {
                        validate(name)?;
                        self.ask(path_msg(17, &child(dir, name))?, 18)?;
                    }
                    Edit::Rename(from, to) => {
                        validate(from)?;
                        validate(to)?;
                        self.rename(&child(dir, from), &child(dir, to))?;
                    }
                    Edit::Delete(names) => {
                        for name in names {
                            progress.check_cancel()?;
                            validate(name)?;
                            let path = child(dir, name);
                            self.ask(path_msg(19, &path)?, 20)?;
                        }
                    }
                }
                return self.list(dir).map(Done::List);
            }
            Job::Receive(paths, seq) => {
                let mut existing = self.names(dir)?;
                let items = paths
                    .iter()
                    .map(|p| {
                        let (parent, leaf) = p.rsplit_once('/').ok_or_else(invalid)?;
                        if parent != dir {
                            return Err(invalid());
                        }
                        existing.remove(&leaf.to_lowercase()).ok_or_else(invalid)
                    })
                    .collect::<Result<Vec<_>>>()?;
                return self.run(dir, &Job::Copy(items, *seq), progress);
            }
            Job::Home(spec) => return self.home(spec).map(|(path, rows)| Done::Home(path, rows)),
            Job::List => return self.list(dir).map(Done::List),
            Job::Upload(paths) => {
                if dir == "/" {
                    return Err(invalid());
                }
                let existing = self.names(dir)?;
                let mut names = std::collections::HashSet::new();
                let mut total = Some(0u64);
                for p in paths {
                    progress.check_cancel()?;
                    let meta = check_local(p)?;
                    total = if meta.is_file() {
                        total.and_then(|n| n.checked_add(meta.len()))
                    } else {
                        None
                    };
                    let name = file_name(p)?;
                    if !names.insert(name.to_lowercase()) {
                        return Err(format!("{name} · {}", exists()));
                    }
                }
                progress.total.store(total.unwrap_or(0), super::Relaxed);
                for p in paths {
                    self.upload(
                        p,
                        dir,
                        progress,
                        0,
                        existing.get(&file_name(p)?.to_lowercase()),
                    )?;
                }
            }
            Job::Download(items, folder) => {
                check_local(folder)?;
                for item in items {
                    self.download(dir, item, folder, progress, 0)?;
                }
            }
            Job::Copy(items, sequence) => {
                let temp = tempfile::Builder::new()
                    .prefix("Notepad-VNC-")
                    .tempdir()
                    .map_err(err)?;
                let mut paths = Vec::new();
                for item in items {
                    self.download(dir, item, temp.path(), progress, 0)?;
                    paths.push(temp.path().join(&item.name));
                }
                return Ok(Done::Copy(temp, paths, *sequence));
            }
        }
        Ok(Done::Transfer)
    }
}
pub(super) enum Done {
    Home(String, Vec<Entry>),
    List(Vec<Entry>),
    Copy(tempfile::TempDir, Vec<PathBuf>, u32),
    Transfer,
}
