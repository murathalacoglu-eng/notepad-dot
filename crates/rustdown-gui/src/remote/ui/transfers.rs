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
            Self::List | Self::Reveal(_) | Self::Expand => tr!("Folder", "Klasör"),
            Self::Open => tr!("Open", "Aç"),
            Self::Download(_) | Self::DownloadTree(_) => tr!("Download", "İndir"),
            Self::Delete(_) => tr!("Delete", "Sil"),
            Self::Rename(_) => tr!("Rename", "Yeniden adlandır"),
            Self::Move(_) => tr!("Move", "Taşı"),
            Self::Copy(_) => tr!("Copy", "Kopyala"),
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
        self.running.as_ref().is_some_and(|run| {
            !matches!(
                run.job.action,
                Action::List | Action::Reveal(_) | Action::Expand
            )
        }) || self
            .queue
            .iter()
            .any(|j| !matches!(j.action, Action::List | Action::Reveal(_) | Action::Expand))
            || self.failed.is_some()
            || !self.history.is_empty()
    }
    pub(in crate::remote) fn panel_visible(&self) -> bool {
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
            if total > 1 {
                ui.strong(format!(
                    "{}/{total}",
                    progress.completed.load(Ordering::Relaxed)
                ));
            }
            ui.weak(format!("{kb} KiB   {speed} KiB/s"));
            ui.add(egui::Label::new(&run.job.path).truncate())
                .on_hover_text(&run.job.path);
        } else if !self.show_queue
            && let Some(item) = self.history.front()
        {
            let text = format!("{}  ·  {}  ·  {}", item.account, item.operation, item.path);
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
        egui::ScrollArea::vertical()
            .id_salt("transfer_rows")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let mut remove = None;
                for (index, job) in self.queue.iter().enumerate() {
                    ui.horizontal(|ui| {
                        if icon_button(ui, Icon::Close, tr!("Cancel", "İptal")).clicked() {
                            remove = Some(index);
                        }
                        ui.strong(job.action.label());
                        if let Some(a) = self.get(&job.account) {
                            ui.weak(&a.name);
                        }
                        ui.add(egui::Label::new(&job.path).truncate())
                            .on_hover_text(&job.path);
                    });
                }
                if let Some(index) = remove {
                    self.queue.remove(index);
                }
                if !self.has_activity() {
                    ui.centered_and_justified(|ui| {
                        ui.weak(tr!("No transfers", "Aktarım yok"));
                    });
                }
                for record in &self.history {
                    ui.horizontal(|ui| {
                        let width = ui.available_width();
                        let (symbol, mark, tip) = record.error.as_deref().map_or_else(
                            || ("✓", Mark::Key, tr!("Completed", "Tamamlandı")),
                            |e| ("!", Mark::Alert, e),
                        );
                        let color = dialog::ink(ui.visuals().dark_mode, mark);
                        let (rect, status) =
                            ui.allocate_exact_size(egui::vec2(24., 24.), egui::Sense::hover());
                        ui.painter()
                            .circle_filled(rect.center(), 9., color.gamma_multiply(0.12));
                        ui.painter().text(
                            rect.center(),
                            egui::Align2::CENTER_CENTER,
                            symbol,
                            egui::FontId::proportional(13.),
                            color,
                        );
                        status.on_hover_text(tip);
                        let col = (width * 0.22).clamp(52., 144.);
                        ui.allocate_ui(egui::vec2(col, 24.), |ui| {
                            ui.set_min_width(col);
                            ui.add(
                                egui::Label::new(egui::RichText::new(&record.account).strong())
                                    .truncate(),
                            )
                            .on_hover_text(&record.account);
                        });
                        ui.allocate_ui(egui::vec2(col.min(114.), 24.), |ui| {
                            ui.set_min_width(col.min(114.));
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(record.operation)
                                        .color(dialog::ink(ui.visuals().dark_mode, Mark::Server)),
                                )
                                .truncate(),
                            )
                            .on_hover_text(record.operation);
                        });
                        ui.add(egui::Label::new(&record.path).truncate())
                            .on_hover_text(&record.path);
                    });
                    if let Some(error) = &record.error {
                        ui.horizontal_wrapped(|ui| {
                            ui.add_space(32.);
                            ui.colored_label(
                                dialog::ink(ui.visuals().dark_mode, Mark::Alert),
                                error,
                            );
                        });
                    }
                }
            });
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
            if visible {
                self.remote.accounts_panel = self.remote.panel_open();
                self.remote.disconnect_all();
            }
            self.remote.hide_transfers = visible;
            self.remote.show_queue = !visible;
            self.save_preferences();
            ui.close();
        }
    }
    pub(super) fn transfer_panel(&mut self, ctx: &egui::Context) {
        let r = &mut self.remote;
        if !r.panel_visible() || self.focus_mode {
            return;
        }
        let expanded = r.show_queue;
        let mut close = false;
        let mut expand = false;
        let mut retry = false;
        let height = (ctx.available_rect().height() * 0.6).max(78.);
        let panel = if expanded {
            egui::TopBottomPanel::bottom("transfer_details")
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
        if let Some(id) = job.action.tab() {
            let Some(tab) = self.tabs.iter().find(|t| t.id == id) else {
                return;
            };
            if matches!(job.action, Action::SaveAs(..)) {
                if tab.remote.is_none() && tab.text_editor() && !self.remote.writing(id) {
                    job.action = Action::SaveAs(Some(id), tab.doc.text.clone(), tab.encoding);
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
