use super::*;
use crate::remote::Protocol;
use std::time::Instant;

fn wait(console: &Session, condition: impl Fn(&Screen) -> bool) -> Result<()> {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        {
            let s = console.screen.lock().map_err(|_| "screen")?;
            if condition(&s) {
                return Ok(());
            }
            if let Some(e) = &s.error {
                return Err(e.clone());
            }
        }
        if Instant::now() > deadline {
            return Err("SSH fixture timed out".into());
        }
        std::thread::sleep(Duration::from_millis(15));
    }
}

#[test]
#[ignore = "requires the isolated servers from tools/remote-fixture.py"]
fn loopback_interactive_shells() -> Result<()> {
    let ctx = egui::Context::default();
    let mut a = Account::new();
    a.protocol = Protocol::Ssh;
    a.host = "127.0.0.1".into();
    a.name = "fixture".into();
    a.user = a.name.clone();
    a.port = std::env::var("TEST_SSH_PORT")
        .map_err(err)?
        .parse()
        .map_err(err)?;
    a.secret = std::env::var("TEST_TRANSFER_PASSWORD").map_err(err)?;
    let probe = start(&ctx, a.clone(), Arc::default());
    wait(&probe, |s| s.ended)?;
    let pin = probe
        .screen
        .lock()
        .map_err(|_| "screen")?
        .verify
        .clone()
        .ok_or("pin")?;
    a.pinned = "different".into();
    let changed = start(&ctx, a.clone(), Arc::default());
    wait(&changed, |s| s.ended && s.error.is_some() && !s.ready)?;
    a.pinned = pin;
    let mut invalid = a.clone();
    invalid.secret = "deliberately-wrong".into();
    let rejected = start(&ctx, invalid, Arc::default());
    wait(&rejected, |s| s.ended && s.error.is_some() && !s.ready)?;
    let mut limited = a.clone();
    limited.port = std::env::var("TEST_SSH_RESTRICTED_PORT")
        .map_err(err)?
        .parse()
        .map_err(err)?;
    let restricted = start(&ctx, limited, Arc::default());
    wait(&restricted, |s| s.ended && s.error.is_some() && !s.ready)?;
    let stop = Arc::new(Progress::default());
    let one = start(&ctx, a.clone(), stop.clone());
    wait(&one, |s| {
        s.ready && s.parser.screen().contents().contains("READY")
    })?;
    a.secret.clear();
    a.key = std::env::var("TEST_SSH_KEY").map_err(err)?;
    let two = start(&ctx, a.clone(), Arc::default());
    wait(&two, |s| {
        s.ready && s.parser.screen().contents().contains("READY")
    })?;
    one.sender
        .send(Request::Resize(PtySize {
            cols: 110,
            rows: 30,
            ..Default::default()
        }))
        .map_err(err)?;
    one.sender
        .send(Request::Input("Türkçe\r".as_bytes().to_vec()))
        .map_err(err)?;
    two.sender
        .send(Request::Input(b"second\r".to_vec()))
        .map_err(err)?;
    wait(&one, |s| {
        s.parser.screen().size().0.get() == 30
            && s.parser.screen().contents().contains("ECHO Türkçe")
    })?;
    wait(&two, |s| {
        s.parser.screen().contents().contains("ECHO second")
    })?;
    assert!(
        !two.screen
            .lock()
            .map_err(|_| "screen")?
            .parser
            .screen()
            .contents()
            .contains("Türkçe")
    );
    stop.stop();
    wait(&one, |s| s.ended)?;
    two.sender
        .send(Request::Input(b"quit\r".to_vec()))
        .map_err(err)?;
    wait(&two, |s| s.ended)?;
    let fresh = start(&ctx, a, Arc::default());
    wait(&fresh, |s| {
        s.ready && s.parser.screen().contents().contains("READY")
    })?;
    assert!(
        !fresh
            .screen
            .lock()
            .map_err(|_| "screen")?
            .parser
            .screen()
            .contents()
            .contains("second")
    );
    Ok(())
}

#[test]
#[ignore = "requires the isolated servers from tools/remote-fixture.py"]
fn loopback_password_only_key_exchanges() -> Result<()> {
    use super::super::{Connection, connect};

    let ctx = egui::Context::default();
    let ports = std::env::var("TEST_SSH_PASSWORD_PORTS").map_err(err)?;
    let mut count = 0;
    for entry in ports.split(',') {
        let (kex, port) = entry.split_once(':').ok_or("missing test port")?;
        let mut a = Account::new();
        a.host = "127.0.0.1".into();
        a.name = kex.into();
        a.user = "fixture".into();
        a.secret = std::env::var("TEST_TRANSFER_PASSWORD").map_err(err)?;
        a.port = port.parse().map_err(err)?;
        let progress = Progress::default();
        let Connection::Verify(pin) = connect(&a, &progress).map_err(|e| format!("{kex} · {e}"))?
        else {
            return Err("missing host verification".into());
        };
        a.pinned = pin;
        assert!(matches!(connect(&a, &progress)?, Connection::Ready(_)));
        a.protocol = Protocol::Ssh;
        assert!(a.key.is_empty());
        let stop = Arc::new(Progress::default());
        let session = start(&ctx, a, stop.clone());
        wait(&session, |s| {
            s.ready && s.parser.screen().contents().contains("READY")
        })
        .map_err(|e| format!("{kex} · {e}"))?;
        stop.stop();
        wait(&session, |s| s.ended)?;
        count += 1;
    }
    assert!(count >= 3);
    Ok(())
}
