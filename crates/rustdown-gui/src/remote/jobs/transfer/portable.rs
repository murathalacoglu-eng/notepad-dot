//! Only explicitly owned profile data may cross the machine boundary.
//! No browser cache, cookies, browser databases or arbitrary filesystem paths.
use super::{LIMIT, Paths, Result, err, notes, read};
use crate::{
    remote::recovery,
    session::backup::Snapshot,
    terminal::{history, integration},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
};
use zeroize::Zeroize as _;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Portable {
    session: Snapshot,
    commands: Vec<String>,
    drafts: Vec<notes::Saved>,
    notes_at: PathBuf,
    drafts_at: PathBuf,
    recovery: Vec<Recovery>,
    transfers: Vec<CopyFile>,
    pub(super) windows_cmd: Option<bool>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Recovery {
    name: String,
    codec: String,
    text: String,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CopyFile {
    parts: Vec<String>,
    data: String,
}

impl Drop for Portable {
    fn drop(&mut self) {
        self.commands.zeroize();
        for r in &mut self.recovery {
            r.text.zeroize();
        }
    }
}

fn recovery_name(name: &str) -> bool {
    name.strip_suffix(".npdraft")
        .is_some_and(|key| key.len() == 64 && key.bytes().all(|b| b.is_ascii_hexdigit()))
}
fn collect_files(
    root: &Path,
    parts: &mut Vec<String>,
    remaining: &mut u64,
    copies: &mut Vec<CopyFile>,
) -> Result<()> {
    if !notes::check_dir(root)? {
        return Ok(());
    }
    if parts.len() > 64 {
        return Err("Aktarım klasörü çok derin.".into());
    }
    for e in fs::read_dir(root).map_err(err)? {
        let entry = e.map_err(err)?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| "Dosya adı okunamadı.")?;
        parts.push(name);
        let ty = entry.file_type().map_err(err)?;
        if ty.is_dir() {
            collect_files(&entry.path(), parts, remaining, copies)?;
        } else if ty.is_file() {
            let data = STANDARD.encode(read(&entry.path())?);
            *remaining = remaining
                .checked_sub(data.len() as u64)
                .ok_or("Aktarım kopyaları yedek sınırını aşıyor.")?;
            copies.push(CopyFile {
                parts: parts.clone(),
                data,
            });
        } else {
            return Err("Aktarım kopyalarında bağlantılı dosya var.".into());
        }
        parts.pop();
    }
    Ok(())
}

impl Portable {
    pub(super) fn collect(p: &Paths, live: Option<Snapshot>) -> Result<Self> {
        let dir = p.root.join("recovery");
        let mut recovery = Vec::new();
        if notes::check_dir(&dir)? {
            for entry in fs::read_dir(&dir).map_err(err)? {
                let entry = entry.map_err(err)?;
                let name = entry
                    .file_name()
                    .into_string()
                    .map_err(|_| "Kurtarma adı geçersiz.")?;
                if !name.ends_with(".npdraft") {
                    continue;
                }
                if !recovery_name(&name) || !entry.file_type().map_err(err)?.is_file() {
                    return Err("Geçersiz kurtarma dosyası.".into());
                }
                let (enc, text) = recovery::read(&entry.path())?;
                recovery.push(Recovery {
                    name,
                    codec: enc.label().to_owned(),
                    text,
                });
            }
        }
        let mut transfers = Vec::new();
        let mut left = LIMIT;
        collect_files(
            &p.root.join("TransferBackups"),
            &mut Vec::new(),
            &mut left,
            &mut transfers,
        )?;
        let session = if let Some(s) = live {
            s
        } else {
            let folder = p.root.join("session");
            notes::check_dir(&folder)?;
            Snapshot::from_disk(&folder).map_err(err)?
        };
        Ok(Self {
            session,
            commands: history::read(&p.root.join("cmd-history.bin")).map_err(err)?,
            drafts: notes::collect(&p.drafts, true)?,
            notes_at: p.root.join("Notes"),
            drafts_at: p.drafts.clone(),
            windows_cmd: if p.system {
                integration::enabled().ok()
            } else {
                None
            },
            recovery,
            transfers,
        })
    }
    pub(super) fn validate(&self) -> Result<()> {
        notes::validate(&self.drafts, true)?;
        if !history::valid_backup(&self.commands) {
            return Err("Geçersiz CMD geçmişi.".into());
        }
        let mut names = HashSet::new();
        for r in &self.recovery {
            if !recovery_name(&r.name)
                || !names.insert(r.name.to_lowercase())
                || crate::encoding::Encoding::named(&r.codec).is_none()
            {
                return Err("Geçersiz kurtarma verisi.".into());
            }
        }
        for file in &self.transfers {
            if file.parts.is_empty()
                || file.parts.len() > 65
                || file
                    .parts
                    .iter()
                    .any(|s| !crate::tab::valid_document_name(s))
                || !names.insert(file.parts.join("/").to_lowercase())
            {
                return Err("Geçersiz aktarım yolu.".into());
            }
            STANDARD.decode(&file.data).map_err(err)?;
        }
        Ok(())
    }
    pub(super) fn summary(&self) -> String {
        format!(
            "{} sekme · {} taslak · {} CMD komutu · {} kurtarma · {} aktarım kopyası",
            self.session.count(),
            self.drafts.len(),
            self.commands.len(),
            self.recovery.len(),
            self.transfers.len()
        )
    }
    pub(super) fn restore(&self, p: &Paths, notes: Vec<(String, PathBuf)>) -> Result<()> {
        let mut moved = HashMap::new();
        for (dir, files) in [
            (&self.notes_at, notes),
            (&self.drafts_at, notes::merge(&p.drafts, &self.drafts)?),
        ] {
            for (name, target) in files {
                moved.insert(dir.join(name), target);
            }
        }
        for file in &self.transfers {
            let mut dir = p.root.join("TransferBackups");
            let (name, dirs) = file.parts.split_last().ok_or("Aktarım yolu eksik.")?;
            for part in dirs {
                notes::check_dir(&dir)?;
                dir.push(part);
            }
            notes::check_dir(&dir)?;
            let data = STANDARD.decode(&file.data).map_err(err)?;
            let path = dir.join(name);
            if path.try_exists().map_err(err)? {
                if !path.symlink_metadata().map_err(err)?.is_file() || read(&path)? != data {
                    return Err("Farklı bir aktarım kopyası var. Mevcut dosya korundu.".into());
                }
            } else {
                fs::create_dir_all(&dir).map_err(err)?;
                let mut temp = tempfile::NamedTempFile::new_in(&dir).map_err(err)?;
                use std::io::Write as _;
                temp.write_all(&data).map_err(err)?;
                temp.persist_noclobber(&path).map_err(err)?;
            }
        }
        let dir = p.root.join("recovery");
        notes::check_dir(&dir)?;
        for r in &self.recovery {
            let codec = crate::encoding::Encoding::named(&r.codec).ok_or("Kodlama tanınmadı.")?;
            let file = dir.join(&r.name);
            if file.try_exists().map_err(err)? {
                let (existing, text) = recovery::read(&file)?;
                if existing != codec || text != r.text {
                    return Err("Yerel FTP kurtarma kopyası farklı. Mevcut metin korundu.".into());
                }
            } else {
                recovery::store(&file, codec, &r.text)?;
            }
        }
        let session = p.root.join("session");
        notes::check_dir(&session)?;
        self.session.write(&session, &moved).map_err(err)?;
        history::restore(&p.root.join("cmd-history.bin"), &self.commands).map_err(err)?;
        Ok(())
    }
}
