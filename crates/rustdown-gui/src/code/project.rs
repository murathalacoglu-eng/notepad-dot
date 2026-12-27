use super::{Path, PathBuf, RustdownApp, Tool, language, mpsc};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
#[derive(Clone)]
pub(super) struct Entry {
    pub path: Arc<PathBuf>,
    pub line: usize,
    pub name: String,
}
type Cache = std::collections::HashMap<PathBuf, (std::time::SystemTime, u64, Vec<Entry>)>;
#[derive(Default)]
pub(super) struct Index {
    pub(super) lookup: Option<super::navigation::Lookup>,
    pub root: Option<PathBuf>,
    pub entries: Vec<Entry>,
    pending: Option<mpsc::Receiver<(Vec<Entry>, Cache)>>,
    cache: Cache,
    references: Option<String>,
    open_matches: std::collections::HashMap<u64, (u64, Vec<(usize, String)>)>,
    cancel: Arc<AtomicBool>,
}
impl Index {
    pub(super) const fn active(&self) -> bool {
        self.lookup.is_some() || self.pending.is_some() || self.references.is_some()
    }
}
impl Drop for Index {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}
fn scan(
    root: &Path,
    cancel: &AtomicBool,
    mut old: Cache,
    needle: Option<&str>,
    buffers: &std::collections::HashMap<PathBuf, Arc<String>>,
) -> (Vec<Entry>, Cache) {
    let mut cache = Cache::new();
    let Ok(pattern) = regex::Regex::new(
        r"(?i)(?:^|<\?php\b|[;{}])\s*(?:(?:export|default|final|abstract|public|static|private|protected|async|pub|declare|create|const|virtual|override|sealed|internal)\s+)*(?:(?:function|def|class|fn|struct|interface|enum|trait|namespace|func|fun|table|view|procedure|type|sub|module|const|let|var|val)\s+&?\s*([\pL_][\w$]*)|(?:(?:void|int|bool|string|char|long|double|float|auto|String|Task)\s+)?([\pL_][\w$]*)\s*\([^;{}]*\)\s*(?:\{|=>))",
    ) else {
        return (vec![], cache);
    };
    let mut out = Vec::new();
    let mut remaining: usize = 64 * 1024 * 1024;
    for entry in ignore::WalkBuilder::new(root)
        .max_depth(Some(32))
        .max_filesize(Some(524_288))
        .require_git(false)
        .follow_links(false)
        .filter_entry(|e| {
            !matches!(
                e.file_name().to_str(),
                Some(
                    "node_modules"
                        | "vendor"
                        | "dist"
                        | "target"
                        | "build"
                        | "__pycache__"
                        | ".git"
                        | ".venv"
                )
            )
        })
        .build()
        .flatten()
        .take(20_000)
    {
        if cancel.load(Ordering::Relaxed) || out.len() >= 12000 || remaining == 0 {
            break;
        }
        let path = entry.path();
        if !entry.file_type().is_some_and(|t| t.is_file())
            || matches!(
                language::detect(&language::key(path), ""),
                "Text" | "Markdown" | "dotenv" | "INI" | "JSON" | "TOML" | "YAML"
            )
        {
            continue;
        }
        let buffer = buffers.get(path);
        let stamp = if buffer.is_none() {
            entry
                .metadata()
                .ok()
                .and_then(|m| Some((m.modified().ok()?, m.len())))
        } else {
            None
        };
        if needle.is_none()
            && let Some((time, len, entries)) = old.remove(path)
            && Some((time, len)) == stamp
        {
            out.extend_from_slice(&entries);
            remaining = remaining.saturating_sub(len as usize);
            cache.insert(path.into(), (time, len, entries));
            continue;
        }
        let bytes;
        let text = if let Some(source) = buffer {
            std::borrow::Cow::Borrowed(source.as_str())
        } else {
            let Ok(contents) = std::fs::read(path) else {
                continue;
            };
            bytes = contents;
            if bytes.contains(&0) {
                continue;
            }
            String::from_utf8_lossy(&bytes)
        };
        remaining = remaining.saturating_sub(text.len());
        let path = Arc::new(path.to_path_buf());
        let start = out.len();
        for (n, line) in text.lines().enumerate() {
            if let Some(query) = needle {
                if contains_word(line, query) {
                    out.push(Entry {
                        path: path.clone(),
                        line: n + 1,
                        name: line.trim().chars().take(110).collect(),
                    });
                    if out.len() >= 12000 {
                        break;
                    }
                }
                continue;
            }
            for c in pattern.captures_iter(line) {
                let Some(name) = c
                    .get(1)
                    .or_else(|| c.get(2))
                    .map(|m| m.as_str())
                    .filter(|n| n.len() <= 128)
                else {
                    continue;
                };
                if matches!(
                    name,
                    "if" | "while" | "for" | "switch" | "catch" | "foreach" | "match"
                ) {
                    continue;
                }
                out.push(Entry {
                    path: path.clone(),
                    line: n + 1,
                    name: name.to_owned(),
                });
                if out.len() >= 12000 {
                    break;
                }
            }
            if out.len() >= 12000 {
                break;
            }
        }
        if needle.is_none()
            && let Some((time, len)) = stamp
        {
            cache.insert((*path).clone(), (time, len, out[start..].to_vec()));
        }
    }
    if needle.is_none() {
        out.sort_by_cached_key(|row| row.name.to_lowercase());
    }
    (out, cache)
}
fn contains_word(line: &str, needle: &str) -> bool {
    line.match_indices(needle).any(|(n, _)| {
        !line[..n].ends_with(super::scan::ident)
            && !line[n + needle.len()..].starts_with(super::scan::ident)
    })
}
impl RustdownApp {
    pub(super) fn project_dir(&self) -> Option<PathBuf> {
        if self.tab().remote.is_some() {
            return None;
        }
        self.explorer
            .tree
            .as_ref()
            .map(|t| t.root().to_owned())
            .or_else(|| self.tab().doc.path.as_deref()?.parent().map(Path::to_owned))
    }
    pub(crate) fn open_symbols(&mut self, ctx: &egui::Context, project: bool, query: String) {
        self.code.window = Some(if project {
            Tool::Workspace
        } else {
            Tool::Symbols
        });
        self.code.focused = true;
        self.code.filter = query;
        if project {
            self.index_project(ctx, true);
        }
    }
    pub(super) fn open_references(&mut self, ctx: &egui::Context, at: usize) {
        let text = &self.tab().doc.text;
        let word = text[super::input::word(text, at)].to_owned();
        if word.is_empty() {
            return;
        }
        self.code.window = Some(Tool::References);
        self.code.focused = true;
        self.code.filter.clear();
        self.code.project = Index::default();
        self.code.project.references = Some(word);
        self.index_project(ctx, true);
    }
    pub(super) fn index_project(&mut self, ctx: &egui::Context, force: bool) {
        let root = self.project_dir().filter(|dir| dir.parent().is_some());
        if self.code.project.root.is_some() && self.code.project.root != root {
            self.code.project = Index::default();
        }
        let refs = self.code.window == Some(Tool::References);
        if !refs && self.code.project.references.is_some() {
            self.code.project = Index::default();
        }
        if let Some(rx) = &self.code.project.pending {
            match rx.try_recv() {
                Ok((rows, cache)) => {
                    self.code.project.entries = rows;
                    self.code.project.cache = cache;
                    self.code.project.pending = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => self.code.project.pending = None,
            }
        }
        if !force {
            if self.code.project.pending.is_none() && self.code.project.lookup.is_some() {
                self.finish_lookup(ctx);
            }
            return;
        }
        let Some(root) = root else { return };
        let same = self.code.project.root.as_ref() == Some(&root);
        if same && self.code.project.pending.is_some() {
            return;
        }
        if !same && !refs {
            self.code.project = Index::default();
        }
        self.code.project.root = Some(root.clone());
        let previous = std::mem::take(&mut self.code.project.cache);
        let query = self.code.project.references.clone();
        // Use the same immutable document versions as the editor. Unsaved
        // declarations must never enter the on-disk modification-time cache.
        let buffers = self
            .tabs
            .iter()
            .filter(|tab| tab.remote.is_none() && tab.doc.dirty && tab.doc.text.len() <= 1_048_576)
            .filter_map(|tab| Some((tab.doc.path.clone()?, tab.doc.text.clone())))
            .collect();
        let cancel = self.code.project.cancel.clone();
        let (tx, rx) = mpsc::channel();
        let repaint = ctx.clone();
        self.code.project.pending = Some(rx);
        std::thread::spawn(move || {
            if tx
                .send(scan(&root, &cancel, previous, query.as_deref(), &buffers))
                .is_ok()
            {
                repaint.request_repaint();
            }
        });
    }
    pub(super) fn symbols_window(&mut self, ui: &mut egui::Ui, project: bool) -> bool {
        self.index_project(ui.ctx(), false);
        let response = ui.add(
            egui::TextEdit::singleline(&mut self.code.filter)
                .hint_text(tr!("Search", "Ara"))
                .desired_width(f32::INFINITY),
        );
        if std::mem::take(&mut self.code.focused) {
            response.request_focus();
        }
        let mut accept = ui.input(|i| i.key_pressed(egui::Key::Enter));
        let query = self.code.filter.to_lowercase();
        let mut jump = None;
        if self.code.project.pending.is_some() {
            ui.spinner();
        }
        let query_word = self.code.project.references.clone();
        let references = query_word.as_deref();
        if let Some(word) = references {
            ui.strong(word);
        }
        egui::ScrollArea::vertical()
            .max_height(350.)
            .show(ui, |ui| {
                let mut count = 0;
                for tab in &self.tabs {
                    if !project && tab.id != self.tab().id {
                        continue;
                    }
                    if let Some(needle) = references {
                        if tab.remote.is_some() != self.tab().remote.is_some()
                            || tab.doc.text.len() > 1024 * 1024
                        {
                            continue;
                        }
                        let cached = self
                            .code
                            .project
                            .open_matches
                            .entry(tab.id)
                            .or_insert_with(|| (u64::MAX, vec![]));
                        if cached.0 != tab.doc.edit_seq {
                            cached.0 = tab.doc.edit_seq;
                            cached.1 = tab
                                .doc
                                .text
                                .lines()
                                .enumerate()
                                .filter(|(_, s)| contains_word(s, needle))
                                .take(1000)
                                .map(|(i, s)| (i, s.trim().chars().take(100).collect()))
                                .collect();
                        }
                        for (i, line) in cached
                            .1
                            .iter()
                            .filter(|(_, s)| query.is_empty() || s.to_lowercase().contains(&query))
                            .take(100)
                        {
                            count += 1;
                            if ui
                                .selectable_label(
                                    count == 1,
                                    format!("{} · {}    {}", tab.title(), i + 1, line),
                                )
                                .clicked()
                                || std::mem::take(&mut accept)
                            {
                                jump = Some((Some(tab.id), None, i + 1));
                            }
                        }
                        continue;
                    }
                    if let Some(report) = tab.analysis() {
                        for sym in report
                            .symbols
                            .iter()
                            .filter(|s| s.name.to_lowercase().contains(&query))
                            .take(150)
                        {
                            count += 1;
                            if ui
                                .selectable_label(
                                    count == 1,
                                    format!("{}     {}  ·  {}", sym.name, tab.title(), sym.line),
                                )
                                .clicked()
                                || std::mem::take(&mut accept)
                            {
                                jump = Some((Some(tab.id), None, sym.line));
                            }
                        }
                    }
                }
                if project
                    && self.tab().remote.is_none()
                    && self.project_dir() == self.code.project.root
                {
                    for e in self
                        .code
                        .project
                        .entries
                        .iter()
                        .filter(|e| {
                            !self.tabs.iter().any(|tab| {
                                tab.code_path() == Some(e.path.as_path())
                                    && (references.is_some()
                                        || tab.analysis().is_some_and(|r| {
                                            r.symbols
                                                .iter()
                                                .any(|s| s.line == e.line && s.name == e.name)
                                        }))
                            })
                        })
                        .filter(|e| e.name.to_lowercase().contains(&query))
                        .take(150)
                    {
                        count += 1;
                        if ui
                            .selectable_label(
                                count == 1,
                                format!("{}   ·  {}    {}", e.name, e.line, e.path.display()),
                            )
                            .clicked()
                            || std::mem::take(&mut accept)
                        {
                            jump = Some((None, Some(e.clone()), e.line));
                        }
                    }
                }
                if count == 0 && self.code.project.pending.is_none() {
                    ui.weak(tr!("No results", "Sonuç yok"));
                }
            });
        if let Some((id, path, line)) = jump {
            if let Some(i) = id.and_then(|n| self.tab_index(n)) {
                self.activate_tab(i);
            }
            if let Some(mut entry) = path {
                if let Some(reference) = references {
                    reference.clone_into(&mut entry.name);
                }
                self.jump_entry(ui.ctx(), &entry);
            } else {
                self.go_to_line(ui.ctx(), line);
            }
            return true;
        }
        false
    }
}
