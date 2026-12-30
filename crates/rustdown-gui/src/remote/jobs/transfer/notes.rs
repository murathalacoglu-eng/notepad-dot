//! Notes are additive. Restoring settings, including a rollback, never deletes local writing.
use super::{LIMIT, Result, err, read};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Write as _},
    path::{Path, PathBuf},
    time::SystemTime,
};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Saved {
    name: String,
    data: String,
    modified: Option<SystemTime>,
}

pub(super) fn check_dir(dir: &Path) -> Result<bool> {
    use std::os::windows::fs::MetadataExt as _;
    match dir.symlink_metadata() {
        Ok(m) if m.is_dir() && m.file_attributes() & 0x400 == 0 => Ok(true),
        Ok(_) => Err("Notlar için gerçek bir klasör gerekli.".into()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(err(e)),
    }
}

pub(super) fn collect(dir: &Path, drafts: bool) -> Result<Vec<Saved>> {
    let mut notes = Vec::new();
    if !check_dir(dir)? {
        return Ok(notes);
    }
    let mut remaining = LIMIT;
    for entry in fs::read_dir(dir).map_err(err)? {
        let entry = entry.map_err(err)?;
        let file = entry.path();
        if !drafts && !crate::notes::supported(&file) {
            continue;
        }
        let m = file.symlink_metadata().map_err(err)?;
        if m.is_symlink() {
            return Err("Notlar klasöründe bağlantılı dosya var.".into());
        }
        if !m.is_file() {
            continue;
        }
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| "Not adı okunamadı.")?;
        let data = STANDARD.encode(if !drafts && crate::notes::is_table(&file) {
            crate::sheets::snapshot(&file)?
        } else {
            read(&file)?
        });
        remaining = remaining
            .checked_sub(data.len() as u64)
            .ok_or("Notlar 128 MB yedek sınırını aşıyor.")?;
        notes.push(Saved {
            name,
            data,
            modified: m.modified().ok().filter(|t| *t >= SystemTime::UNIX_EPOCH),
        });
    }
    notes.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(notes)
}

pub(super) fn validate(notes: &[Saved], drafts: bool) -> Result<()> {
    let mut seen = std::collections::HashSet::new();
    for note in notes {
        if !crate::tab::valid_document_name(&note.name)
            || (!drafts && !crate::notes::valid_name(&note.name))
            || !seen.insert(note.name.to_lowercase())
        {
            return Err("Geçersiz veya yinelenen not adı.".into());
        }
        let bytes = STANDARD
            .decode(&note.data)
            .map_err(|_| "Not içeriği bozuk.")?;
        if !drafts && crate::notes::is_table(Path::new(&note.name)) {
            crate::sheets::validate_snapshot(&bytes)?;
        }
    }
    Ok(())
}

pub(super) fn merge(dir: &Path, notes: &[Saved]) -> Result<Vec<(String, PathBuf)>> {
    let mut targets = Vec::new();
    if notes.is_empty() {
        return Ok(targets);
    }
    if !check_dir(dir)? {
        fs::create_dir_all(dir).map_err(err)?;
    }
    let names: std::collections::HashSet<_> = notes.iter().map(|n| n.name.to_lowercase()).collect();
    for note in notes {
        let data = STANDARD.decode(&note.data).map_err(err)?;
        let stem = Path::new(&note.name)
            .file_stem()
            .ok_or("Geçersiz not adı.")?
            .to_string_lossy();
        let mut number = 1_usize;
        loop {
            let target = if number == 1 {
                dir.join(&note.name)
            } else {
                let suffix = Path::new(&note.name)
                    .extension()
                    .and_then(|s| s.to_str())
                    .map_or_else(String::new, |s| format!(".{s}"));
                let name = format!(
                    "{} ({number}){suffix}",
                    stem.chars().take(110).collect::<String>()
                );
                if names.contains(&name.to_lowercase()) {
                    number += 1;
                    continue;
                }
                dir.join(name)
            };
            match target.symlink_metadata() {
                Ok(m) => {
                    if m.is_file() && m.len() == data.len() as u64 && read(&target)? == data {
                        targets.push((note.name.clone(), target));
                        break;
                    }
                    number += 1;
                    continue;
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => (),
                Err(e) => return Err(err(e)),
            }
            let mut file = tempfile::NamedTempFile::new_in(dir).map_err(err)?;
            file.write_all(&data).map_err(err)?;
            file.as_file().sync_all().map_err(err)?;
            if let Some(t) = note.modified {
                file.as_file().set_modified(t).map_err(err)?;
            }
            file.persist_noclobber(&target).map_err(err)?;
            targets.push((note.name.clone(), target));
            break;
        }
    }
    Ok(targets)
}
