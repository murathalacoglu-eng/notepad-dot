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
#[cfg(any(test, windows))]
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
// A transfer file is always distinct from the Windows-protected local store.
// NPDV1 is read only when a user explicitly imports a previous version.
const HEADER: &str = "# Notepad. FTP profiles v2\n";
const MAX_BYTES: usize = 4_194_304;

fn serialize(items: &[Account], export: Option<bool>) -> Result<Zeroizing<String>> {
    let mut accounts = items.to_vec();
    for a in &mut accounts {
        if !a.remember || export == Some(false) || (export.is_some() && !a.key.is_empty()) {
            a.secret.clear();
            a.remember = false;
        }
        if export.is_some() {
            a.key.clear();
            a.local.clear();
            a.pinned.clear();
            a.id.clear();
            a.startup = false;
        }
    }
    let raw = Zeroizing::new(toml::to_string(&Profiles { accounts }).map_err(|_| error())?);
    if raw.len() > MAX_BYTES - 4096 {
        return Err(error());
    }
    Ok(raw)
}

fn parse(raw: &[u8], import: bool) -> Result<Vec<Account>> {
    let mut profiles: Profiles =
        toml::from_str(std::str::from_utf8(raw).map_err(|_| error())?).map_err(|_| error())?;
    for a in &mut profiles.accounts {
        a.validate()?;
        if import {
            a.key.clear();
            a.pinned.clear();
            a.local.clear();
            a.id = unique();
            a.startup = false;
            if !a.remember {
                a.secret.clear();
            }
        }
    }
    Ok(profiles.accounts)
}

pub(super) fn pasted_export(text: &str) -> Option<Result<Vec<Account>>> {
    let (header, body) = text.split_once('\n')?;
    (header.trim_end() == HEADER.trim_end()).then(|| parse(body.as_bytes(), true))
}

fn contents(path: &Path) -> Result<Zeroizing<Vec<u8>>> {
    use std::io::Read as _;
    let mut raw = Zeroizing::new(Vec::new());
    fs::File::open(path)
        .map_err(super::err)?
        .take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut raw)
        .map_err(super::err)?;
    if raw.len() > MAX_BYTES {
        return Err(error());
    }
    Ok(raw)
}

#[cfg(all(windows, test))]
pub(super) fn save_local(path: &Path, items: &[Account]) -> Result<()> {
    save_store(path, items, &super::work::Book::default())
}
#[cfg(windows)]
#[derive(Serialize, Deserialize, Default)]
struct Extra {
    #[serde(default)]
    workspace: super::work::Book,
}
#[cfg(windows)]
pub(super) fn save_store(path: &Path, items: &[Account], book: &super::work::Book) -> Result<()> {
    let raw = store_contents(items, book)?;
    let encrypted = crate::win_ffi::protect_profile(raw.as_bytes(), true).map_err(super::err)?;
    // Keep the exact encrypted legacy vault before the first directory-aware write.
    if book.directory.current() && path.try_exists().map_err(super::err)? {
        let backup = path.with_extension("pre-groups.npvault");
        if !backup.try_exists().map_err(super::err)? {
            let prior = contents(path)?;
            let dir = path.parent().ok_or_else(error)?;
            let mut temp = tempfile::NamedTempFile::new_in(dir).map_err(super::err)?;
            temp.write_all(&prior).map_err(super::err)?;
            temp.as_file().sync_all().map_err(super::err)?;
            temp.persist_noclobber(&backup).map_err(super::err)?;
        }
    }
    write(path, &encrypted)
}
#[cfg(windows)]
pub(super) fn store_contents(
    items: &[Account],
    book: &super::work::Book,
) -> Result<Zeroizing<String>> {
    let mut raw = serialize(items, None)?;
    if !book.api.valid() {
        return Err(error());
    }
    let more = Zeroizing::new(
        toml::to_string(&Extra {
            workspace: book.stored(),
        })
        .map_err(|_| error())?,
    );
    raw.push('\n');
    raw.push_str(&more);
    if raw.len() > MAX_BYTES - 4096 {
        return Err(error());
    }
    Ok(raw)
}
#[cfg(all(windows, test))]
pub(super) fn load_local(path: &Path) -> Result<Vec<Account>> {
    load_store(path).map(|pair| pair.0)
}
#[cfg(windows)]
pub(super) fn load_store(path: &Path) -> Result<(Vec<Account>, super::work::Book)> {
    if !path.try_exists().map_err(super::err)? {
        return Ok((Vec::new(), super::work::Book::default()));
    }
    let data = contents(path)?;
    let decoded =
        Zeroizing::new(crate::win_ffi::protect_profile(&data, false).map_err(|_| error())?);
    let extra: Extra =
        toml::from_str(std::str::from_utf8(&decoded).map_err(|_| error())?).map_err(|_| error())?;
    if !extra.workspace.api.valid() {
        return Err(error());
    }
    Ok((parse(&decoded, false)?, extra.workspace))
}
#[cfg(not(windows))]
pub(super) fn save_local(_path: &Path, _items: &[Account]) -> Result<()> {
    Err(error())
}
#[cfg(not(windows))]
pub(super) fn load_local(_path: &Path) -> Result<Vec<Account>> {
    Err(error())
}

