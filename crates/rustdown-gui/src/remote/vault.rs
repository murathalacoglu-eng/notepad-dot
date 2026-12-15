use super::{Account, Result};
use chacha20poly1305::{
    KeyInit as _, XChaCha20Poly1305,
    aead::{Aead as _, OsRng, rand_core::RngCore as _},
};
use serde::{Deserialize, Serialize};
use std::{fs, io::Write as _, path::Path};
use zeroize::Zeroizing;
#[derive(Serialize, Deserialize)]
struct Profiles {
    accounts: Vec<Account>,
}
const SIGN: &[u8] = b"NPDV1";
pub(super) fn unique() -> String {
    format!("{:016x}{:016x}", OsRng.next_u64(), OsRng.next_u64())
}
fn error() -> String {
    tr!(
        "Check password or file",
        "Parolayı veya dosyayı kontrol edin"
    )
    .to_string()
}
fn cipher(pass: &str, salt: &[u8]) -> Result<XChaCha20Poly1305> {
    if pass.chars().count() < 8 {
        return Err(tr!("At least 8 characters", "En az 8 karakter").to_owned());
    }
    let mut key = Zeroizing::new([0u8; 32]);
    argon2::Argon2::default()
        .hash_password_into(pass.as_bytes(), salt, key.as_mut())
        .map_err(|_| error())?;
    Ok(XChaCha20Poly1305::new((&*key).into()))
}
pub(super) fn seal(pass: &str, plain: &[u8]) -> Result<Vec<u8>> {
    let mut out = vec![0; 45];
    out[..5].copy_from_slice(SIGN);
    OsRng.fill_bytes(&mut out[5..]);
    let encrypted = cipher(pass, &out[5..21])?
        .encrypt((&out[21..45]).into(), plain)
        .map_err(|_| error())?;
    out.extend(encrypted);
    Ok(out)
}
pub(super) fn unseal(pass: &str, input: &[u8]) -> Result<Vec<u8>> {
    if input.len() < 61 || !input.starts_with(SIGN) {
        return Err(error());
    }
    cipher(pass, &input[5..21])?
        .decrypt((&input[21..45]).into(), &input[45..])
        .map_err(|_| error())
}
pub(super) fn write(path: &Path, data: &[u8]) -> Result<()> {
    let folder = path.parent().ok_or_else(error)?;
    fs::create_dir_all(folder).map_err(super::err)?;
    let mut file = tempfile::NamedTempFile::new_in(folder).map_err(super::err)?;
    file.write_all(data).map_err(super::err)?;
    file.as_file().sync_all().map_err(super::err)?;
    file.persist(path).map_err(super::err)?;
    Ok(())
}
pub(super) fn save(
    path: &Path,
    items: &[Account],
    pass: &str,
    include: bool,
    export: bool,
) -> Result<()> {
    let mut accounts = items.to_vec();
    for a in &mut accounts {
        if !include || !a.remember {
            a.secret.clear();
            a.remember = false;
        }
        if export {
            a.key.clear();
        }
    }
    let raw = Zeroizing::new(toml::to_string(&Profiles { accounts }).map_err(|_| error())?);
    #[cfg(windows)]
    if pass.is_empty() && !export && crate::app_identity::portable_dir().is_none() {
        return write(
            path,
            &crate::win_ffi::protect_profile(raw.as_bytes(), true).map_err(super::err)?,
        );
    }
    write(path, &seal(pass, raw.as_bytes())?)
}
pub(super) fn read(path: &Path, pass: &str, import: bool) -> Result<Vec<Account>> {
    if fs::metadata(path).map_err(super::err)?.len() > 4_194_304 {
        return Err(error());
    }
    let data = fs::read(path).map_err(super::err)?;
    let decoded = if data.starts_with(SIGN) {
        unseal(pass, &data)?
    } else {
        if import {
            return Err(error());
        }
        #[cfg(windows)]
        {
            crate::win_ffi::protect_profile(&data, false).map_err(|_| error())?
        }
        #[cfg(not(windows))]
        return Err(error());
    };
    let decoded = Zeroizing::new(decoded);
    let mut profiles: Profiles =
        toml::from_str(std::str::from_utf8(&decoded).map_err(|_| error())?).map_err(|_| error())?;
    for a in &mut profiles.accounts {
        a.validate()?;
        if import {
            a.key.clear();
            a.pinned.clear();
            a.local.clear();
            a.id = unique();
        }
    }
    Ok(profiles.accounts)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn encrypted_export_rejects_tampering_and_omits_secrets() -> Result<()> {
        let dir = tempfile::tempdir().map_err(super::super::err)?;
        let path = dir.path().join("export");
        let mut a = Account::new();
        a.host = "host.test".into();
        a.name = "private".into();
        a.user = "sample".into();
        a.remember = true;
        a.secret = "sensitive".into();
        save(&path, &[a], "test phrase", false, true)?;
        let mut data = fs::read(&path).map_err(super::super::err)?;
        assert!(!data.windows(9).any(|w| w == b"host.test"));
        assert!(read(&path, "wrong phrase", true).is_err());
        assert!(read(&path, "test phrase", true)?[0].secret.is_empty());
        data[46] ^= 1;
        assert!(unseal("test phrase", &data).is_err());
        Ok(())
    }
}
