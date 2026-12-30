use super::{
    Account, Action, NameMode, Protocol, Remote, RustdownApp, err, join, safe_name, valid_path,
    vault,
};
use crate::ui_style::controls::Controls as _;
use eframe::egui;
mod accounts;
pub(super) mod dialog;
mod files;
use super::profiles_text::Scope;
mod folder;
mod save;
pub(super) use save::SaveTarget;
#[cfg(windows)]
pub(crate) mod ssh;
mod text;
mod transfers;
use dialog::{Mark, actions, badge, caption, card, detail, field, identity, input, primary, sheet};
pub(super) fn conflict_sheet(
    ctx: &egui::Context,
    progress: &super::Progress,
    account: Option<&Account>,
) -> bool {
    use super::server::Decision;
    use std::sync::atomic::Ordering::Relaxed;
    let Some(mut prompt) = progress
        .conflicts
        .pending
        .lock()
        .ok()
        .and_then(|mut p| p.take())
    else {
        return false;
    };
    let total = progress.total.load(Relaxed);
    let bulk = total > 1 || progress.conflicts.bulk.load(Relaxed);
    let offer = progress.offer.as_ref().filter(|o| o.folder.load(Relaxed));
    let mut choice = None;
    let mut abort = false;
    let closed = sheet(
        ctx,
        "transfer_conflict",
        if offer.is_some() {
            tr!("Upload folder", "Klasör yükle")
        } else if bulk {
            tr!("Files with matching names", "Aynı adlı dosyalar")
        } else {
            tr!("File already exists", "Dosya zaten var")
        },
        Mark::Transfer,
        if offer.is_some() { 590. } else { 530. },
        |ui| {
            if let Some(offer) = offer {
                folder::upload_options(ui, offer, account);
            }
            if prompt.folder_setup {
                actions(ui, |ui| {
                    let label = if offer.is_some_and(super::links::Offer::enabled) {
                        tr!("Upload and link", "Yükle ve eşleştir")
                    } else {
                        tr!("Upload", "Yükle")
                    };
                    if primary(ui, label, true, false) {
                        choice = Some((Decision::Replace, false));
                    }
                    abort = cancel(ui);
                });
                return;
            }
            let count = progress.conflicts.count.load(Relaxed);
            if bulk {
                ui.horizontal_wrapped(|ui| {
                    let title = if offer.is_some() {
                        tr!("This upload", "Bu yüklemede")
                    } else {
                        tr!("This transfer only", "Sadece bu aktarım")
                    };
                    ui.label(dialog::emphasis(ui, title, 15.));
                    badge(
                        ui,
                        &format!("{}  {total}", tr!("Files", "Dosya")),
                        Mark::File,
                    );
                    badge(
                        ui,
                        &format!("{}  {}", tr!("Conflicts", "Çakışma"), count.max(1)),
                        Mark::Transfer,
                    );
                });
                ui.label(tr!(
                    "New files are copied. Folders merge without deleting other files.",
                    "Yeni dosyalar kopyalanır. Klasörler birleşir, diğer dosyalar korunur."
                ));
            }
            let file_info = |ui: &mut egui::Ui| {
                let bytes =
                    |n: Option<u64>| n.map_or_else(|| "—".to_string(), |n| format!("{n} B"));
                for (title, path, len) in [
                    (tr!("Source", "Kaynak"), &prompt.source, prompt.sizes.0),
                    (tr!("Target", "Hedef"), &prompt.target, prompt.sizes.1),
                ] {
                    ui.strong(format!("{title}  ·  {}", bytes(len)));
                    detail(ui, path);
                }
            };
            let time = match prompt.times {
                (Some(a), Some(b)) if a > b => tr!("Source is newer", "Kaynak daha yeni"),
                (Some(a), Some(b)) if b > a => tr!("Target is newer", "Hedef daha yeni"),
                (Some(_), Some(_)) => {
                    tr!("Same modification time", "Değiştirme tarihleri eşit")
                }
                _ => tr!(
                    "Unknown dates are skipped in newer-only mode",
                    "Yalnızca daha yeniler seçilirse tarihi bilinmeyenler atlanır"
                ),
            };
            if let Some(offer) = offer {
                let file = prompt
                    .target
                    .strip_prefix(&offer.link.target)
                    .and_then(|suffix| suffix.strip_prefix('/'))
                    .unwrap_or(&prompt.target);
                ui.push_id(&prompt.target, |ui| {
                    ui.spacing_mut().item_spacing.y = 4.;
                    egui::CollapsingHeader::new(format!("{file}  ·  {time}")).show(ui, file_info);
                });
            } else {
                card(ui, |ui| {
                    if let Some(a) = account {
                        identity(ui, a);
                    }
                    file_info(ui);
                    ui.weak(time);
                });
            }
            let button = |ui: &mut egui::Ui, option: Decision, all: bool| {
                let mark = match option {
                    Decision::Replace => Mark::Remove,
                    Decision::Newer | Decision::Different => Mark::Server,
                    Decision::Skip => Mark::File,
                    Decision::Backup | Decision::Both => Mark::Key,
                };
                let color = dialog::ink(ui.visuals().dark_mode, mark);
                let result = ui.add_sized(
                    [
                        ui.available_width(),
                        if offer.is_some() { 46. } else { 38. },
                    ],
                    egui::Button::new(egui::RichText::new(option.label(all)).strong().color(color))
                        .wrap()
                        .fill(color.gamma_multiply(0.09))
                        .stroke(egui::Stroke::new(1., color.gamma_multiply(0.5))),
                );
                result
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
            };
            if bulk {
                ui.strong(tr!(
                    "Apply to ALL remaining conflicts",
                    "Kalan TÜM çakışmalara uygula"
                ));
            }
            let options = &Decision::OPTIONS[..if prompt.advanced { 6 } else { 3 }];
            if offer.is_some() && ui.available_width() >= 535. {
                for row in options.chunks(3) {
                    ui.columns(3, |cols| {
                        for (column, &option) in cols.iter_mut().zip(row) {
                            if button(column, option, bulk) {
                                choice = Some((option, bulk));
                            }
                        }
                    });
                }
            } else {
                for &option in options {
                    if button(ui, option, bulk) {
                        choice = Some((option, bulk));
                    }
                }
            }
            if prompt.advanced {
                if let Some(root) = crate::app_identity::local_data_dir() {
                    ui.small(root.join("TransferBackups").display().to_string());
                }
            } else if ui
                .link(tr!(
                    "More options · Keep both, compare, back up",
                    "Diğer seçenekler · İkisini sakla, karşılaştır, yedekle"
                ))
                .clicked()
            {
                prompt.advanced = true;
            }
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                if bulk {
                    ui.label(tr!("This file only", "Sadece bu dosya"));
                    for option in [Decision::Replace, Decision::Skip, Decision::Both] {
                        if ui.button(option.label(false)).clicked() {
                            choice = Some((option, false));
                        }
                    }
                }
                abort = cancel(ui);
            });
        },
    );
    if closed || abort {
        progress.stop();
    } else if let Some(answer) = choice {
        let _ = prompt.reply.send(answer);
    } else if let Ok(mut p) = progress.conflicts.pending.lock() {
        *p = Some(prompt);
    }
    true
}
fn cancel(ui: &mut egui::Ui) -> bool {
    ui.button(tr!("Cancel", "İptal")).clicked()
}
impl Remote {
    pub(crate) fn rename_document(&mut self, origin: &super::Origin) {
        if self.get(&origin.account).is_some_and(|a| !a.readonly) {
            self.rename = Some((
                origin.account.clone(),
                origin.path.clone(),
                NameMode::Rename,
            ));
            origin
                .path
                .rsplit('/')
                .next()
                .unwrap_or_default()
                .clone_into(&mut self.new_name);
            self.focus_name = true;
        }
    }

