use super::{Remote, RustdownApp, egui};
use crate::{AppCommand, menu};
use egui::{Color32, RichText, Sense, vec2};

const fn online() -> Color32 {
    Color32::from_rgb(28, 173, 120)
}

impl RustdownApp {
    pub(crate) fn ssh_menu(&mut self, ui: &mut egui::Ui) {
        use menu::{Mark::None as Plain, plain_row};
        menu::hide_lead_column(ui);
        self.menu_item(
            ui,
            tr!("SSH terminal", "SSH terminali"),
            AppCommand::ToggleSsh,
        );
        if plain_row(ui, tr!("Accounts", "Hesaplar"), Plain) {
            self.reveal_ssh();
        }
        if plain_row(ui, tr!("New connection", "Yeni bağlantı"), Plain) {
            self.remote.new_ssh();
        }
        if plain_row(ui, tr!("Manage accounts", "Hesapları yönet"), Plain) {
            self.remote
                .manage_accounts(crate::remote::profiles_text::Scope::Ssh);
        }
        if plain_row(ui, tr!("Import / Export", "İçe aktar / Dışa aktar"), Plain) {
            self.remote.manager = true;
            self.remote.archive = true;
            self.remote.message.clear();
        }
        if plain_row(ui, tr!("Edit as text", "Metin olarak düzenle"), Plain) {
            self.remote
                .open_text_scope(crate::remote::profiles_text::Scope::Ssh);
        }
        if let Some((id, dir)) = self
            .remote
            .ssh_target(self.tab())
            .map(|(id, dir)| (id.to_owned(), dir.to_owned()))
        {
            ui.separator();
            if plain_row(ui, tr!("Open SSH terminal", "SSH terminali aç"), Plain) {
                self.remote.ssh.open(&id, Some(dir), true);
            }
        }
        if !self.remote.ssh.tabs.is_empty() {
            ui.separator();
            let mut picked = None;
            for slot in &self.remote.ssh.tabs {
                if plain_row(ui, &format!("{}  ·  #{}", slot.title, slot.id), Plain) {
                    picked = Some(slot.id);
                }
            }
            if let Some(id) = picked {
                self.remote.ssh.activate(id);
                self.terminal.hide(ui.ctx());
                self.focus_editor = false;
            }
        }
    }

