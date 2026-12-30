use super::{
    Mark, Prompt, Remote, RustdownApp, actions, cancel, card, detail, egui, field, identity,
    primary, sheet,
};
use crate::terminal::Request;
use crate::ui_style::controls::Controls as _;

fn change_dir(path: &str) -> Option<String> {
    // Only offer a POSIX-shell command for a single absolute path. Never
    // submit it: the user can review it in the actual shell before Enter.
    (crate::remote::valid_path(path) && !path.chars().any(char::is_control))
        .then(|| format!("cd -- '{}'", path.replace('\'', "'\\''")))
}

impl Remote {
    fn ssh_update(&mut self, id: &str, update: impl FnOnce(&mut super::Account)) -> bool {
        let Some(index) = self.accounts.iter().position(|a| a.id == id) else {
            return false;
        };
        let original = self.accounts[index].clone();
        update(&mut self.accounts[index]);
        if self.save() {
            return true;
        }
        self.accounts[index] = original;
        self.ssh.prompt = Some(Prompt::Message(self.message.clone()));
        false
    }
    pub(super) fn ssh_confirm(&mut self, prompt: Prompt) {
        match prompt {
            Prompt::Login(open, password, remember) => {
                if self.ssh_update(&open.account, |a| {
                    a.secret.clone_from(&password);
                    a.remember = remember;
                }) {
                    self.ssh.pending = Some(open);
                }
            }
            Prompt::Trust(open, pin) => {
                if self.ssh_update(&open.account, |a| a.pinned = pin) {
                    self.ssh.pending = Some(open);
                }
            }
            Prompt::Folder(id, path) => {
                if let Some(cmd) = change_dir(&path) {
                    self.ssh_send(id, cmd.into_bytes());
                }
            }
            Prompt::Paste(id, text) => {
                let content = text.replace("\r\n", "\n").replace('\n', "\r");
                self.ssh_send(id, content.into_bytes());
            }
            Prompt::Close(id) => self.ssh.remove(id),
            Prompt::Message(_) | Prompt::Exit => (),
        }
    }

    fn ssh_send(&mut self, id: u64, bytes: Vec<u8>) {
        if let Some(tab) = self.ssh.current().filter(|s| s.id == id && s.ready())
            && tab.console.sender.try_send(Request::Input(bytes)).is_ok()
        {
            self.ssh.focus = true;
        } else {
            self.ssh.prompt = Some(Prompt::Message(
                tr!("Could not send input", "Girdi gönderilemedi").into(),
            ));
        }
    }
}

