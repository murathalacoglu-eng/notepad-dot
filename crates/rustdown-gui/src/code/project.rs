use super::{Path, PathBuf, RustdownApp, Tool, language, mpsc};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
pub(super) struct Entry {
    pub path: Arc<PathBuf>,
    pub line: usize,
    pub name: String,
}
#[derive(Default)]
pub(super) struct Index {
    pub entries: Vec<Entry>,
    pub pending: Option<mpsc::Receiver<Vec<Entry>>>,
    cancel: Arc<AtomicBool>,
}
impl Drop for Index {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}
fn scan(root: &Path, cancel: &AtomicBool) -> Vec<Entry> {
    let Ok(pattern) = regex::Regex::new(
        r"(?i)^\s*(?:(?:export|default|final|abstract|public|static|private|protected|async|pub|declare|create|const|virtual)\s+)*(?:function|def|class|fn|struct|interface|enum|trait|namespace|func|fun|table|view|procedure|type|sub|module)\s+([\pL_][\w$]*)",
    ) else {
        return vec![];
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
        let Ok(bytes) = std::fs::read(path) else {
            continue;
        };
        remaining = remaining.saturating_sub(bytes.len());
        if bytes.contains(&0) {
            continue;
        }
        let text = String::from_utf8_lossy(&bytes);
        let path = Arc::new(path.to_path_buf());
        for (n, line) in text.lines().enumerate() {
            if let Some(c) = pattern.captures(line)
                && c[1].len() <= 128
            {
                out.push(Entry {
                    path: path.clone(),
                    line: n + 1,
                    name: c[1].to_owned(),
                });
                if out.len() >= 12000 {
                    break;
                }
            }
        }
    }
    out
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
        self.code.project = Index::default();
        if project && let Some(root) = self.explorer.tree.as_ref().map(|t| t.root().to_owned()) {
            let cancel = self.code.project.cancel.clone();
            let (tx, rx) = mpsc::channel();
            let repaint = ctx.clone();
            self.code.project.pending = Some(rx);
            std::thread::spawn(move || {
                if tx.send(scan(&root, &cancel)).is_ok() {
                    repaint.request_repaint();
                }
            });
        }
    }
    pub(super) fn symbols_window(&mut self, ui: &mut egui::Ui, project: bool) -> bool {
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
        if let Some(rx) = &self.code.project.pending {
            match rx.try_recv() {
                Ok(rows) => {
                    self.code.project.entries = rows;
                    self.code.project.pending = None;
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ui.spinner();
                }
                Err(mpsc::TryRecvError::Disconnected) => self.code.project.pending = None,
            }
        }
        egui::ScrollArea::vertical()
            .max_height(350.)
            .show(ui, |ui| {
                let mut count = 0;
                for tab in &self.tabs {
                    if !project && tab.id != self.tab().id {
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
                if project {
                    for e in self
                        .code
                        .project
                        .entries
                        .iter()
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
                            jump = Some((None, Some(e.path.clone()), e.line));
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
            if let Some(path) = path {
                self.open_from_explorer((*path).clone());
            }
            self.go_to_line(ui.ctx(), line);
            return true;
        }
        false
    }
}
