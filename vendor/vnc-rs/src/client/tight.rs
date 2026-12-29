//! Optional TightVNC 2.x interaction capabilities (RFB 3.8).
use super::{auth::SecurityType, messages::ServerMsg};
use crate::VncError;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

pub(super) async fn negotiate<S: AsyncRead + AsyncWrite + Unpin>(
    io: &mut S,
    offered: &[SecurityType],
) -> Result<bool, VncError> {
    SecurityType::Tight.write(io).await?;
    // TightVNC Windows uses an empty tunnel list.
    if io.read_u32().await? != 0 {
        return Err(VncError::ConnectError);
    }
    let count = io.read_u32().await?;
    if count == 0 && offered.contains(&SecurityType::None) {
        return Ok(true);
    }
    if count > 64 {
        return Err(VncError::ConnectError);
    }
    let mut vnc = false;
    for _ in 0..count {
        let mut record = [0; 16];
        io.read_exact(&mut record).await?;
        vnc |= &record == b"\0\0\0\x02STDVVNCAUTH_";
    }
    if !vnc || !offered.contains(&SecurityType::VncAuth) {
        return Err(VncError::ConnectError);
    }
    io.write_u32(2).await?;
    Ok(false)
}

pub(super) async fn files_available<S: AsyncRead + Unpin>(io: &mut S) -> Result<bool, VncError> {
    let rx = usize::from(io.read_u16().await?);
    let tx = usize::from(io.read_u16().await?);
    let n = rx + tx + usize::from(io.read_u16().await?);
    io.read_u16().await?;
    if n > 4096 {
        return Err(VncError::WrongServerMessage);
    }
    let mut found = 0u32;
    for i in 0..n {
        let mut record = [0; 16];
        io.read_exact(&mut record).await?;
        if i >= rx + tx || record[..3] != [252, 0, 1] || &record[4..8] != b"TGHT" {
            continue;
        }
        let code = record[3];
        let client = matches!(code, 2 | 6 | 8 | 10 | 12 | 14 | 17 | 19 | 21);
        if (i >= rx) != client || code > 25 {
            continue;
        }
        if &record[8..] == SIGNATURES[code as usize] {
            found |= 1 << code;
        }
    }
    Ok([
        2, 3, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 25,
    ]
    .iter()
    .all(|code| found & (1 << code) != 0))
}
const SIGNATURES: [&[u8; 8]; 26] = [
    b"FTCCSRST",
    b"FTSCSRLY",
    b"FTCFLRST",
    b"FTSFLRLY",
    b"FTCM5RST",
    b"FTSM5RLY",
    b"FTCFURST",
    b"FTSFURLY",
    b"FTCUDRST",
    b"FTSUDRLY",
    b"FTCUERST",
    b"FTSUERLY",
    b"FTCFDRST",
    b"FTSFDRLY",
    b"FTCDDRST",
    b"FTSDDRLY",
    b"FTSDERLY",
    b"FTCMDRST",
    b"FTSMDRLY",
    b"FTCFRRST",
    b"FTSFTRLY",
    b"FTCFMRST",
    b"FTSFMRLY",
    b"FTCDSRST",
    b"FTSDSRLY",
    b"FTLRFRLY",
];

pub(super) async fn reply<S: AsyncRead + Unpin>(io: &mut S) -> Result<ServerMsg, VncError> {
    if io.read_u16().await? != 1 {
        return Err(VncError::WrongServerMessage);
    }
    let code = io.read_u8().await?;
    let length = match code {
        3 | 15 => {
            let compressed = io.read_u8().await?;
            let size = io.read_u32().await?;
            let raw = io.read_u32().await?;
            let max = if code == 3 {
                8 * 1024 * 1024
            } else {
                256 * 1024
            };
            if compressed != 0 || size != raw || size > max {
                return Err(VncError::WrongServerMessage);
            }
            size
        }
        7 | 9 | 11 | 13 | 18 | 20 | 22 => 0,
        16 => 9,
        25 => io.read_u32().await?,
        _ => return Err(VncError::WrongServerMessage),
    };
    if code == 25 && length > 65536 {
        return Err(VncError::WrongServerMessage);
    }
    let mut data = vec![0; length as usize];
    io.read_exact(&mut data).await?;
    Ok(ServerMsg::FileTransfer(code, data))
}
