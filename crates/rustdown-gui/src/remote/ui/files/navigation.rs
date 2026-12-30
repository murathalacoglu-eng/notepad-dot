//! Remote locations use the same visual controls as the local tree.
//! Server paths stay case-sensitive and never go through the local filesystem.
use super::{
    Action, Command, NameMode, Remote, RemoteItem, View, drop_into, folder_menu, folder_target,
    join, local_name, open, parent_dir, remote_parts,
};
use crate::{
    explorer_ui::{
        self,
        navigation::{Tool, tool, tool_at},
    },
    menu::{self, Symbol},
    remote::desktop::FavoriteInfo,
};
use eframe::egui::{self, Id, Ui};

impl Remote {
    pub(super) fn path_bar(
        &mut self,
        ui: &mut Ui,
        id: &str,
        dir: &str,
        readonly: bool,
        command: &mut Option<Command>,
    ) {
        let editor = Id::new(("ftp_path_edit", id));
        let key = editor.with(dir);
        if let Some(mut value) = ui.data(|d| d.get_temp::<String>(key)) {
            let mut edit = egui::TextEdit::singleline(&mut value)
                .id(editor)
                .desired_width(f32::INFINITY)
                .show(ui);
            if ui
                .data_mut(|d| d.remove_temp::<bool>(key.with("focus")))
                .is_some()
            {
                edit.response.request_focus();
                use egui::text::{CCursor, CCursorRange};
                edit.state.cursor.set_char_range(Some(CCursorRange::two(
                    CCursor::new(0),
                    CCursor::new(value.chars().count()),
                )));
                edit.state.store(ui.ctx(), editor);
            }
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                ui.data_mut(|d| d.remove::<String>(key));
                return;
            }
            if edit.response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                let path = value.trim();
                if crate::remote::valid_path(path) && !path.contains("//") {
                    *command = Some(open(path, true));
                    ui.data_mut(|d| d.remove::<String>(key));
                    return;
                }
                edit.response.request_focus();
            }
            if !edit.response.has_focus() {
                ui.data_mut(|d| d.remove::<String>(key));
                return;
            }
            if !crate::remote::valid_path(value.trim()) || value.trim().contains("//") {
                ui.weak(tr!(
                    "Enter a path like /sites/www",
                    "/siteler/www gibi bir yol girin"
                ));
            }
            ui.data_mut(|d| d.insert_temp(key, value));
            return;
        }
        let (names, paths) = remote_parts(dir);
        let (clicked, response) = ui
            .push_id(("remote_path", id, dir), |ui| {
                explorer_ui::navigation::crumbs(
                    ui,
                    &names,
                    egui::Id::new(("remote_path", id, dir)),
                    |ui, i, refresh| {
                        let parent = &paths[i];
                        let waiting = self
                            .queue
                            .iter()
                            .chain(self.running.iter().map(|r| &r.job))
                            .chain(self.trust.iter().map(|(j, _)| j))
                            .any(|j| {
                                j.account == id
                                    && j.path == *parent
                                    && matches!(j.action, Action::Peek)
                            });
                        if refresh && !waiting {
                            if let Some(v) = self.views.get_mut(id) {
                                v.siblings = None;
                            }
                            *command = Some(Command::Request(parent.clone(), Action::Peek));
                        }
                        let view = self.views.get(id);
                        let cached = view
                            .and_then(|v| v.siblings.as_ref())
                            .filter(|(p, _)| p == parent);
                        if waiting || refresh {
                            ui.spinner();
                        } else if let Some((_, rows)) = cached {
                            let hidden = view.is_some_and(|v| v.hidden);
                            let mut empty = true;
                            egui::ScrollArea::vertical()
                                .max_height(320.)
                                .show(ui, |ui| {
                                    for entry in
                                        rows.iter().filter(|e| hidden || !e.name.starts_with('.'))
                                    {
                                        empty = false;
                                        if menu::plain_row(
                                            ui,
                                            &entry.name,
                                            menu::Mark::Check(
                                                names.get(i + 1) == Some(&entry.name),
                                            ),
                                        ) {
                                            *command = Some(open(&join(parent, &entry.name), true));
                                            ui.close();
                                        }
                                    }
                                });
                            if empty {
                                ui.weak(tr!("No subfolders", "Alt klasör yok"));
                            }
                        } else if menu::Symbol::Refresh
                            .row(ui, tr!("Load folders", "Klasörleri yükle"))
                        {
                            *command = Some(Command::Request(parent.clone(), Action::Peek));
                        }
                    },
                )
            })
            .inner;
        if let Some(i) = clicked
            && paths[i] != dir
        {
            *command = Some(open(&paths[i], true));
        }

        if clicked.is_none() && response.clicked() {
            edit_path(ui, id, dir);
        }
        let path = response.on_hover_text(dir);
        if !readonly {
            folder_target(
                ui,
                &path,
                id,
                dir,
                self.views.get(id).and_then(|v| v.clipboard.as_ref()),
                command,
            );
        }
        explorer_ui::folder_widget(
            &path,
            explorer_ui::RefreshTarget::Remote(id.to_owned(), dir.to_owned()),
        );
        menu::context_menu(&path, |ui| self.more(ui, id, dir, readonly, command));
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn file_toolbar(
        &mut self,
        ui: &mut Ui,
        id: &str,
        dir: &str,
        readonly: bool,
        command: &mut Option<Command>,
        target: &mut String,
    ) {
        ui.horizontal(|ui| {
            let wide = ui.available_width() >= 218. && !readonly;
            let controls = ui.available_width() >= 164. && self.views.contains_key(id);
            let gap = if ui.available_width() >= 175. { 3. } else { 0. };
            let count = (if wide { 7. } else { 5. }) + if controls { 2. } else { 0. };
            let w = ((ui.available_width() - gap * (count - 1.)) / count).clamp(20., 32.);
            ui.spacing_mut().item_spacing.x = gap;
            let up = tool_at(
                ui,
                Tool::Up,
                dir != "/" && !dir.is_empty(),
                w,
                tr!("Parent folder", "Üst klasör"),
                Id::new(("ftp_up", id)),
            );
            if up.enabled() {
                let parent = parent_dir(dir);
                if up.clicked() {
                    *command = Some(open(parent, true));
                }
                if !readonly {
                    if self.drag_pos.map_or_else(
                        || up.hovered(),
                        |pos| up.rect.intersect(ui.clip_rect()).contains(pos),
                    ) {
                        parent.clone_into(target);
                    }
                    drop_into(ui, &up, id, parent, command);
                }
            }
            let busy = self.busy(id);
            let refresh = tool_at(
                ui,
                Tool::Refresh,
                !busy,
                w,
                tr!("Refresh · F5", "Yenile · F5"),
                Id::new(("ftp_refresh", id)),
            );
            if busy {
                ui.painter().hline(
                    refresh.rect.shrink(3.).x_range(),
                    refresh.rect.bottom() - 2.,
                    egui::Stroke::new(2., ui.visuals().hyperlink_color),
                );
            }
            if refresh.clicked() {
                *command = Some(open(dir, true));
            }
            if controls {
                let running = self.views.get(id).is_some_and(|v| !v.expansion.is_empty());
                let (symbol, hint) = if running {
                    (Symbol::Close, tr!("Stop expanding", "Genişletmeyi durdur"))
                } else {
                    (Symbol::Expand, tr!("Expand all", "Tümünü genişlet"))
                };
                if tool_at(
                    ui,
                    Tool::Action(symbol),
                    true,
                    w,
                    hint,
                    Id::new(("ftp_expand", id)),
                )
                .clicked()
                {
                    *command = Some(if running {
                        Command::StopExpansion
                    } else {
                        Command::ExpandBranch(dir.into())
                    });
                }
                if tool_at(
                    ui,
                    Tool::Action(Symbol::Collapse),
                    true,
                    w,
                    tr!("Collapse all", "Tümünü daralt"),
                    Id::new(("ftp_collapse", id)),
                )
                .clicked()
                {
                    *command = Some(Command::Collapse(dir.into()));
                }
            }
            let saved = self.saved(id, dir);
            let star = tool_at(
                ui,
                Tool::Star(saved),
                true,
                w,
                tr!(
                    "Favorites · Drop a folder here",
                    "Favoriler · Klasörü buraya bırakın"
                ),
                Id::new(("ftp_star", id)),
            );
            if let Some(item) = star.dnd_hover_payload::<RemoteItem>()
                && item.account == id
                && item.dir
                && item.group.is_none()
            {
                ui.painter().rect_stroke(
                    star.rect,
                    4.,
                    ui.visuals().selection.stroke,
                    egui::StrokeKind::Inside,
                );
                if star.dnd_release_payload::<RemoteItem>().is_some() && !self.saved(id, &item.path)
                {
                    self.toggle_remote_favorite(id, &item.path);
                }
            }
            menu::popup_menu(&star)
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| self.remote_favorites(ui, id, dir, command));
            if wide {
                let new = tool_at(
                    ui,
                    Tool::Action(Symbol::Add),
                    true,
                    w,
                    tr!("New file or folder", "Yeni dosya veya klasör"),
                    Id::new(("ftp_new", id)),
                );
                if new.clicked() {
                    *command = Some(Command::Name(
                        dir.to_owned(),
                        String::new(),
                        NameMode::Create,
                    ));
                }
                let upload = tool_at(
                    ui,
                    Tool::Action(Symbol::Upload),
                    true,
                    w,
                    tr!("Upload", "Yükle"),
                    Id::new(("ftp_upload", id)),
                );
                menu::popup_menu(&upload).show(|ui| self.upload_menu(ui, id, dir));
            }
            ui.add_space((2.0f32.mul_add(-w, ui.available_width()) - gap).max(0.));
            let close = tool_at(
                ui,
                Tool::Action(Symbol::Disconnect),
                true,
                w,
                if busy {
                    tr!("Cancel and disconnect", "İptal et ve bağlantıyı kes")
                } else {
                    tr!("Disconnect", "Bağlantıyı kes")
                },
                Id::new(("ftp_disconnect", id)),
            );
            if close.clicked() {
                self.disconnect(id);
            }
            let more = tool_at(
                ui,
                Tool::More,
                true,
                w,
                tr!("More actions", "Diğer işlemler"),
                Id::new(("ftp_more", id)),
            );
            menu::popup_menu(&more).show(|ui| self.more(ui, id, dir, readonly, command));
        });
    }
    fn upload_menu(&mut self, ui: &mut Ui, id: &str, dir: &str) {
        if Symbol::Upload.row(ui, tr!("Upload files", "Dosya yükle"))
            && let Some(paths) = rfd::FileDialog::new().pick_files()
        {
            self.upload_selection(id, dir, paths);
        }
        if Symbol::Folder.row(ui, tr!("Upload folder", "Klasör yükle"))
            && let Some(path) = rfd::FileDialog::new().pick_folder()
            && let Ok(name) = local_name(&path)
        {
            self.enqueue(id, join(dir, name), Action::Upload(path));
        }
    }
    fn more(
        &mut self,
        ui: &mut Ui,
        id: &str,
        dir: &str,
        readonly: bool,
        command: &mut Option<Command>,
    ) {
        if !readonly {
            folder_menu(
                ui,
                dir,
                self.views.get(id).and_then(|v| v.clipboard.as_ref()),
                command,
            );
            self.upload_menu(ui, id, dir);
            menu::separator(ui);
        }
        if Symbol::Edit.row(ui, tr!("Edit path", "Adresi düzenle")) {
            edit_path(ui, id, dir);
        }
        if Symbol::Path.row(ui, tr!("Copy path", "Yolu kopyala")) {
            ui.ctx().copy_text(dir.to_owned());
        }
        if Symbol::Favorite.row(
            ui,
            if self.saved(id, dir) {
                tr!("Remove favorite", "Favorilerden kaldır")
            } else {
                tr!("Add favorite", "Favorilere ekle")
            },
        ) {
            self.toggle_remote_favorite(id, dir);
        }
        #[cfg(windows)]
        if self
            .get(id)
            .is_some_and(crate::remote::Account::shell_enabled)
            && Symbol::Terminal.row(ui, tr!("Open SSH terminal", "SSH terminali aç"))
        {
            self.ssh.open(id, Some(dir.to_owned()), true);
        }
        if Symbol::Move.row(
            ui,
            tr!("Compare with local folder…", "Yerel klasörle karşılaştır…"),
        ) {
            let mut picker = rfd::FileDialog::new();
            if let Some(a) = self.get(id)
                && !a.local.is_empty()
            {
                picker = picker.set_directory(&a.local);
            }
            if let Some(folder) = picker.pick_folder() {
                *command = Some(Command::Request(
                    dir.to_owned(),
                    Action::Compare(folder, false),
                ));
            }
        }
        if let Some(v) = self.views.get_mut(id) {
            menu::separator(ui);
            if v.expansion.is_empty() {
                if Symbol::Expand.row(ui, tr!("Expand all", "Tümünü genişlet")) {
                    *command = Some(Command::ExpandBranch(dir.into()));
                }
            } else if Symbol::Close.row(ui, tr!("Stop expanding", "Genişletmeyi durdur")) {
                v.stop_expansion();
            }
            if Symbol::Collapse.row(ui, tr!("Collapse all", "Tümünü daralt")) {
                v.collapse(dir);
            }
            if menu::plain_row(
                ui,
                tr!("Show hidden files", "Gizli dosyaları göster"),
                menu::Mark::Check(v.hidden),
            ) {
                v.hidden = !v.hidden;
                v.marked.clear();
                v.anchor.clear();
                v.visible.take();
                if !v.hidden && v.selected.split('/').any(|s| s.starts_with('.')) {
                    v.selected.clear();
                }
            }
        }
    }
    fn saved(&self, id: &str, path: &str) -> bool {
        self.desktop
            .places
            .remote
            .get(id)
            .is_some_and(|list| list.iter().any(|p| p == path))
    }
    pub(super) fn toggle_remote_favorite(&mut self, id: &str, path: &str) {
        if !crate::remote::valid_path(path) {
            return;
        }
        let places = &mut self.desktop.places;
        let list = places.remote.entry(id.to_owned()).or_default();
        if let Some(i) = list.iter().position(|p| p == path) {
            list.remove(i);
            if let Some(tags) = places.remote_tags.get_mut(id) {
                tags.remove(path);
            }
        } else {
            list.push(path.to_owned());
        }
        self.folder_prefs_changed = true;
    }
    fn remote_favorites(
        &mut self,
        ui: &mut Ui,
        id: &str,
        dir: &str,
        command: &mut Option<Command>,
    ) {
        ui.set_width(254.);
        if Symbol::Favorite.row(
            ui,
            if self.saved(id, dir) {
                tr!("Remove current favorite", "Bu klasörü favorilerden kaldır")
            } else {
                tr!("Add current folder", "Bu klasörü favorilere ekle")
            },
        ) {
            self.toggle_remote_favorite(id, dir);
            ui.close();
        }
        if let Some(path) = self
            .views
            .get(id)
            .map(View::favorite_dir)
            .filter(|p| *p != dir && !p.is_empty())
        {
            let title = if self.saved(id, path) {
                tr!("Remove", "Kaldır")
            } else {
                tr!("Add", "Ekle")
            };
            if Symbol::Folder.row(ui, &format!("{title} · {}", leaf(path))) {
                let p = path.to_owned();
                self.toggle_remote_favorite(id, &p);
                ui.close();
            }
        }
        menu::separator(ui);
        if Symbol::Settings.row(ui, tr!("Manage favorites", "Favorileri yönet")) {
            self.edit_favorite = Some((id.into(), None));
            egui::Popup::close_all(ui.ctx());
        }
        if let Some(list) = self
            .desktop
            .places
            .remote
            .get(id)
            .filter(|list| !list.is_empty())
        {
            menu::separator(ui);
            let key = Id::new(("ftp_favorite_search", id));
            let mut filter = ui
                .data_mut(|d| d.remove_temp::<String>(key))
                .unwrap_or_default();
            ui.add(
                egui::TextEdit::singleline(&mut filter)
                    .hint_text(tr!("Find favorite…", "Favori ara…"))
                    .desired_width(f32::INFINITY),
            );
            let needle = explorer_ui::fold_name(filter.trim());
            ui.data_mut(|d| d.insert_temp(key, filter));
            let tags = self.desktop.places.remote_tags.get(id);
            let mut groups = Vec::<(&str, Vec<&str>)>::new();
            let mut plain = vec![];
            for p in list {
                let tag = tags.and_then(|t| t.get(p));
                let group = tag.map_or("", |t| t.group.as_str());
                if !needle.is_empty()
                    && !explorer_ui::name_matches(
                        &format!("{group} {} {p}", label(p, tag)),
                        &needle,
                    )
                {
                    continue;
                }
                if group.is_empty() || !needle.is_empty() {
                    plain.push(p.as_str());
                } else if let Some(g) = groups.iter_mut().find(|g| g.0 == group) {
                    g.1.push(p);
                } else {
                    groups.push((group, vec![p.as_str()]));
                }
            }
            let mut edit = None;
            egui::ScrollArea::vertical()
                .max_height(270.)
                .show(ui, |ui| {
                    let mut row = |ui: &mut Ui, p: &str| {
                        let r = menu::menu_row(
                            ui,
                            label(p, tags.and_then(|t| t.get(p))),
                            menu::Mark::Action(Symbol::Folder),
                            &menu::Trailing::Nothing,
                            true,
                        )
                        .on_hover_text(p);
                        if r.secondary_clicked() {
                            edit = Some(p.to_owned());
                        }
                        if r.clicked() {
                            *command = Some(open(p, true));
                            ui.close();
                        }
                    };
                    for (name, items) in groups {
                        menu::submenu(ui, name, |ui| {
                            egui::ScrollArea::vertical()
                                .max_height(290.)
                                .show(ui, |ui| {
                                    for p in items {
                                        row(ui, p);
                                    }
                                });
                        });
                    }
                    for p in plain {
                        row(ui, p);
                    }
                });
            if edit.is_some() {
                self.edit_favorite = Some((id.into(), edit));
                egui::Popup::close_all(ui.ctx());
            }
        }
    }
    pub(super) fn pinned_folders(&mut self, ui: &mut Ui, id: &str, command: &mut Option<Command>) {
        let places = &self.desktop.places;
        let (Some(tags), Some(list)) = (places.remote_tags.get(id), places.remote.get(id)) else {
            return;
        };
        let pins: Vec<_> = list
            .iter()
            .filter(|p| tags.get(*p).is_some_and(|m| m.pinned))
            .collect();
        if pins.is_empty() {
            return;
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.;
            let count = ((ui.available_width() - 34.) / 67.).floor().max(1.) as usize;
            let n = count.min(pins.len());
            let width = ((ui.available_width() - if n < pins.len() { 34. } else { 0. }) / n as f32
                - 3.)
                .min(112.);
            for &p in &pins[..n] {
                let r = ui
                    .add_sized(
                        [width, 24.],
                        egui::Button::new(egui::RichText::new(label(p, tags.get(p))).small())
                            .truncate(),
                    )
                    .on_hover_text(p);
                if r.clicked() {
                    *command = Some(open(p, true));
                }
                if r.secondary_clicked() {
                    self.edit_favorite = Some((id.into(), Some(p.clone())));
                }
            }
            if n < pins.len() {
                let r = tool(
                    ui,
                    Tool::More,
                    true,
                    30.,
                    tr!("Pinned favorites", "Sabit favoriler"),
                );
                menu::popup_menu(&r).show(|ui| {
                    for &p in &pins[n..] {
                        if Symbol::Folder.row(ui, label(p, tags.get(p))) {
                            *command = Some(open(p, true));
                        }
                    }
                });
            }
        });
    }
}
fn edit_path(ui: &Ui, id: &str, dir: &str) {
    let key = Id::new(("ftp_path_edit", id)).with(dir);
    ui.data_mut(|d| {
        d.insert_temp(key, dir.to_owned());
        d.insert_temp(key.with("focus"), true);
    });
}
fn leaf(path: &str) -> &str {
    path.rsplit('/')
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or("/")
}
fn label<'a>(p: &'a str, tag: Option<&'a FavoriteInfo>) -> &'a str {
    tag.filter(|t| !t.label.is_empty())
        .map_or_else(|| leaf(p), |t| t.label.as_str())
}