    pub(crate) fn show_ssh(&mut self, ctx: &egui::Context) {
        let Some(id) = self.remote.ssh.active else {
            return;
        };
        let available = ctx.available_rect().height();
        if ctx.input(|i| i.viewport().minimized == Some(true)) || available < 100. {
            return;
        }
        // egui persists the clamped size even when only the window shrank.
        // Keep the user's normal split separate from a maximized console.
        let normal = egui::Id::new("ssh_console");
        let large = self.remote.ssh.large;
        let clipped = egui::containers::panel::PanelState::load(ctx, normal)
            .filter(|s| !large && s.rect.height() > available);
        let panel = if large {
            egui::TopBottomPanel::bottom("ssh_console_max")
                .exact_height((available - 4.).max(100.))
                .resizable(false)
        } else {
            egui::TopBottomPanel::bottom(normal)
                .resizable(true)
                .default_height(265.)
                .min_height(138.)
        };
        let mut cmd = false;
        let mut files = false;
        let mut edit = None;
        let output = panel.show(ctx, |ui| {
            let w = &mut self.remote.ssh;
            ui.horizontal(|ui| {
                cmd = ui
                    .small_button("CMD")
                    .on_hover_text(tr!("Local folder", "Yerel klasör"))
                    .clicked();
                ui.separator();
                ui.allocate_ui(vec2((ui.available_width() - 144.).max(54.), 26.), |ui| {
                    egui::ScrollArea::horizontal()
                        .id_salt("shell_tabs")
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let mut pick = None;
                                for s in &w.tabs {
                                    let title = format!("{} · {}", s.title, s.id);
                                    let text = ui.painter().layout_no_wrap(
                                        title.clone(),
                                        egui::TextStyle::Button.resolve(ui.style()),
                                        Color32::PLACEHOLDER,
                                    );
                                    let (rect, r) = ui.allocate_exact_size(
                                        vec2(text.size().x + 37., 24.),
                                        Sense::click(),
                                    );
                                    let active = id == s.id;
                                    r.widget_info(|| {
                                        egui::WidgetInfo::selected(
                                            egui::WidgetType::SelectableLabel,
                                            true,
                                            active,
                                            &title,
                                        )
                                    });
                                    let style = ui.style().interact_selectable(&r, active);
                                    if active || r.hovered() {
                                        ui.painter().rect_filled(
                                            rect,
                                            4.,
                                            if active {
                                                ui.visuals().selection.bg_fill.gamma_multiply(0.2)
                                            } else {
                                                style.weak_bg_fill
                                            },
                                        );
                                    }
                                    crate::connection_icon::ssh(
                                        ui.painter(),
                                        rect.left_center() + vec2(14., 0.),
                                        ui.visuals().dark_mode,
                                    );
                                    ui.painter().galley(
                                        rect.left_center() + vec2(28., -text.size().y / 2.),
                                        text,
                                        ui.visuals().text_color(),
                                    );
                                    let r = r.on_hover_text(format!("SSH · {}", s.address));
                                    if r.clicked() {
                                        pick = Some(s.id);
                                    }
                                    if w.focus && id == s.id {
                                        r.scroll_to_me(None);
                                    }
                                }
                                if let Some(n) = pick {
                                    w.activate(n);
                                }
                            });
                        });
                });
                if ui
                    .small_button("+")
                    .on_hover_text(tr!("New session", "Yeni oturum"))
                    .clicked()
                    && let Some(tab) = w.current()
                {
                    let key = tab.account.clone();
                    w.open(&key, None, true);
                    ctx.request_repaint();
                }
                if ui
                    .small_button("□")
                    .on_hover_text(tr!("Maximize / Restore", "Büyüt / Geri yükle"))
                    .clicked()
                {
                    w.large = !w.large;
                }
                if ui
                    .small_button("−")
                    .on_hover_text(tr!("Hide", "Gizle"))
                    .clicked()
                {
                    w.hide();
                }
                if ui
                    .small_button("×")
                    .on_hover_text(tr!("Disconnect", "Bağlantıyı kes"))
                    .clicked()
                    && let Some(n) = w.active
                {
                    w.close(n);
                }
            });
            let Some(slot) = w.tabs.iter_mut().find(|t| Some(t.id) == w.active) else {
                return;
            };
            let mut abort = false;
            let mut again = false;
            let ready = slot.ready();
            let ended = slot.ended();
            ui.horizontal(|ui| {
                if ready {
                    ui.colored_label(online(), "●");
                } else if !ended {
                    ui.spinner();
                    if ui.small_button(tr!("Cancel", "İptal")).clicked() {
                        abort = true;
                    }
                } else {
                    again = ui
                        .small_button(tr!("Reconnect", "Yeniden bağlan"))
                        .clicked();
                    if ui.small_button(tr!("Edit", "Düzenle")).clicked() {
                        edit = Some(slot.account.clone());
                    }
                }
                files = ui
                    .small_button("SFTP")
                    .on_hover_text(tr!("Open in SFTP", "SFTP’de aç"))
                    .clicked();
                ui.add(egui::Label::new(RichText::new(&slot.address).monospace()).truncate())
                    .on_hover_text(&slot.address);
            });
            if ended && let Ok(s) = slot.console.screen.lock() {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    s.error
                        .as_deref()
                        .unwrap_or_else(|| tr!("Disconnected", "Bağlantı kesildi")),
                );
            }
            slot.console.paint(ui, std::mem::take(&mut w.focus));
            if abort {
                let n = slot.id;
                w.remove(n);
            } else if again {
                let (n, key) = (slot.id, slot.account.clone());
                w.remove(n);
                w.open(&key, None, true);
                ctx.request_repaint();
            }
        });
        if let Some(state) = clipped
            && output.response.rect.height() >= available - 1.
        {
            ctx.data_mut(|data| data.insert_persisted(normal, state));
        }
        if let Some(key) = edit {
            self.remote.ssh_edit(&key);
        }
        if files && let Some(slot) = self.remote.ssh.current() {
            let key = slot.account.clone();
            if self.remote.active.as_ref() != Some(&key) {
                self.remote.open_panel(key);
            }
            self.show_remote_sidebar();
            self.remote.ssh.large = false;
        }
        if cmd {
            self.remote.ssh.hide();
            self.toggle_terminal(ctx);
        } else if !self.remote.ssh.visible() {
            self.terminal.hide(ctx);
            self.focus_editor = true;
        }
    }
}

