//! Failed ordinary saves can be recovered from the original account and path.
//! Keep neither names nor contents in plaintext in the session directory.
use super::{Account, Encoding, Result, err, vault};
use sha2::{Digest as _, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub(super) fn location(account: &Account, path: &str) -> Option<PathBuf> {
    let mut sha = Sha256::new();
    for part in [
        account.id.as_str(),
        &account.host,
        &account.user,
        account.protocol.label(),
        path,
    ] {
        sha.update(part.as_bytes());
        sha.update([0]);
    }
    sha.update(account.port.to_be_bytes());
    let key = sha.finalize();
    Some(
        crate::app_identity::local_data_dir()?
            .join("recovery")
            .join(format!("{key:x}.npdraft")),
    )
}

pub(super) fn store(path: &Path, enc: Encoding, text: &str) -> Result<()> {
    let plain = zeroize::Zeroizing::new(format!("{}\n{text}", enc.label()));
    let sealed = crate::win_ffi::protect_profile(plain.as_bytes(), true).map_err(err)?;
    vault::write(path, &sealed)
}

pub(super) fn read(path: &Path) -> Result<(Encoding, String)> {
    let data = fs::read(path).map_err(err)?;
    let plain =
        zeroize::Zeroizing::new(crate::win_ffi::protect_profile(&data, false).map_err(err)?);
    let (label, text) = std::str::from_utf8(&plain)
        .map_err(err)?
        .split_once('\n')
        .ok_or_else(|| "npdraft".to_owned())?;
    Ok((
        Encoding::named(label).ok_or_else(|| "npdraft".to_owned())?,
        text.to_owned(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_protects_recovery_text() -> Result<()> {
        let dir = tempfile::tempdir().map_err(err)?;
        let path = dir.path().join("sample");
        let sample = "Türkçe secret\nİade\r\n";
        let codec = Encoding::Other("Windows-1254");
        store(&path, codec, sample)?;
        assert!(
            !fs::read(&path)
                .map_err(err)?
                .windows(6)
                .any(|s| s == b"secret")
        );
        assert_eq!(read(&path)?, (codec, sample.to_owned()));
        Ok(())
    }
}
