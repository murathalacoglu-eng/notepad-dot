//! Search workspace files from the Folders sidebar.
mod files;

use crate::{
    RustdownApp,
    explorer::{ExplorerCommand, SidebarPage},
    explorer_fs::display_path,
    tab::canonical_path,
};
use egui::{Key, RichText};
use files::{Edit, Outcome, Report};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Name,
    #[default]
    Text,
    Replace,
}

#[derive(Default, Clone)]
struct Query {
    text: String,
    replace: String,
    mask: String,
    mode: Mode,
    exact: bool,
    regex: bool,
    word: bool,
}

enum Reply {
    Results(Result<Report, String>),
    Written(Outcome),
}

#[derive(Default)]
pub(crate) struct Search {
    open: bool,
    focus: bool,
    scope: Option<PathBuf>,
    query: Query,
    due: Option<Instant>,
    rx: Option<mpsc::Receiver<Reply>>,
    cancel: Arc<AtomicBool>,
    report: Option<Report>,
    error: String,
    confirm: Option<bool>,
    writing: bool,
    last: Option<Outcome>,
}

pub(crate) fn input_focused(ctx: &egui::Context) -> bool {
    ctx.memory(|m| {
        [
            "folder_search_text",
            "folder_search_replace",
            "folder_search_mask",
        ]
        .iter()
        .any(|&key| m.has_focus(egui::Id::new(key)))
    })
}

impl Drop for Search {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

impl Search {
    pub(crate) const fn active(&self) -> bool {
        self.open || self.writing
    }

