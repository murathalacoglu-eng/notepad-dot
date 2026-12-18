//! Lightweight, cancellable file-name search in the Folders sidebar.
mod files;

use crate::{
    RustdownApp,
    explorer::{ExplorerCommand, SidebarPage},
    explorer_fs::display_path,
    explorer_ui,
};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

#[derive(Default)]
pub(crate) struct Search {
    focus: bool,
    scope: Option<PathBuf>,
    query: String,
    due: Option<Instant>,
    rx: Option<mpsc::Receiver<Result<files::Report, String>>>,
    cancel: Arc<AtomicBool>,
    result: Option<Result<files::Report, String>>,
}

const FIELD: &str = "folder_search_text";

pub(crate) fn input_focused(ctx: &egui::Context) -> bool {
    ctx.memory(|m| m.has_focus(egui::Id::new(FIELD)))
}

impl Drop for Search {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

impl Search {
    pub(crate) const fn active(&self) -> bool {
        self.focus || !self.query.is_empty()
    }

    pub(crate) fn reset(&mut self) {
        *self = Self::default();
    }

    pub(crate) fn refresh(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.rx = None;
        self.result = None;
        self.due = (!self.query.trim().is_empty()).then(Instant::now);
    }

    fn poll(&mut self, ctx: &egui::Context, root: &Path) {
        if let Some(due) = self.due.take() {
            if let Some(wait) = due.checked_duration_since(Instant::now()) {
                self.due = Some(due);
                ctx.request_repaint_after(wait);
                return;
            }
            let folder = self.scope.clone().unwrap_or_else(|| root.to_owned());
            let query = self.query.trim().to_owned();
            let (tx, rx) = mpsc::channel();
            self.rx = Some(rx);
            self.cancel = Arc::default();
            let cancel = self.cancel.clone();
            let wake = ctx.clone();
            std::thread::spawn(move || {
                if tx.send(files::scan(&folder, &query, &cancel)).is_ok() {
                    wake.request_repaint();
                }
            });
        }
        if let Some(rx) = &self.rx {
            self.result = Some(match rx.try_recv() {
                Ok(reply) => reply,
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => {
                    Err(tr!("Operation failed", "İşlem başarısız").into())
                }
            });
            self.rx = None;
        }
    }

    pub(crate) fn panel(
        &mut self,
        ui: &mut egui::Ui,
        root: &Path,
        out: &mut Vec<ExplorerCommand>,
    ) -> bool {
        let field = egui::Id::new(FIELD);
        let edit = explorer_ui::name_filter(ui, field, &mut self.query, None);
        if std::mem::take(&mut self.focus) {
            edit.request_focus();
        }
        if edit.changed() {
            self.refresh();
            if self.due.is_some() {
                self.due = Some(Instant::now() + Duration::from_millis(160));
            } else {
                self.scope = None;
            }
        }
        if let Some(scope) = &self.scope {
            let label = display_path(scope.strip_prefix(root).unwrap_or(scope));
            ui.horizontal(|ui| {
                if ui.small_button("×").clicked() {
                    self.scope = None;
                    self.refresh();
                }
                ui.add(egui::Label::new(egui::RichText::new(&label).small().weak()).truncate())
                    .on_hover_text(label);
            });
        }
        ui.separator();
        if self.query.trim().is_empty() {
            return false;
        }
        self.poll(ui.ctx(), root);
        match &self.result {
            None => {
                ui.weak(tr!("Loading…", "Yükleniyor…"));
            }
            Some(Err(e)) => {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
            Some(Ok(report)) => {
                if report.limited {
                    ui.weak(tr!(
                        "Partial results. Narrow the search.",
                        "Kısmi sonuçlar. Aramayı daraltın."
                    ));
                }
                if report.rows.is_empty() {
                    ui.weak(tr!("No results", "Sonuç yok"));
                } else {
                    if edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        out.push(ExplorerCommand::OpenFile(report.rows[0].path.clone()));
                    }
                    explorer_ui::name_results(ui, root, &report.rows, out);
                }
            }
        }
        true
    }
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
        self.show_sidebar_page(SidebarPage::Folders);
        self.focus_editor = false;
        let search = &mut self.explorer.search;
        search.scope = scope;
        search.focus = true;
        search.refresh();
    }
}
