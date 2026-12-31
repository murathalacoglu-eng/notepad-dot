//! Portable document sessions. Never accept an archive-supplied output filename.
use super::{SESSION_FILE, SessionFile, SessionTab, Tab, describe, simple_hash};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Snapshot {
    active: usize,
    tabs: Vec<Editor>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Editor {
    meta: SessionTab,
    text: Option<String>,
    dirty: bool,
}

impl Snapshot {
    pub(crate) fn capture(tabs: &[Tab], active: usize, limit: usize) -> io::Result<Self> {
        let mut snapshot = Self::default();
        let mut left = limit;
        for (i, tab) in tabs.iter().enumerate() {
            let doc = &tab.doc;
            if tab.connection.is_some()
                || tab.is_preview_tab()
                || tab.media.is_some()
                || (doc.path.is_none() && doc.text.is_empty() && tab.code.lang.is_none())
            {
                continue;
            }
            if i == active {
                snapshot.active = snapshot.tabs.len();
            }
            let mut meta = describe(tab, None);
            if tab.remote.is_some() {
                // Restore as detached text, never write to a server or its local cache.
                meta.path = None;
                meta.base_hash = None;
            }
            let text = if tab.reader.is_some() {
                None
            } else {
                left = left
                    .checked_sub(doc.text.len())
                    .ok_or(io::ErrorKind::FileTooLarge)?;
                Some(doc.text.as_ref().clone())
            };
            snapshot.tabs.push(Editor {
                meta,
                text,
                dirty: doc.dirty,
            });
        }
        Ok(snapshot)
    }
    pub(crate) fn from_disk(dir: &Path) -> io::Result<Self> {
        let file = dir.join(SESSION_FILE);
        if !file.try_exists()? {
            return Ok(Self::default());
        }
        let session: SessionFile =
            toml::from_str(&fs::read_to_string(file)?).map_err(io::Error::other)?;
        let mut tabs = Vec::new();
        for mut meta in session.tabs {
            let text = if let Some(name) = meta.unsaved.take() {
                if !name.starts_with("tab-")
                    || !Path::new(&name)
                        .extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("txt"))
                    || !crate::tab::valid_document_name(&name)
                {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                let path = dir.join(name);
                if !path.symlink_metadata()?.is_file() {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                Some(fs::read_to_string(path)?)
            } else {
                None
            };
            tabs.push(Editor {
                meta,
                dirty: text.is_some(),
                text,
            });
        }
        Ok(Self {
            active: session.active,
            tabs,
        })
    }
    pub(crate) const fn count(&self) -> usize {
        self.tabs.len()
    }
    pub(crate) fn write(
        &self,
        dir: &Path,
        relocated: &HashMap<PathBuf, PathBuf>,
    ) -> io::Result<()> {
        fs::create_dir_all(dir)?;
        let mut session = SessionFile {
            active: self.active,
            ..Default::default()
        };
        let mut files = Vec::new();
        for entry in &self.tabs {
            let mut meta = entry.meta.clone();
            meta.unsaved = None;
            if let Some(s) = &meta.path {
                let original = Path::new(s);
                let path = relocated.get(original).map_or(original, PathBuf::as_path);
                // Restrict automatic reopening to local drive paths. A moved or
                // replaced external document becomes a separate, unsaved buffer.
                let drive = matches!(path.components().next(),Some(std::path::Component::Prefix(p))
                    if matches!(p.kind(),std::path::Prefix::Disk(_) | std::path::Prefix::VerbatimDisk(_)));
                let usable = drive && path.is_absolute() && path.is_file();
                meta.path = usable.then(|| path.to_string_lossy().into_owned());
                if usable
                    && !entry.dirty
                    && let Some(text) = &entry.text
                {
                    meta.base_hash = Some(simple_hash(text));
                }
            }
            if let Some(text) = &entry.text {
                use std::io::Write as _;
                let mut part = tempfile::Builder::new()
                    .prefix("tab-portable-")
                    .suffix(".txt")
                    .tempfile_in(dir)?;
                part.write_all(text.as_bytes())?;
                part.as_file().sync_all()?;
                meta.unsaved = part
                    .path()
                    .file_name()
                    .map(|s| s.to_string_lossy().into_owned());
                files.push(part);
            }
            session.tabs.push(meta);
        }
        let data = toml::to_string_pretty(&session).map_err(io::Error::other)?;
        for file in files {
            file.keep()?;
        }
        crate::disk::io::atomic_write_utf8(&dir.join(SESSION_FILE), &data)
    }
}

#[test]
fn portable_session_recovers_changed_and_missing_files_without_touching_them() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let external = dir.path().join("file.txt");
    fs::write(&external, "different")?;
    let mut tabs = Vec::new();
    for name in ["file.txt", "missing.txt"] {
        let mut tab = Tab::default();
        tab.init_document(Some(dir.path().join(name)), "original".into(), None);
        tab.code.lang = Some("HTML");
        tabs.push(tab);
    }
    assert!(Snapshot::capture(&tabs, 1, 2).is_err());
    let snapshot = Snapshot::capture(&tabs, 1, 256)?;
    snapshot.write(dir.path(), &HashMap::new())?;
    let (restored, active) = super::read_session(dir.path(), crate::Mode::Edit);
    assert_eq!(active, 1);
    assert_eq!(restored.len(), 2);
    for tab in restored {
        assert!(tab.doc.path.is_none() && tab.doc.dirty);
        assert_eq!(tab.doc.text.as_str(), "original");
        assert_eq!(tab.code.lang, Some("HTML"));
    }
    assert_eq!(fs::read_to_string(&external)?, "different");
    assert!(!dir.path().join("missing.txt").exists());
    Ok(())
}