    pub(crate) fn dialog_open(&self) -> bool {
        #[cfg(windows)]
        if self.ssh.modal() || self.work.organizer.modal() {
            return true;
        }
        self.desktop.modal()
            || self.ftp_panel.modal()
            || self.edit_favorite.is_some()
            || self.rename_account.is_some()
            || self.manager
            || self.running.as_ref().is_some_and(|run| {
                run.progress
                    .conflicts
                    .pending
                    .lock()
                    .is_ok_and(|p| p.is_some())
            })
            || self.save_as.is_some()
            || self.confirm.is_some()
            || self.login.is_some()
            || self.trust.is_some()
            || self.failure_notice.is_some()
            || self.rename.is_some()
    }
    fn account_form(&mut self, ui: &mut egui::Ui, mut a: Account, locked: bool) {
        let wide = ui.available_width() >= 430.;
        card(ui, |ui| {
            ui.columns(4, |parts| {
                for (column, p) in parts.iter_mut().zip([
                    Protocol::Sftp,
                    Protocol::Ftps,
                    Protocol::Ftp,
                    Protocol::Ssh,
                ]) {
                    let selected = a.protocol == p;
                    let size = egui::vec2(column.available_width(), 34.);
                    let name = egui::RichText::new(p.label()).strong();
                    let button = if selected {
                        egui::Button::new(name.color(egui::Color32::WHITE))
                            .fill(egui::Color32::from_rgb(0, 99, 184))
                            .stroke(egui::Stroke::NONE)
                    } else {
                        egui::Button::new(name)
                    };
                    if column.add_sized(size, button.selected(selected)).clicked() && !selected {
                        a.protocol = p;
                        a.port = if p.ssh() { 22 } else { 21 };
                        a.key.clear();
                        a.secret.clear();
                        a.startup = false;
                        a.pinned.clear();
                    }
                }
            });
            if a.protocol == Protocol::Ftp {
                warning(ui);
            }
            field(ui, tr!("Name", "Ad"), &mut a.name, false, "");
            #[cfg(windows)]
            {
                let existing = self.get(&a.id).is_some();
                if a.protocol != Protocol::Ssh {
                    caption(ui, tr!("FTP/SFTP folder", "FTP/SFTP klasörü"));
                    self.ftp_panel.picker(
                        ui,
                        &self.work.book.ftp_groups,
                        &mut self.draft_ftp_group,
                        &a.id,
                        existing,
                    );
                }
                if a.protocol.ssh() {
                    caption(ui, tr!("SSH folder", "SSH klasörü"));
                    self.ssh.groups.picker(
                        ui,
                        &self.work.book.ssh_groups,
                        &mut self.ssh.draft_group,
                        &a.id,
                        existing,
                    );
                }
            }
            let password_label = if a.protocol.ssh() && !a.key.is_empty() {
                tr!("Key passphrase", "Anahtar parolası")
            } else {
                tr!("Password", "Parola")
            };
            if wide {
                ui.horizontal_top(|ui| {
                    let size = egui::vec2(ui.available_width() - 106., 0.);
                    ui.allocate_ui_with_layout(
                        size,
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            field(
                                ui,
                                tr!("Host", "Sunucu"),
                                &mut a.host,
                                false,
                                "server.example.com",
                            );
                        },
                    );
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 4.;
                        caption(ui, tr!("Port", "Port"));
                        ui.add_sized(
                            [ui.available_width(), 32.],
                            egui::DragValue::new(&mut a.port).range(1..=65535),
                        );
                    });
                });
                ui.columns(2, |cols| {
                    field(
                        &mut cols[0],
                        tr!("Username", "Kullanıcı adı"),
                        &mut a.user,
                        false,
                        "",
                    );
                    field(&mut cols[1], password_label, &mut a.secret, true, "");
                });
            } else {
                field(
                    ui,
                    tr!("Host", "Sunucu"),
                    &mut a.host,
                    false,
                    "server.example.com",
                );
                ui.horizontal(|ui| {
                    caption(ui, tr!("Port", "Port"));
                    ui.add(egui::DragValue::new(&mut a.port).range(1..=65535));
                });
                field(ui, tr!("Username", "Kullanıcı adı"), &mut a.user, false, "");
                field(ui, password_label, &mut a.secret, true, "");
            }
            if a.protocol.ssh() {
                caption(ui, tr!("Private key", "Özel anahtar"));
                ui.horizontal(|ui| {
                    let width = (ui.available_width() - 62.).max(45.);
                    ui.add(
                        egui::TextEdit::singleline(&mut a.key)
                            .margin(egui::Margin::symmetric(9, 7))
                            .desired_width(width),
                    );
                    if ui
                        .button("…")
                        .on_hover_text(tr!("Private key", "Özel anahtar"))
                        .clicked()
                        && let Some(path) = rfd::FileDialog::new().pick_file()
                    {
                        a.key = path.display().to_string();
                    }
                });
            }
            if wide {
                ui.columns(2, |cols| {
                    dialog::switch(
                        &mut cols[0],
                        &mut a.remember,
                        tr!("Remember password", "Parolayı hatırla"),
                    );
                    dialog::switch(
                        &mut cols[1],
                        &mut a.visible,
                        tr!("Show in sidebar", "Sol panelde göster"),
                    );
                });
            } else {
                dialog::switch(
                    ui,
                    &mut a.remember,
                    tr!("Remember password", "Parolayı hatırla"),
                );
                dialog::switch(
                    ui,
                    &mut a.visible,
                    tr!("Show in sidebar", "Sol panelde göster"),
                );
            }
        });
        if a.protocol == Protocol::Ssh {
            a.startup = false;
            a.readonly = false;
            card(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    caption(ui, tr!("Timeout (s)", "Zaman aşımı (sn)"));
                    ui.add(egui::DragValue::new(&mut a.timeout).range(3..=120));
                });
                field(
                    ui,
                    tr!("Environment", "Ortam"),
                    &mut a.environment,
                    false,
                    "Test",
                );
                if !a.pinned.is_empty() {
                    detail(ui, &a.pinned);
                }
            });
        } else {
            card(ui, |ui| {
                dialog::switch(ui, &mut a.readonly, tr!("Read only", "Salt okunur"));
                ui.separator();
                egui::CollapsingHeader::new(
                    egui::RichText::new(tr!("Advanced settings", "Gelişmiş ayarlar")).strong(),
                )
                .id_salt(("remote_options", &a.id))
                .show_unindented(ui, |ui| {
                    if a.protocol.ssh() {
                        field(
                            ui,
                            tr!("Environment", "Ortam"),
                            &mut a.environment,
                            false,
                            "Test",
                        );
                    }
                    field(
                        ui,
                        tr!("Remote folder", "Uzak klasör"),
                        &mut a.root,
                        false,
                        "/",
                    );
                    field(
                        ui,
                        tr!("Local folder", "Yerel klasör"),
                        &mut a.local,
                        false,
                        "",
                    );
                    caption(ui, tr!("Encoding", "Kodlama"));
                    crate::ui_style::controls::Choice::from_id_salt("remote_encoding")
                        .width(ui.available_width())
                        .selected_text(if a.codec.is_empty() { "Auto" } else { &a.codec })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut a.codec, String::new(), "Auto");
                            for &enc in crate::encoding::ALL {
                                ui.selectable_value(
                                    &mut a.codec,
                                    enc.label().to_string(),
                                    enc.label(),
                                );
                            }
                        });
                    if !a.protocol.ssh() {
                        caption(ui, tr!("File name encoding", "Dosya adı kodlaması"));
                        crate::ui_style::controls::Choice::from_id_salt("ftp_names")
                            .width(ui.available_width())
                            .selected_text(if a.filename_codec.is_empty() {
                                "UTF-8"
                            } else {
                                &a.filename_codec
                            })
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut a.filename_codec, String::new(), "UTF-8");
                                for &enc in crate::encoding::ALL {
                                    if let crate::encoding::Encoding::Other(label) = enc {
                                        ui.selectable_value(
                                            &mut a.filename_codec,
                                            label.to_owned(),
                                            label,
                                        );
                                    }
                                }
                            });
                    }
                    ui.horizontal_wrapped(|ui| {
                        caption(ui, tr!("Timeout (s)", "Zaman aşımı (sn)"));
                        ui.add(egui::DragValue::new(&mut a.timeout).range(3..=120));
                    });
                    ui.horizontal_wrapped(|ui| {
                        caption(ui, tr!("Parallel transfers", "Eşzamanlı aktarım"));
                        ui.add(egui::Slider::new(&mut a.parallel, 1..=super::MAX_PARALLEL));
                    });
                    for (label, policy) in [
                        (tr!("Upload", "Yükleme"), &mut a.upload_policy),
                        (tr!("Download", "İndirme"), &mut a.download_policy),
                    ] {
                        let ask = tr!("Ask once per transfer", "Her aktarımda bir kez sor");
                        ui.horizontal_wrapped(|ui| {
                            caption(ui, label);
                            crate::ui_style::controls::Choice::from_id_salt(label)
                                .selected_text(policy.map_or(ask, |p| p.label(true)))
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(policy, None, ask);
                                    for p in super::server::Decision::OPTIONS {
                                        ui.selectable_value(policy, Some(p), p.label(true));
                                    }
                                });
                        });
                    }
                    ui.weak(tr!(
                        "Fewer connections are used if the server limits them.",
                        "Sunucu sınır koyarsa daha az bağlantı kullanılır."
                    ));
                    if dialog::switch(
                        ui,
                        &mut a.startup,
                        tr!("Connect at startup", "Başlangıçta bağlan"),
                    ) && a.startup
                    {
                        a.visible = true;
                        a.remember = true;
                    }
                    if !a.pinned.is_empty() {
                        detail(ui, &a.pinned);
                    }
                });
            });
        }
        let mut keep = true;
        actions(ui, |ui| {
            let test = primary(ui, tr!("Save and connect", "Kaydet ve bağlan"), true, false);
            let save = ui.button(tr!("Save", "Kaydet")).clicked();
            if save || test {
                if test {
                    a.visible = true;
                }
                if let Err(e) = a.validate() {
                    self.message = e;
                } else if locked {
                    self.message = tr!(
                        "Close files and transfers first",
                        "Önce dosyaları ve aktarımları kapatın"
                    )
                    .into();
                } else {
                    let before = self.accounts.clone();
                    if let Some(old) = self.accounts.iter_mut().find(|x| x.id == a.id) {
                        if a.endpoint() != old.endpoint() {
                            a.pinned.clear();
                        }
                        *old = a.clone();
                    } else {
                        self.accounts.push(a.clone());
                    }
                    #[cfg(windows)]
                    let old_groups = (
                        self.work.book.ssh_groups.clone(),
                        self.work.book.ftp_groups.clone(),
                    );
                    #[cfg(windows)]
                    if a.protocol != Protocol::Ssh
                        && let Some((_, g)) = &self.draft_ftp_group
                    {
                        self.work.book.ftp_groups.assign(&a.id, g);
                    } else {
                        self.work.book.ftp_groups.assign(&a.id, "");
                    }
                    #[cfg(windows)]
                    if a.protocol.ssh()
                        && let Some((_, g)) = &self.ssh.draft_group
                    {
                        self.work.book.ssh_groups.assign(&a.id, g);
                    } else {
                        self.work.book.ssh_groups.assign(&a.id, "");
                    }
                    if self.save() {
                        self.views.remove(&a.id);
                        if self.failed.as_ref().is_some_and(|j| j.account == a.id) {
                            self.failed = None;
                        }
                        keep = false;
                        self.message.clear();
                        if !a.visible && self.active.as_ref() == Some(&a.id) {
                            self.active = None;
                        }
                        if test {
                            if a.protocol == Protocol::Ssh {
                                #[cfg(windows)]
                                self.ssh.open(&a.id, None, true);
                            } else {
                                self.active = Some(a.id.clone());
                                self.browse(&a.id, a.root.clone());
                            }
                            self.manager = false;
                        }
                    } else {
                        self.accounts = before;
                        #[cfg(windows)]
                        {
                            (self.work.book.ssh_groups, self.work.book.ftp_groups) = old_groups;
                        }
                    }
                }
            }
            if cancel(ui) {
                keep = false;
            }
        });
        if keep {
            self.draft = Some(a);
        }
        #[cfg(windows)]
        if !keep {
            self.ssh.draft_group = None;
            self.draft_ftp_group = None;
        }
    }
    fn profiles(&mut self, ui: &mut egui::Ui, open: &[String]) {
        if let Some(error) = &self.store_error {
            ui.label(error);
            return;
        }
        if let Some(edit) = self.text_edit.take() {
            self.text_page(ui, open, edit);
            return;
        }
        if let Some(id) = self.remove.clone() {
            if let Some(account) = self.get(&id) {
                card(ui, |ui| identity(ui, account));
            }
            actions(ui, |ui| {
                if crate::ui_style::fluent::default_primary(
                    ui,
                    tr!("Confirm removal", "Kaldırmayı onayla"),
                    true,
                    true,
                ) {
                    if self.busy(&id) || open.contains(&id) {
                        self.message = tr!(
                            "Close files and transfers first",
                            "Önce dosyaları ve aktarımları kapatın"
                        )
                        .into();
                    } else if let Some(index) = self.accounts.iter().position(|a| a.id == id) {
                        let removed = self.accounts.remove(index);
                        #[cfg(windows)]
                        let previous = (
                            self.work.book.ssh_groups.clone(),
                            self.work.book.ftp_groups.clone(),
                        );
                        #[cfg(windows)]
                        self.work.book.ftp_groups.assign(&id, "");
                        #[cfg(windows)]
                        self.work.book.ssh_groups.assign(&id, "");
                        if self.save() {
                            self.views.remove(&id);
                            self.selected.retain(|s| s != &id);
                            self.failed = None;
                            if self.active.as_ref() == Some(&id) {
                                self.active = None;
                            }
                            self.remove = None;
                        } else {
                            self.accounts.insert(index, removed);
                            #[cfg(windows)]
                            {
                                (self.work.book.ssh_groups, self.work.book.ftp_groups) = previous;
                            }
                        }
                    }
                }
                if cancel(ui) {
                    self.remove = None;
                }
            });
            return;
        }
        if let Some(a) = self.draft.take() {
            let locked = open.contains(&a.id) || self.busy(&a.id);
            self.account_form(ui, a, locked);
            return;
        }
        if !self.imports.is_empty() {
            ui.strong(tr!("Import", "İçe aktar"));
            let mut next = None;
            for (i, a) in self.imports.iter().enumerate() {
                card(ui, |ui| {
                    identity(ui, a);
                    if a.protocol == Protocol::Ftp {
                        warning(ui);
                    }
                    actions(ui, |ui| {
                        if primary(ui, tr!("Add copy", "Kopya ekle"), true, false) {
                            next = Some((i, true));
                        }
                        if ui.button(tr!("Skip", "Atla")).clicked() {
                            next = Some((i, false));
                        }
                    });
                });
            }
            if let Some((i, add)) = next {
                if add {
                    self.accounts.push(self.imports[i].clone());
                    if !self.save() {
                        self.accounts.pop();
                        return;
                    }
                }
                self.imports.remove(i);
            }
            if cancel(ui) {
                self.imports.clear();
            }
            return;
        }
        if self.archive {
            self.archive_page(ui);
            return;
        }
        self.account_tabs(ui);
        let scope = self.manager_scope;
        #[cfg(windows)]
        if scope == Scope::Database {
            self.database_accounts(ui);
            return;
        }
        #[cfg(windows)]
        if let Scope::Desktop(k) = scope {
            self.desktop_accounts(ui, k);
            return;
        }
        ui.horizontal_wrapped(|ui| {
            if primary(ui, tr!("New connection", "Yeni bağlantı"), true, false) {
                let mut a = Account::new();
                if scope == Scope::Ssh {
                    a.protocol = Protocol::Ssh;
                    a.port = 22;
                }
                self.draft = Some(a);
                self.message.clear();
            }
            if ui
                .button(tr!("Import / Export", "İçe aktar / Dışa aktar"))
                .clicked()
            {
                self.archive = true;
                self.message.clear();
            }
            if ui
                .button(tr!("Edit as text", "Metin olarak düzenle"))
                .clicked()
            {
                self.open_text_scope(scope);
            }
        });
        let count = self.accounts.iter().filter(|a| scope.accepts(a)).count();
        if count == 0 {
            card(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(18.);
                    dialog::illustration(ui);
                    ui.label(
                        egui::RichText::new(tr!("No connections yet", "Henüz bağlantı yok"))
                            .size(17.)
                            .strong(),
                    );
                    ui.weak(tr!(
                        "Add a server or import a backup.",
                        "Bir sunucu ekleyin veya yedeğinizi içe aktarın."
                    ));
                    ui.add_space(18.);
                });
            });
            return;
        }
        let mut save = false;
        input(ui, &mut self.filter, false, tr!("Search", "Ara"));
        ui.horizontal_wrapped(|ui| {
            badge(
                ui,
                &format!(
                    "{} / {}",
                    self.accounts
                        .iter()
                        .filter(|a| a.visible && scope.accepts(a))
                        .count(),
                    count
                ),
                Mark::Server,
            );
            for (visible, label) in [
                (true, tr!("Show all", "Tümünü göster")),
                (false, tr!("Hide all", "Tümünü gizle")),
            ] {
                if ui.small_button(label).clicked() {
                    for a in self.accounts.iter_mut().filter(|a| scope.accepts(a)) {
                        a.visible = visible;
                    }
                    save = true;
                }
            }
        });
        let mut movement = None;
        let mut connect = None;
        let filter = self.filter.to_lowercase();
        let mut found = false;
        let mut previous = None;
        for (i, a) in self.accounts.iter_mut().enumerate() {
            if !scope.accepts(a) {
                continue;
            }
            if !a.name.to_lowercase().contains(&filter) && !a.host.to_lowercase().contains(&filter)
            {
                continue;
            }
            found = true;
            ui.push_id(egui::Id::new(&a.id), |ui| {
                card(ui, |ui| {
                    let mut visible = a.visible;
                    let mut details = |ui: &mut egui::Ui| {
                        if dialog::account_details(ui, a, true) {
                            self.rename_account = Some(super::rename::Prompt::new(&a.id, &a.name));
                        }
                    };
                    let mut controls = |ui: &mut egui::Ui| {
                        ui.with_layout(egui::Layout::top_down(egui::Align::Max), |ui| {
                            ui.horizontal_wrapped(|ui| {
                                let more =
                                    ui.button("•••").on_hover_text(tr!("Settings", "Ayarlar"));
                                crate::menu::popup_menu(&more).show(|ui| {
                                    use crate::menu::{Mark as MenuMark, plain_row};
                                    if let Some(prior) = previous
                                        && plain_row(
                                            ui,
                                            tr!("Move up", "Yukarı taşı"),
                                            MenuMark::Action(crate::menu::Symbol::Move),
                                        )
                                    {
                                        movement = Some((i, prior));
                                        ui.close();
                                    }
                                    if plain_row(
                                        ui,
                                        tr!("Duplicate", "Çoğalt"),
                                        MenuMark::Action(crate::menu::Symbol::Duplicate),
                                    ) {
                                        let mut copy = a.clone();
                                        copy.id = vault::unique();
                                        copy.secret.clear();
                                        copy.remember = false;
                                        copy.startup = false;
                                        copy.name.push_str(" (2)");
                                        self.draft = Some(copy);
                                        self.message.clear();
                                        ui.close();
                                    }
                                    crate::menu::separator(ui);
                                    if plain_row(
                                        ui,
                                        tr!("Remove", "Kaldır"),
                                        MenuMark::Action(crate::menu::Symbol::Delete),
                                    ) {
                                        self.remove = Some(a.id.clone());
                                        ui.close();
                                    }
                                });
                                if ui.button(tr!("Edit", "Düzenle")).clicked() {
                                    self.draft = Some(a.clone());
                                    self.message.clear();
                                }
                                if ui.button(tr!("Connect", "Bağlan")).clicked() {
                                    connect = Some(a.id.clone());
                                }
                            });
                            save |= dialog::switch(
                                ui,
                                &mut visible,
                                tr!("Show in sidebar", "Sol panelde göster"),
                            );
                        });
                    };
                    if ui.available_width() >= 490. {
                        ui.columns(2, |cols| {
                            details(&mut cols[0]);
                            controls(&mut cols[1]);
                        });
                    } else {
                        details(ui);
                        ui.vertical(controls);
                    }
                    a.visible = visible;
                });
            });
            previous = Some(i);
        }
        if !found {
            ui.weak(tr!("No results", "Sonuç yok"));
        }
        if let Some(id) = connect {
            if let Some(a) = self.accounts.iter_mut().find(|a| a.id == id) {
                a.visible = true;
                save = true;
            }
            if self.get(&id).is_some_and(|a| a.protocol == Protocol::Ssh) {
                #[cfg(windows)]
                self.ssh.open(&id, None, true);
            } else {
                self.active = Some(id.clone());
                if let Some(a) = self.get(&id) {
                    let dir = self
                        .views
                        .get(&id)
                        .map_or_else(|| a.root.clone(), |v| v.dir.clone());
                    self.browse(&id, dir);
                }
            }
            self.manager = false;
        }
        if let Some((i, prior)) = movement {
            self.accounts.swap(i, prior);
            save = true;
        }
        if save {
            self.save();
            if self
                .active
                .as_ref()
                .is_some_and(|id| self.get(id).is_none_or(|a| !a.visible))
            {
                self.active = None;
            }
        }
    }
    fn read_import(&mut self, path: std::path::PathBuf, legacy: bool) {
        match vault::import(&path, legacy.then_some(self.legacy_pass.as_str())) {
            Ok(vault::Import::Accounts(items)) => {
                self.imports = items;
                self.legacy = None;
                self.legacy_pass = zeroize::Zeroizing::default();
                self.message.clear();
            }
            Ok(vault::Import::Legacy) => {
                self.legacy = Some(path);
                self.message.clear();
            }
            Err(e) => self.message = e,
        }
    }
    fn archive_page(&mut self, ui: &mut egui::Ui) {
        if let Some(path) = self.legacy.clone() {
            card(ui, |ui| {
                field(
                    ui,
                    tr!(
                        "Old encrypted file password",
                        "Eski şifreli dosyanın parolası"
                    ),
                    &mut self.legacy_pass,
                    true,
                    "",
                );
            });
            actions(ui, |ui| {
                if primary(
                    ui,
                    tr!("Import", "İçe aktar"),
                    !self.legacy_pass.is_empty(),
                    false,
                ) {
                    self.read_import(path, true);
                }
                if cancel(ui) {
                    self.legacy = None;
                    self.legacy_pass = zeroize::Zeroizing::default();
                    self.message.clear();
                }
            });
            return;
        }
        if !self.accounts.is_empty() {
            card(ui, |ui| {
                caption(ui, tr!("Export selected", "Seçilenleri dışa aktar"));
                for a in &self.accounts {
                    let mut checked = self.selected.contains(&a.id);
                    ui.push_id(&a.id, |ui| {
                        if ui
                            .check(&mut checked, &a.name)
                            .on_hover_text(&a.host)
                            .changed()
                        {
                            self.selected.retain(|id| id != &a.id);
                            if checked {
                                self.selected.push(a.id.clone());
                            }
                        }
                    });
                }
            });
        }
        if !self.accounts.is_empty() {
            card(ui, |ui| {
                dialog::switch(
                    ui,
                    &mut self.include,
                    tr!("Include saved passwords", "Kayıtlı parolaları dahil et"),
                );
                if self.include {
                    ui.colored_label(
                        ui.visuals().error_fg_color,
                        tr!(
                            "Anyone with this file can read the passwords.",
                            "Bu dosyayı alan herkes parolaları okuyabilir."
                        ),
                    );
                } else {
                    ui.weak(tr!(
                        "Unencrypted file. Passwords excluded.",
                        "Dosya şifresizdir. Parolalar dahil edilmez."
                    ));
                }
            });
        }
        actions(ui, |ui| {
            let export = if self.selected.is_empty() {
                tr!("Export all", "Tümünü dışa aktar")
            } else {
                tr!("Export selected", "Seçilenleri dışa aktar")
            };
            if !self.accounts.is_empty()
                && primary(ui, export, true, self.include)
                && let Some(path) = rfd::FileDialog::new()
                    .set_file_name("Notepad.npvault")
                    .save_file()
            {
                let accounts = self
                    .accounts
                    .iter()
                    .filter(|a| self.selected.is_empty() || self.selected.contains(&a.id))
                    .cloned()
                    .collect::<Vec<_>>();
                self.message = match vault::export(&path, &accounts, self.include) {
                    Ok(()) => "✓".into(),
                    Err(e) => e,
                };
                self.include = false;
            }
            if ui.button(tr!("Import", "İçe aktar")).clicked()
                && let Some(path) = rfd::FileDialog::new()
                    .add_filter("Notepad.", &["npvault"])
                    .pick_file()
            {
                self.read_import(path, false);
            }
        });
    }
}
fn warning(ui: &mut egui::Ui) {
    ui.colored_label(
        ui.visuals().warn_fg_color,
        tr!(
            "FTP sends passwords and files without encryption",
            "FTP parola ve dosyaları şifrelemeden gönderir"
        ),
    );
}
impl RustdownApp {
    pub(crate) fn remote_menu(&mut self, ui: &mut egui::Ui) {
        self.link_menu(ui);
        if crate::menu::Symbol::Add.row(ui, tr!("New connection", "Yeni bağlantı")) {
            self.remote.message.clear();
            self.remote.manager = true;
            self.remote.draft = Some(Account::new());
            ui.close();
        }
        if crate::menu::Symbol::Settings.row(ui, tr!("Manage accounts", "Hesapları yönet")) {
            self.remote.manage_accounts(Scope::Files);
            ui.close();
        }
        if crate::menu::Symbol::Move.row(ui, tr!("Import / Export", "İçe aktar / Dışa aktar")) {
            self.remote.manager = true;
            self.remote.message.clear();
            self.remote.archive = true;
            self.remote.draft = None;
            ui.close();
        }
        if crate::menu::Symbol::Edit.row(ui, tr!("Edit as text", "Metin olarak düzenle")) {
            self.remote.open_text();
            ui.close();
        }
        crate::menu::separator(ui);
        let mut changed = false;
        let mut open = None;
        egui::ScrollArea::vertical()
            .max_height((ui.ctx().content_rect().height() - 260.).clamp(80., 420.))
            .show(ui, |ui| {
                for a in self
                    .remote
                    .accounts
                    .iter_mut()
                    .filter(|a| a.protocol != Protocol::Ssh)
                {
                    ui.horizontal(|ui| {
                        changed |= ui
                            .check(&mut a.visible, &a.name)
                            .on_hover_text(tr!("Show in sidebar", "Sol panelde göster"))
                            .changed();
                        if ui
                            .button(a.protocol.label())
                            .on_hover_text(tr!("Connect", "Bağlan"))
                            .clicked()
                        {
                            a.visible = true;
                            changed = true;
                            open = Some(a.id.clone());
                            ui.close();
                        }
                    });
                }
            });
        if changed {
            self.remote.save();
            if self
                .remote
                .active
                .as_ref()
                .is_some_and(|id| self.remote.get(id).is_none_or(|a| !a.visible))
            {
                self.remote.active = None;
                self.hide_remote_sidebar();
            }
        }
        if let Some(id) = open {
            self.remote.active = None;
            self.remote.open_panel(id);
            self.show_remote_sidebar();
        }
        if let Some(id) = self.remote.active.clone()
            && ui.button(tr!("Disconnect", "Bağlantıyı kes")).clicked()
        {
            self.remote.disconnect(&id);
            self.hide_remote_sidebar();
            ui.close();
        }
        #[cfg(windows)]
        if let Some(file) = self.tab().remote.as_ref().and_then(|o| o.recovery.as_ref())
            && self.tab().text_editor()
            && !self.tab().doc.dirty
            && file.is_file()
            && ui
                .button(tr!(
                    "Recover unsent changes",
                    "Gönderilmemiş değişiklikleri kurtar"
                ))
                .clicked()
        {
            match super::recovery::read(file) {
                Ok((codec, text)) => {
                    let tab = self.tab_mut();
                    tab.doc.text = std::sync::Arc::new(text);
                    tab.encoding = codec;
                    tab.bump_edit_seq();
                    tab.note_text_changed(false);
                    tab.doc.dirty = true;
                }
                Err(e) => self.remote.message = e,
            }
            ui.close();
        }
        self.server_save_item(ui);
        if self.tab().remote.is_some()
            && ui
                .button(tr!("Save local copy", "Yerel kopya kaydet"))
                .clicked()
        {
            self.local_copy();
            ui.close();
        }
    }
    fn local_copy(&mut self) {
        let tab = self.tab();
        let Some(o) = &tab.remote else {
            return;
        };
        if let Some(path) = rfd::FileDialog::new()
            .set_file_name(o.path.rsplit('/').next().unwrap_or("file.txt"))
            .save_file()
        {
            let result = if tab.text_editor() {
                crate::disk::io::atomic_write_text(&path, &tab.doc.text, tab.encoding).map_err(err)
            } else {
                tab.doc.path.as_ref().map_or_else(
                    || Err("path".to_owned()),
                    |p| std::fs::copy(p, path).map(|_| ()).map_err(err),
                )
            };
            if let Err(e) = result {
                self.remote.message = e;
            }
        }
    }
    pub(crate) fn remote_status(&mut self, ctx: &egui::Context) {
        let r = &mut self.remote;
        if let Some(o) = &self.tabs[self.active].remote {
            egui::TopBottomPanel::bottom("remote_origin").show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if let Some(a) = r.get(&o.account) {
                        ui.strong(a.protocol.label());
                    }
                    ui.label(format!("{} · {}", o.label, o.path));
                    if self.tabs[self.active].doc.dirty {
                        ui.strong(tr!("Not uploaded", "Gönderilmedi"));
                    }
                });
            });
        }
        r.drop_target = None;
        self.transfer_panel(ctx);
    }
    pub(crate) fn remote_dialogs(&mut self, ctx: &egui::Context) {
        #[cfg(windows)]
        if let Some(tab) = self.remote.work.organizer.reveal.take() {
            match tab {
                crate::explorer::SidebarTab::Ftp => self.show_remote_sidebar(),
                crate::explorer::SidebarTab::Page(page) => self.show_sidebar_page(page),
            }
        }
        if self.remote.desktop.modal() {
            if let Some(req) = self.remote.desktop.dialog(ctx) {
                self.manage(ctx, req);
            }
            return;
        }
        let r = &mut self.remote;
        if r.conflict_dialog(ctx) {
            return;
        }
        #[cfg(windows)]
        if r.directory_actions(ctx) {
            return;
        }
        #[cfg(windows)]
        if r.ftp_panel.modal() {
            if let Some(groups) =
                r.ftp_panel
                    .finish(ctx, &r.work.book.ftp_groups, crate::groups::Kind::Ftp)
            {
                let previous = std::mem::replace(&mut r.work.book.ftp_groups, groups);
                if !r.save() {
                    r.work.book.ftp_groups = previous;
                    r.ftp_panel.selected.clear();
                    let message = r.message.clone();
                    self.notify(ctx, &message);
                }
            }
            return;
        }
        if r.rename_account.is_some() {
            if let Some((id, name)) = super::rename::Prompt::show(ctx, &mut r.rename_account)
                && let Some(index) = r.accounts.iter().position(|a| a.id == id)
            {
                let old = std::mem::replace(&mut r.accounts[index].name, name.clone());
                if !cfg!(test) && !r.save() {
                    r.accounts[index].name = old;
                } else {
                    #[cfg(windows)]
                    r.ssh.update_titles(&r.accounts[index]);
                    for tab in &mut self.tabs {
                        if let Some(origin) = &mut tab.remote
                            && origin.account == id
                        {
                            origin.label.clone_from(&name);
                        }
                    }
                }
            }
            return;
        }
        if !r.dialog_open() {
            r.show_comparison(ctx);
        }
        if r.manager {
            let open = self
                .tabs
                .iter()
                .filter_map(|t| t.remote.as_ref().map(|o| o.account.clone()))
                .collect::<Vec<_>>();
            #[cfg(windows)]
            let open = r.ssh.with_running(open);
            let (id, title, mark) = if r.remove.is_some() {
                ("remove_account", tr!("Remove", "Kaldır"), Mark::Remove)
            } else if let Some(a) = &r.draft {
                if r.get(&a.id).is_some() {
                    (
                        "edit_account",
                        tr!("Edit connection", "Bağlantıyı düzenle"),
                        Mark::Server,
                    )
                } else {
                    (
                        "new_account",
                        tr!("New connection", "Yeni bağlantı"),
                        Mark::Server,
                    )
                }
            } else if r.text_edit.is_some() {
                (
                    "text_accounts",
                    tr!("Edit as text", "Metin olarak düzenle"),
                    Mark::File,
                )
            } else if r.archive {
                (
                    "transfer_accounts",
                    tr!("Import / Export", "İçe aktar / Dışa aktar"),
                    Mark::Transfer,
                )
            } else {
                (
                    "remote_accounts",
                    tr!("Manage accounts", "Hesapları yönet"),
                    Mark::Server,
                )
            };
            let width = if r.text_edit.is_some() { 690. } else { 550. };
            let closed = sheet(ctx, id, title, mark, width, |ui| {
                r.profiles(ui, &open);
                if !r.message.is_empty() {
                    ui.label(egui::RichText::new(&r.message).strong());
                }
            });
            if closed || !r.manager {
                r.manager = false;
                r.manager_scope = Scope::Files;
                r.draft = None;
                r.remove = None;
                r.archive = false;
                r.close_text(ctx);
                r.imports.clear();
                r.legacy = None;
                r.legacy_pass = zeroize::Zeroizing::default();
                r.selected.clear();
                r.include = false;
                r.filter.clear();
            }
            if !r.manager && r.active.is_some() && !r.queue.is_empty() {
                self.show_remote_sidebar();
            }
            return;
        }
        if let Some(target) = r.save_as.take() {
            self.server_save_dialog(ctx, target);
            return;
        }
        if r.failure_notice.is_some() {
            self.failure_dialog(ctx);
            return;
        }
        if let Some((id, path, mode)) = r.rename.take() {
            let mut keep = true;
            let title = match mode {
                NameMode::Rename => tr!("Rename", "Yeniden adlandır"),
                NameMode::Create => tr!("Create", "Oluştur"),
                NameMode::File => tr!("New file", "Yeni dosya"),
                NameMode::Folder => tr!("New folder", "Yeni klasör"),
            };
            let mut submit = false;
            let closed = sheet(ctx, "ftp_name", title, Mark::File, 442., |ui| {
                card(ui, |ui| {
                    crate::dialog::location(ui, &path);
                    caption(
                        ui,
                        match mode {
                            NameMode::Folder => tr!("Folder name", "Klasör adı"),
                            NameMode::Rename => tr!("New name", "Yeni ad"),
                            NameMode::File | NameMode::Create => tr!("File name", "Dosya adı"),
                        },
                    );
                    submit = crate::explorer_ui::name_input(
                        ui,
                        &mut r.new_name,
                        std::mem::take(&mut r.focus_name),
                    );
                });
                actions(ui, |ui| {
                    let valid = safe_name(&r.new_name);
                    let label = match mode {
                        NameMode::Folder => tr!("Create", "Oluştur"),
                        NameMode::Rename => title,
                        NameMode::File | NameMode::Create => tr!("Save", "Kaydet"),
                    };
                    if primary(ui, label, valid, false) || (submit && valid) {
                        match mode {
                            NameMode::Rename => r.enqueue(
                                &id,
                                path.clone(),
                                Action::Rename(join(super::parent_dir(&path), &r.new_name)),
                            ),
                            NameMode::Folder => {
                                r.enqueue(&id, join(&path, &r.new_name), Action::Mkdir);
                            }
                            NameMode::File | NameMode::Create => {
                                r.enqueue(&id, join(&path, &r.new_name), Action::New);
                            }
                        }
                        keep = false;
                    }
                    if mode == NameMode::Create
                        && ui
                            .add_enabled(valid, egui::Button::new(tr!("New folder", "Yeni klasör")))
                            .clicked()
                    {
                        r.enqueue(&id, join(&path, &r.new_name), Action::Mkdir);
                        keep = false;
                    }
                    if cancel(ui) {
                        keep = false;
                    }
                });
            });
            keep &= !closed;
            if keep {
                r.rename = Some((id, path, mode));
            }
            return;
        }
        if let Some((job, pin)) = r.trust.take() {
            let mut keep = true;
            let closed = sheet(
                ctx,
                "ssh_fingerprint",
                tr!("Verify SSH host key", "SSH sunucu anahtarını doğrula"),
                Mark::Key,
                470.,
                |ui| {
                    card(ui, |ui| {
                        if let Some(a) = r.get(&job.account) {
                            identity(ui, a);
                        }
                        ui.separator();
                        detail(ui, &pin);
                        if ui.small_button(tr!("Copy", "Kopyala")).clicked() {
                            ctx.copy_text(pin.clone());
                        }
                    });
                    actions(ui, |ui| {
                        if primary(ui, tr!("Trust and connect", "Güven ve bağlan"), true, false) {
                            if let Some(a) = r.accounts.iter_mut().find(|a| a.id == job.account) {
                                a.pinned.clone_from(&pin);
                            }
                            if r.save() {
                                r.start(ctx, job.clone());
                                keep = false;
                            } else if let Some(a) =
                                r.accounts.iter_mut().find(|a| a.id == job.account)
                            {
                                a.pinned.clear();
                            }
                        }
                        if cancel(ui) {
                            r.disconnect(&job.account);
                            keep = false;
                        }
                    });
                },
            );
            if closed {
                r.disconnect(&job.account);
            }
            keep &= !closed;
            if keep {
                r.trust = Some((job, pin));
            }
            return;
        }
        if let Some(j) = r.login.take() {
            let mut keep = true;
            let closed = sheet(
                ctx,
                "remote_password",
                tr!("Connect", "Bağlan"),
                Mark::Key,
                406.,
                |ui| {
                    if let Some(a) = r.accounts.iter().find(|a| a.id == j.account) {
                        card(ui, |ui| {
                            identity(ui, a);
                            if a.protocol == Protocol::Ftp {
                                warning(ui);
                            }
                            field(ui, tr!("Password", "Parola"), &mut r.login_secret, true, "");
                            dialog::switch(
                                ui,
                                &mut r.remember_login,
                                tr!("Remember password", "Parolayı hatırla"),
                            );
                        });
                    }
                    actions(ui, |ui| {
                        if primary(
                            ui,
                            tr!("Connect", "Bağlan"),
                            !r.login_secret.is_empty(),
                            false,
                        ) && let Some(account) =
                            r.accounts.iter_mut().find(|a| a.id == j.account)
                        {
                            account.secret.clone_from(&r.login_secret);
                            account.remember = r.remember_login;
                            if r.remember_login {
                                r.save();
                            }
                            r.start(ctx, j.clone());
                            keep = false;
                        }
                        if cancel(ui) {
                            r.disconnect(&j.account);
                            keep = false;
                        }
                    });
                },
            );
            if closed {
                r.disconnect(&j.account);
            }
            keep &= !closed;
            if keep {
                r.login = Some(j);
            } else {
                r.login_secret = zeroize::Zeroizing::default();
            }
            return;
        }
        if let Some(mut j) = r.confirm.take() {
            let mut keep = true;
            let (title, mark) = match &j.action {
                Action::Delete(_) => (tr!("Delete", "Sil"), Mark::Remove),
                Action::Rename(_) => (tr!("Rename", "Yeniden adlandır"), Mark::File),
                Action::Move(_)
                | Action::Copy(_)
                | Action::Take(_)
                | Action::SendMove(_)
                | Action::Bridge(_) => (j.action.label(), Mark::Transfer),
                Action::Mkdir => (tr!("New folder", "Yeni klasör"), Mark::File),
                Action::New => (tr!("New file", "Yeni dosya"), Mark::File),
                _ => (tr!("Upload", "Yükle"), Mark::Transfer),
            };
            let blocked = self.tabs.iter().any(|tab| match &j.action {
                Action::Take(path) | Action::SendMove(path) => {
                    tab.doc.path.as_ref() == Some(path)
                        || tab
                            .remote
                            .as_ref()
                            .is_some_and(|o| j.affected_suffix(o).is_some())
                }
                _ => false,
            }) || matches!(
                j.action,
                Action::Delete(_) | Action::Rename(_) | Action::Move(_)
            ) && self.tabs.iter().any(|tab| {
                tab.remote
                    .as_ref()
                    .is_some_and(|o| j.affected_suffix(o).is_some())
                    && (matches!(j.action, Action::Delete(_)) || tab.doc.dirty || r.writing(tab.id))
            });
            let closed = sheet(ctx, "remote_confirm", title, mark, 480., |ui| {
                card(ui, |ui| {
                    if let Some(a) = r.get(&j.account) {
                        identity(ui, a);
                    }
                    ui.separator();
                    if matches!(j.action, Action::Upload(_)) {
                        input(ui, &mut j.path, false, "/");
                    } else {
                        detail(ui, &j.path);
                    }
                });
                let label = match &j.action {
                    Action::Delete(true) => {
                        ui.colored_label(ui.visuals().warn_fg_color,tr!("All files, hidden files and subfolders will be permanently deleted.","Tüm dosyalar, gizli dosyalar ve alt klasörler kalıcı olarak silinecek."));
                        tr!("Delete folder and contents", "Klasörü ve içeriğini sil")
                    }
                    Action::Delete(false) => tr!("Delete", "Sil"),
                    Action::Take(p) | Action::SendMove(p) => {
                        detail(ui, &p.display().to_string());
                        ui.colored_label(ui.visuals().warn_fg_color,if matches!(j.action,Action::Take(_)){
                            tr!("After SHA-256 verification the server file will be deleted permanently.","SHA-256 doğrulamasından sonra sunucudaki dosya kalıcı olarak silinecek.")
                        }else{
                            tr!("After SHA-256 verification the local file will be removed.","SHA-256 doğrulamasından sonra yerel dosya kaldırılacak.")
                        });
                        j.action.label()
                    }
                    Action::Bridge(item) => {
                        if let Some(source) = r.get(&item.account) {
                            detail(ui, &format!("{} · {}", source.name, item.path));
                        }
                        ui.weak(tr!(
                            "A temporary local copy is removed afterwards. The source is kept.",
                            "Geçici yerel kopya işlem sonunda kaldırılır. Kaynak korunur."
                        ));
                        j.action.label()
                    }
                    Action::UploadMany(files) => {
                        ui.label(format!(
                            "{} · {}",
                            tr!("Upload files", "Dosya yükle"),
                            files.len()
                        ));
                        egui::ScrollArea::vertical()
                            .id_salt("upload_list")
                            .max_height(145.)
                            .show(ui, |ui| {
                                for path in files.iter() {
                                    ui.label(path.display().to_string());
                                }
                            });
                        ui.small(tr!(
                            "Sensitive files inside folders are excluded.",
                            "Klasörlerin içindeki hassas dosyalar hariç tutulur."
                        ));
                        tr!("Upload", "Yükle")
                    }
                    Action::Rename(to) | Action::Copy(to) | Action::Move(to) => {
                        ui.label(format!("→ {to}"));
                        j.action.label()
                    }
                    Action::Mkdir => tr!("New folder", "Yeni klasör"),
                    Action::New => tr!("New file", "Yeni dosya"),
                    Action::Upload(p) => {
                        ui.label(p.display().to_string());
                        tr!("Upload", "Yükle")
                    }
                    _ => tr!("Upload", "Yükle"),
                };
                if blocked {
                    ui.colored_label(
                        ui.visuals().warn_fg_color,
                        tr!(
                            "Close files and transfers first",
                            "Önce dosyaları ve aktarımları kapatın"
                        ),
                    );
                }
                actions(ui, |ui| {
                    if crate::ui_style::fluent::default_primary(
                        ui,
                        label,
                        !blocked
                            && valid_path(&j.path)
                            && (!j.path.ends_with('/')
                                || matches!(j.action, Action::UploadMany(_))),
                        mark == Mark::Remove,
                    ) {
                        r.start(ctx, j.clone());
                        keep = false;
                    }
                    if cancel(ui) {
                        keep = false;
                    }
                });
            });
            // No network work has started. Dismissing a confirmation must
            // leave the connection, folder tree and other accounts intact.
            keep &= !closed;
            if keep {
                r.confirm = Some(j);
            }
        }
    }
}
impl Remote {
    fn conflict_dialog(&self, ctx: &egui::Context) -> bool {
        if let Some(run) = &self.running
            && conflict_sheet(ctx, &run.progress, self.get(&run.job.account))
        {
            return true;
        }
        false
    }

