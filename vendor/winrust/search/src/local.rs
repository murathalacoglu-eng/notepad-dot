//! Reuse WinRust's per-drive indexes. Optional ordinary folders need neither a service nor admin access.
use crate::bridge::fold;
use std::{
    path::PathBuf,
    sync::{
        Arc, RwLock,
        atomic::{AtomicUsize, Ordering},
    },
};
use winrust_common::search;
static REV: AtomicUsize = AtomicUsize::new(0);
static INDEX: RwLock<Option<Arc<Vec<(String, String)>>>> = RwLock::new(None);
const LIMIT: usize = 200_000;
static LAST: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
pub fn refresh_if_needed(roots: Vec<PathBuf>) {
    if !roots.is_empty()
        && LAST
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .is_some_and(|t| t.elapsed().as_secs() >= 120)
    {
        rebuild(roots, false);
    }
}
pub fn refresh(mut roots: Vec<PathBuf>) {
    roots.sort();
    roots.dedup();
    rebuild(roots, true);
}
fn rebuild(mut roots: Vec<PathBuf>, reset: bool) {
    use std::os::windows::fs::MetadataExt;
    let generation = REV.fetch_add(1, Ordering::SeqCst) + 1;
    *LAST
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    if reset {
        *INDEX
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    }
    if roots.is_empty() {
        return;
    }
    std::thread::spawn(move || {
        let mut result = vec![];
        let mut visited = std::collections::HashSet::new();
        while let Some(dir) = roots.pop() {
            if generation != REV.load(Ordering::Relaxed) {
                return;
            }
            if !dir.is_absolute()
                || dir.to_string_lossy().starts_with(r"\\")
                || !visited.insert(dir.clone())
                || !dir
                    .symlink_metadata()
                    .is_ok_and(|m| m.file_attributes() & 0x400 == 0)
            {
                continue;
            }
            let Ok(entries) = dir.read_dir() else {
                continue;
            };
            for item in entries.flatten() {
                if result.len() >= LIMIT {
                    roots.clear();
                    break;
                }
                let Ok(meta) = item.metadata() else { continue };
                if meta.file_attributes() & 0x400 != 0 {
                    continue;
                }
                let path = item.path();
                let file = fold(&item.file_name().to_string_lossy());
                if file == ".git" {
                    continue;
                }
                result.push((file, path.display().to_string()));
                if meta.is_dir() {
                    roots.push(path);
                }
            }
        }
        let mut state = INDEX
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if generation == REV.load(Ordering::SeqCst) {
            *state = Some(Arc::new(result));
            *LAST
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) =
                Some(std::time::Instant::now());
        }
    });
}
pub fn content_candidates(query: &winrust_common::content::Query) -> Vec<String> {
    let Some(index) = INDEX
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
    else {
        return Vec::new();
    };
    let exts: std::collections::HashSet<_> = query.exts.split(',').collect();
    let scope = query
        .folder
        .as_ref()
        .map(|s| format!("{}\\", s.to_lowercase()));
    index
        .iter()
        .filter(|(name, path)| {
            name.rsplit_once('.')
                .is_some_and(|(_, ext)| exts.contains(ext))
                && scope
                    .as_ref()
                    .is_none_or(|dir| path.to_lowercase().starts_with(dir))
        })
        .map(|(_, p)| p.clone())
        .collect()
}
pub fn query(q: &str) -> Vec<String> {
    let mut rules = search::excludes();
    rules.extend(search::parse_excludes(&crate::bridge::exclusions()));
    let mut out = Vec::new();
    for drive in search::drive_letters() {
        if let Some(Ok(s)) = search::ask_excluding(drive, q, &rules) {
            out.extend(
                s.lines()
                    .filter(|p| {
                        !p.is_empty()
                            && !p.starts_with("... ")
                            && !p.chars().any(char::is_control)
                            && std::path::Path::new(p).is_absolute()
                    })
                    .map(String::from),
            );
        }
    }
    let state = INDEX
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    if let Some(index) = state {
        let terms: Vec<_> = q.split_whitespace().map(fold).collect();
        out.extend(
            index
                .iter()
                .filter(|(file, path)| {
                    terms.iter().all(|t| file.contains(t)) && !search::hidden(&rules, path)
                })
                .take(100)
                .map(|(_, path)| path.clone()),
        );
    }
    search::sort_paths(&mut out, q);
    search::pin_first(&mut out, q, &search::pins(), |p| {
        std::path::Path::new(p).exists()
    });
    out
}
