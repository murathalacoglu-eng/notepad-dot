//! Fail the normal Windows test suite when an unclassified module starts using
//! app data paths, the registry or account-bound storage.
use std::{fs, io, path::Path};

#[test]
fn new_profile_storage_requires_a_backup_decision() -> io::Result<()> {
    const SIGNALS: &[&str] = &[
        "local_data_dir(",
        "config_file_path(",
        "protect_profile(",
        "dirs::config_dir(",
        "dirs::data_dir(",
        "dirs::data_local_dir(",
        "RegKey::predef(",
        "temp_dir().join(\"NotepadDot\")",
    ];
    let base = Path::new(env!("CARGO_MANIFEST_DIR"));
    let policy = fs::read_to_string(base.join("../../docs/yedekleme-standardi.md"))?;
    let root = base.join("src");
    let mut dirs = vec![root.clone()];
    let mut missing = Vec::new();
    while let Some(dir) = dirs.pop() {
        for file in fs::read_dir(dir)? {
            let file = file?;
            let path = file.path();
            if file.file_type()?.is_dir() {
                dirs.push(path);
                continue;
            }
            if path.extension().is_none_or(|x| x != "rs")
                || path.ends_with("remote/jobs/transfer/coverage.rs")
            {
                continue;
            }
            let contents = fs::read_to_string(&path)?;
            if SIGNALS.iter().any(|key| contents.contains(key)) {
                let relative = path
                    .strip_prefix(&root)
                    .map_err(io::Error::other)?
                    .to_string_lossy()
                    .replace('\\', "/");
                if !policy.contains(&format!("| {relative} |")) {
                    missing.push(relative);
                }
            }
        }
    }
    assert!(
        missing.is_empty(),
        "Classify new storage, implement migration and test it before updating docs/yedekleme-standardi.md: {missing:?}"
    );
    Ok(())
}