    pub(super) fn disconnect(&mut self, id: &str) {
        self.hold_links(Some(id));
        if self.peer.as_deref() == Some(id) {
            self.peer = None;
        }
        if self.views.contains_key(id) {
            self.desktop.places = self.locations();
        }
        self.comparison = None;
        if self.parked_account.as_deref() == Some(id) {
            self.parked_account = None;
        }
        if self.active.as_deref() == Some(id) {
            self.active = None;
        }
        if self.failed.as_ref().is_some_and(|j| j.account == id) {
            self.failed = None;
            self.failure_notice = None;
        }
        if self.login.as_ref().is_some_and(|j| j.account == id) {
            self.login = None;
            self.login_secret = zeroize::Zeroizing::default();
        }
        if self.confirm.as_ref().is_some_and(|j| j.account == id) {
            self.confirm = None;
        }
        if self.trust.as_ref().is_some_and(|(j, _)| j.account == id) {
            self.trust = None;
        }
        self.drop_target = None;
        self.views.remove(id);
        self.cancel_queue(Some(id));
        if let Some(run) = &self.running
            && run.job.account == id
        {
            self.cancel_current();
        }
        if let Some(a) = self.accounts.iter_mut().find(|a| a.id == id && !a.remember) {
            a.secret.clear();
        }
    }
}
