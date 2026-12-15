use super::{
    Account, Action, Ordering, Protocol, Remote, RustdownApp, err, join, local_name, safe_name,
    valid_path, vault,
};
use eframe::egui;
mod dialog;
use dialog::{Mark, actions, badge, caption, card, detail, field, identity, input, primary, sheet};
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
                self.message.clear();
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
        let wide = ui.available_width() >= 430.;
        card(ui, |ui| {
            ui.columns(3, |parts| {
                for (column, p) in
                    parts
                        .iter_mut()
                        .zip([Protocol::Sftp, Protocol::Ftps, Protocol::Ftp])
                {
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
                        a.port = if p == Protocol::Sftp { 22 } else { 21 };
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
                    field(
                        &mut cols[1],
                        tr!("Password", "Parola"),
                        &mut a.secret,
                        true,
                        "",
                    );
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
                field(ui, tr!("Password", "Parola"), &mut a.secret, true, "");
            }
            if a.protocol == Protocol::Sftp {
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
        card(ui, |ui| {
            ui.columns(2, |cols| {
                dialog::switch(
                    &mut cols[0],
                    &mut a.readonly,
                    tr!("Read only", "Salt okunur"),
                );
                dialog::switch(&mut cols[1], &mut a.live, tr!("Live", "Canlı"));
            });
            ui.separator();
            egui::CollapsingHeader::new(
                egui::RichText::new(tr!("Advanced settings", "Gelişmiş ayarlar")).strong(),
            )
            .id_salt(("remote_options", &a.id))
            .show_unindented(ui, |ui| {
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
                egui::ComboBox::from_id_salt("remote_encoding")
                    .width(ui.available_width())
                    .selected_text(if a.codec.is_empty() { "Auto" } else { &a.codec })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut a.codec, String::new(), "Auto");
                        for &enc in crate::encoding::ALL {
                            ui.selectable_value(&mut a.codec, enc.label().to_string(), enc.label());
                        }
                    });
                if a.protocol != Protocol::Sftp {
                    caption(ui, tr!("File name encoding", "Dosya adı kodlaması"));
                    egui::ComboBox::from_id_salt("ftp_names")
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
        if let Some(error) = &self.store_error {
            ui.label(error);
            return;
        }
        if let Some(id) = self.remove.clone() {
            if let Some(account) = self.get(&id) {
                card(ui, |ui| identity(ui, account));
            }
            actions(ui, |ui| {
                if primary(ui, tr!("Confirm removal", "Kaldırmayı onayla"), true, true) {
                    if self.busy(&id) || open.contains(&id) {
                        self.message = tr!(
                            "Close files and transfers first",
                            "Önce dosyaları ve aktarımları kapatın"
                        )
                        .into();
                    } else if let Some(index) = self.accounts.iter().position(|a| a.id == id) {
                        let removed = self.accounts.remove(index);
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
        ui.horizontal_wrapped(|ui| {
            if primary(ui, tr!("New connection", "Yeni bağlantı"), true, false) {
                self.draft = Some(Account::new());
                self.message.clear();
            }
            if ui
                .button(tr!("Import / Export", "İçe aktar / Dışa aktar"))
                .clicked()
            {
                self.archive = true;
                self.message.clear();
            }
        });
        if self.accounts.is_empty() {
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
                    self.accounts.iter().filter(|a| a.visible).count(),
                    self.accounts.len()
                ),
                Mark::Server,
            );
            for (visible, label) in [
                (true, tr!("Show all", "Tümünü göster")),
                (false, tr!("Hide all", "Tümünü gizle")),
            ] {
                if ui.small_button(label).clicked() {
                    for a in &mut self.accounts {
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
        for (i, a) in self.accounts.iter_mut().enumerate() {
            if !a.name.to_lowercase().contains(&filter) && !a.host.to_lowercase().contains(&filter)
            {
                continue;
            }
            found = true;
            ui.push_id(egui::Id::new(&a.id), |ui| {
                card(ui, |ui| {
                    let mut visible = a.visible;
                    let details = |ui: &mut egui::Ui| identity(ui, a);
                    let mut controls = |ui: &mut egui::Ui| {
                        ui.with_layout(egui::Layout::top_down(egui::Align::Max), |ui| {
                            ui.horizontal_wrapped(|ui| {
                                let more =
                                    ui.button("•••").on_hover_text(tr!("Settings", "Ayarlar"));
                                crate::menu::popup_menu(&more).show(|ui| {
                                    use crate::menu::{Mark as MenuMark, plain_row};
                                    if i > 0
                                        && plain_row(
                                            ui,
                                            tr!("Move up", "Yukarı taşı"),
                                            MenuMark::None,
                                        )
                                    {
                                        movement = Some(i);
                                        ui.close();
                                    }
                                    if plain_row(ui, tr!("Duplicate", "Çoğalt"), MenuMark::None) {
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
                                    if plain_row(ui, tr!("Remove", "Kaldır"), MenuMark::None) {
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
        }
        if !found {
            ui.weak(tr!("No results", "Sonuç yok"));
        }
        if let Some(id) = connect {
            if let Some(a) = self.accounts.iter_mut().find(|a| a.id == id) {
                a.visible = true;
                save = true;
            }
            self.active = Some(id.clone());
            if let Some(a) = self.get(&id) {
                let dir = self
                    .views
                    .get(&id)
                    .map_or_else(|| a.root.clone(), |v| v.dir.clone());
                self.browse(&id, dir);
            }
            self.manager = false;
        }
        if let Some(i) = movement {
            self.accounts.swap(i, i - 1);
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
                            .checkbox(&mut checked, &a.name)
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
        if ui.button(tr!("New connection", "Yeni bağlantı")).clicked() {
            self.remote.message.clear();
            self.remote.manager = true;
            self.remote.draft = Some(Account::new());
            ui.close();
        }
        if ui
            .button(tr!("Manage accounts", "Hesapları yönet"))
            .clicked()
        {
            self.remote.message.clear();
            self.remote.manager = true;
            ui.close();
        }
        if ui
            .button(tr!("Import / Export", "İçe aktar / Dışa aktar"))
            .clicked()
        {
            self.remote.manager = true;
            self.remote.message.clear();
            self.remote.archive = true;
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
            let closed = sheet(ctx, id, title, mark, 550., |ui| {
                r.profiles(ui, &open);
                if !r.message.is_empty() {
                    ui.label(egui::RichText::new(&r.message).strong());
                }
            });
            if closed || !r.manager {
                r.manager = false;
                r.draft = None;
                r.remove = None;
                r.archive = false;
                r.imports.clear();
                r.legacy = None;
                r.legacy_pass = zeroize::Zeroizing::default();
                r.selected.clear();
                r.include = false;
                r.filter.clear();
            }
            if !r.manager && r.active.is_some() && !r.queue.is_empty() {
                self.show_explorer = true;
                self.explorer.expand_panel();
            }
            return;
        }
        if let Some((id, mut path, text, enc)) = r.save_as.take() {
            let mut keep = true;
            let closed = sheet(
                ctx,
                "remote_copy",
                tr!("Save remote copy", "Sunucuda farklı kaydet"),
                Mark::File,
                442.,
                |ui| {
                    card(ui, |ui| {
                        if let Some(account) = r.get(&id) {
                            identity(ui, account);
                        }
                        input(ui, &mut path, false, "/");
                    });
                    actions(ui, |ui| {
                        if primary(
                            ui,
                            tr!("Save", "Kaydet"),
                            valid_path(&path) && !path.ends_with('/'),
                            false,
                        ) {
                            r.enqueue(&id, path.clone(), Action::CopyAs(text.clone(), enc));
                            keep = false;
                        }
                        if cancel(ui) {
                            keep = false;
                        }
                    });
                },
            );
            keep &= !closed;
            if keep {
                r.save_as = Some((id, path, text, enc));
            }
            return;
        }
        if let Some((id, path)) = r.rename.take() {
            let mut keep = true;
            let old = path.strip_prefix('=');
            let title = if old.is_some() {
                tr!("Rename", "Yeniden adlandır")
            } else {
                tr!("Create", "Oluştur")
            };
            let closed = sheet(ctx, "ftp_name", title, Mark::File, 442., |ui| {
                card(ui, |ui| {
                    detail(ui, old.unwrap_or(&path));
                    field(ui, tr!("Name", "Ad"), &mut r.new_name, false, "");
                });
                actions(ui, |ui| {
                    let valid = safe_name(&r.new_name);
                    if let Some(previous) = old {
                        if primary(ui, title, valid, false)
                            && let Some((parent, _)) = previous.rsplit_once('/')
                        {
                            r.enqueue(
                                &id,
                                previous.to_string(),
                                Action::Rename(join(parent, &r.new_name)),
                            );
                            keep = false;
                        }
                    } else {
                        if primary(ui, tr!("New file", "Yeni dosya"), valid, false) {
                            r.enqueue(&id, join(&path, &r.new_name), Action::New);
                            keep = false;
                        }
                        if ui
                            .add_enabled(valid, egui::Button::new(tr!("New folder", "Yeni klasör")))
                            .clicked()
                        {
                            r.enqueue(&id, join(&path, &r.new_name), Action::Mkdir);
                            keep = false;
                        }
                    }
                    if cancel(ui) {
                        keep = false;
                    }
                });
            });
            keep &= !closed;
            if keep {
                r.rename = Some((id, path));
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
                            keep = false;
                        }
                    });
                },
            );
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
                            keep = false;
                        }
                    });
                },
            );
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
                Action::Mkdir => (tr!("New folder", "Yeni klasör"), Mark::File),
                Action::New => (tr!("New file", "Yeni dosya"), Mark::File),
                _ => (tr!("Upload", "Yükle"), Mark::Transfer),
            };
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
                                    dialog::diff(ui, a, b);
                                } else {
                                    break;
                                }
                            }
                        }
                        tr!("Upload", "Yükle")
                    }
                    _ => tr!("Upload", "Yükle"),
                };
                actions(ui, |ui| {
                    if primary(
                        ui,
                        label,
                        valid_path(&j.path) && !j.path.ends_with('/'),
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
            keep &= !closed;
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
