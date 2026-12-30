//! Single header layout for every connection panel.
use super::{Account, Remote, egui};
use crate::{
    explorer::SidebarTab,
    explorer_ui::{Icon, icon_button},
    remote::profiles_text::Scope,
};

impl Remote {
    pub(in crate::remote) fn manage_accounts(&mut self, scope: Scope) {
        self.manager_scope = scope;
        self.manager = true;
        self.filter.clear();
        self.message.clear();
    }

    pub(crate) fn connection_header(&mut self, ui: &mut egui::Ui, tab: SidebarTab) {
        let scope = match tab {
            SidebarTab::Ftp => Scope::Files,
            #[cfg(windows)]
            SidebarTab::Page(crate::explorer::SidebarPage::Ssh) => Scope::Ssh,
            #[cfg(windows)]
            SidebarTab::Page(crate::explorer::SidebarPage::Database) => Scope::Database,
            #[cfg(windows)]
            SidebarTab::Page(page) => Scope::Desktop(crate::remote::work::Kind::page(page)),
            #[cfg(not(windows))]
            SidebarTab::Page(_) => return,
        };
        ui.spacing_mut().item_spacing.x = 3.;
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if icon_button(
                ui,
                Icon::Accounts,
                tr!("Manage accounts", "Hesapları yönet"),
            )
            .clicked()
            {
                self.manage_accounts(scope);
            }
            if icon_button(ui, Icon::Add, tr!("New connection", "Yeni bağlantı")).clicked() {
                match scope {
                    #[cfg(windows)]
                    Scope::Database => self.db.add_menu(),
                    #[cfg(windows)]
                    Scope::Desktop(k) => self.work.new_profile(k),
                    #[cfg(windows)]
                    Scope::Ssh => self.new_ssh(),
                    _ => {
                        self.manage_accounts(scope);
                        self.draft = Some(Account::new());
                    }
                }
            }
            #[cfg(windows)]
            if icon_button(
                ui,
                Icon::NewFolder,
                tr!("New shared folder", "Yeni ortak klasör"),
            )
            .clicked()
            {
                crate::remote::work::directory::new_root(ui, tab);
            }
            #[cfg(windows)]
            if let Scope::Desktop(k) = scope {
                self.work.group_actions(ui, k);
            }
            ui.with_layout(
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| match tab {
                    SidebarTab::Ftp => self.ftp_picker(ui),
                    SidebarTab::Page(page) => {
                        ui.add(
                            egui::Label::new(egui::RichText::new(page.title()).strong()).truncate(),
                        )
                        .on_hover_text(page.title());
                    }
                },
            );
        });
    }

    pub(super) fn account_tabs(&mut self, ui: &mut egui::Ui) {
        let mut scope = self.manager_scope;
        if scope == Scope::All {
            scope = Scope::Files;
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            ui.selectable_value(&mut scope, Scope::Files, "FTP / SFTP");
            ui.selectable_value(&mut scope, Scope::Ssh, "SSH");
            #[cfg(windows)]
            {
                use crate::remote::work::Kind;
                ui.selectable_value(&mut scope, Scope::Database, tr!("Database", "Veritabanı"));
                for kind in [Kind::Rdp, Kind::Vnc, Kind::Browser] {
                    ui.selectable_value(&mut scope, Scope::Desktop(kind), kind.label());
                }
            }
        });
        if self.manager_scope != scope {
            self.manage_accounts(scope);
        }
        ui.separator();
    }
}

/// Duplicating a profile never copies credentials or session state.
#[derive(Clone, Copy)]
pub(super) enum AccountAction {
    Edit,
    Rename,
    Duplicate,
    Remove,
}
pub(super) fn account_menu(ui: &mut egui::Ui, a: &Account) -> Option<AccountAction> {
    use crate::menu::{Symbol, separator};
    separator(ui);
    if Symbol::Edit.row(ui, tr!("Edit connection", "Bağlantıyı düzenle")) {
        return Some(AccountAction::Edit);
    }
    if crate::remote::rename::menu(ui) {
        return Some(AccountAction::Rename);
    }
    if Symbol::Duplicate.row(ui, tr!("Duplicate", "Çoğalt")) {
        return Some(AccountAction::Duplicate);
    }
    #[cfg(windows)]
    a.copy_fields().menu(ui);
    #[cfg(not(windows))]
    if Symbol::Path.row(ui, tr!("Copy address", "Adresi kopyala")) {
        let host = a.host.trim_matches(['[', ']']);
        let text = if host.contains(':') {
            format!("[{host}]:{}", a.port)
        } else {
            format!("{host}:{}", a.port)
        };
        ui.ctx().copy_text(text);
    }
    separator(ui);
    Symbol::Delete
        .key(ui, tr!("Remove", "Kaldır"), "Delete", true)
        .then_some(AccountAction::Remove)
}
impl Remote {
    pub(super) fn account_action(&mut self, id: &str, action: AccountAction, scope: Scope) {
        let Some(mut a) = self.get(id).cloned() else {
            return;
        };
        if !matches!(action, AccountAction::Rename) {
            self.manage_accounts(scope);
        }
        match action {
            AccountAction::Rename => {
                self.rename_account = Some(crate::remote::rename::Prompt::new(id, &a.name));
            }
            AccountAction::Remove => self.remove = Some(id.to_owned()),
            AccountAction::Edit => self.draft = Some(a),
            AccountAction::Duplicate => {
                a.id = crate::remote::vault::unique();
                zeroize::Zeroize::zeroize(&mut a.secret);
                a.key.clear();
                a.pinned.clear();
                a.remember = false;
                a.startup = false;
                a.name.push_str(" (2)");
                self.draft = Some(a);
            }
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::{explorer::SidebarPage, remote::work::Kind};
    #[test]
    fn same_header_button_opens_the_right_manager_on_both_themes() {
        for theme in [egui::Theme::Light, egui::Theme::Dark] {
            for (tab, scope) in [
                (SidebarTab::Ftp, Scope::Files),
                (SidebarTab::Page(SidebarPage::Ssh), Scope::Ssh),
                (SidebarTab::Page(SidebarPage::Database), Scope::Database),
                (
                    SidebarTab::Page(SidebarPage::Rdp),
                    Scope::Desktop(Kind::Rdp),
                ),
                (
                    SidebarTab::Page(SidebarPage::Vnc),
                    Scope::Desktop(Kind::Vnc),
                ),
                (
                    SidebarTab::Page(SidebarPage::Browser),
                    Scope::Desktop(Kind::Browser),
                ),
            ] {
                let ctx = crate::test_harness::Harness::new().ctx;
                ctx.set_theme(theme);
                let mut app = crate::RustdownApp::default();
                let mut pos = egui::Pos2::ZERO;
                for step in 0..4 {
                    let mut input = crate::diagnostics::diagnostics_raw_input();
                    if step > 0 {
                        input.events.push(egui::Event::PointerMoved(pos));
                    }
                    if step >= 2 {
                        input.events.push(egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed: step == 2,
                            modifiers: egui::Modifiers::NONE,
                        });
                    }
                    let _ = ctx.run(input, |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            ui.set_max_width(188.);
                            ui.horizontal(|ui| {
                                pos = ui.cursor().min + egui::vec2(ui.available_width() - 12., 12.);
                                app.remote.connection_header(ui, tab);
                            });
                        });
                    });
                }
                assert!(
                    app.remote.manager
                        && app.remote.manager_scope == scope
                        && app.remote.draft.is_none(),
                    "{}",
                    tab.key()
                );
            }
        }
    }
}