    pub(crate) fn reset(&mut self) {
        // A tab reveal may switch folders while a batch is finishing. Keep
        // its worker and undo result, but return to the tree once it finishes.
        if !self.writing {
            self.stop();
        }
        self.open = false;
        self.scope = None;
        self.focus = false;
        self.query = Query::default();
    }
    fn stop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.rx = None;
        self.due = None;
        self.confirm = None;
        self.report = None;
        self.error.clear();
    }
    fn queue(&mut self, ctx: &egui::Context, now: bool) {
        self.stop();
        if !self.query.text.is_empty() {
            let delay = Duration::from_millis(if now { 0 } else { 300 });
            self.due = Some(Instant::now() + delay);
            ctx.request_repaint_after(delay);
        }
    }
    fn launch(
        &mut self,
        ctx: &egui::Context,
        job: impl FnOnce(&AtomicBool) -> Reply + Send + 'static,
    ) {
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.cancel = Arc::default();
        let cancel = self.cancel.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let reply = job(&cancel);
            if tx.send(reply).is_ok() {
                ctx.request_repaint();
            }
        });
    }

    pub(crate) fn poll(&mut self) {
        let Some(rx) = self.rx.as_ref() else { return };
        match rx.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => {
                tr!("Operation failed", "İşlem başarısız").clone_into(&mut self.error);
            }
            Ok(Reply::Results(Ok(report))) => self.report = Some(report),
            Ok(Reply::Results(Err(error))) => self.error = error,
            Ok(Reply::Written(mut result)) => {
                if result.undo.is_empty()
                    && let Some(last) = self.last.as_mut()
                {
                    result.undo = std::mem::take(&mut last.undo);
                }
                self.last = Some(result);
                self.report = None;
                self.query.mode = Mode::Text;
            }
        }
        self.rx = None;
        self.writing = false;
    }

    fn run_write(&mut self, ctx: &egui::Context, undo: bool, blocked: Vec<PathBuf>) {
        if self.writing || self.confirm != Some(undo) {
            return;
        }
        let edits = if undo {
            self.last
                .as_mut()
                .map(|last| std::mem::take(&mut last.undo))
                .unwrap_or_default()
        } else {
            self.report
                .iter_mut()
                .flat_map(|r| &mut r.groups)
                .filter(|g| g.selected)
                .filter_map(|g| g.edit.take())
                .collect::<Vec<Edit>>()
        };
        if edits.is_empty() {
            return;
        }
        self.stop();
        self.writing = true;
        self.launch(ctx, move |cancel| {
            Reply::Written(files::apply(edits, &blocked, undo, cancel))
        });
    }

    pub(crate) fn panel(
        &mut self,
        ui: &mut egui::Ui,
        root: &Path,
        out: &mut Vec<ExplorerCommand>,
    ) -> bool {
        if self.writing {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(tr!("Apply", "Uygula"));
                if ui.button(tr!("Stop", "Durdur")).clicked() {
                    self.cancel.store(true, Ordering::Relaxed);
                }
            });
            return true;
        }
        let mut changed = false;
        let mut enter = false;
        let mut close = false;
        let ctx = ui.ctx().clone();
        let focused = input_focused(&ctx);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.;
            // Reserve the button and gap from the outer width. TextEdit's
            // desired_width excludes its margins, which can grow the sidebar
            // every frame and invalidate the editor's cached wrap width.
            ui.spacing_mut().button_padding.x = 3.;
            let input = ui.add_sized(
                [(ui.available_width() - 27.).max(40.), 24.],
                egui::TextEdit::singleline(&mut self.query.text)
                    .id(egui::Id::new("folder_search_text"))
                    .hint_text(tr!("Search in folder", "Klasörde ara"))
                    .desired_width(f32::INFINITY),
            );
            if std::mem::take(&mut self.focus) {
                input.request_focus();
            }
            changed = input.changed();
            enter = input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            self.open |= input.has_focus() || input.clicked() || changed || enter;
            if self.open {
                close = crate::explorer_ui::icon_button(
                    ui,
                    crate::explorer_ui::Icon::Close,
                    tr!("Close", "Kapat"),
                )
                .clicked();
            } else if ui
                .small_button("…")
                .on_hover_text(tr!("Search in folder", "Klasörde ara"))
                .clicked()
            {
                self.open = true;
                self.focus = true;
            }
        });
        if !self.open {
            return false;
        }
        if close || (focused && ui.input(|i| i.key_pressed(Key::Escape))) {
            self.reset();
            return false;
        }
        if let Some(dir) = &self.scope {
            let path = display_path(dir);
            ui.horizontal(|ui| {
                if ui
                    .small_button("×")
                    .on_hover_text(tr!("All files", "Tüm dosyalar"))
                    .clicked()
                {
                    self.scope = None;
                    changed = true;
                }
                ui.add(egui::Label::new(RichText::new(&path).small()).truncate())
                    .on_hover_text(path);
            });
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 3.;
            for (mode, label) in [
                (Mode::Name, tr!("Name", "Ad")),
                (Mode::Text, tr!("Text", "Metin")),
                (Mode::Replace, tr!("Replace", "Değiştir")),
            ] {
                changed |= ui
                    .selectable_value(&mut self.query.mode, mode, label)
                    .changed();
            }
        });
        if self.query.mode == Mode::Replace {
            let response = ui.add(
                egui::TextEdit::singleline(&mut self.query.replace)
                    .id(egui::Id::new("folder_search_replace"))
                    .hint_text(tr!(
                        "Replace with (empty deletes)",
                        "Yeni metin (boşsa sil)"
                    ))
                    .desired_width(f32::INFINITY),
            );
            changed |= response.changed();
            enter |= response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 2.;
            changed |= ui
                .toggle_value(&mut self.query.exact, "Aa")
                .on_hover_text(tr!("Match case", "Büyük/küçük harf eşleştir"))
                .changed();
            changed |= ui
                .toggle_value(&mut self.query.word, "ab")
                .on_hover_text(tr!("Whole word", "Tam kelime"))
                .changed();
            changed |= ui
                .toggle_value(&mut self.query.regex, ".*")
                .on_hover_text("Regex")
                .changed();
            if self.rx.is_some() {
                ui.spinner();
                if ui.small_button(tr!("Stop", "Durdur")).clicked() {
                    self.stop();
                }
            } else {
                enter |= ui.small_button(tr!("Search", "Ara")).clicked();
            }
        });
        let mask = ui.add(
            egui::TextEdit::singleline(&mut self.query.mask)
                .id(egui::Id::new("folder_search_mask"))
                .hint_text("*.php, *.js, *.css")
                .desired_width(f32::INFINITY),
        );
        changed |= mask.changed();
        enter |= mask.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        if changed || enter {
            self.queue(&ctx, enter);
        }
        if let Some(due) = self.due {
            if Instant::now() >= due {
                self.due = None;
                let dir = self.scope.as_deref().unwrap_or(root).to_owned();
                let query = self.query.clone();
                self.launch(&ctx, move |cancel| {
                    Reply::Results(files::scan(&dir, &query, cancel))
                });
            } else {
                ctx.request_repaint_after(due.saturating_duration_since(Instant::now()));
            }
        }
        if !self.error.is_empty() {
            ui.colored_label(ui.visuals().error_fg_color, &self.error);
        }
        ui.separator();
        self.results(ui, out);
        true
    }

    fn results(&mut self, ui: &mut egui::Ui, out: &mut Vec<ExplorerCommand>) {
        if let Some(last) = &self.last {
            ui.horizontal_wrapped(|ui| {
                ui.label(format!(
                    "✓ {}  ·  {} {}",
                    last.written,
                    tr!("Skipped", "Atlandı"),
                    last.failed.len()
                ));
                if !last.undo.is_empty() && ui.small_button(tr!("Undo", "Geri al")).clicked() {
                    self.confirm = Some(true);
                }
            });
        }
        let replace = self.query.mode == Mode::Replace;
        if let Some(report) = &mut self.report {
            ui.horizontal_wrapped(|ui| {
                ui.small(format!(
                    "{} {} · {} {}",
                    tr!("Matches", "Eşleşme"),
                    report.count,
                    tr!("Skipped", "Atlandı"),
                    report.skipped
                ));
            });
            if report.limited {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    tr!(
                        "Partial results. Narrow the search.",
                        "Kısmi sonuçlar. Aramayı daraltın."
                    ),
                );
            }
            if report.groups.is_empty() {
                ui.weak(tr!("No results", "Sonuç yok"));
            }
            if replace && !report.groups.is_empty() {
                let count = report.groups.iter().filter(|g| g.selected).count();
                let mut all = count == report.groups.len();
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .checkbox(&mut all, tr!("Select all", "Tümünü seç"))
                        .changed()
                    {
                        for group in &mut report.groups {
                            group.selected = all;
                        }
                        self.confirm = None;
                    }
                    if ui
                        .add_enabled(
                            count > 0,
                            egui::Button::new(format!("{} ({count})", tr!("Apply", "Uygula"))),
                        )
                        .clicked()
                    {
                        self.confirm = Some(false);
                    }
                });
            }
        }
        if let Some(undo) = self.confirm {
            let edits: Vec<_> = if undo {
                self.last.iter().flat_map(|r| &r.undo).collect()
            } else {
                self.report
                    .iter()
                    .flat_map(|r| &r.groups)
                    .filter(|g| g.selected)
                    .filter_map(|g| g.edit.as_ref())
                    .collect()
            };
            ui.group(|ui| {
                ui.strong(format!(
                    "{} ({})",
                    tr!(
                        "Write selected files to disk?",
                        "Seçili dosyalar diske yazılsın mı?"
                    ),
                    edits.len()
                ));
                egui::ScrollArea::vertical()
                    .id_salt("folder_confirmation")
                    .max_height(68.)
                    .show(ui, |ui| {
                        for edit in &edits {
                            let path = display_path(&edit.path);
                            let name = edit.path.file_name().unwrap_or_default().to_string_lossy();
                            ui.add(
                                egui::Label::new(RichText::new(name.as_ref()).small()).truncate(),
                            )
                            .on_hover_text(path);
                        }
                    });
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .button(if undo {
                            tr!("Undo", "Geri al")
                        } else {
                            tr!("Replace", "Değiştir")
                        })
                        .clicked()
                    {
                        out.push(ExplorerCommand::WriteMatches(undo));
                    }
                    if ui.button(tr!("Cancel", "İptal")).clicked() {
                        self.confirm = None;
                    }
                });
            });
        }
        egui::ScrollArea::vertical()
            .id_salt("folder_hits")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if let Some(last) = &self.last
                    && self.report.is_none()
                {
                    for (path, reason) in &last.failed {
                        ui.add(
                            egui::Label::new(
                                RichText::new(display_path(path)).color(ui.visuals().warn_fg_color),
                            )
                            .truncate(),
                        )
                        .on_hover_text(format!("{}\n{reason}", display_path(path)));
                    }
                }
                let Some(report) = &mut self.report else {
                    return;
                };
                for (i, group) in report.groups.iter_mut().enumerate() {
                    ui.push_id(&group.path, |ui| {
                        if group.hits.is_empty() {
                            if crate::explorer_ui::file_clicked(
                                &row(ui, &group.label, None),
                                &group.path,
                            ) {
                                out.push(ExplorerCommand::OpenFile(group.path.clone()));
                            }
                            return;
                        }
                        let id = ui.make_persistent_id("expanded");
                        let mut expanded = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(i < 3);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.;
                            if replace && ui.checkbox(&mut group.selected, "").changed() {
                                self.confirm = None;
                            }
                            let label = format!(
                                "{} {}  {}",
                                if expanded { "▾" } else { "▸" },
                                group.hits.len(),
                                group.label
                            );
                            if row(ui, &label, None).clicked() {
                                expanded = !expanded;
                                ui.data_mut(|d| d.insert_temp(id, expanded));
                            }
                        });
                        if expanded {
                            for hit in &group.hits {
                                let original = format!("  {}  {}", hit.line, hit.snippet);
                                let before_color =
                                    hit.after.as_ref().map(|_| ui.visuals().error_fg_color);
                                let mut clicked = row(ui, &original, before_color).clicked();
                                if let Some(after) = &hit.after {
                                    let color = ui.visuals().hyperlink_color;
                                    clicked |=
                                        row(ui, &format!("  →  {after}"), Some(color)).clicked();
                                }
                                if clicked {
                                    out.push(ExplorerCommand::SearchHit(
                                        group.path.clone(),
                                        hit.span.clone(),
                                    ));
                                }
                            }
                        }
                    });
                }
            });
    }
}

