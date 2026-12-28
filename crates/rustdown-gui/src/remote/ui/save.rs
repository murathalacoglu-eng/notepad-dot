//! Save the current editor buffer without first asking for a local file.
use super::{Account, Action, Protocol, Remote, RustdownApp, cancel, dialog, egui};
use crate::{
    commands::AppCommand,
    menu,
    remote::{join, parent_dir, safe_name, save_label, valid_path},
    tab::{Tab, TabId},
};

pub(in crate::remote) struct SaveTarget {
    tab: TabId,
    account: String,
    folder: String,
    name: String,
    attach: bool,
    focus: bool,
}

fn writable(account: &Account) -> bool {
    !account.readonly && account.protocol != Protocol::Ssh
}

impl Remote {
    fn suggested_folder(&self, account: &Account) -> String {
        let Some(view) = self.views.get(&account.id) else {
            return account.root.clone();
        };
        if !view.selected.is_empty() {
            if view.contains_directory(&view.selected) {
                return view.selected.clone();
            }
            let parent = parent_dir(&view.selected);
            if view.branches.contains_key(parent) {
                return parent.to_owned();
            }
        }
        view.dir.clone()
    }

    fn save_target(&self, tab: &Tab) -> Option<SaveTarget> {
        let origin = tab.remote.as_ref();
        let account = origin
            .map(|o| &o.account)
            .into_iter()
            .chain(self.active.as_ref())
            .chain(self.parked_account.as_ref())
            .filter_map(|id| self.get(id))
            .chain(&self.accounts)
            .find(|a| writable(a))?;
        let folder = origin.filter(|o| o.account == account.id).map_or_else(
            || self.suggested_folder(account),
            |o| parent_dir(&o.path).to_owned(),
        );
        let name = origin.and_then(|o| o.path.rsplit('/').next()).map_or_else(
            || {
                if tab.doc.path.is_none() {
                    format!("{}.txt", tab.title())
                } else {
                    tab.title().into_owned()
                }
            },
            str::to_owned,
        );
        Some(SaveTarget {
            tab: tab.id,
            account: account.id.clone(),
            folder,
            name,
            attach: tab.doc.path.is_none() && origin.is_none(),
            focus: true,
        })
    }
}

impl SaveTarget {
    fn path(&self) -> Option<String> {
        (valid_path(&self.folder)
            && !self.folder.contains("//")
            && safe_name(&self.name)
            && !self.name.trim().is_empty())
        .then(|| join(&self.folder, &self.name))
    }

    fn fields(&mut self, ui: &mut egui::Ui, remote: &Remote, tab: &Tab) -> bool {
        let label = |a: &Account| {
            format!(
                "{} · {} · {}:{}",
                a.protocol.label(),
                a.name,
                a.host,
                a.port
            )
        };
        dialog::caption(ui, tr!("Accounts", "Hesaplar"));
        crate::ui_style::controls::Choice::from_id_salt("save_account")
            .width(ui.available_width())
            .truncate()
            .selected_text(remote.get(&self.account).map_or_else(String::new, label))
            .show_ui(ui, |ui| {
                for account in remote.accounts.iter().filter(|a| writable(a)) {
                    if ui
                        .selectable_value(&mut self.account, account.id.clone(), label(account))
                        .changed()
                    {
                        self.folder = remote.suggested_folder(account);
                    }
                }
            });
        if remote
            .get(&self.account)
            .is_some_and(|a| a.protocol == Protocol::Ftp)
        {
            super::warning(ui);
        }
        ui.horizontal(|ui| {
            dialog::caption(ui, tr!("Folder", "Klasör"));
            if let Some(view) = remote.views.get(&self.account) {
                crate::ui_style::controls::Choice::from_id_salt("save_folders")
                    .width(ui.available_width())
                    .truncate()
                    .selected_text(tr!("Choose destination folder", "Hedef klasörü seçin"))
                    .show_ui(ui, |ui| {
                        let mut folders =
                            std::collections::BTreeSet::from([String::from("/"), view.dir.clone()]);
                        for (dir, rows) in
                            std::iter::once((&view.dir, &view.rows)).chain(&view.branches)
                        {
                            for entry in rows.iter().filter(|e| e.dir) {
                                folders.insert(join(dir, &entry.name));
                            }
                        }
                        for path in folders {
                            if ui.selectable_label(path == self.folder, &path).clicked() {
                                self.folder = path;
                            }
                        }
                    });
            }
        });
        dialog::input(ui, &mut self.folder, false, "/");
        dialog::caption(ui, tr!("Name", "Ad"));
        let enter =
            crate::explorer_ui::name_input(ui, &mut self.name, std::mem::take(&mut self.focus));
        if tab.remote.is_none() {
            dialog::switch(
                ui,
                &mut self.attach,
                tr!(
                    "Continue editing on server",
                    "Düzenlemeye sunucuda devam et"
                ),
            );
        }
        if let Some(path) = self.path() {
            dialog::detail(ui, &path);
        } else {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                tr!("Invalid file name", "Geçersiz dosya adı"),
            );
        }
        enter
    }
}

