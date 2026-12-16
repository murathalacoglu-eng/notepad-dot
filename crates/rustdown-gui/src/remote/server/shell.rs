//! The shell has its own transport, independent of the SFTP job queue.
use super::{Account, Progress, Result, authenticate, dial, err};
use crate::terminal::{Request, Screen, Session};
use eframe::egui;
use portable_pty::PtySize;
use std::{
    io::{ErrorKind, Read, Write},
    num::NonZeroU16,
    sync::{Arc, Mutex, mpsc},
    time::Duration,
};
use zeroize::Zeroize as _;
#[cfg(test)]
mod tests;

pub(in crate::remote) fn start(
    ctx: &egui::Context,
    account: Account,
    stop: Arc<Progress>,
) -> Session {
    let size = PtySize {
        cols: 90,
        rows: 18,
        ..Default::default()
    };
    let mut initial = Screen::default();
    if let (Some(rows), Some(cols)) = (NonZeroU16::new(size.rows), NonZeroU16::new(size.cols)) {
        initial.parser = vt100::Parser::new(rows, cols, 2000);
    }
    let screen = Arc::new(Mutex::new(initial));
    let output = screen.clone();
    let (sender, rx) = mpsc::sync_channel(128);
    let repaint = ctx.clone();
    if let Err(e) = std::thread::Builder::new()
        .name("ssh-terminal".into())
        .spawn(move || {
            let result = run(account, &stop, &output, &rx, &repaint, size);
            // Ended tabs retain their screen for inspection, not a socket.
            stop.stop();
            if let Ok(mut s) = output.lock() {
                s.ready = false;
                s.ended = true;
                s.error = result.err();
            }
            repaint.request_repaint();
        })
        && let Ok(mut s) = screen.lock()
    {
        s.ended = true;
        s.error = Some(e.to_string());
    }
    Session {
        screen,
        sender,
        size,
        selection: None,
        remote: true,
    }
}

fn run(
    mut a: Account,
    stop: &Progress,
    screen: &Mutex<Screen>,
    rx: &mpsc::Receiver<Request>,
    ctx: &egui::Context,
    size: PtySize,
) -> Result<()> {
    if !a.shell_enabled() {
        return Err(tr!("Read only", "Salt okunur").into());
    }
    let (stream, _) = dial(&a, stop)?;
    let _ = stream.set_nodelay(true);
    let auth = authenticate(&a, stream);
    a.secret.zeroize();
    let session = match auth? {
        Ok(s) => s,
        Err(key) => {
            if let Ok(mut s) = screen.lock() {
                s.verify = Some(key);
            }
            return Ok(());
        }
    };
    stop.check()?;
    let denied = |e: ssh2::Error| {
        format!(
            "{} · {e}",
            tr!(
                "Shell access denied. SFTP may still work.",
                "Kabuk erişimi reddedildi. SFTP çalışabilir."
            )
        )
    };
    let mut channel = session.channel_session().map_err(denied)?;
    channel
        .handle_extended_data(ssh2::ExtendedData::Merge)
        .map_err(err)?;
    channel
        .request_pty(
            "xterm-256color",
            None,
            Some((size.cols.into(), size.rows.into(), 0, 0)),
        )
        .and_then(|()| channel.shell())
        .map_err(denied)?;
    session.set_blocking(false);
    if let Ok(mut s) = screen.lock() {
        s.ready = true;
    }
    ctx.request_repaint();
    let mut buf = [0; 16 * 1024];
    let mut pending = None;
    let mut sent = 0;
    let mut wait = Duration::ZERO;
    loop {
        stop.check()?;
        if pending.is_none() {
            match rx.recv_timeout(wait) {
                Ok(request) => pending = Some(request),
                Err(mpsc::RecvTimeoutError::Timeout) => (),
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        } else if !wait.is_zero() {
            std::thread::sleep(wait);
        }
        wait = Duration::from_millis(18);
        // Retry the same buffer on EAGAIN. Do not discard partial writes.
        if let Some(request) = &pending {
            let done = match request {
                Request::Resize(dim) => {
                    match channel.request_pty_size(dim.cols.into(), dim.rows.into(), None, None) {
                        Ok(()) => {
                            if let (Ok(mut s), Some(rows), Some(cols)) = (
                                screen.lock(),
                                NonZeroU16::new(dim.rows),
                                NonZeroU16::new(dim.cols),
                            ) {
                                s.parser.set_size(rows, cols);
                            }
                            ctx.request_repaint();
                            true
                        }
                        Err(e) if e.code() == ssh2::ErrorCode::Session(-37) => false,
                        Err(e) => return Err(err(e)),
                    }
                }
                Request::Input(bytes) => match channel.write(&bytes[sent..]) {
                    Ok(0) => break,
                    Ok(n) => {
                        sent += n;
                        wait = Duration::ZERO;
                        sent == bytes.len()
                    }
                    Err(e) if e.kind() == ErrorKind::WouldBlock => false,
                    Err(e) => return Err(err(e)),
                },
            };
            if done {
                pending = None;
                sent = 0;
            }
        }
        match channel.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                if let Ok(mut s) = screen.lock() {
                    s.parser.process(&buf[..n]);
                }
                ctx.request_repaint();
                wait = Duration::ZERO;
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                if channel.eof() {
                    break;
                }
            }
            Err(e) => return Err(err(e)),
        }
    }
    let _ = channel.close();
    Ok(())
}
