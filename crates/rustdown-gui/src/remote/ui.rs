use super::{
    Account, Action, Ordering, Protocol, Remote, RustdownApp, err, join, local_name, safe_name,
    valid_path, vault, vault_path,
};
use eframe::egui;
fn field(ui: &mut egui::Ui, label: &str, value: &mut String, secret: bool) {
    ui.label(label);
    ui.add(
        egui::TextEdit::singleline(value)
            .password(secret)
            .desired_width(255.0),
    );
    ui.end_row();
}
fn cancel(ui: &mut egui::Ui) -> bool {
    ui.button(tr!("Cancel", "İptal")).clicked()
}
impl Remote {
    pub(crate) const fn dialog_open(&self) -> bool {
        self.manager
            || self.save_as.is_some()
            || self.confirm.is_some()
            || self.login.is_some()
            || self.trust.is_some()
            || self.rename.is_some()
    }
    pub(crate) fn panel_header(&self, ui: &mut egui::Ui) {
        if let Some(a) = self.active.as_deref().and_then(|id| self.get(id)) {
            ui.strong(&a.name);
            ui.weak(a.protocol.label());
            if a.live {
                ui.colored_label(ui.visuals().warn_fg_color, tr!("Live", "Canlı"));
            }
            if a.readonly {
                ui.label("🔒");
            }
        }
    }
    pub(crate) fn panel(&mut self, ui: &mut egui::Ui) {
        let Some(id) = self.active.clone() else {
            return;
        };
        let Some(a) = self.get(&id) else {
            return;
        };
        let readonly = a.readonly;
        let pair = if a.local.is_empty() {
            None
        } else {
            Some(std::path::PathBuf::from(&a.local))
        };
        let root = a.root.clone();
        let dir = self
            .views
            .get(&id)
            .map_or_else(|| a.root.clone(), |v| v.dir.clone());
        let mut target = dir.clone();
        let mut todo = None;
        ui.horizontal_wrapped(|ui| {
            if ui.button("↑").clicked() {
                todo = Some((
                    dir.trim_end_matches('/')
                        .rsplit_once('/')
                        .map_or(
                            "/",
                            |(parent, _)| if parent.is_empty() { "/" } else { parent },
                        )
                        .to_string(),
                    Action::List,
                ));
            }
            if ui
                .button("↻")
                .on_hover_text(tr!("Refresh", "Yenile"))
                .clicked()
            {
                todo = Some((dir.clone(), Action::List));
            }
            if ui.button("⚙").clicked() {
                self.manager = true;
            }
            if !readonly {
                if ui.button("＋").clicked() {
                    self.new_name.clear();
                    self.rename = Some((id.clone(), dir.clone()));
                }
                if ui.button(tr!("Upload", "Yükle")).clicked()
                    && let Some(files) = rfd::FileDialog::new().pick_files()
                {
                    for file in files {
                        if let Ok(name) = local_name(&file) {
                            self.enqueue(&id, join(&dir, name), Action::Upload(file));
                        }
                    }
                }
                if ui.button("↑ 📁").clicked()
                    && let Some(folder) = rfd::FileDialog::new().pick_folder()
                    && let Ok(name) = local_name(&folder)
                {
                    self.enqueue(&id, join(&dir, name), Action::Upload(folder));
                }
            }
        });
        ui.label(egui::RichText::new(&dir).monospace().small())
            .context_menu(|ui| {
                if ui.button(tr!("Copy", "Kopyala")).clicked() {
                    ui.ctx().copy_text(dir.clone());
                    ui.close();
                }
            });
        if let Some(v) = self.views.get_mut(&id) {
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut v.filter)
                        .hint_text(tr!("Search", "Ara"))
                        .desired_width((ui.available_width() - 45.0).max(40.0)),
                );
                ui.checkbox(&mut v.hidden, ".*");
            });
            ui.separator();
            let filter = v.filter.to_lowercase();
            egui::ScrollArea::vertical().id_salt(&id).show(ui, |ui| {
                for e in &v.rows {
                    if (!v.hidden && e.name.starts_with('.'))
                        || !e.name.to_lowercase().contains(&filter)
                    {
                        continue;
                    }
                    let path = join(&dir, &e.name);
                    let icon = if e.dir { "📁" } else { "▤" };
                    let response = ui.add_sized(
                        [ui.available_width(), 25.0],
                        egui::Button::selectable(
                            v.selected == e.name,
                            format!("{icon}  {}", e.name),
                        )
                        .truncate()
                        .sense(egui::Sense::click_and_drag()),
                    );
                    if response.clicked() {
                        v.selected.clone_from(&e.name);
                    }
                    if !e.dir && response.drag_started() {
                        response.dnd_set_drag_payload((id.clone(), path.clone()));
                    }
                    if response.double_clicked()
                        || (response.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                    {
                        todo = Some((
                            path.clone(),
                            if e.dir { Action::List } else { Action::Open },
                        ));
                    }
                    if e.dir
                        && self.drag_pos.map_or_else(
                            || response.hovered(),
                            |pos| response.rect.intersect(ui.clip_rect()).contains(pos),
                        )
                    {
                        if ui.input(|i| !i.raw.hovered_files.is_empty()) {
                            ui.painter().rect_stroke(
                                response.rect,
                                3.0,
                                ui.visuals().selection.stroke,
                                egui::StrokeKind::Inside,
                            );
                        }
                        target.clone_from(&path);
                    }
                    if !e.dir {
                        response
                            .clone()
                            .on_hover_text(format!("{} · {} B", e.name, e.size));
                    }
                    response.context_menu(|ui| {
                        if ui.button(tr!("Open…", "Aç…")).clicked() {
                            todo = Some((
                                path.clone(),
                                if e.dir { Action::List } else { Action::Open },
                            ));
                            ui.close();
                        }
                        if !e.dir && ui.button(tr!("Download", "İndir")).clicked() {
                            if let Some(dest) =
                                rfd::FileDialog::new().set_file_name(&e.name).save_file()
                            {
                                todo = Some((path.clone(), Action::Download(dest)));
                            }
                            ui.close();
                        }
                        if !e.dir
                            && let Some(local) = &pair
                            && let Ok(relative) = std::path::Path::new(&path).strip_prefix(&root)
                        {
                            let dest = local.join(relative);
                            if ui
                                .button(tr!("Local folder", "Yerel klasör"))
                                .on_hover_text(dest.display().to_string())
                                .clicked()
                            {
                                if dest.is_file() {
                                    self.paired = Some(dest);
                                } else if dest.parent().is_some_and(std::path::Path::is_dir) {
                                    todo = Some((path.clone(), Action::Download(dest)));
                                }
                                ui.close();
                            }
                        }
                        if ui.button(tr!("Copy path", "Yolu kopyala")).clicked() {
                            ui.ctx().copy_text(path.clone());
                            ui.close();
                        }
                        if !readonly {
                            if ui.button(tr!("Rename", "Yeniden adlandır")).clicked() {
                                self.new_name.clone_from(&e.name);
                                self.rename = Some((id.clone(), format!("={path}")));
                                ui.close();
                            }
                            if ui.button(tr!("Delete", "Sil")).clicked() {
                                todo = Some((path.clone(), Action::Delete(e.dir)));
                                ui.close();
                            }
                        }
                    });
                }
            });
        }
        let rect = ui.max_rect();
        self.drop_target = Some((rect, id.clone(), target.clone()));
        if !readonly
            && ui.input(|i| {
                !i.raw.hovered_files.is_empty()
                    && self
                        .drag_pos
                        .or_else(|| i.pointer.hover_pos())
                        .is_some_and(|p| rect.contains(p))
            })
        {
            ui.painter().rect_stroke(
                rect.shrink(1.0),
                3.0,
                egui::Stroke::new(2.0, ui.visuals().selection.stroke.color),
                egui::StrokeKind::Inside,
            );
            ui.painter().text(
                rect.left_bottom(),
                egui::Align2::LEFT_BOTTOM,
                format!("↑ {target}"),
                egui::FontId::proportional(13.0),
                ui.visuals().text_color(),
            );
        }
        if let Some((path, action)) = todo {
            self.enqueue(&id, path, action);
        }
    }
    fn account_form(&mut self, ui: &mut egui::Ui, mut a: Account, locked: bool) {
        egui::Grid::new("ftp_form")
            .spacing([16.0, 6.0])
            .show(ui, |ui| {
                field(ui, tr!("Name", "Ad"), &mut a.name, false);
                ui.label(tr!("Protocol", "Protokol"));
                ui.horizontal(|ui| {
                    for p in [Protocol::Sftp, Protocol::Ftps, Protocol::Ftp] {
                        if ui.selectable_value(&mut a.protocol, p, p.label()).changed() {
                            a.port = if p == Protocol::Sftp { 22 } else { 21 };
                            a.key.clear();
                            a.secret.clear();
                            a.remember = false;
                            a.pinned.clear();
                        }
                    }
                });
                ui.end_row();
                field(ui, tr!("Host", "Sunucu"), &mut a.host, false);
                ui.label(tr!("Port", "Port"));
                ui.add(egui::DragValue::new(&mut a.port).range(1..=65535));
                ui.end_row();
                field(ui, tr!("Username", "Kullanıcı adı"), &mut a.user, false);
                field(ui, tr!("Password", "Parola"), &mut a.secret, true);
                if a.protocol == Protocol::Sftp {
                    ui.label(tr!("Private key", "Özel anahtar"));
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut a.key).desired_width(207.0));
                        if ui.button("…").clicked()
                            && let Some(p) = rfd::FileDialog::new().pick_file()
                        {
                            a.key = p.display().to_string();
                        }
                    });
                    ui.end_row();
                }
                field(ui, tr!("Remote folder", "Uzak klasör"), &mut a.root, false);
                field(ui, tr!("Local folder", "Yerel klasör"), &mut a.local, false);
                ui.label(tr!("Encoding", "Kodlama"));
                egui::ComboBox::from_id_salt("remote_encoding")
                    .selected_text(if a.codec.is_empty() { "Auto" } else { &a.codec })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut a.codec, String::new(), "Auto");
                        for &enc in crate::encoding::ALL {
                            ui.selectable_value(&mut a.codec, enc.label().to_string(), enc.label());
                        }
                    });
                ui.end_row();
                if a.protocol != Protocol::Sftp {
                    ui.label(tr!("File name encoding", "Dosya adı kodlaması"));
                    egui::ComboBox::from_id_salt("ftp_names")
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
                    ui.end_row();
                }
                ui.label(tr!("Timeout (s)", "Zaman aşımı (sn)"));
                ui.add(egui::DragValue::new(&mut a.timeout).range(3..=120));
                ui.end_row();
            });
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut a.visible, tr!("Show in sidebar", "Sol panelde göster"));
            ui.checkbox(
                &mut a.remember,
                tr!("Remember password", "Parolayı hatırla"),
            );
            ui.checkbox(&mut a.readonly, tr!("Read only", "Salt okunur"));
            ui.checkbox(&mut a.live, tr!("Live", "Canlı"));
        });
        if a.protocol == Protocol::Ftp {
            warning(ui);
        }
        if !a.pinned.is_empty() {
            ui.small(&a.pinned);
        }
        let mut keep = true;
        ui.horizontal(|ui| {
            let save = ui.button(tr!("Save", "Kaydet")).clicked();
            let test = ui
                .button(tr!("Save and connect", "Kaydet ve bağlan"))
                .clicked();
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
                            self.sessions.remove(&a.id);
                        }
                        *old = a.clone();
                    } else {
                        self.accounts.push(a.clone());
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
                            self.active = Some(a.id.clone());
                            self.browse(&a.id, a.root.clone());
                            self.manager = false;
                        }
                    } else {
                        self.accounts = before;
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
    }
    fn profiles(&mut self, ui: &mut egui::Ui, open: &[String]) {
        if !self.loaded {
            ui.label(tr!("Master password", "Ana parola"));
            ui.add(egui::TextEdit::singleline(&mut self.pass).password(true));
            if ui.button(tr!("Unlock", "Kilidi aç")).clicked() {
                match vault_path().and_then(|p| vault::read(&p, &self.pass, false)) {
                    Ok(v) => {
                        self.accounts = v;
                        self.loaded = true;
                        self.message.clear();
                    }
                    Err(e) => self.message = e,
                }
            }
            return;
        }
        if crate::app_identity::portable_dir().is_some() && self.accounts.is_empty() {
            ui.label(tr!("Master password", "Ana parola"));
            ui.add(egui::TextEdit::singleline(&mut self.pass).password(true));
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
                ui.horizontal(|ui| {
                    ui.label(format!("{} · {} · {}", a.name, a.protocol.label(), a.host));
                    if ui.button(tr!("Add copy", "Kopya ekle")).clicked() {
                        next = Some((i, true));
                    }
                    if ui.button(tr!("Skip", "Atla")).clicked() {
                        next = Some((i, false));
                    }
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
        if ui.button(tr!("New connection", "Yeni bağlantı")).clicked() {
            self.draft = Some(Account::new());
        }
        let mut save = false;
        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.filter)
                    .hint_text(tr!("Search", "Ara"))
                    .desired_width(128.0),
            );
            for (visible, label) in [
                (true, tr!("Show all", "Tümünü göster")),
                (false, tr!("Hide all", "Tümünü gizle")),
            ] {
                if ui.button(label).clicked() {
                    for a in &mut self.accounts {
                        a.visible = visible;
                    }
                    save = true;
                }
            }
        });
        let mut movement = None;
        let filter = self.filter.to_lowercase();
        for (i, a) in self.accounts.iter_mut().enumerate() {
            if !a.name.to_lowercase().contains(&filter) && !a.host.to_lowercase().contains(&filter)
            {
                continue;
            }
            ui.push_id(egui::Id::new(&a.id), |ui| {
                ui.horizontal_wrapped(|ui| {
                    let mut checked = self.selected.contains(&a.id);
                    if ui
                        .checkbox(&mut checked, "↗")
                        .on_hover_text(tr!("Export selected", "Seçilenleri dışa aktar"))
                        .changed()
                    {
                        self.selected.retain(|id| id != &a.id);
                        if checked {
                            self.selected.push(a.id.clone());
                        }
                    }
                    if ui
                        .checkbox(&mut a.visible, &a.name)
                        .on_hover_text(tr!("Show in sidebar", "Sol panelde göster"))
                        .changed()
                    {
                        save = true;
                    }
                    ui.weak(a.protocol.label());
                    if ui.button("↑").clicked() && i > 0 {
                        movement = Some(i);
                    }
                    if ui.button(tr!("Edit", "Düzenle")).clicked() {
                        self.draft = Some(a.clone());
                    }
                    if ui.button(tr!("Duplicate", "Çoğalt")).clicked() {
                        let mut c = a.clone();
                        c.id = vault::unique();
                        c.secret.clear();
                        c.remember = false;
                        c.name.push_str(" (2)");
                        self.draft = Some(c);
                    }
                    if ui.button(tr!("Remove", "Kaldır")).clicked() {
                        self.remove = Some(a.id.clone());
                    }
                });
            });
        }
        if let Some(i) = movement {
            self.accounts.swap(i, i - 1);
            save = true;
        }
        if let Some(id) = self.remove.clone() {
            ui.horizontal(|ui| {
                if ui
                    .button(tr!("Confirm removal", "Kaldırmayı onayla"))
                    .clicked()
                {
                    if self.busy(&id) || open.contains(&id) {
                        self.message = tr!(
                            "Close files and transfers first",
                            "Önce dosyaları ve aktarımları kapatın"
                        )
                        .into();
                    } else {
                        self.accounts.retain(|a| a.id != id);
                        self.views.remove(&id);
                        self.failed = None;
                        save = true;
                    }
                    self.remove = None;
                }
                if cancel(ui) {
                    self.remove = None;
                }
            });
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
        ui.separator();
        ui.label(tr!("Transfer password", "Aktarım parolası"));
        ui.add(egui::TextEdit::singleline(&mut self.export_pass).password(true));
        ui.checkbox(
            &mut self.include,
            tr!("Include saved passwords", "Kayıtlı parolaları dahil et"),
        );
        ui.horizontal_wrapped(|ui| {
            let export = if self.selected.is_empty() {
                tr!("Export all", "Tümünü dışa aktar")
            } else {
                tr!("Export selected", "Seçilenleri dışa aktar")
            };
            if ui.button(export).clicked()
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
                if vault_path().is_ok_and(|p| {
                    p.to_string_lossy()
                        .eq_ignore_ascii_case(&path.to_string_lossy())
                }) {
                    self.message = "accounts.npvault".into();
                } else {
                    self.message = match vault::save(
                        &path,
                        &accounts,
                        &self.export_pass,
                        self.include,
                        true,
                    ) {
                        Ok(()) => {
                            self.export_pass.clear();
                            self.include = false;
                            "✓".into()
                        }
                        Err(e) => e,
                    };
                }
            }
            if ui.button(tr!("Import", "İçe aktar")).clicked()
                && let Some(path) = rfd::FileDialog::new()
                    .add_filter("Notepad.", &["npvault"])
                    .pick_file()
            {
                match vault::read(&path, &self.export_pass, true) {
                    Ok(v) => {
                        self.imports = v;
                        self.export_pass.clear();
                        self.message.clear();
                    }
                    Err(e) => self.message = e,
                }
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
        if !self.remote.loaded {
            if ui.button(tr!("Unlock", "Kilidi aç")).clicked() {
                self.remote.manager = true;
                ui.close();
            }
            return;
        }
        if ui.button(tr!("New connection", "Yeni bağlantı")).clicked() {
            self.remote.manager = true;
            self.remote.draft = Some(Account::new());
            ui.close();
        }
        if ui
            .button(tr!("Manage accounts", "Hesapları yönet"))
            .clicked()
        {
            self.remote.manager = true;
            ui.close();
        }
        if ui
            .button(tr!("Import / Export", "İçe aktar / Dışa aktar"))
            .clicked()
        {
            self.remote.manager = true;
            self.remote.draft = None;
            ui.close();
        }
        ui.separator();
        if ui.button(tr!("Transfers", "Aktarımlar")).clicked() {
            self.remote.show_queue = !self.remote.show_queue;
            ui.close();
        }
        let mut changed = false;
        let mut open = None;
        for a in &mut self.remote.accounts {
            ui.horizontal(|ui| {
                changed |= ui
                    .checkbox(&mut a.visible, &a.name)
                    .on_hover_text(tr!("Show in sidebar", "Sol panelde göster"))
                    .changed();
                if ui
                    .small_button(a.protocol.label())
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
        if changed {
            self.remote.save();
            if self
                .remote
                .active
                .as_ref()
                .is_some_and(|id| self.remote.get(id).is_none_or(|a| !a.visible))
            {
                self.remote.active = None;
                self.show_explorer = false;
            }
        }
        if let Some(id) = open {
            self.remote.active = None;
            self.remote.open_panel(id);
            self.show_explorer = true;
            self.explorer.expand_panel();
        }
        if let Some(id) = self.remote.active.clone()
            && ui.button(tr!("Disconnect", "Bağlantıyı kes")).clicked()
        {
            self.remote.disconnect(&id);
            self.show_explorer = false;
            ui.close();
        }
        #[cfg(windows)]
        if let Some(file) = self.tab().remote.as_ref().and_then(|o| o.recovery.as_ref())
            && self.tab().reader.is_none()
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
        if let Some(o) = &self.tab().remote
            && self.tab().reader.is_none()
            && ui
                .button(tr!("Save remote copy", "Sunucuda farklı kaydet"))
                .clicked()
        {
            self.remote.save_as = Some((
                o.account.clone(),
                o.path.clone(),
                self.tab().doc.text.clone(),
                self.tab().encoding,
            ));
            ui.close();
        }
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
            let result = if tab.reader.is_some() {
                tab.doc.path.as_ref().map_or_else(
                    || Err("path".to_owned()),
                    |p| std::fs::copy(p, path).map(|_| ()).map_err(err),
                )
            } else {
                crate::disk::io::atomic_write_text(&path, &tab.doc.text, tab.encoding).map_err(err)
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
                        if a.live {
                            ui.colored_label(ui.visuals().warn_fg_color, tr!("Live", "Canlı"));
                        }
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
        if !r.show_queue
            && r.running.is_none()
            && r.message.is_empty()
            && r.queue.is_empty()
            && r.failed.is_none()
        {
            return;
        }
        egui::TopBottomPanel::bottom("transfers").show(ctx, |ui| {
            if r.show_queue {
                let mut remove = None;
                egui::ScrollArea::vertical()
                    .max_height(120.0)
                    .show(ui, |ui| {
                        for (i, j) in r.queue.iter().enumerate() {
                            ui.horizontal(|ui| {
                                if ui.small_button("×").clicked() {
                                    remove = Some(i);
                                }
                                if let Some(a) = r.get(&j.account) {
                                    ui.strong(&a.name);
                                }
                                ui.label(&j.path);
                            });
                        }
                    });
                if let Some(i) = remove {
                    r.queue.remove(i);
                }
            }
            ui.horizontal_wrapped(|ui| {
                if ui
                    .small_button(if r.show_queue { "▾" } else { "▴" })
                    .clicked()
                {
                    r.show_queue = !r.show_queue;
                }
                ui.strong(format!(
                    "{} ({})",
                    tr!("Transfers", "Aktarımlar"),
                    r.queue.len() + usize::from(r.running.is_some())
                ));
                if let Some(run) = &r.running {
                    let progress = &run.progress;
                    ui.spinner();
                    ui.label(&run.job.path);
                    let kb = progress.bytes.load(Ordering::Relaxed) / 1024;
                    ui.label(format!(
                        "{kb} KiB · {} KiB/s",
                        kb / run.start.elapsed().as_secs().max(1)
                    ));
                    if ui
                        .button(if progress.paused.load(Ordering::Relaxed) {
                            "▶"
                        } else {
                            "Ⅱ"
                        })
                        .clicked()
                    {
                        progress.paused.fetch_xor(true, Ordering::Relaxed);
                    }
                    if cancel(ui) {
                        progress.cancel.store(true, Ordering::Relaxed);
                    }
                } else {
                    ui.label(&r.message);
                }
                if r.failed.is_some()
                    && ui.button(tr!("Retry", "Yeniden dene")).clicked()
                    && let Some(j) = r.failed.take()
                {
                    if let Some(id) = j.action.tab() {
                        if let Some(tab) = self.tabs.iter().find(|t| t.id == id)
                            && let Some(origin) = &tab.remote
                            && origin.account == j.account
                            && origin.path == j.path
                        {
                            let mut retry = j;
                            if let Action::Save(..) = retry.action {
                                retry.action = Action::Save(
                                    id,
                                    tab.doc.text.clone(),
                                    tab.encoding,
                                    origin.hash,
                                );
                            }
                            r.queue.push_front(retry);
                        }
                    } else {
                        r.queue.push_front(j);
                    }
                }
                if ui.button("×").clicked() {
                    r.message.clear();
                    r.show_queue = false;
                    r.failed = None;
                }
            });
        });
    }
    pub(crate) fn remote_dialogs(&mut self, ctx: &egui::Context) {
        let r = &mut self.remote;
        if r.manager {
            let open = self
                .tabs
                .iter()
                .filter_map(|t| t.remote.as_ref().map(|o| o.account.clone()))
                .collect::<Vec<_>>();
            egui::Modal::new("remote_accounts".into()).show(ctx, |ui| {
                ui.set_width(474.0_f32.min(ctx.content_rect().width() - 36.0));
                ui.heading(tr!("Manage accounts", "Hesapları yönet"));
                ui.separator();
                egui::ScrollArea::vertical()
                    .max_height(ctx.content_rect().height() * 0.65)
                    .show(ui, |ui| r.profiles(ui, &open));
                if !r.message.is_empty() {
                    ui.label(&r.message);
                }
                if ui.button(tr!("Close", "Kapat")).clicked() {
                    r.manager = false;
                    r.draft = None;
                    r.imports.clear();
                    r.export_pass.clear();
                    r.include = false;
                }
            });
            if !r.manager && r.active.is_some() && !r.queue.is_empty() {
                self.show_explorer = true;
                self.explorer.expand_panel();
            }
            return;
        }
        if let Some((id, mut path, text, enc)) = r.save_as.take() {
            let mut keep = true;
            egui::Modal::new("remote_copy".into()).show(ctx, |ui| {
                ui.heading(tr!("Save remote copy", "Sunucuda farklı kaydet"));
                ui.text_edit_singleline(&mut path);
                if ui.button(tr!("Save", "Kaydet")).clicked() {
                    r.enqueue(&id, path.clone(), Action::CopyAs(text.clone(), enc));
                    keep = false;
                }
                if cancel(ui) {
                    keep = false;
                }
            });
            if keep {
                r.save_as = Some((id, path, text, enc));
            }
            return;
        }
        if let Some((id, path)) = r.rename.take() {
            let mut keep = true;
            egui::Modal::new("ftp_name".into()).show(ctx, |ui| {
                ui.label(&path);
                ui.text_edit_singleline(&mut r.new_name);
                ui.add_enabled_ui(safe_name(&r.new_name), |ui| {
                    if let Some(old) = path.strip_prefix('=') {
                        if ui.button(tr!("Rename", "Yeniden adlandır")).clicked()
                            && let Some((parent, _)) = old.rsplit_once('/')
                        {
                            r.enqueue(
                                &id,
                                old.to_string(),
                                Action::Rename(join(parent, &r.new_name)),
                            );
                            keep = false;
                        }
                    } else {
                        for (title, kind) in [
                            (tr!("New folder", "Yeni klasör"), Action::Mkdir),
                            (tr!("New file", "Yeni dosya"), Action::New),
                        ] {
                            if ui.button(title).clicked() {
                                r.enqueue(&id, join(&path, &r.new_name), kind);
                                keep = false;
                            }
                        }
                    }
                });
                if cancel(ui) {
                    keep = false;
                }
            });
            if keep {
                r.rename = Some((id, path));
            }
            return;
        }
        if let Some((job, pin)) = r.trust.take() {
            let mut keep = true;
            egui::Modal::new("ssh_fingerprint".into()).show(ctx, |ui| {
                ui.heading(tr!("Verify SSH host key", "SSH sunucu anahtarını doğrula"));
                if let Some(a) = r.get(&job.account) {
                    ui.label(format!("{} · {}:{}", a.name, a.host, a.port));
                }
                ui.monospace(&pin);
                if ui
                    .button(tr!("Trust and connect", "Güven ve bağlan"))
                    .clicked()
                {
                    if let Some(a) = r.accounts.iter_mut().find(|a| a.id == job.account) {
                        a.pinned.clone_from(&pin);
                    }
                    if r.save() {
                        r.start(ctx, job.clone());
                        keep = false;
                    }
                }
                if cancel(ui) {
                    keep = false;
                }
            });
            if keep {
                r.trust = Some((job, pin));
            }
            return;
        }
        if let Some(j) = r.login.take() {
            let mut keep = true;
            egui::Modal::new("remote_password".into()).show(ctx, |ui| {
                if let Some(a) = r.accounts.iter_mut().find(|a| a.id == j.account) {
                    ui.heading(&a.name);
                    ui.label(&a.host);
                    if a.protocol == Protocol::Ftp {
                        warning(ui);
                    }
                    ui.add(
                        egui::TextEdit::singleline(&mut a.secret)
                            .password(true)
                            .hint_text(tr!("Password", "Parola")),
                    );
                    if ui.button(tr!("Connect", "Bağlan")).clicked() {
                        r.sessions.insert(j.account.clone(), String::new());
                        r.start(ctx, j.clone());
                        keep = false;
                    }
                }
                if cancel(ui) {
                    keep = false;
                }
            });
            if keep {
                r.login = Some(j);
            }
            return;
        }
        if let Some(mut j) = r.confirm.take() {
            let mut keep = true;
            egui::Modal::new("remote_confirm".into()).show(ctx, |ui| {
                ui.set_max_width(460.0);
                if let Some(a) = r.get(&j.account) {
                    if a.live {
                        ui.colored_label(ui.visuals().warn_fg_color, tr!("Live", "Canlı"));
                    }
                    ui.heading(format!("{} · {}", a.name, a.host));
                }
                if matches!(j.action, Action::Upload(_)) {
                    ui.add(egui::TextEdit::singleline(&mut j.path).desired_width(410.0));
                } else {
                    ui.monospace(&j.path);
                }
                let label = match &j.action {
                    Action::Delete(_) => tr!("Delete", "Sil"),
                    Action::Rename(to) => {
                        ui.label(format!("→ {to}"));
                        tr!("Rename", "Yeniden adlandır")
                    }
                    Action::Mkdir => tr!("New folder", "Yeni klasör"),
                    Action::New => tr!("New file", "Yeni dosya"),
                    Action::Upload(p) => {
                        ui.label(p.display().to_string());
                        if p.is_dir() {
                            ui.small(tr!("Sensitive files excluded", "Hassas dosyalar hariç"));
                        }
                        tr!("Upload", "Yükle")
                    }
                    Action::Save(id, text, enc, _) => {
                        ui.label(enc.label());
                        if let Some(t) = self.tabs.iter().find(|t| t.id == *id) {
                            let mut before = t.doc.base_text.lines();
                            let mut after = text.lines();
                            for _ in 0..3 {
                                let change = std::iter::from_fn(|| {
                                    let a = before.next();
                                    let b = after.next();
                                    (a.is_some() || b.is_some()).then_some((a, b))
                                })
                                .find(|(a, b)| a != b);
                                if let Some((a, b)) = change {
                                    ui.monospace(format!(
                                        "− {}\n+ {}",
                                        a.unwrap_or("").chars().take(90).collect::<String>(),
                                        b.unwrap_or("").chars().take(90).collect::<String>()
                                    ));
                                } else {
                                    break;
                                }
                            }
                        }
                        tr!("Upload", "Yükle")
                    }
                    _ => tr!("Upload", "Yükle"),
                };
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(
                            valid_path(&j.path) && !j.path.ends_with('/'),
                            egui::Button::new(label),
                        )
                        .clicked()
                    {
                        r.start(ctx, j.clone());
                        keep = false;
                    }
                    if cancel(ui) {
                        keep = false;
                    }
                });
            });
            if keep {
                r.confirm = Some(j);
            }
        }
    }
}
impl Remote {
    fn disconnect(&mut self, id: &str) {
        self.active = None;
        self.views.remove(id);
        self.sessions.remove(id);
        self.queue.retain(|j| j.account != id);
        if let Some(run) = &self.running
            && run.job.account == id
        {
            run.progress.cancel.store(true, Ordering::Relaxed);
        }
        if let Some(a) = self.accounts.iter_mut().find(|a| a.id == id && !a.remember) {
            a.secret.clear();
        }
    }
}
