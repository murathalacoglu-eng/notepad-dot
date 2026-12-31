//! Persistent text and code notes share the document editor, never the temp draft folder.
use std::{
    fs,
    io::{self, Read as _},
    path::{Path, PathBuf},
    time::SystemTime,
};

pub(crate) fn directory() -> io::Result<PathBuf> {
    #[cfg(not(test))]
    let root = crate::app_identity::local_data_dir();
    #[cfg(test)]
    let root = {
        // UI tests must never read, create, or rename the user's notes.
        thread_local! {
            static ROOT: Option<tempfile::TempDir> = tempfile::tempdir().ok();
        }
        ROOT.with(|dir| dir.as_ref().map(|d| d.path().to_owned()))
    };
    root.map(|dir| dir.join("Notes"))
        .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
}

pub(crate) fn is_table(path: &Path) -> bool {
    cfg!(windows)
        && path.extension().is_some_and(|ext| {
            ext.eq_ignore_ascii_case("nptab") || ext.eq_ignore_ascii_case("table")
        })
}
pub(crate) fn supported(path: &Path) -> bool {
    if crate::is_markdown_path(path) || is_table(path) {
        return true;
    }
    let Some(ext) = path.extension() else {
        return path
            .file_name()
            .is_some_and(|name| !name.to_string_lossy().starts_with('.'));
    };
    // Keep the note archive restricted to editor documents, never command
    // files, registry imports, binary databases or Windows shortcuts.
    !["cmd", "bat", "reg", "sqlite", "vbs", "ps1", "psm1", "psd1"]
        .iter()
        .any(|x| ext.eq_ignore_ascii_case(x))
        && crate::is_text_path(path)
}

pub(crate) fn contains(path: &Path) -> bool {
    let Some(parent) = path.parent() else {
        return false;
    };
    parent
        .file_name()
        .is_some_and(|s| s.eq_ignore_ascii_case("Notes"))
        && supported(path)
        && directory().is_ok_and(|dir| {
            parent == dir
                || crate::explorer_fs::display_path(parent)
                    .eq_ignore_ascii_case(&crate::explorer_fs::display_path(&dir))
                // The recent-files list receives canonical paths. On Windows TEMP
                // and portable roots can use an 8.3 alias for the same directory.
                || dir.canonicalize().is_ok_and(|root| {
                    parent == root || parent.canonicalize().is_ok_and(|p| p == root)
                })
        })
}

#[test]
fn only_the_real_notes_directory_is_excluded_from_history() -> io::Result<()> {
    let note = create()?;
    let dir = directory()?;
    let other = tempfile::tempdir()?;
    let unrelated = other.path().join("Notes");
    fs::create_dir(&unrelated)?;
    assert!(contains(&note.canonicalize()?));
    assert!(contains(&dir.join("..").join("Notes").join("example.md")));
    assert!(!contains(&unrelated.join("example.md")));
    assert!(contains(&dir.join("example.txt")));
    assert!(contains(&dir.join("TatilUygula.gs")));
    assert!(contains(&dir.join("sayfa.html")));
    assert!(contains(&dir.join("Toplantı")));
    assert!(!contains(&dir.join("setup.exe")));
    assert!(!contains(&dir.join("task.cmd")));
    assert!(note.extension().is_none());
    Ok(())
}

pub(crate) fn valid_name(name: &str) -> bool {
    supported(Path::new(name))
        && crate::tab::valid_document_name(name)
        && !name.starts_with('.')
        && name.encode_utf16().count() <= 255
}

pub(crate) fn create() -> io::Result<PathBuf> {
    let dir = directory()?;
    fs::create_dir_all(&dir)?;
    let t = crate::edit_ops::now_local();
    let title = format!(
        "{} {:04}-{:02}-{:02} {:02}-{:02}",
        tr!("Note", "Not"),
        t.year,
        t.month,
        t.day,
        t.hour,
        t.minute
    );
    for n in 1..=u32::MAX {
        let file = dir.join(if n == 1 {
            title.clone()
        } else {
            format!("{title} ({n})")
        });
        match fs::File::create_new(&file) {
            Ok(_) => return Ok(file),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => (),
            Err(e) => return Err(e),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

#[derive(Default, Clone)]
pub(crate) struct Entry {
    pub path: PathBuf,
    pub preview: String,
    modified: Option<SystemTime>,
    search: String,
}
impl Entry {
    pub(crate) fn key(&self) -> &str {
        self.path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
    }
    pub fn matches(&self, query: &str) -> bool {
        self.search.contains(query)
    }
}

pub(crate) fn fold(text: &str) -> String {
    text.replace('İ', "i").to_lowercase()
}

fn preview(path: &Path) -> io::Result<String> {
    let mut bytes = Vec::new();
    fs::File::open(path)?.take(512).read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes)
        .trim_start_matches('\u{feff}')
        .trim_start()
        .lines()
        .next()
        .unwrap_or_default()
        .trim_start_matches('#')
        .trim()
        .chars()
        .take(120)
        .collect())
}

/// Executed only by the list worker. Reuse snippets of unchanged files.
pub(crate) fn scan(dir: &Path, previous: &[Entry]) -> io::Result<Vec<Entry>> {
    let cache: std::collections::HashMap<_, _> = previous.iter().map(|e| (&e.path, e)).collect();
    let mut list = Vec::new();
    for (std::cmp::Reverse(modified), path) in crate::explorer::list_modified(dir)? {
        if !supported(&path) {
            continue;
        }
        if modified.is_some()
            && let Some(&old) = cache.get(&path)
            && old.modified == modified
        {
            list.push(old.clone());
            continue;
        }
        let preview = if is_table(&path) {
            tr!("Table", "Tablo").into()
        } else {
            preview(&path).unwrap_or_default()
        };
        let search = fold(&format!(
            "{}\n{preview}",
            path.file_name().unwrap_or_default().to_string_lossy()
        ));
        list.push(Entry {
            path,
            preview,
            modified,
            search,
        });
    }
    Ok(list)
}
