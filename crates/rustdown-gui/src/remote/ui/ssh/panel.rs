use super::{Remote, RustdownApp, egui};
use crate::{AppCommand, menu};
use egui::{Color32, RichText, Sense, vec2};

const fn online() -> Color32 {
    Color32::from_rgb(28, 173, 120)
}

impl RustdownApp {
    pub(crate) fn ssh_menu(&mut self, ui: &mut egui::Ui) {
        use menu::Symbol;
        self.menu_item(
            ui,
            tr!("SSH terminal", "SSH terminali"),
            AppCommand::ToggleSsh,
        );
        if Symbol::View.row(ui, tr!("Accounts", "Hesaplar")) {
            self.reveal_ssh();
        }
        if Symbol::Add.row(ui, tr!("New connection", "Yeni bağlantı")) {
            self.remote.new_ssh();
        }
        if Symbol::Settings.row(ui, tr!("Manage accounts", "Hesapları yönet")) {
            self.remote
                .manage_accounts(crate::remote::profiles_text::Scope::Ssh);
        }
        if Symbol::Move.row(ui, tr!("Import / Export", "İçe aktar / Dışa aktar")) {
            self.remote.manager = true;
            self.remote.archive = true;
            self.remote.message.clear();
        }
        if Symbol::Edit.row(ui, tr!("Edit as text", "Metin olarak düzenle")) {
            self.remote
                .open_text_scope(crate::remote::profiles_text::Scope::Ssh);
        }
        if let Some((id, dir)) = self
            .remote
            .ssh_target(self.tab())
            .map(|(id, dir)| (id.to_owned(), dir.to_owned()))
        {
            menu::separator(ui);
            if Symbol::Terminal.row(ui, tr!("Open SSH terminal", "SSH terminali aç")) {
                self.remote.ssh.open(&id, Some(dir), true);
            }
        }
        if !self.remote.ssh.tabs.is_empty() {
            menu::separator(ui);
            let mut picked = None;
            for slot in &self.remote.ssh.tabs {
                if Symbol::Terminal.row(ui, &format!("{}  ·  #{}", slot.title, slot.id)) {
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
        if crate::split::hidden(ctx) {
            return;
        }
        // egui persists the clamped size even when only the window shrank.
        // Keep the user's normal split separate from a maximized console.
        let normal = crate::split::remember(ctx, "ssh_console");
        let large = self.remote.ssh.large;
        let panel = if large {
            egui::TopBottomPanel::bottom("ssh_console_max")
                .exact_height((available - 4.).max(100.))
                .resizable(false)
        } else {
            egui::TopBottomPanel::bottom(normal.id)
                .resizable(true)
                .default_height(265.)
                .min_height(138.)
        };
        let mut cmd = false;
        let mut files = false;
        let mut edit = None;
        panel.show(ctx, |ui| {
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
        use crate::groups::{Kind, Row};
        let filter = crate::notes::fold(self.ssh.search.trim());
        let groups = &self.work.book.ssh_groups;
        let mut create = false;
        let mut account_action = None;
        let mut edit = None;
        let mut found = false;
        let w = &mut self.ssh;
        let matches = |a: &crate::remote::Account, address: &str| {
            filter.is_empty()
                || crate::notes::fold(&a.name).contains(&filter)
                || crate::notes::fold(address).contains(&filter)
                || crate::notes::fold(groups.group(&a.id)).contains(&filter)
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
                crate::remote::work::directory::scroll_drag(ui);
                ui.spacing_mut().item_spacing.y = 0.;
                let rows = groups.connection_rows(
                    ui,
                    &filter,
                    self.accounts
                        .iter()
                        .enumerate()
                        .filter(|(_, a)| a.visible && a.shell_enabled())
                        .map(|(index, a)| {
                            (
                                index,
                                a.id.as_str(),
                                matches(a, &format!("{}@{}:{}", a.user, a.host, a.port)),
                            )
                        }),
                );
                found = !rows.is_empty();
                for row in rows {
                    let (index, depth) = match row {
                        Row::Folder(g, closed) => {
                            let (add, clear) = w.groups.folder(
                                ui,
                                groups,
                                Kind::Ssh,
                                &g,
                                closed,
                                !filter.is_empty(),
                            );
                            if clear {
                                w.selected = None;
                            }
                            create |= add;
                            continue;
                        }
                        Row::Item(index, depth) => (index, depth),
                    };
                    let a = &self.accounts[index];
                    let address = format!("{}@{}:{}", a.user, a.host, a.port);
                    let count = w
                        .tabs
                        .iter()
                        .filter(|s| s.account == a.id && s.ready())
                        .count();
                    let clicked = w.selected.as_ref() == Some(&a.id);
                    use crate::remote::work::tree::{self, Node};
                    let detail = if count > 0 {
                        Some(format!("● {count}"))
                    } else if a.environment.is_empty() {
                        None
                    } else {
                        Some(a.environment.clone())
                    };
                    let r = ui
                        .push_id(&a.id, |ui| {
                            tree::row_detail(
                                ui,
                                Node::Entry(Kind::Ssh, count > 0),
                                depth,
                                &a.name,
                                clicked,
                                detail.as_deref(),
                            )
                        })
                        .inner;
                    w.groups.item(&r, groups, Kind::Ssh, &a.id);
                    if crate::explorer_ui::delete_key(&r) {
                        account_action =
                            Some((a.id.clone(), super::super::accounts::AccountAction::Remove));
                    }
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
                        w.groups.move_menu(ui, groups, &a.id);
                        if let Some(action) = super::super::accounts::account_menu(ui, a) {
                            account_action = Some((a.id.clone(), action));
                        }
                    });
                    r.on_hover_text(format!("{}\n{address}\n{}", a.name, a.environment).trim_end());
                }
            });
        if create {
            self.new_ssh();
        }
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
