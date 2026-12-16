//! Local search workers. No write is attempted until a preview is confirmed.
#[cfg(test)]
mod tests;
use super::{Mode, Query};
use crate::{encoding::Encoding, explorer_fs, large_file::THRESHOLD};
use regex::{Regex, RegexSet, RegexSetBuilder};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Read, Write},
    ops::Range,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

const LIMIT: usize = 2000;
const BUDGET: usize = 64 * 1024 * 1024;

pub(super) struct Hit {
    pub line: usize,
    pub span: Range<usize>,
    pub snippet: String,
    pub after: Option<String>,
}

pub(super) struct Group {
    pub path: PathBuf,
    pub label: String,
    pub hits: Vec<Hit>,
    pub selected: bool,
    pub edit: Option<Edit>,
}

#[derive(Default)]
pub(super) struct Report {
    pub groups: Vec<Group>,
    pub count: usize,
    pub skipped: usize,
    pub limited: bool,
    bytes: usize,
}

// Keep exactly the bytes shown by the preview. Undo uses the same compare-and-swap
// path with reversed images and never needs to guess the file encoding again.
pub(super) struct Edit {
    pub path: PathBuf,
    canonical: PathBuf,
    expected: [u8; 32],
    bytes: Vec<u8>,
}

fn regular(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt as _;
        if meta.file_attributes() & 0x400 != 0 {
            return false;
        } // reparse point
    }
    !meta.file_type().is_symlink()
}

fn read(path: &Path) -> io::Result<Vec<u8>> {
    let meta = path.symlink_metadata()?;
    if !regular(&meta) || !meta.is_file() || meta.len() >= THRESHOLD {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(THRESHOLD)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 >= THRESHOLD {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    Ok(bytes)
}

fn masks(filter: &str) -> Result<RegexSet, String> {
    let patterns = filter
        .split([',', ';'])
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(|v| {
            let escaped = regex::escape(v).replace(r"\*", ".*").replace(r"\?", ".");
            format!("^{escaped}$")
        });
    RegexSetBuilder::new(patterns)
        .case_insensitive(true)
        .build()
        .map_err(|e| e.to_string())
}

fn snippet(text: &str, range: &Range<usize>, replacement: &str) -> String {
    let start = text.floor_char_boundary(range.start.saturating_sub(10));
    let before = text[start..range.start]
        .rsplit('\n')
        .next()
        .unwrap_or_default();
    before
        .trim_start()
        .chars()
        .chain(replacement.chars())
        .chain(text[range.end..].chars().take_while(|&c| c != '\n'))
        .filter(|&c| c != '\r')
        .map(|c| if c == '\n' { '↵' } else { c })
        .take(144)
        .collect()
}

impl Report {
    fn file(
        &mut self,
        path: &Path,
        label: &str,
        query: &Query,
        pattern: &Regex,
        cancel: &AtomicBool,
    ) -> io::Result<()> {
        if query.mode == Mode::Name {
            if pattern.is_match(label.rsplit('/').next().unwrap_or(label)) {
                self.count += 1;
                self.groups.push(Group {
                    path: path.to_owned(),
                    label: label.to_owned(),
                    hits: Vec::new(),
                    selected: false,
                    edit: None,
                });
            }
            return Ok(());
        }
        if crate::explorer::viewer_file(path) {
            self.skipped += 1;
            return Ok(());
        }
        let raw = read(path)?;
        let encoding = Encoding::detect(path, &raw);
        let bom = encoding.bom();
        let body = raw.strip_prefix(bom).ok_or(io::ErrorKind::InvalidData)?;
        let text = encoding.decode(body)?;
        if text.bytes().any(|b| matches!(b, 0..=8 | 14..=26 | 28..=31)) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let replacing = query.mode == Mode::Replace;
        let substitutions = if query.regex && replacing {
            query.replace.matches('$').count()
        } else {
            0
        };
        let mut hits = Vec::new();
        let mut updated = String::new();
        let mut line = 1;
        let mut previous = 0;
        let mut last = 0;
        for cap in pattern.captures_iter(&text) {
            if cancel.load(Ordering::Relaxed) {
                return Ok(());
            }
            if self.count + hits.len() >= LIMIT {
                self.limited = true;
                if replacing {
                    self.skipped += 1;
                    return Ok(());
                }
                break;
            }
            let Some(m) = cap.get(0) else { continue };
            let span = m.range();
            line += memchr::memchr_iter(b'\n', &text.as_bytes()[previous..span.start]).count();
            previous = span.start;
            let after = if replacing {
                updated.push_str(&text[last..span.start]);
                let from = updated.len();
                // Bound capture expansion before allocating (e.g. repeated $0).
                if from
                    .saturating_add(query.replace.len())
                    .saturating_add(substitutions.saturating_mul(span.len()))
                    > 32 * 1024 * 1024
                {
                    return Err(io::ErrorKind::FileTooLarge.into());
                }
                if query.regex {
                    cap.expand(&query.replace, &mut updated);
                } else {
                    updated.push_str(&query.replace);
                }
                last = span.end;
                Some(snippet(&text, &span, &updated[from..]))
            } else {
                None
            };
            hits.push(Hit {
                line,
                snippet: snippet(&text, &span, m.as_str()),
                span,
                after,
            });
        }
        if hits.is_empty() {
            return Ok(());
        }
        let edit = if replacing {
            updated.push_str(&text[last..]);
            if updated == text {
                return Ok(());
            }
            if path.metadata()?.permissions().readonly()
                || encoding.checked(&text)?.as_ref() != body
            {
                return Err(io::ErrorKind::InvalidData.into());
            }
            let mut bytes = bom.to_vec();
            bytes.extend_from_slice(&encoding.checked(&updated)?);
            if bytes.len() as u64 >= THRESHOLD {
                return Err(io::ErrorKind::FileTooLarge.into());
            }
            self.bytes += bytes.len().max(raw.len());
            if self.bytes > BUDGET {
                self.limited = true;
                self.skipped += 1;
                return Ok(());
            }
            Some(Edit {
                path: path.to_owned(),
                canonical: path.canonicalize()?,
                expected: Sha256::digest(&raw).into(),
                bytes,
            })
        } else {
            None
        };
        self.count += hits.len();
        self.groups.push(Group {
            path: path.to_owned(),
            label: label.to_owned(),
            hits,
            selected: replacing,
            edit,
        });
        Ok(())
    }
}

pub(super) fn scan(root: &Path, query: &Query, cancel: &AtomicBool) -> Result<Report, String> {
    let pattern =
        crate::editing::search_pattern(&query.text, query.regex, query.exact, query.word)?;
    let filter = masks(&query.mask)?;
    let mut report = Report::default();
    let mut dirs = vec![root.to_owned()];
    while let Some(dir) = dirs.pop() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(e) if dir == root => return Err(e.to_string()),
            Err(_) => {
                report.skipped += 1;
                continue;
            }
        };
        for entry in entries {
            if cancel.load(Ordering::Relaxed) {
                return Ok(report);
            }
            let Ok(entry) = entry else {
                report.skipped += 1;
                continue;
            };
            let path = entry.path();
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let Ok(meta) = path.symlink_metadata() else {
                report.skipped += 1;
                continue;
            };
            if !regular(&meta) {
                continue;
            }
            if meta.is_dir() {
                if !name.starts_with('.') && !explorer_fs::is_heavy_dir_name(&name) {
                    dirs.push(path);
                }
                continue;
            }
            if !meta.is_file() || (!filter.is_empty() && !filter.is_match(&name)) {
                continue;
            }
            let label = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            if report.file(&path, &label, query, &pattern, cancel).is_err() {
                report.skipped += 1;
            }
            if report.count >= LIMIT || report.limited {
                report.limited = true;
                break;
            }
        }
        if report.limited {
            break;
        }
    }
    report.groups.sort_by(|a, b| a.label.cmp(&b.label));
    Ok(report)
}

