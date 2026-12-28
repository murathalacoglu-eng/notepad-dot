//! A bounded per-user command list. Never store redirected input or program responses.
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

const LIMIT: usize = 250;
fn path() -> Option<PathBuf> {
    crate::app_identity::local_data_dir().map(|p| p.join("cmd-history.bin"))
}

fn eligible(text: &str) -> bool {
    if text.starts_with(char::is_whitespace)
        || text.len() > 2048
        || text.chars().any(char::is_control)
    {
        return false;
    }
    let lower = text.to_ascii_lowercase();
    let command = lower.split_whitespace().next().unwrap_or_default();
    matches!(
        command,
        "dir"
            | "cd"
            | "chdir"
            | "tree"
            | "where"
            | "type"
            | "pushd"
            | "popd"
            | "help"
            | "git"
            | "cargo"
            | "npm"
            | "rustc"
            | "node"
            | "python"
            | "ping"
            | "ipconfig"
            | "cls"
    ) && !lower.contains(['@', '=', '&', '|', '>', '<', '%', '^'])
        && ![
            "pass",
            "token",
            "secret",
            "auth",
            "credential",
            "key",
            "://",
            "login",
            "config ",
            " -m ",
            " -c ",
            " -e ",
        ]
        .iter()
        .any(|s| lower.contains(s))
}

pub(crate) fn read(file: &Path) -> io::Result<Vec<String>> {
    if !file.try_exists()? {
        return Ok(Vec::new());
    }
    if fs::metadata(file)?.len() > 2_000_000 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let text = zeroize::Zeroizing::new(crate::win_ffi::protect_profile(&fs::read(file)?, false)?);
    let mut lines: Vec<String> = serde_json::from_slice(&text)?;
    lines.retain(|s| eligible(s));
    lines.truncate(LIMIT);
    Ok(lines)
}

pub(crate) fn valid_backup(lines: &[String]) -> bool {
    lines.len() <= LIMIT && lines.iter().all(|s| eligible(s))
}

pub(crate) fn restore(file: &Path, lines: &[String]) -> io::Result<()> {
    if !valid_backup(lines) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    save(file, |current| lines.clone_into(current)).map(drop)
}

pub(super) fn load() -> Vec<String> {
    path().and_then(|file| read(&file).ok()).unwrap_or_default()
}

pub(super) fn remember(lines: &mut Vec<String>, command: &str) {
    if !eligible(command) {
        return;
    }
    let insert = |items: &mut Vec<String>| {
        items.retain(|s| s != command);
        items.insert(0, command.to_owned());
        items.truncate(LIMIT);
    };
    insert(lines);
    if let Some(file) = path()
        && let Ok(merged) = save(&file, insert)
    {
        *lines = merged;
    }
}

fn save(file: &Path, insert: impl FnOnce(&mut Vec<String>)) -> io::Result<Vec<String>> {
    let dir = file.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(dir)?;
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(file.with_extension("lock"))?;
    lock.try_lock()?;
    let mut lines = read(file)?;
    insert(&mut lines);
    let bytes = zeroize::Zeroizing::new(serde_json::to_vec(&lines)?);
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(&crate::win_ffi::protect_profile(&bytes, true)?)?;
    tmp.persist(file)?;
    Ok(lines)
}

#[test]
fn history_filters_and_roundtrips() -> io::Result<()> {
    for command in [
        " git status",
        "git push https://token@localhost",
        "set password=secret",
        "git config credential.helper",
        "git status & echo sensitive",
        "echo secret",
    ] {
        assert!(!eligible(command));
    }
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("test.bin");
    save(&file, |v| v.push("git status".into()))?;
    save(&file, |v| v.push("cd örnek".into()))?;
    assert_eq!(read(&file)?, ["git status", "cd örnek"]);
    Ok(())
}
