use crate::{
    explorer_fs,
    explorer_tree::{Row, RowKind},
};
use std::{
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

const LIMIT: usize = 2000;

#[derive(Default)]
pub(super) struct Report {
    pub rows: Vec<Row>,
    pub limited: bool,
}

// Read directory entries directly: no content reads, per-folder sorting or
// extra metadata lookups for non-matches. Windows caches attributes in DirEntry.
pub(super) fn stream(
    root: &Path,
    query: &str,
    cancel: &AtomicBool,
    (hidden, shallow): (bool, bool),
    mut send: impl FnMut(Report),
) -> Result<Report, String> {
    let mut report = Report::default();
    let mut dirs = std::collections::VecDeque::from([root.to_owned()]);
    let needle = crate::explorer_ui::fold_name(query);
    let mut count = 0;
    let mut last = std::time::Instant::now();
    while let Some(dir) = dirs.pop_front() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let entries = match std::fs::read_dir(&dir) {
            Ok(contents) => contents,
            Err(e) if dir == root => return Err(explorer_fs::listing_error_message(&e)),
            Err(_) => {
                report.limited = true;
                continue;
            }
        };
        for entry in entries.flatten() {
            if cancel.load(Ordering::Relaxed) {
                return Ok(report);
            }
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if !kind.is_file() && !kind.is_dir() {
                continue;
            }
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt as _;
                // Hidden, system, or reparse point (including junctions).
                if !entry.metadata().is_ok_and(|m| {
                    m.file_attributes() & (if hidden { 0 } else { 2 } | 4 | 0x400) == 0
                }) {
                    continue;
                }
            }
            let os = entry.file_name();
            let name = os.to_string_lossy();
            if kind.is_dir() {
                if !hidden && explorer_fs::is_dot_name(&name)
                    || explorer_fs::is_heavy_dir_name(&name)
                {
                    continue;
                }
                if !shallow {
                    dirs.push_back(entry.path());
                }
            } else if !hidden
                && explorer_fs::is_dot_name(&name)
                && !crate::is_text_path(&entry.path())
            {
                continue;
            }
            if crate::explorer_ui::name_matches(&name, &needle) {
                if count >= LIMIT {
                    report.limited = true;
                    return Ok(report);
                }
                count += 1;
                let path = entry.path();
                let kind = if kind.is_dir() {
                    RowKind::Folder { expanded: false }
                } else {
                    RowKind::File {
                        markdown: crate::is_markdown_path(&path),
                    }
                };
                report.rows.push(Row {
                    depth: 0,
                    name: name.into_owned(),
                    path,
                    kind,
                });
                if count == 1 || report.rows.len() >= 100 || last.elapsed().as_millis() >= 75 {
                    send(std::mem::take(&mut report));
                    last = std::time::Instant::now();
                }
            }
        }
    }
    Ok(report)
}

#[cfg(test)]
fn scan(root: &Path, query: &str, cancel: &AtomicBool) -> Result<Report, String> {
    let mut rows = Vec::new();
    let report = stream(root, query, cancel, (false, false), |batch| {
        rows.extend(batch.rows);
    })?;
    rows.extend(report.rows);
    Ok(Report {
        rows,
        limited: report.limited,
    })
}

#[cfg(test)]
mod tests;