impl Edit {
    fn write(&self, blocked: &[PathBuf]) -> io::Result<Self> {
        let path = &self.path;
        if blocked.contains(&self.canonical) || path.canonicalize()? != self.canonical {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
        let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
        tmp.write_all(&self.bytes)?;
        tmp.as_file().sync_all()?;
        let original = read(path)?;
        let hash: [u8; 32] = Sha256::digest(&original).into();
        let permissions = path.metadata()?.permissions();
        if hash != self.expected || permissions.readonly() || path.canonicalize()? != self.canonical
        {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        tmp.as_file().set_permissions(permissions)?;
        tmp.persist(path).map_err(|e| e.error)?;
        Ok(Self {
            path: path.clone(),
            canonical: self.canonical.clone(),
            expected: Sha256::digest(&self.bytes).into(),
            bytes: original,
        })
    }
}

#[derive(Default)]
pub(super) struct Outcome {
    pub undo: Vec<Edit>,
    pub written: usize,
    pub failed: Vec<(PathBuf, String)>,
}

pub(super) fn apply(
    edits: Vec<Edit>,
    blocked: &[PathBuf],
    undo: bool,
    cancel: &AtomicBool,
) -> Outcome {
    let mut result = Outcome::default();
    for edit in edits {
        let outcome = if cancel.load(Ordering::Relaxed) {
            Err(io::ErrorKind::Interrupted.into())
        } else {
            edit.write(blocked)
        };
        match outcome {
            Ok(back) => {
                result.written += 1;
                if !undo {
                    result.undo.push(back);
                }
            }
            Err(err) => {
                result.failed.push((edit.path.clone(), err.to_string()));
                if undo {
                    result.undo.push(edit);
                }
            }
        }
    }
    result
}
