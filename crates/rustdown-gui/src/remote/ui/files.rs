use super::{
    Action, Remote,
    dialog::{Mark, badge},
};
use crate::{
    explorer::FileAction,
    explorer_tree::{Row, RowKind},
    explorer_ui::{self, Icon, icon_button},
    menu,
    remote::{Entry, View, join, local_name, parent_dir},
};
use eframe::egui;
use std::path::{Path, PathBuf};

impl View {
    fn visible_rows(&self) -> Vec<(usize, &str, &Entry)> {
        let filter = self.filter.to_lowercase();
        let mut stack = vec![(0, self.dir.as_str(), self.rows.iter())];
        let mut rows = Vec::with_capacity(self.rows.len());
        while let Some((depth, dir, entries)) = stack.last_mut() {
            let Some(entry) = entries.next() else {
                stack.pop();
                continue;
            };
            if !self.hidden && entry.name.starts_with('.') {
                continue;
            }
            let level = *depth;
            if filter.is_empty() || entry.name.to_lowercase().contains(&filter) {
                rows.push((level, *dir, entry));
            }
            if entry.dir
                && !self.branches.is_empty()
                && let Some((child, items)) = self.branches.get_key_value(&join(dir, &entry.name))
            {
                stack.push((level + 1, child.as_str(), items.iter()));
            }
        }
        rows
    }
}
enum Command {
    Request(String, Action),
    SelectFile(PathBuf),
    Rename(String, String),
    Collapse(String),
}
fn open(path: &str, dir: bool) -> Command {
    Command::Request(
        path.to_owned(),
        if dir { Action::List } else { Action::Open },
    )
}
fn modify(op: FileAction, path: &str, e: &Entry) -> Command {
    match op {
        FileAction::Delete => Command::Request(path.to_owned(), Action::Delete(e.dir)),
        FileAction::Rename => Command::Rename(format!("={path}"), e.name.clone()),
    }
}
fn row_menu(
    ui: &mut egui::Ui,
    path: &str,
    e: &Entry,
    readonly: bool,
    paired: Option<&Path>,
    command: &mut Option<Command>,
) {
    use menu::{Mark::None as Plain, plain_row};
    menu::hide_lead_column(ui);
    if plain_row(ui, tr!("Open", "Aç"), Plain) {
        *command = Some(open(path, e.dir));
    }
    if !e.dir {
        if plain_row(ui, tr!("Download", "İndir"), Plain)
            && let Some(file) = rfd::FileDialog::new().set_file_name(&e.name).save_file()
        {
            *command = Some(Command::Request(path.to_owned(), Action::Download(file)));
        }
        if let Some(dest) = paired
            && plain_row(ui, tr!("Local folder", "Yerel klasör"), Plain)
        {
            if dest.is_file() {
                *command = Some(Command::SelectFile(dest.to_path_buf()));
            } else if dest.parent().is_some_and(Path::is_dir) {
                *command = Some(Command::Request(
                    path.to_owned(),
                    Action::Download(dest.to_path_buf()),
                ));
            }
        }
    }
    if plain_row(ui, tr!("Copy path", "Yolu kopyala"), Plain) {
        ui.ctx().copy_text(path.to_owned());
    }
    if !readonly {
        menu::separator(ui);
        if let Some(op) = explorer_ui::action_menu(ui) {
            *command = Some(modify(op, path, e));
        }
    }
}

