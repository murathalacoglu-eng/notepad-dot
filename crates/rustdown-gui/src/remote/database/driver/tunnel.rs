use super::super::{Profile, Result, invalid};
use crate::remote::{Account, Progress, server};
use std::{
    io::{ErrorKind, Read, Write},
    net::TcpListener,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};
pub(super) struct Tunnel {
    pub port: u16,
    closed: Arc<AtomicBool>,
}
impl Drop for Tunnel {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::Release);
    }
}
impl Tunnel {
    pub fn start(a: &Account, p: &Profile) -> Result<Self> {
        let (stream, _) = server::dial(a, &Progress::default())?;
        let session = server::authenticate(a, stream)?.map_err(|_| {
            tr!(
                "Verify the host first in SSH",
                "Önce SSH sekmesinde sunucuyu doğrulayın"
            )
            .to_string()
        })?;
        let mut channel = session
            .channel_direct_tcpip(&p.host, p.port, None)
            .map_err(super::err)?;
        let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(super::err)?;
        let port = listener.local_addr().map_err(super::err)?.port();
        listener.set_nonblocking(true).map_err(super::err)?;
        let closed = Arc::new(AtomicBool::new(false));
        let signal = closed.clone();
        thread::Builder::new()
            .name("db-ssh".into())
            .spawn(move || {
                while !signal.load(Ordering::Acquire) {
                    match listener.accept() {
                        Ok((mut local, _)) => {
                            drop(listener);
                            session.set_blocking(false);
                            if local.set_nonblocking(true).is_err() {
                                return;
                            }
                            let mut up = Vec::new();
                            let mut down = Vec::new();
                            while !signal.load(Ordering::Acquire) {
                                let a = pump(&mut local, &mut channel, &mut up);
                                let b = pump(&mut channel, &mut local, &mut down);
                                if a.is_err() || b.is_err() {
                                    break;
                                }
                                if a == Ok(false) && b == Ok(false) {
                                    thread::sleep(Duration::from_millis(3));
                                }
                            }
                            return;
                        }
                        Err(e) if e.kind() == ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(5));
                        }
                        Err(_) => return,
                    }
                }
            })
            .map_err(super::err)?;
        Ok(Self { port, closed })
    }
}
fn pump(mut input: impl Read, mut output: impl Write, buf: &mut Vec<u8>) -> Result<bool> {
    if buf.is_empty() {
        let mut chunk = [0; 16384];
        match input.read(&mut chunk) {
            Ok(0) => return Err(invalid()),
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            Err(e) if e.kind() == ErrorKind::WouldBlock => return Ok(false),
            Err(e) => return Err(super::err(e)),
        }
    }
    match output.write(buf) {
        Ok(n) => {
            buf.drain(..n);
            Ok(n != 0)
        }
        Err(e) if e.kind() == ErrorKind::WouldBlock => Ok(false),
        Err(e) => Err(super::err(e)),
    }
}
