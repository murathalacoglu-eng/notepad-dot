//! Per-user integration for plain interactive CMD. Never chain or replace an
//! existing startup command. The absence of a value is the only state we change.
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};
use winreg::{
    RegKey,
    enums::{
        HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_QUERY_VALUE, KEY_SET_VALUE, KEY_WOW64_32KEY,
        KEY_WOW64_64KEY,
    },
    types::ToRegValue as _,
};

const KEY: &str = r"Software\Microsoft\Command Processor";
const VALUE: &str = "AutoRun";
const FILE: &str = "NotepadDot-interactive.cmd";

fn script() -> String {
    include_str!("interactive.cmd")
        .replace("\r\n", "\n")
        .replace('\n', "\r\n")
}

fn location() -> io::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    if !exe
        .file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case("NotepadDot.exe"))
    {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok(exe.with_file_name(FILE))
}

fn command(path: &Path) -> io::Result<String> {
    let text = path.to_str().ok_or(io::ErrorKind::InvalidInput)?;
    if !path.is_absolute() || text.starts_with(r"\\") || text.contains(['%', '!', '"', '\r', '\n'])
    {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok(format!(r#"if exist "{text}" "{text}""#))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    Free,
    Ours,
    Conflict,
}

fn state(root: &RegKey, key: &str, view: u32, ours: &str) -> io::Result<State> {
    match root
        .open_subkey_with_flags(key, KEY_QUERY_VALUE | view)
        .and_then(|k| k.get_raw_value(VALUE))
    {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(State::Free),
        Err(e) => Err(e),
        Ok(value) if value == ours.to_reg_value() => Ok(State::Ours),
        Ok(_) => Ok(State::Conflict),
    }
}

pub(crate) fn enabled() -> io::Result<bool> {
    let ours = command(&location()?)?;
    Ok(state(&RegKey::predef(HKEY_CURRENT_USER), KEY, 0, &ours)? == State::Ours)
}

pub(crate) fn configure(enable: bool) -> io::Result<()> {
    let file = location()?;
    let user = RegKey::predef(HKEY_CURRENT_USER);
    if enable {
        let machine = RegKey::predef(HKEY_LOCAL_MACHINE);
        let ours = command(&file)?;
        for view in [KEY_WOW64_32KEY, KEY_WOW64_64KEY] {
            if state(&machine, KEY, view, &ours)? != State::Free
                || state(&user, KEY, view, &ours)? == State::Conflict
            {
                return Err(io::ErrorKind::AlreadyExists.into());
            }
        }
    }
    apply(&user, KEY, &file, enable)
}

fn apply(user: &RegKey, key: &str, path: &Path, enable: bool) -> io::Result<()> {
    let ours = command(path)?;
    let before = state(user, key, 0, &ours)?;
    let body = script();
    if !enable {
        if before == State::Ours {
            let writable = user.open_subkey_with_flags(key, KEY_QUERY_VALUE | KEY_SET_VALUE)?;
            if writable.get_raw_value(VALUE)? == ours.to_reg_value() {
                writable.delete_value(VALUE)?;
            }
        }
        if before != State::Conflict && fs::read(path).is_ok_and(|v| v == body.as_bytes()) {
            fs::remove_file(path)?;
        }
        return Ok(());
    }
    if before == State::Conflict {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    let created = match fs::read(path) {
        Ok(bytes) if bytes == body.as_bytes() => false,
        Ok(_) => return Err(io::ErrorKind::AlreadyExists.into()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let mut tmp =
                tempfile::NamedTempFile::new_in(path.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
            tmp.write_all(body.as_bytes())?;
            tmp.persist_noclobber(path)?;
            true
        }
        Err(e) => return Err(e),
    };
    let result = (|| {
        let (writable, _) = user.create_subkey_with_flags(key, KEY_QUERY_VALUE | KEY_SET_VALUE)?;
        match state(user, key, 0, &ours)? {
            State::Ours => Ok(()),
            State::Conflict => Err(io::ErrorKind::AlreadyExists.into()),
            State::Free => writable.set_value(VALUE, &ours),
        }
    })();
    if result.is_err()
        && created
        && before == State::Free
        && fs::read(path).is_ok_and(|v| v == body.as_bytes())
    {
        let _ = fs::remove_file(path);
    }
    result
}

pub(crate) fn message(error: &io::Error) -> &'static str {
    if error.kind() == io::ErrorKind::AlreadyExists {
        tr!(
            "Another CMD startup setting or launcher exists. No changes were made.",
            "Başka bir CMD başlangıç ayarı veya başlatıcısı var. Mevcut kayıt korundu."
        )
    } else {
        tr!(
            "Could not change CMD integration. Check the installation folder and permissions.",
            "CMD ayarı değiştirilemedi. Kurulum klasörünü ve izinleri kontrol edin."
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cmd_registration_roundtrip_never_replaces_another_command() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("Test folder").join(FILE);
        fs::create_dir(dir.path().join("Test folder"))?;
        let key = format!(r"Software\NotepadDot-cmd-test-{}", std::process::id());
        let user = RegKey::predef(HKEY_CURRENT_USER);
        let (test, _) = user.create_subkey(&key)?;
        let ours = command(&path)?;
        for _ in 0..2 {
            apply(&user, &key, &path, true)?;
            assert_eq!(state(&user, &key, 0, &ours)?, State::Ours);
            assert_eq!(fs::read_to_string(&path)?, script());
        }
        apply(&user, &key, &path, false)?;
        assert_eq!(state(&user, &key, 0, &ours)?, State::Free);
        assert!(!path.exists());
        test.set_value(VALUE, &"another app")?;
        assert!(apply(&user, &key, &path, true).is_err());
        apply(&user, &key, &path, false)?;
        assert_eq!(test.get_value::<String, _>(VALUE)?, "another app");
        test.delete_value(VALUE)?;
        fs::write(&path, b"custom")?;
        assert!(apply(&user, &key, &path, true).is_err());
        apply(&user, &key, &path, false)?;
        assert_eq!(fs::read(&path)?, b"custom");
        drop(test);
        user.delete_subkey(key)?;
        Ok(())
    }
}