impl RustdownApp {
    pub(crate) fn server_save_item(&mut self, ui: &mut egui::Ui) {
        let tab = self.tab();
        if menu::menu_row(
            ui,
            save_label(),
            menu::Mark::Action(menu::Symbol::Upload),
            &menu::Trailing::Nothing,
            tab.text_editor() && !self.remote.writing(tab.id),
        )
        .clicked()
        {
            self.execute(AppCommand::SaveToServer(tab.id), ui.ctx());
            ui.close();
        }
    }

    pub(crate) fn choose_server_target(&mut self, id: TabId) {
        let Some(index) = self.tab_index(id) else {
            return;
        };
        if !self.tabs[index].text_editor() || self.remote.writing(id) {
            return;
        }
        self.activate_tab(index);
        self.remote.save_as = self.remote.save_target(self.tab());
        if self.remote.save_as.is_none() {
            self.remote.manager = true;
            self.remote.message.clear();
            if self
                .remote
                .accounts
                .iter()
                .all(|a| a.protocol == Protocol::Ssh)
            {
                self.remote.draft = Some(Account::new());
            } else {
                tr!("Read only", "Salt okunur").clone_into(&mut self.remote.message);
            }
        }
    }

    pub(super) fn server_save_dialog(&mut self, ctx: &egui::Context, mut target: SaveTarget) {
        let Some(tab) = self
            .tabs
            .iter()
            .find(|t| t.id == target.tab && t.text_editor())
        else {
            return;
        };
        let mut keep = true;
        let closed = dialog::sheet(
            ctx,
            "remote_copy",
            save_label(),
            dialog::Mark::File,
            490.,
            |ui| {
                let mut enter = false;
                dialog::card(ui, |ui| enter = target.fields(ui, &self.remote, tab));
                dialog::actions(ui, |ui| {
                    let path = target.path().filter(|_| {
                        self.remote.get(&target.account).is_some_and(writable)
                            && !self.remote.writing(tab.id)
                    });
                    let label = if target.attach {
                        tr!("Save", "Kaydet")
                    } else {
                        tr!("Save remote copy", "Sunucuda farklı kaydet")
                    };
                    if (dialog::primary(ui, label, path.is_some(), false) || enter)
                        && let Some(path) = path
                    {
                        let attach = (target.attach && tab.remote.is_none()).then_some(tab.id);
                        self.remote.enqueue(
                            &target.account,
                            path,
                            Action::SaveAs(
                                attach,
                                tab.doc.text.clone(),
                                tab.encoding,
                                crate::remote::activity::document(tab),
                            ),
                        );
                        keep = false;
                    }
                    if cancel(ui) {
                        keep = false;
                    }
                });
            },
        );
        if keep && !closed {
            self.remote.save_as = Some(target);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        remote::{Entry, View},
        test_harness::{Harness, find_text},
    };

    #[test]
    fn returning_from_folders_preserves_the_tree_and_save_destination() -> Result<(), &'static str>
    {
        let mut remote = Remote::default();
        let account = Account::new();
        let id = account.id.clone();
        remote.accounts = vec![Account::new(), account];
        let mut view = View {
            dir: "/www".into(),
            selected: "/www/src/lib".into(),
            filter: "lib".into(),
            hidden: true,
            ..Default::default()
        };
        view.branches.insert(
            "/www/src".into(),
            vec![Entry {
                modified: None,
                name: "lib".into(),
                dir: true,
                size: 0,
            }],
        );
        view.branches.insert(view.selected.clone(), vec![]);
        remote.views.insert(id.clone(), view);
        remote.open_panel(id.clone());
        assert!(remote.leave_panel());
        assert!(!remote.leave_panel());
        let target = remote.save_target(&Tab::default()).ok_or("save target")?;
        assert_eq!(target.account, id);
        assert_eq!(target.folder, "/www/src/lib");
        assert!(target.attach);
        remote.resume_panel();
        assert!(remote.queue.is_empty());
        assert_eq!(remote.active.as_ref(), Some(&id));
        let view = &remote.views[&id];
        assert!(view.hidden && view.branches.contains_key(&view.selected));
        assert_eq!(view.filter, "lib");
        remote.disconnect(&id);
        remote.leave_panel();
        remote.resume_panel();
        assert!(remote.active.is_none() && remote.views.is_empty());
        Ok(())
    }

    #[test]
    fn editor_save_uses_the_buffer_and_only_writable_file_accounts() -> Result<(), &'static str> {
        for local in [true, false] {
            let mut app = RustdownApp::default();
            let mut ssh = Account::new();
            ssh.protocol = Protocol::Ssh;
            let mut readonly = Account::new();
            readonly.readonly = true;
            let mut dest = Account::new();
            dest.name = "Web".into();
            dest.root = "/public".into();
            let account = dest.id.clone();
            app.remote.accounts = vec![ssh, readonly, dest];
            let tab = app.tab_mut();
            if local {
                tab.doc.path = Some("src/test.php".into());
            }
            tab.doc.text = "Gönderilecek veri".to_owned().into();
            tab.doc.dirty = true;
            let id = tab.id;
            let harness = Harness::new();
            app.execute(AppCommand::SaveToServer(id), &harness.ctx);
            let target = app.remote.save_as.as_mut().ok_or("save target")?;
            assert_eq!(target.account, account);
            assert_eq!(target.attach, !local);
            if local {
                assert_eq!(target.name, "test.php");
            }
            target.name = "../file".into();
            assert!(target.path().is_none());
            target.name = "test.php".into();
            let mut frame = |events| {
                let mut raw = crate::diagnostics::diagnostics_raw_input();
                raw.events = events;
                harness.ctx.run(raw, |ctx| app.remote_dialogs(ctx))
            };
            let _ = frame(vec![]);
            let _ = frame(vec![]);
            let out = frame(vec![]);
            let label = if local {
                tr!("Save remote copy", "Sunucuda farklı kaydet")
            } else {
                tr!("Save", "Kaydet")
            };
            let pos = find_text(&out, label)
                .ok_or("missing save button")?
                .center();
            let _ = frame(vec![egui::Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                let _ = frame(vec![egui::Event::PointerButton {
                    pos,
                    pressed,
                    button: egui::PointerButton::Primary,
                    modifiers: egui::Modifiers::NONE,
                }]);
            }
            let job = app.remote.queue.front().ok_or("no save queued")?;
            assert_eq!(job.account, account);
            assert_eq!(job.path, "/public/test.php");
            assert!(
                matches!(&job.action, Action::SaveAs(attach, text, _,source) if *attach == (!local).then_some(id) && text.as_str()=="Gönderilecek veri"&&!source.is_empty())
            );
            assert!(app.tab().remote.is_none() && app.tab().doc.dirty);
        }
        Ok(())
    }
}