fn row(ui: &mut egui::Ui, label: &str, color: Option<egui::Color32>) -> egui::Response {
    let mut text = RichText::new(label);
    if let Some(color) = color {
        text = text.color(color);
    }
    ui.add(
        egui::Label::new(text)
            .truncate()
            .sense(egui::Sense::click()),
    )
    .on_hover_text(label)
}

impl RustdownApp {
    pub(crate) fn begin_folder_search(&mut self, ctx: &egui::Context, scope: Option<PathBuf>) {
        if self.explorer.tree.is_none() {
            self.execute_explorer(ExplorerCommand::OpenFolderDialog, ctx);
        }
        let Some(tree) = self.explorer.tree.as_ref() else {
            return;
        };
        let scope = scope.filter(|s| s.as_path() != tree.root() && s.starts_with(tree.root()));
        let tab = self.tab();
        let selected = if tab.text_editor() && ctx.memory(|m| m.has_focus(tab.editor_id())) {
            let range = self.editor_selection(ctx);
            if range.is_empty() || range.len() > 256 {
                None
            } else {
                Some(
                    tab.doc
                        .text
                        .chars()
                        .skip(range.start)
                        .take(range.len())
                        .collect::<String>(),
                )
                .filter(|s| !s.contains(['\r', '\n']))
            }
        } else {
            None
        };
        self.remote.leave_panel();
        self.show_explorer = true;
        self.explorer.page = SidebarPage::Folders;
        self.explorer
            .hidden_tabs
            .retain(|p| *p != SidebarPage::Folders);
        self.explorer.expand_panel();
        self.focus_editor = false;
        let search = &mut self.explorer.search;
        if search.writing {
            return;
        }
        search.scope = scope;
        search.open = true;
        search.focus = true;
        search.query.mode = Mode::Text;
        if let Some(text) = selected {
            search.query.text = text;
            search.query.regex = false;
        }
        search.queue(ctx, true);
    }

    pub(crate) fn write_folder_matches(&mut self, ctx: &egui::Context, undo: bool) {
        let blocked = self
            .tabs
            .iter()
            .filter(|t| t.doc.dirty || t.disk.awaits_answer() || !t.text_editor())
            .filter_map(|t| t.doc.path.as_deref())
            .map(canonical_path)
            .collect();
        self.explorer.search.run_write(ctx, undo, blocked);
    }
}