impl Remote {
    pub(crate) fn ssh_panel(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.);
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(7, 1))
            .show(ui, |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.ssh.search)
                        .hint_text(tr!("Search", "Ara"))
                        .desired_width(f32::INFINITY)
                        .margin(egui::Margin::symmetric(7, 5)),
                );
            });
        ui.add_space(5.);
        let filter = self.ssh.search.trim().to_lowercase();
        let mut account_action = None;
        let mut edit = None;
        let mut found = false;
        let w = &mut self.ssh;
        let matches = |a: &crate::remote::Account, address: &str| {
            filter.is_empty()
                || a.name.to_lowercase().contains(&filter)
                || address.to_lowercase().contains(&filter)
        };
        if let Some(a) = self
            .accounts
            .iter()
            .find(|a| a.visible && a.shell_enabled() && w.selected.as_ref() == Some(&a.id))
            && matches(a, &format!("{}@{}:{}", a.user, a.host, a.port))
        {
            let connected = w.tabs.iter().any(|s| s.account == a.id && s.ready());
            a.copy_fields().footer(
                ui,
                &a.name,
                Some(&mut |ui| {
                    if ui
                        .button(if connected {
                            tr!("Open", "Aç")
                        } else {
                            tr!("Connect", "Bağlan")
                        })
                        .clicked()
                    {
                        w.open(&a.id, None, false);
                    }
                    if ui
                        .button("+")
                        .on_hover_text(tr!("New session", "Yeni oturum"))
                        .clicked()
                    {
                        w.open(&a.id, None, true);
                    }
                    if ui
                        .button("✎")
                        .on_hover_text(tr!("Edit connection", "Bağlantıyı düzenle"))
                        .clicked()
                    {
                        edit = Some(a.id.clone());
                    }
                }),
            );
        }
        egui::ScrollArea::vertical()
            .id_salt("ssh_accounts")
            .show(ui, |ui| {
                for a in self
                    .accounts
                    .iter()
                    .filter(|a| a.visible && a.shell_enabled())
                {
                    let address = format!("{}@{}:{}", a.user, a.host, a.port);
                    if !matches(a, &address) {
                        continue;
                    }
                    found = true;
                    let count = w
                        .tabs
                        .iter()
                        .filter(|s| s.account == a.id && s.ready())
                        .count();
                    let clicked = w.selected.as_ref() == Some(&a.id);
                    let (rect, r) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 51.), Sense::click());
                    let vis = ui.visuals();
                    let rect = rect.shrink2(vec2(5., 1.));
                    if clicked || r.hovered() {
                        ui.painter().rect_filled(
                            rect,
                            6.,
                            if clicked {
                                vis.selection.bg_fill.gamma_multiply(0.35)
                            } else {
                                vis.widgets.hovered.weak_bg_fill
                            },
                        );
                    }
                    let color = if count > 0 {
                        online()
                    } else {
                        vis.weak_text_color()
                    };
                    let center = rect.left_center() + vec2(15., 0.);
                    crate::connection_icon::ssh(ui.painter(), center, vis.dark_mode);
                    if count > 0 {
                        ui.painter()
                            .circle_filled(center + vec2(6., 5.), 4., vis.panel_fill);
                        ui.painter().circle_filled(center + vec2(6., 5.), 3., color);
                    }
                    let suffix = if a.environment.is_empty() {
                        a.protocol.label()
                    } else {
                        a.environment.as_str()
                    };
                    let tag = if count == 0 {
                        suffix.to_owned()
                    } else {
                        format!("{suffix} · {count}")
                    };
                    let bounds = ui.painter().text(
                        rect.right_top() + vec2(-7., 7.),
                        egui::Align2::RIGHT_TOP,
                        tag,
                        egui::FontId::proportional(11.),
                        color,
                    );
                    let start = rect.left_top() + vec2(31., 5.);
                    let p = ui.painter().with_clip_rect(rect);
                    p.with_clip_rect(egui::Rect::from_min_max(
                        start,
                        egui::pos2((bounds.left() - 4.).max(start.x), rect.bottom()),
                    ))
                    .text(
                        start,
                        egui::Align2::LEFT_TOP,
                        &a.name,
                        egui::FontId::proportional(14.),
                        vis.strong_text_color(),
                    );
                    p.text(
                        start + vec2(0., 21.),
                        egui::Align2::LEFT_TOP,
                        &address,
                        egui::FontId::proportional(12.),
                        vis.weak_text_color(),
                    );
                    if crate::remote::rename::key(&r) {
                        account_action =
                            Some((a.id.clone(), super::super::accounts::AccountAction::Rename));
                    }
                    if r.clicked() || r.secondary_clicked() {
                        w.selected = Some(a.id.clone());
                    }
                    if r.double_clicked() {
                        w.open(&a.id, None, false);
                    }
                    menu::context_menu(&r, |ui| {
                        if menu::Symbol::Connect.row(ui, tr!("Connect", "Bağlan")) {
                            w.open(&a.id, None, false);
                        }
                        if menu::Symbol::Terminal.row(ui, tr!("New session", "Yeni oturum")) {
                            w.open(&a.id, None, true);
                        }
                        if let Some(action) = super::super::accounts::account_menu(ui, a) {
                            account_action = Some((a.id.clone(), action));
                        }
                    });
                    r.on_hover_text(format!("{}\n{address}", a.name));
                }
            });
        if let Some((id, action)) = account_action {
            self.account_action(&id, action, crate::remote::profiles_text::Scope::Ssh);
        }
        if let Some(key) = edit {
            self.ssh_edit(&key);
        }
        if !found {
            let (symbol, hint) = if filter.is_empty() {
                (
                    crate::menu::Symbol::Terminal,
                    tr!("No connections yet", "Henüz bağlantı yok"),
                )
            } else {
                (crate::menu::Symbol::Search, tr!("No results", "Sonuç yok"))
            };
            if crate::ui_style::fluent::empty_state(
                ui,
                symbol,
                hint,
                Some(tr!("New connection", "Yeni bağlantı")),
            ) {
                self.new_ssh();
            }
        }
    }
}