impl Remote {
    pub(crate) fn panel_header(&self, ui: &mut egui::Ui) {
        if let Some(a) = self.active.as_deref().and_then(|id| self.get(id)) {
            badge(ui, a.protocol.label(), Mark::Server);
            if a.live {
                badge(ui, tr!("Live", "Canlı"), Mark::Remove);
            }
            if a.readonly {
                ui.label("🔒")
                    .on_hover_text(tr!("Read only", "Salt okunur"));
            }
            ui.add(egui::Label::new(egui::RichText::new(&a.name).strong()).truncate())
                .on_hover_text(&a.name);
        }
    }
    fn file_toolbar(&mut self, ui: &mut egui::Ui, id: &str, dir: &str, readonly: bool) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 3.;
            if icon_button(ui, Icon::Up, tr!("Parent folder", "Üst klasör")).clicked() {
                self.browse(id, parent_dir(dir).to_owned());
            }
            if icon_button(ui, Icon::Refresh, tr!("Refresh", "Yenile")).clicked() {
                self.browse(id, dir.to_owned());
            }
            if icon_button(ui, Icon::CollapseAll, tr!("Collapse all", "Tümünü daralt")).clicked()
                && let Some(v) = self.views.get_mut(id)
            {
                v.branches.clear();
            }
            if !readonly {
                if icon_button(
                    ui,
                    Icon::Add,
                    tr!("New file or folder", "Yeni dosya veya klasör"),
                )
                .clicked()
                {
                    self.focus_name = true;
                    self.new_name.clear();
                    self.rename = Some((id.to_owned(), dir.to_owned()));
                }
                if icon_button(ui, Icon::Upload(false), tr!("Upload files", "Dosya yükle"))
                    .clicked()
                    && let Some(files) = rfd::FileDialog::new().pick_files()
                {
                    for file in files {
                        if let Ok(name) = local_name(&file) {
                            self.enqueue(id, join(dir, name), Action::Upload(file));
                        }
                    }
                }
                if icon_button(ui, Icon::Upload(true), tr!("Upload folder", "Klasör yükle"))
                    .clicked()
                    && let Some(folder) = rfd::FileDialog::new().pick_folder()
                    && let Ok(name) = local_name(&folder)
                {
                    self.enqueue(id, join(dir, name), Action::Upload(folder));
                }
            }
            if icon_button(
                ui,
                Icon::Accounts,
                tr!("Manage accounts", "Hesapları yönet"),
            )
            .clicked()
            {
                self.message.clear();
                self.manager = true;
            }
        });
        let path = ui
            .add(egui::Label::new(egui::RichText::new(dir).small().monospace()).truncate())
            .on_hover_text(dir);
        menu::context_menu(&path, |ui| {
            if menu::plain_row(ui, tr!("Copy path", "Yolu kopyala"), menu::Mark::None) {
                ui.ctx().copy_text(dir.to_owned());
            }
        });
    }
    pub(crate) fn panel(&mut self, ui: &mut egui::Ui) {
        let Some(id) = self.active.clone() else {
            return;
        };
        let Some(a) = self.get(&id) else {
            return;
        };
        let readonly = a.readonly;
        let root = a.root.clone();
        let local = (!a.local.is_empty()).then(|| PathBuf::from(&a.local));
        let dir = self
            .views
            .get(&id)
            .map_or_else(|| root.clone(), |v| v.dir.clone());
        let mut target = dir.clone();
        let mut command = None;
        ui.add_space(3.);
        ui.separator();
        ui.scope(|ui| {
            ui.set_width((ui.available_width() - 12.).max(60.));
            ui.horizontal(|ui| {
                ui.add_space(4.);
                ui.vertical(|ui| self.file_toolbar(ui, &id, &dir, readonly));
            });
        });
        let busy = self.busy(&id);
        if busy {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.weak(tr!("Loading…", "Yükleniyor…"));
            });
        }
        if let Some(view) = self.views.get_mut(&id) {
            ui.horizontal(|ui| {
                ui.add_space(4.);
                ui.add(
                    egui::TextEdit::singleline(&mut view.filter)
                        .hint_text(tr!("Search", "Ara"))
                        .desired_width((ui.available_width() - 55.).max(45.)),
                );
                ui.checkbox(&mut view.hidden, ".*")
                    .on_hover_text(tr!("Show hidden files", "Gizli dosyaları göster"));
            });
            ui.separator();
            #[cfg(windows)]
            let icons = self
                .type_icons
                .get_or_insert_with(crate::shell_icons::Icons::types);
            #[cfg(windows)]
            icons.prepare(ui.ctx());
            let font = explorer_ui::tree_font(ui);
            let rows = view.visible_rows();
            let mut selection = None;
            if rows.is_empty() && !busy {
                ui.weak(if view.filter.is_empty() {
                    tr!("Empty folder", "Klasör boş")
                } else {
                    tr!("No results", "Sonuç yok")
                });
            }
            ui.spacing_mut().item_spacing.y = 0.;
            egui::ScrollArea::vertical()
                .id_salt((&id, &dir))
                .auto_shrink([false, false])
                .show_rows(
                    ui,
                    explorer_ui::row_height(&font),
                    rows.len(),
                    |ui, range| {
                        for &(depth, parent, e) in rows.get(range).unwrap_or_default() {
                            let path = join(parent, &e.name);
                            let expanded = view.branches.contains_key(&path);
                            let kind = if e.dir {
                                RowKind::Folder { expanded }
                            } else {
                                RowKind::File {
                                    markdown: crate::is_markdown_path(Path::new(&e.name)),
                                }
                            };
                            let row = Row {
                                kind,
                                name: e.name.clone(),
                                depth,
                                path: PathBuf::from(&path),
                            };
                            #[cfg(windows)]
                            let icon = icons.for_entry(&e.name, e.dir);
                            #[cfg(not(windows))]
                            let icon = None;
                            let widget = egui::Id::new(("ftp_entry", &id, &path));
                            let (response, _) = explorer_ui::paint_row(
                                ui,
                                &row,
                                view.selected == path,
                                true,
                                &font,
                                icon,
                                widget,
                            );
                            if response.clicked() || response.secondary_clicked() {
                                selection = Some(path.clone());
                            }
                            let key = explorer_ui::file_key(&response);
                            if let Some(op) = key
                                && !readonly
                            {
                                command = Some(modify(op, &path, e));
                            }
                            if !e.dir && response.drag_started() {
                                response.dnd_set_drag_payload((id.clone(), path.clone()));
                            }
                            if response.double_clicked()
                                || (response.has_focus()
                                    && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                            {
                                command = Some(open(&path, e.dir));
                            } else if e.dir && response.clicked() {
                                command = Some(if expanded {
                                    Command::Collapse(path.clone())
                                } else {
                                    Command::Request(path.clone(), Action::Expand)
                                });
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
                                        3.,
                                        ui.visuals().selection.stroke,
                                        egui::StrokeKind::Inside,
                                    );
                                }
                                target.clone_from(&path);
                            }
                            menu::context_menu(&response, |ui| {
                                let dest = local.as_ref().and_then(|p| {
                                    Path::new(&path).strip_prefix(&root).ok().map(|s| p.join(s))
                                });
                                row_menu(ui, &path, e, readonly, dest.as_deref(), &mut command);
                            });
                            response.on_hover_ui(|ui| {
                                ui.label(&path);
                                if !e.dir {
                                    ui.weak(format!("{} B", e.size));
                                }
                            });
                        }
                    },
                );
            if let Some(path) = selection {
                view.selected = path;
            }
        } else if !busy {
            ui.vertical_centered(|ui| {
                if ui.button(tr!("Connect", "Bağlan")).clicked() {
                    self.browse(&id, dir);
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
                rect.shrink(1.),
                3.,
                egui::Stroke::new(2., ui.visuals().selection.stroke.color),
                egui::StrokeKind::Inside,
            );
            ui.painter().text(
                rect.left_bottom(),
                egui::Align2::LEFT_BOTTOM,
                format!("↑ {target}"),
                egui::FontId::proportional(13.),
                ui.visuals().text_color(),
            );
        }
        match command {
            Some(Command::Request(path, action)) => self.enqueue(&id, path, action),
            Some(Command::Rename(path, name)) => {
                self.rename = Some((id, path));
                self.new_name = name;
                self.focus_name = true;
            }
            Some(Command::SelectFile(path)) => self.paired = Some(path),
            Some(Command::Collapse(path)) => {
                if let Some(v) = self.views.get_mut(&id) {
                    v.collapse(&path);
                }
            }
            None => {}
        }
    }
}
