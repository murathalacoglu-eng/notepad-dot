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

// Never descend through junctions or symbolic links during a recursive search.
fn directory(path: &Path) -> bool {
    let Ok(meta) = path.symlink_metadata() else {
        return false;
    };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt as _;
        if meta.file_attributes() & 0x400 != 0 {
            return false;
        }
    }
    meta.is_dir()
}

pub(super) fn scan(root: &Path, query: &str, cancel: &AtomicBool) -> Result<Report, String> {
    let mut report = Report::default();
    let mut dirs = vec![root.to_owned()];
    let needle = crate::explorer_ui::fold_name(query);
    while let Some(dir) = dirs.pop() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let entries = match explorer_fs::read_listing(&dir) {
            Ok(list) => list,
            Err(e) if dir == root => return Err(e),
            Err(_) => {
                report.limited = true;
                continue;
            }
        };
        for entry in entries {
            if cancel.load(Ordering::Relaxed) {
                return Ok(report);
            }
            if entry.is_dir {
                if directory(&entry.path) {
                    dirs.push(entry.path);
                }
            } else if crate::explorer_ui::fold_name(&entry.name).contains(&needle) {
                if report.rows.len() == LIMIT {
                    report.limited = true;
                    return Ok(report);
                }
                report.rows.push(Row {
                    depth: 0,
                    name: entry.name,
                    path: entry.path,
                    kind: RowKind::File {
                        markdown: entry.is_markdown,
                    },
                });
            }
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests;
