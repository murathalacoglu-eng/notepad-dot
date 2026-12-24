//! Desktop drops never imply a remote filesystem path or a move.
use super::{Kind, egui};
use crate::remote::{Account, Protocol, Remote, ui::dialog, valid_path};
use std::path::PathBuf;

pub(super) struct Upload {
    host: String,
    files: Vec<PathBuf>,
    account: String,
    dir: String,
}
fn compatible(a: &Account, host: &str) -> bool {
    !a.readonly
        && a.protocol != Protocol::Ssh
        && a.host.trim_matches(['[', ']']).eq_ignore_ascii_case(host)
}
impl Remote {
    pub(super) fn desktop_drop(
        &mut self,
        ctx: &egui::Context,
        kind: Kind,
        host: String,
        files: Vec<PathBuf>,
    ) {
        if files.is_empty() {
            return;
        }
        if kind == Kind::Rdp {
            match crate::win_ffi::set_clipboard_paths(&files, false) {
                Ok(()) => self.work.paste_hint = Some(std::time::Instant::now()),
                Err(e) => self.work.error = e.to_string(),
            }
        } else if kind == Kind::Vnc {
            let mut upload = Upload {
                host,
                files,
                account: String::new(),
                dir: String::new(),
            };
            let mut list = self.accounts.iter().filter(|a| compatible(a, &upload.host));
            if let Some(a) = list.next()
                && list.next().is_none()
            {
                upload.account.clone_from(&a.id);
                upload.dir = self
                    .views
                    .get(&a.id)
                    .map_or_else(|| self.last_dir(a), |v| v.dir.clone());
            }
            self.work.upload = Some(upload);
        }
        ctx.request_repaint();
    }
    pub(super) fn desktop_upload_sheet(&mut self, ctx: &egui::Context) {
        let Some(mut upload) = self.work.upload.take() else {
            return;
        };
        let mut send = false;
        let mut cancel = false;
        let closed = dialog::sheet(
            ctx,
            "vnc_files",
            tr!("Upload via FTP/SFTP", "FTP/SFTP ile gönder"),
            dialog::Mark::Transfer,
            470.,
            |ui| {
                ui.strong(format!("VNC  ·  {}", upload.host));
                ui.weak(tr!(
                    "Copy only. The remote desktop is not the upload folder.",
                    "Dosyalar kopyalanır. Hedefi aşağıdaki sunucu klasöründen seçin."
                ));
                for path in upload.files.iter().take(3) {
                    ui.add(egui::Label::new(path.display().to_string()).truncate())
                        .on_hover_text(path.display().to_string());
                }
                if upload.files.len() > 3 {
                    ui.weak(format!("+ {}", upload.files.len() - 3));
                }
                ui.separator();
                let mut any = false;
                for a in self.accounts.iter().filter(|a| compatible(a, &upload.host)) {
                    any = true;
                    let title = format!(
                        "{}  ·  {}  ·  {}:{}",
                        a.protocol.label(),
                        a.name,
                        a.host,
                        a.port
                    );
                    if ui.selectable_label(upload.account == a.id, title).clicked() {
                        upload.account.clone_from(&a.id);
                        upload.dir = self
                            .views
                            .get(&a.id)
                            .map_or_else(|| self.last_dir(a), |v| v.dir.clone());
                    }
                }
                if any {
                    ui.label(tr!("Destination folder", "Hedef klasör"));
                    ui.add(
                        egui::TextEdit::singleline(&mut upload.dir).desired_width(f32::INFINITY),
                    );
                } else {
                    ui.label(tr!(
                        "Add a writable FTP/SFTP account for this host first.",
                        "Bu sunucu için önce yazma yetkili bir FTP/SFTP hesabı ekleyin."
                    ));
                }
                let valid = valid_path(&upload.dir)
                    && self
                        .get(&upload.account)
                        .is_some_and(|a| compatible(a, &upload.host));
                ui.horizontal(|ui| {
                    if any {
                        send = dialog::primary(ui, tr!("Upload", "Yükle"), valid, false);
                    }
                    cancel = ui.button(tr!("Cancel", "İptal")).clicked();
                });
            },
        );
        if send {
            self.upload_selection(&upload.account, &upload.dir, upload.files);
        } else if !closed && !cancel {
            self.work.upload = Some(upload);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_writable_file_accounts_on_the_vnc_host_are_offered() {
        let mut a = Account::new();
        a.host = "Test.example".into();
        a.protocol = Protocol::Sftp;
        assert!(compatible(&a, "test.example"));
        assert!(!compatible(&a, "test.example.org"));
        a.readonly = true;
        assert!(!compatible(&a, "test.example"));
        a.readonly = false;
        a.protocol = Protocol::Ssh;
        assert!(!compatible(&a, "test.example"));
    }
}