pub(super) fn export(path: &Path, items: &[Account], include: bool) -> Result<()> {
    if path
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| {
            ["accounts.npvault", "accounts.windows.npvault"]
                .iter()
                .any(|f| name.eq_ignore_ascii_case(f))
        })
    {
        return Err(tr!("Choose a different file name", "Başka bir dosya adı seçin").into());
    }
    let mut raw = serialize(items, Some(include))?;
    raw.insert_str(0, HEADER);
    write(path, raw.as_bytes())
}

pub(super) enum Import {
    Accounts(Vec<Account>),
    Legacy,
}
pub(super) fn import(path: &Path, legacy_pass: Option<&str>) -> Result<Import> {
    let data = contents(path)?;
    let accounts = if let Some(raw) = data.strip_prefix(HEADER.as_bytes()) {
        parse(raw, true)?
    } else if data.starts_with(SIGN) {
        let Some(pass) = legacy_pass else {
            return Ok(Import::Legacy);
        };
        let decoded = Zeroizing::new(unseal(pass, &data)?);
        parse(&decoded, true)?
    } else {
        return Err(error());
    };
    Ok(Import::Accounts(accounts))
}

#[cfg(test)]
mod tests {
    use super::super::err;
    use super::*;
    fn fixture() -> Account {
        let mut a = Account::new();
        a.host = "host.test".into();
        a.name = "Şirket".into();
        a.user = "sample".into();
        a.secret = "example-value".into();
        a.startup = true;
        a
    }
    #[cfg(windows)]
    #[test]
    fn local_store_needs_only_windows_and_respects_remember() -> Result<()> {
        let folder = tempfile::tempdir().map_err(err)?;
        let path = folder.path().join("accounts.windows.npvault");
        let mut account = fixture();
        save_local(&path, std::slice::from_ref(&account))?;
        let data = fs::read(&path).map_err(err)?;
        assert!(!data.windows(9).any(|w| w == b"host.test"));
        assert!(!data.starts_with(SIGN));
        let loaded = load_local(&path)?;
        assert_eq!(loaded[0].secret, account.secret);
        assert!(loaded[0].startup);
        account.remember = false;
        save_local(&path, &[account])?;
        assert!(load_local(&path)?[0].secret.is_empty());
        Ok(())
    }
    #[test]
    fn exports_need_no_password_and_never_enable_startup() -> Result<()> {
        let folder = tempfile::tempdir().map_err(err)?;
        let path = folder.path().join("backup.npvault");
        let mut a = fixture();
        a.local = "private-folder".into();
        for include in [false, true] {
            export(&path, std::slice::from_ref(&a), include)?;
            let text = fs::read_to_string(&path).map_err(err)?;
            assert!(!text.contains("private-folder"));
            assert_eq!(text.contains(&a.secret), include);
            let Import::Accounts(items) = import(&path, None)? else {
                return Err(error());
            };
            assert_eq!(items[0].name, a.name);
            assert!(!items[0].startup);
            assert_ne!(items[0].id, a.id);
            assert_eq!(!items[0].secret.is_empty(), include);
        }
        a.key = "file.key".into();
        export(&path, &[a], true)?;
        let text = fs::read_to_string(&path).map_err(err)?;
        assert!(!text.contains("file.key") && !text.contains("example-value"));
        Ok(())
    }
    #[test]
    fn old_archives_are_preserved_and_remain_importable() -> Result<()> {
        let folder = tempfile::tempdir().map_err(err)?;
        let path = folder.path().join("accounts.npvault");
        let mut data = seal("test phrase", serialize(&[fixture()], None)?.as_bytes())?;
        write(&path, &data)?;
        assert!(matches!(import(&path, None)?, Import::Legacy));
        assert!(import(&path, Some("wrong phrase")).is_err());
        assert!(export(&path, &[fixture()], true).is_err());
        assert_eq!(fs::read(&path).map_err(err)?, data);
        let Import::Accounts(items) = import(&path, Some("test phrase"))? else {
            return Err(error());
        };
        assert_eq!(items[0].host, "host.test");
        data[46] ^= 1;
        assert!(unseal("test phrase", &data).is_err());
        Ok(())
    }
}