impl RustdownApp {
    pub(crate) fn ssh_dialogs(&mut self, ctx: &egui::Context) {
        if let Some(groups) = self.remote.ssh.groups.finish(
            ctx,
            &self.remote.work.book.ssh_groups,
            crate::groups::Kind::Ssh,
        ) {
            let previous = std::mem::replace(&mut self.remote.work.book.ssh_groups, groups);
            if !self.remote.save() {
                self.remote.work.book.ssh_groups = previous;
                self.remote.ssh.groups.selected.clear();
                self.remote.ssh.prompt = Some(Prompt::Message(self.remote.message.clone()));
            }
        }
        let Some(mut prompt) = self.remote.ssh.prompt.take() else {
            return;
        };
        let (title, button, mark) = match &prompt {
            Prompt::Close(_) | Prompt::Exit => (
                tr!("Close SSH session?", "SSH oturumu kapatılsın mı?"),
                tr!("Disconnect", "Bağlantıyı kes"),
                Mark::Remove,
            ),
            Prompt::Login(..) => ("SSH", tr!("Connect", "Bağlan"), Mark::Key),
            Prompt::Trust(..) => (
                tr!("Verify host key", "Sunucu anahtarını doğrula"),
                tr!("Trust and connect", "Güven ve bağlan"),
                Mark::Key,
            ),
            Prompt::Folder(..) => (
                tr!("Remote folder", "Uzak klasör"),
                tr!("Insert command", "Komutu ekle"),
                Mark::File,
            ),
            Prompt::Paste(..) => (
                tr!("Preview paste", "Yapıştırmayı önizle"),
                tr!("Paste", "Yapıştır"),
                Mark::Alert,
            ),
            Prompt::Message(_) => ("SSH", tr!("Close", "Kapat"), Mark::Alert),
        };
        let mut accept = false;
        let mut dismiss = false;
        let closed = sheet(ctx, "ssh_prompt", title, mark, 465., |ui| {
            let mut valid = true;
            match &mut prompt {
                Prompt::Trust(open, _) | Prompt::Login(open, ..) => {
                    if let Some(account) = self.remote.get(&open.account) {
                        card(ui, |ui| identity(ui, account));
                    } else {
                        dismiss = true;
                        return;
                    }
                }
                Prompt::Folder(id, _) | Prompt::Paste(id, _) | Prompt::Close(id) => {
                    if let Some(tab) = self.remote.ssh.tabs.iter().find(|s| s.id == *id) {
                        card(ui, |ui| {
                            ui.strong(&tab.title);
                            detail(ui, &tab.address);
                        });
                    } else {
                        dismiss = true;
                        return;
                    }
                }
                Prompt::Exit | Prompt::Message(_) => (),
            }
            match &mut prompt {
                Prompt::Trust(_, pin) => {
                    ui.label(tr!(
                        "Compare this fingerprint with your server administrator.",
                        "Bu parmak izini sunucu yöneticinle doğrula."
                    ));
                    detail(ui, pin);
                }
                Prompt::Login(_, password, remember) => {
                    field(ui, tr!("Password", "Parola"), password, true, "");
                    ui.check(remember, tr!("Remember password", "Parolayı hatırla"));
                    valid = !password.is_empty();
                }
                Prompt::Folder(_, path) => {
                    ui.label(tr!(
                        "Check the path in your shell before pressing Enter.",
                        "Enter tuşuna basmadan önce yolu terminalde kontrol et."
                    ));
                    let cmd = change_dir(path);
                    valid = cmd.is_some();
                    detail(ui, cmd.as_deref().unwrap_or(path));
                    if ui.button(tr!("Copy path", "Yolu kopyala")).clicked() {
                        ctx.copy_text(path.clone());
                        dismiss = true;
                    }
                }
                Prompt::Paste(_, value) => {
                    ui.colored_label(
                        ui.visuals().warn_fg_color,
                        tr!(
                            "Pasted lines can run immediately.",
                            "Yapıştırılan satırlar hemen çalışabilir."
                        ),
                    );
                    egui::ScrollArea::vertical()
                        .max_height(180.)
                        .show(ui, |ui| {
                            ui.monospace(value.as_str());
                        });
                }
                Prompt::Message(msg) => {
                    ui.label(msg.as_str());
                }
                Prompt::Exit | Prompt::Close(_) => {
                    ui.label(tr!(
                        "Running commands may stop.",
                        "Çalışan komutlar durabilir."
                    ));
                    if matches!(prompt, Prompt::Exit) {
                        for tab in self.remote.ssh.tabs.iter().filter(|s| !s.ended()) {
                            ui.label(&tab.address);
                        }
                    }
                }
            }
            actions(ui, |ui| {
                let action = if matches!(prompt, Prompt::Trust(..) | Prompt::Paste(..)) {
                    primary
                } else {
                    crate::ui_style::fluent::default_primary
                };
                accept = action(
                    ui,
                    button,
                    valid,
                    matches!(prompt, Prompt::Exit | Prompt::Close(_)),
                );
                if !matches!(prompt, Prompt::Message(_)) {
                    dismiss |= cancel(ui);
                }
            });
        });
        if accept {
            if matches!(prompt, Prompt::Exit) {
                self.remote.ssh.tabs.clear();
                self.remote.ssh.hide();
                self.request_exit();
            } else {
                self.remote.ssh_confirm(prompt);
            }
        } else if !closed && !dismiss {
            self.remote.ssh.prompt = Some(prompt);
        } else {
            self.remote.ssh.focus = true;
        }
        if !self.remote.ssh.modal() {
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn folder_is_quoted_and_never_submitted() {
        assert_eq!(
            change_dir("/a'b/a b").as_deref(),
            Some("cd -- '/a'\\''b/a b'")
        );
        for path in ["/a\nb", "../a", "/x/../y", "/a\rb"] {
            assert!(change_dir(path).is_none());
        }
    }
}
