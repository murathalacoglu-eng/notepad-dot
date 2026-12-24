//! Read the public leaf only after Windows reports an untrusted issuer.
//! No database login, client identity or global Windows trust changes here.
use super::{Engine, Profile, Result, driver::err, invalid};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use schannel::{
    schannel_cred::{self, Direction},
    tls_stream,
};
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Write},
    net::{TcpStream, ToSocketAddrs},
    sync::mpsc,
    time::Duration,
};

pub fn issuer_error(message: &str) -> bool {
    ["-2146762487", "-2146762486", "-2146893019"]
        .iter()
        .any(|code| message.contains(code))
}

fn negotiate(s: &mut TcpStream, e: Engine) -> Result<()> {
    if e == Engine::PostgreSQL {
        s.write_all(&[0, 0, 0, 8, 4, 210, 22, 47]).map_err(err)?;
        let mut response = [0];
        s.read_exact(&mut response).map_err(err)?;
        if response != [b'S'] {
            return Err(invalid());
        }
    } else if e.mysql() {
        let mut header = [0; 4];
        s.read_exact(&mut header).map_err(err)?;
        if header[2..] != [0, 0] {
            return Err(invalid());
        }
        let mut hello = vec![0; usize::from(u16::from_le_bytes([header[0], header[1]]))];
        s.read_exact(&mut hello).map_err(err)?;
        if hello.first() != Some(&10) {
            return Err(invalid());
        }
        let cap = hello.iter().position(|&b| b == 0).ok_or_else(invalid)? + 14;
        if hello.get(cap + 1).is_none_or(|&b| b & 8 == 0) {
            return Err(invalid());
        }
        // Protocol 4.1 SSLRequest. The authentication packet is never sent.
        let mut packet = [0; 36];
        packet[..4].copy_from_slice(&[32, 0, 0, 1]);
        packet[4..8].copy_from_slice(&0x0000_aa01_u32.to_le_bytes());
        packet[8..12].copy_from_slice(&0x0100_0000_u32.to_le_bytes());
        packet[12] = 33;
        s.write_all(&packet).map_err(err)?;
    } else {
        return Err(invalid());
    }
    Ok(())
}
pub fn inspect(p: &Profile) -> Result<String> {
    if !p.tls || !p.ssh.is_empty() || p.engine == Engine::SQLite {
        return Err(invalid());
    }
    let timeout = Duration::from_secs(p.timeout.clamp(1, 5).into());
    let mut s = (p.host.as_str(), p.port)
        .to_socket_addrs()
        .map_err(err)?
        .take(3)
        .find_map(|addr| TcpStream::connect_timeout(&addr, timeout).ok())
        .ok_or_else(invalid)?;
    s.set_read_timeout(Some(timeout)).map_err(err)?;
    s.set_write_timeout(Some(timeout)).map_err(err)?;
    negotiate(&mut s, p.engine)?;
    let cred = schannel_cred::Builder::new()
        .acquire(Direction::Outbound)
        .map_err(err)?;
    let (tx, rx) = mpsc::channel();
    let mut builder = tls_stream::Builder::new();
    builder
        .domain(&p.host)
        .verify_callback(move |verification| {
            let result = verification.result();
            if let Err(e) = &result
                && issuer_error(&e.to_string())
                && let Some(leaf) = verification.chain().and_then(|c| c.get(0))
                && leaf.to_der().len() <= 65536
            {
                let _ = tx.send(STANDARD.encode(leaf.to_der()));
            }
            result
        });
    let _ = builder.connect(cred, s);
    rx.try_recv().map_err(|_| invalid())
}
pub fn fingerprint(data: &str) -> String {
    STANDARD
        .decode(data)
        .map(|bytes| format!("{:X}", Sha256::digest(bytes)))
        .unwrap_or_default()
}
pub fn der(data: &str) -> Result<Vec<u8>> {
    if data.len() > 90_000 {
        return Err(invalid());
    }
    let bytes = STANDARD.decode(data).map_err(err)?;
    native_tls::Certificate::from_der(&bytes).map_err(err)?;
    Ok(bytes)
}
pub fn mysql_file(p: &Profile) -> Result<Option<tempfile::NamedTempFile>> {
    if !p.engine.mysql() || !p.tls || p.trusted_server.is_empty() {
        return Ok(None);
    }
    let mut tmp = tempfile::NamedTempFile::new().map_err(err)?;
    tmp.write_all(&der(&p.trusted_server)?).map_err(err)?;
    Ok(Some(tmp))
}
