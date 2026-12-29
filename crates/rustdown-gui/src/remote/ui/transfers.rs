use super::{
    Action, Remote, RustdownApp,
    dialog::{self, Mark},
    egui,
};
use crate::{
    explorer_ui::{Icon, icon_button},
    menu,
};
use std::sync::atomic::Ordering;

impl Action {
    pub(in crate::remote) fn label(&self) -> &'static str {
        match self {
            Self::Linked(batch) => batch.label(),
            Self::List | Self::Reveal(_) | Self::Expand | Self::Peek => tr!("Folder", "Klasör"),
            Self::Open => tr!("Open", "Aç"),
            Self::Download(_) | Self::DownloadTree(_) | Self::DownloadMany(..) => {
                tr!("Download", "İndir")
            }
            Self::Compare(..) => tr!("Compare folders", "Klasörleri karşılaştır"),
            Self::Delete(_) => tr!("Delete", "Sil"),
            Self::Rename(_) => tr!("Rename", "Yeniden adlandır"),
            Self::Move(_) | Self::Take(_) | Self::SendMove(_) => tr!("Move", "Taşı"),
            Self::Copy(_) => tr!("Copy", "Kopyala"),
            Self::Bridge(_) => tr!("Copy between servers", "Sunucular arası kopyala"),
            Self::Mkdir => tr!("New folder", "Yeni klasör"),
            Self::New => tr!("New file", "Yeni dosya"),
            Self::Save(..)
            | Self::Large(..)
            | Self::Upload(_)
            | Self::UploadMany(_)
            | Self::SaveAs(..) => {
                tr!("Upload", "Yükle")
            }
        }
    }
}
impl Remote {
    fn has_activity(&self) -> bool {
        self.work.vnc_running()
            || self.running.as_ref().is_some_and(|run| {
                !matches!(
                    run.job.action,
                    Action::List | Action::Reveal(_) | Action::Expand | Action::Peek
                )
            })
            || self.queue.iter().any(|j| {
                !matches!(
                    j.action,
                    Action::List | Action::Reveal(_) | Action::Expand | Action::Peek
                )
            })
            || self.failed.is_some()
            || !self.history.is_empty()
    }
    pub(crate) fn panel_visible(&self) -> bool {
        !self.hide_transfers && (self.show_queue || self.has_activity())
    }
    fn running_row(&mut self, ui: &mut egui::Ui) {
        if let Some(run) = &self.running {
            let progress = &run.progress;
            let paused = progress.paused.load(Ordering::Relaxed);
            let kb = progress.bytes.load(Ordering::Relaxed) / 1024;
            let speed = kb / run.start.elapsed().as_secs().max(1);
            if !paused {
                ui.spinner();
            }
            if ui
                .small_button(if paused { "▶" } else { "Ⅱ" })
                .on_hover_text(if paused {
                    tr!("Resume", "Sürdür")
                } else {
                    tr!("Pause", "Duraklat")
                })
                .clicked()
            {
                progress.paused.fetch_xor(true, Ordering::Relaxed);
            }
            if ui
                .add_sized([68., 24.], egui::Button::new(tr!("Cancel", "İptal")))
                .clicked()
            {
                self.cancel_current();
                return;
            }
            let total = progress.total.load(Ordering::Relaxed);
            if progress.preparing.load(Ordering::Relaxed) {
                ui.strong(format!(
                    "{} · {}",
                    tr!("Preparing download", "İndirme hazırlanıyor"),
                    progress.discovered.load(Ordering::Relaxed)
                ));
            } else if total > 1 {
                let done = progress.completed.load(Ordering::Relaxed);
                if done > 0 && done < total && !paused {
                    let eta = run
                        .start
                        .elapsed()
                        .as_secs()
                        .saturating_mul((total - done) as u64)
                        / done as u64;
                    ui.weak(format!("≈ {eta} s"));
                }
                ui.strong(format!(
                    "{}/{total}",
                    progress.completed.load(Ordering::Relaxed)
                ));
            }
            ui.weak(format!("{kb} KiB   {speed} KiB/s"));
            let (from, to) = self.endpoints(&run.job);
            let route = format!("{from} → {to}");
            ui.add(egui::Label::new(&route).truncate())
                .on_hover_text(route);
        } else if !self.show_queue
            && let Some(item) = self.history.front()
        {
            let text = format!(
                "{}  ·  {}  ·  {}  ·  {}  →  {}",
                item.time,
                item.account,
                if item.skipped {
                    tr!("Skipped", "Atlandı")
                } else {
                    item.operation
                },
                item.source,
                item.target
            );
            let label = egui::RichText::new(&text).small();
            if let Some(e) = &item.error {
                ui.add(
                    egui::Label::new(label.color(dialog::ink(ui.visuals().dark_mode, Mark::Alert)))
                        .truncate(),
                )
                .on_hover_text(e);
            } else {
                ui.add(egui::Label::new(label).truncate())
                    .on_hover_text(text);
            }
        }
    }
    fn transfer_rows(&mut self, ui: &mut egui::Ui) {
        ui.separator();
        let mut remove = None;
        let mut promote = None;
        let queued = self.queue.len();
        self.work.vnc_rows(ui);
        let logged = if self.problems_only {
            self.problems.len()
        } else {
            self.history.len()
        };
        if queued == 0 && self.history.is_empty() {
            if !self.work.vnc_running() {
                ui.weak(tr!("No transfers", "Aktarım yok"));
            }
            return;
        }
        let width = (ui.available_width() - 55.).max(240.);
        let account = (width * 0.15).clamp(45., 146.);
        let op = (width * 0.13).clamp(44., 125.);
        let time = if width > 520. { 54. } else { 0. };
        let endpoint = ((width - account - op - time - 28.) / 2.).max(50.);
        ui.spacing_mut().item_spacing = egui::vec2(4., 1.);
        let cell = |ui: &mut egui::Ui, text: &str, size: f32, header: bool| {
            let title = if header {
                egui::RichText::new(text).strong()
            } else {
                egui::RichText::new(text)
            };
            let r = ui.add_sized(
                [size, 24.],
                egui::Label::new(title)
                    .truncate()
                    .sense(egui::Sense::click()),
            );
            if !header && r.clicked() {
                ui.ctx().copy_text(text.to_owned());
            }
            r.on_hover_text(text);
        };
        ui.horizontal(|ui| {
            ui.add_space(28.);
            if time > 0. {
                cell(ui, tr!("Time", "Saat"), time, true);
            }
            cell(ui, tr!("Account", "Hesap"), account, true);
            cell(ui, tr!("Operation", "İşlem"), op, true);
            cell(ui, tr!("Source", "Kaynak"), endpoint, true);
            ui.add_space(20.);
            cell(ui, tr!("Target", "Hedef"), endpoint, true);
        });
        egui::ScrollArea::vertical()
            .id_salt(("transfer_rows", self.problems_only))
            .auto_shrink([false, false])
            .show_rows(ui, 25., queued + logged, |ui, range| {
                for index in range {
                    ui.horizontal(|ui| {
                        if let Some(job) = self.queue.get(index) {
                            if icon_button(ui, Icon::Close, tr!("Cancel", "İptal")).clicked() {
                                remove = Some(index);
                            }
                            if time > 0.
                                && ui
                                    .add_enabled(
                                        index > 0,
                                        egui::Button::new("↑").min_size(egui::vec2(time, 22.)),
                                    )
                                    .on_hover_text(tr!("Move to front", "Öne al"))
                                    .clicked()
                            {
                                promote = Some(index);
                            }
                            let (from, to) = self.endpoints(job);
                            cell(
                                ui,
                                self.get(&job.account).map_or("—", |a| a.name.as_str()),
                                account,
                                false,
                            );
                            cell(ui, job.action.label(), op, false);
                            cell(ui, &from, endpoint, false);
                            ui.add_sized([16., 24.], egui::Label::new("→"));
                            cell(ui, &to, endpoint, false);
                        } else if let Some(row) = self.history_row(index - queued) {
                            let (symbol, mark, hint) = if let Some(error) = &row.error {
                                ("!", Mark::Alert, error.as_str())
                            } else if row.skipped {
                                ("–", Mark::Transfer, tr!("Skipped", "Atlandı"))
                            } else {
                                ("✓", Mark::Key, tr!("Completed", "Tamamlandı"))
                            };
                            let color = dialog::ink(ui.visuals().dark_mode, mark);
                            let status = ui.add_sized(
                                [24., 24.],
                                egui::Button::new(
                                    egui::RichText::new(symbol).strong().color(color),
                                )
                                .fill(color.gamma_multiply(0.11)),
                            );
                            if status.clicked() {
                                ui.ctx().copy_text(format!(
                                    "{} · {} · {} · {} → {} · {hint}",
                                    row.time, row.account, row.operation, row.source, row.target
                                ));
                            }
                            status.on_hover_text(hint);
                            if time > 0. {
                                cell(ui, &row.time, time, false);
                            }
                            cell(ui, &row.account, account, false);
                            cell(ui, row.operation, op, false);
                            cell(ui, &row.source, endpoint, false);
                            ui.add_sized([16., 24.], egui::Label::new("→"));
                            cell(ui, &row.target, endpoint, false);
                        }
                    });
                }
            });
        if let Some(n) = remove
            && let Some(job) = self.queue.remove(n)
        {
            self.log_cancelled(&job);
        }
        if let Some(n) = promote
            && let Some(job) = self.queue.remove(n)
        {
            self.queue.push_front(job);
        }
    }
}
impl RustdownApp {
    pub(crate) fn transfers_menu_item(&mut self, ui: &mut egui::Ui) {
        let visible = self.remote.panel_visible();
        if menu::plain_row(
            ui,
            tr!("Transfers", "Aktarımlar"),
            menu::Mark::Check(visible),
        ) {
            // Hiding from View leaves the queue and the session log running.
            // The explicit close-and-disconnect button is a separate action.
            self.remote.hide_transfers = visible;
            self.remote.show_queue = !visible;
            self.save_preferences();
            ui.close();
        }
    }
    pub(super) fn transfer_panel(&mut self, ctx: &egui::Context) {
        let r = &mut self.remote;
        if !r.panel_visible() || self.focus_mode || crate::split::hidden(ctx) {
            return;
        }
        let expanded = r.show_queue;
        let mut close = false;
        let mut expand = false;
        let mut retry = false;
        let height = (ctx.available_rect().height() * 0.6).max(78.);
        let split = crate::split::remember(ctx, "transfer_details");
        let panel = if expanded {
            egui::TopBottomPanel::bottom(split.id)
                .resizable(true)
                .default_height(168.)
                .height_range(78.0..=height)
        } else {
            egui::TopBottomPanel::bottom("transfer_summary").exact_height(34.)
        };
        panel.show(ctx, |ui| {
            ui.horizontal(|ui| {
                let tip = if expanded {
                    tr!("Collapse", "Daralt")
                } else {
                    tr!("Expand", "Genişlet")
                };
                expand =
                    icon_button(ui, if expanded { Icon::Down } else { Icon::Up }, tip).clicked();
                let count = r.queue.len() + usize::from(r.running.is_some());
                expand |= ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new(if count == 0 {
                                tr!("Transfers", "Aktarımlar").to_owned()
                            } else {
                                format!("{}  ·  {count}", tr!("Transfers", "Aktarımlar"))
                            })
                            .strong(),
                        )
                        .frame(false),
                    )
                    .on_hover_text(tip)
                    .clicked();
                let width = ui.available_width();
                ui.allocate_ui_with_layout(
                    egui::vec2(width, 24.),
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        close = icon_button(
                            ui,
                            Icon::Close,
                            tr!("Close and disconnect", "Kapat ve bağlantıyı kes"),
                        )
                        .clicked();
                        if r.failed.is_some() {
                            retry = ui.small_button(tr!("Retry", "Yeniden dene")).clicked();
                        }
                        if expanded
                            && !r.history.is_empty()
                            && ui
                                .small_button(tr!("Clear history", "Geçmişi temizle"))
                                .clicked()
                        {
                            r.clear_history();
                        }
                        if expanded && !r.problems.is_empty() {
                            let label =
                                format!("{} ({})", tr!("Problems", "Sorunlar"), r.problems.len());
                            ui.toggle_value(&mut r.problems_only, label);
                        }
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            r.running_row(ui);
                        });
                    },
                );
            });
            if expanded {
                r.transfer_rows(ui);
            }
        });
        if close || expand {
            if close {
                r.accounts_panel = r.panel_open();
                r.disconnect_all();
            }
            r.hide_transfers = close;
            r.show_queue = !close && !expanded;
            self.save_preferences();
        }
        if retry {
            self.retry_failed();
        }
    }
    fn retry_failed(&mut self) {
        let Some(mut job) = self.remote.failed.take() else {
            return;
        };
        if let Action::Linked(batch) = &job.action {
            self.remote.retry_link(batch);
        }
        if let Some(id) = job.action.tab() {
            let Some(tab) = self.tabs.iter().find(|t| t.id == id) else {
                return;
            };
            if matches!(job.action, Action::SaveAs(..)) {
                if tab.remote.is_none() && tab.text_editor() && !self.remote.writing(id) {
                    job.action = Action::SaveAs(
                        Some(id),
                        tab.doc.text.clone(),
                        tab.encoding,
                        crate::remote::activity::document(tab),
                    );
                    self.remote.queue.push_front(job);
                }
                return;
            }
            let Some(origin) = &tab.remote else {
                return;
            };
            if origin.account != job.account || origin.path != job.path {
                return;
            }
            if matches!(job.action, Action::Save(..)) {
                job.action = Action::Save(id, tab.doc.text.clone(), tab.encoding, origin.hash);
            }
        }
        self.remote.queue.push_front(job);
    }
    pub(super) fn failure_dialog(&mut self, ctx: &egui::Context) {
        let r = &mut self.remote;
        let Some(error) = r.failure_notice.take() else {
            return;
        };
        let account = r.failed.as_ref().and_then(|j| r.get(&j.account));
        let mut retry = false;
        let mut edit = false;
        let mut close = false;
        let closed = dialog::sheet(
            ctx,
            "remote_failure",
            tr!("Operation failed", "İşlem başarısız"),
            Mark::Alert,
            466.,
            |ui| {
                dialog::card(ui, |ui| {
                    if let Some(a) = account {
                        dialog::identity(ui, a);
                        ui.separator();
                    }
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(&error)
                                .color(dialog::ink(ui.visuals().dark_mode, Mark::Alert)),
                        )
                        .wrap()
                        .selectable(true),
                    );
                    if let Some(job) = &r.failed
                        && job.path != "/"
                    {
                        dialog::detail(ui, &job.path);
                    }
                });
                dialog::actions(ui, |ui| {
                    retry = dialog::primary(
                        ui,
                        tr!("Retry", "Yeniden dene"),
                        r.failed.is_some(),
                        false,
                    );
                    if account.is_some() {
                        edit = ui
                            .button(tr!("Edit connection", "Bağlantıyı düzenle"))
                            .clicked();
                    }
                    close = ui.button(tr!("Close", "Kapat")).clicked();
                });
            },
        );
        if retry {
            self.retry_failed();
        } else if edit {
            r.draft = account.cloned();
            r.manager = true;
            r.message.clear();
        } else if !closed && !close {
            r.failure_notice = Some(error);
        }
    }
}
