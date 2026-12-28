use super::{
    Action, Remote,
    dialog::{Mark, badge},
};
use crate::{
    explorer::FileAction,
    explorer_tree::{Row, RowKind},
    explorer_ui::{self, Icon, icon_button},
    menu,
    remote::{
        Entry, NameMode, RemoteClipboard, RemoteItem, View, clipboard_event, destination, join,
        local_name, parent_dir,
    },
};
use eframe::egui;
use std::path::{Path, PathBuf};

use crate::remote::FileRow;
use std::sync::Arc;

impl View {
    fn marked(&self, path: &str) -> bool {
        self.selected == path || self.marked.contains(path)
    }

    fn select_row(&mut self, path: String, ctrl: bool, shift: bool) {
        if shift {
            let anchor = if self.anchor.is_empty() {
                &self.selected
            } else {
                &self.anchor
            };
            let rows = self.visible.get_or_init(|| self.visible_rows());
            let position = |p: &str| {
                rows.iter().position(|row| {
                    row.parent.as_ref() == parent_dir(p)
                        && row
                            .get(self)
                            .is_some_and(|entry| p.rsplit('/').next() == Some(&entry.name))
                })
            };
            if let (Some(a), Some(b)) = (position(anchor), position(&path)) {
                let range = rows[a.min(b)..=a.max(b)]
                    .iter()
                    .filter_map(|row| row.get(self).map(|e| join(&row.parent, &e.name)))
                    .collect::<Vec<_>>();
                if self.anchor.is_empty() {
                    self.anchor.clone_from(&self.selected);
                }
                if !ctrl {
                    self.marked.clear();
                }
                self.marked.extend(range);
                self.selected = path;
                return;
            }
        }
        self.anchor.clone_from(&path);
        if ctrl {
            if !self.selected.is_empty() {
                self.marked.insert(self.selected.clone());
            }
            if self.marked.remove(&path) {
                if self.selected == path {
                    self.selected = self.marked.iter().min().cloned().unwrap_or_default();
                }
                return;
            }
            self.marked.insert(path.clone());
        } else {
            self.marked.clear();
        }
        self.selected = path;
    }

    // Use the displayed order and omit descendants of a selected directory.
    // Never include hidden rows left over from a refresh or collapsed branch.
    fn group_for(&self, path: &str) -> Option<crate::remote::DownloadItems> {
        if self.marked.len() < 2 || !self.marked(path) {
            return None;
        }
        let mut items = Vec::new();
        let mut skip_depth = None;
        for row in self.visible.get_or_init(|| self.visible_rows()) {
            if skip_depth.is_some_and(|depth| row.depth > depth) {
                continue;
            }
            skip_depth = None;
            if let Some(e) = row.get(self) {
                let name = join(&row.parent, &e.name);
                if self.marked(&name) {
                    skip_depth = e.dir.then_some(row.depth);
                    items.push((name, e.dir));
                }
            }
        }
        (!items.is_empty()).then(|| Arc::new(items))
    }

    fn favorite_dir(&self) -> &str {
        if self.selected.is_empty() {
            return &self.dir;
        }
        let parent = parent_dir(&self.selected);
        let rows = if parent == self.dir {
            Some(&self.rows)
        } else {
            self.branches.get(parent)
        };
        match rows.and_then(|items| {
            items
                .iter()
                .find(|e| Some(e.name.as_str()) == self.selected.rsplit('/').next())
        }) {
            Some(e) if e.dir => &self.selected,
            Some(_) => parent,
            None => &self.dir,
        }
    }
    fn visible_rows(&self) -> Vec<FileRow> {
        let filter = explorer_ui::fold_name(self.filter.trim());
        // Keep the traversal iterative. A matching directory opens its whole
        // subtree. Other ancestors only survive if a descendant matches.
        let mut stack = vec![(
            0,
            Arc::<str>::from(self.dir.as_str()),
            self.rows.iter().enumerate(),
            filter.is_empty(),
            0,
        )];
        let mut rows = Vec::with_capacity(self.rows.len());
        while let Some((depth, dir, entries, show_all, start)) = stack.last_mut() {
            let Some((index, entry)) = entries.next() else {
                if *depth > 0 && rows.len() == *start {
                    if *show_all {
                        rows.push(FileRow {
                            depth: *depth,
                            parent: Arc::clone(dir),
                            entry: None,
                        });
                    } else {
                        rows.pop();
                    }
                }
                stack.pop();
                continue;
            };
            if !self.hidden && entry.name.starts_with('.') {
                continue;
            }
            let level = *depth;
            let matched = *show_all || explorer_ui::name_matches(&entry.name, &filter);
            let branch = if entry.dir && !self.branches.is_empty() {
                self.branches.get_key_value(&join(dir, &entry.name))
            } else {
                None
            };
            if matched || branch.is_some() {
                rows.push(FileRow {
                    depth: level,
                    parent: Arc::clone(dir),
                    entry: Some(index),
                });
            }
            if let Some((child, items)) = branch {
                stack.push((
                    level + 1,
                    Arc::from(child.as_str()),
                    items.iter().enumerate(),
                    matched,
                    rows.len(),
                ));
            }
        }
        rows
    }

    fn filter_bar(&mut self, ui: &mut egui::Ui, account: &str) -> bool {
        let hidden = self.hidden;
        let edit = explorer_ui::name_filter(
            ui,
            egui::Id::new(("ftp_search", account)),
            &mut self.filter,
            Some(&mut self.hidden),
        );
        if edit.changed() || hidden != self.hidden {
            self.marked.clear();
            self.anchor.clear();
            self.visible.take();
            self.scroll_to_selection = self.filter.is_empty();
        }
        edit.changed()
    }
    fn empty_hint(&self, dir: &str) -> &'static str {
        let entries = if dir == self.dir {
            self.rows.as_slice()
        } else {
            self.branches.get(dir).map_or(&[][..], Vec::as_slice)
        };
        if entries.is_empty() {
            tr!("Empty folder", "Klasör boş")
        } else if !self.hidden && entries.iter().all(|e| e.name.starts_with('.')) {
            tr!("Show hidden files", "Gizli dosyaları göster")
        } else {
            tr!("No results", "Sonuç yok")
        }
    }
}
enum Command {
    Shell(String),
    Request(String, Action),
    SelectFile(PathBuf),
    Name(String, String, NameMode),
    Clipboard(RemoteClipboard),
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
        FileAction::Rename => Command::Name(path.to_owned(), e.name.clone(), NameMode::Rename),
    }
}

fn transfer_command(source: &str, dir: &str, cut: bool) -> Option<Command> {
    let to = destination(source, dir)?;
    Some(Command::Request(
        source.to_owned(),
        if cut {
            Action::Move(to)
        } else {
            Action::Copy(to)
        },
    ))
}

fn clipboard_command(path: &str, cut: bool) -> Command {
    Command::Clipboard(RemoteClipboard {
        source: path.to_owned(),
        cut,
    })
}

fn clipboard_key(
    response: &egui::Response,
    path: Option<&str>,
    dir: &str,
    clip: Option<&RemoteClipboard>,
) -> Option<Command> {
    let ctx = &response.ctx;
    if !response.has_focus()
        || egui::Popup::is_any_open(ctx)
        || ctx.memory(|m| m.top_modal_layer().is_some())
    {
        return None;
    }
    ctx.input_mut(|i| {
        let mut command = None;
        i.events.retain(|event| {
            if !clipboard_event(event) {
                return true;
            }
            command = match event {
                egui::Event::Copy
                | egui::Event::Key {
                    key: egui::Key::C, ..
                } => path.map(|p| clipboard_command(p, false)),
                egui::Event::Cut
                | egui::Event::Key {
                    key: egui::Key::X, ..
                } => path.map(|p| clipboard_command(p, true)),
                _ => clip
                    .filter(|c| !matches!(event, egui::Event::Paste(text) if text != &c.source))
                    .and_then(|c| transfer_command(&c.source, dir, c.cut)),
            };
            false
        });
        command
    })
}

fn folder_target(
    ui: &egui::Ui,
    response: &egui::Response,
    id: &str,
    dir: &str,
    clip: Option<&RemoteClipboard>,
    command: &mut Option<Command>,
) {
    drop_into(ui, response, id, dir, command);
    if response.clicked() {
        response.request_focus();
    }
    if explorer_ui::track_row_focus(response)
        && let Some(op) = clipboard_key(response, None, dir, clip)
    {
        *command = Some(op);
    }
}

// Ancestors come from the current path. Showing them never requires a
// listing or permissions on any directory above a linked project's root.
struct Parents<'a> {
    account: &'a str,
    dir: &'a str,
    readonly: bool,
    drag: Option<egui::Pos2>,
    target: &'a mut String,
    command: &'a mut Option<Command>,
}
impl Parents<'_> {
    fn show(&mut self, ui: &mut egui::Ui) {
        let id = egui::Id::new(("ftp_parents", self.account, self.dir));
        let mut expanded = ui.data(|data| data.get_temp::<bool>(id)).unwrap_or(false);
        let parent = parent_dir(self.dir);
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 0.;
            let row = self.row(ui, parent, true);
            if parent == "/" {
                return;
            }
            let toggle = ui
                .interact(
                    egui::Rect::from_min_size(row.min, egui::vec2(24., row.height())),
                    id,
                    egui::Sense::click(),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(if expanded {
                    tr!("Collapse", "Daralt")
                } else {
                    tr!("Expand", "Genişlet")
                });
            if toggle.clicked() {
                expanded = !expanded;
                ui.data_mut(|data| data.insert_temp(id, expanded));
            }
            explorer_ui::paint_chevron(
                ui.painter(),
                toggle.rect.center(),
                expanded,
                ui.visuals().text_color(),
            );
            if expanded {
                egui::ScrollArea::vertical()
                    .id_salt(id)
                    .max_height((ui.available_height() * 0.35).max(28.))
                    .show(ui, |ui| {
                        let mut next = parent;
                        while next != "/" {
                            next = parent_dir(next);
                            self.row(ui, next, false);
                        }
                    });
            }
        });
    }
    fn row(&mut self, ui: &mut egui::Ui, path: &str, first: bool) -> egui::Rect {
        let font = explorer_ui::tree_font(ui);
        let (rect, _) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), explorer_ui::row_height(&font)),
            egui::Sense::hover(),
        );
        let mut hit = rect;
        if first && path != "/" {
            hit.min.x += 24.;
        }
        let id = egui::Id::new(("ftp_parent_row", self.account, self.dir, path));
        let response = ui
            .interact(hit, id, egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(path);
        let over = self.drag.map_or_else(
            || response.hovered(),
            |pos| hit.intersect(ui.clip_rect()).contains(pos),
        );
        if over || response.has_focus() {
            ui.painter()
                .rect_filled(hit, 4., ui.visuals().widgets.hovered.weak_bg_fill);
        }
        if over && !self.readonly {
            path.clone_into(self.target);
        }
        let icon = rect.left_center() + egui::vec2(33., 0.);
        explorer_ui::paint_folder(ui.painter(), icon);
        let label = if first {
            let name = path
                .rsplit('/')
                .next()
                .filter(|s| !s.is_empty())
                .unwrap_or("/");
            format!("..  {}  ·  {name}", tr!("Parent folder", "Üst klasör"))
        } else {
            path.to_owned()
        };
        ui.painter()
            .with_clip_rect(rect.intersect(ui.clip_rect()))
            .text(
                icon + egui::vec2(16., 0.),
                egui::Align2::LEFT_CENTER,
                label,
                font,
                ui.visuals().hyperlink_color,
            );
        if response.clicked() {
            *self.command = Some(open(path, true));
        }
        if !self.readonly {
            drop_into(ui, &response, self.account, path, self.command);
        }
        rect
    }
}

fn folder_menu(
    ui: &mut egui::Ui,
    dir: &str,
    clip: Option<&RemoteClipboard>,
    command: &mut Option<Command>,
) {
    if menu::Symbol::Add.row(ui, tr!("New file", "Yeni dosya")) {
        *command = Some(Command::Name(dir.to_owned(), String::new(), NameMode::File));
    }
    if menu::Symbol::NewFolder.row(ui, tr!("New folder", "Yeni klasör")) {
        *command = Some(Command::Name(
            dir.to_owned(),
            String::new(),
            NameMode::Folder,
        ));
    }
    menu::separator(ui);
    let paste = clip.and_then(|c| transfer_command(&c.source, dir, c.cut));
    if menu::Symbol::Paste.key(ui, tr!("Paste", "Yapıştır"), "Ctrl+V", paste.is_some()) {
        *command = paste;
    }
}

fn drop_into(
    ui: &egui::Ui,
    response: &egui::Response,
    id: &str,
    dir: &str,
    command: &mut Option<Command>,
) {
    use crate::remote::{desktop::Kind, drag};
    if !response.contains_pointer() {
        return;
    }
    if let Some(path) = response.dnd_hover_payload::<PathBuf>() {
        let Ok(name) = local_name(&path) else {
            return;
        };
        let list = explorer_ui::manager::paths(ui.ctx(), &path);
        let moving = list.len() == 1
            && ui.input(|i| i.modifiers.shift && !i.modifiers.ctrl)
            && path.is_file();
        drag::hint(
            ui,
            response.rect,
            if moving { Kind::Move } else { Kind::Upload },
            dir,
            list.len(),
        );
        if response.dnd_release_payload::<PathBuf>().is_some() {
            *command = Some(if list.len() > 1 {
                Command::Request(dir.to_owned(), Action::UploadMany(Arc::new(list)))
            } else if moving {
                Command::Request(join(dir, name), Action::SendMove((*path).clone()))
            } else {
                Command::Request(join(dir, name), Action::Upload((*path).clone()))
            });
        }
    } else if let Some(item) = response.dnd_hover_payload::<RemoteItem>() {
        if item.group.is_some() {
            drag::hint(ui, response.rect, Kind::Invalid, dir, item.count());
            return;
        }
        let bridge = item.account != id;
        let copy = bridge || ui.input(|i| i.modifiers.ctrl);
        let kind = if !bridge && destination(&item.path, dir).is_none() {
            Kind::Invalid
        } else if copy {
            Kind::Copy
        } else {
            Kind::Move
        };
        drag::hint(ui, response.rect, kind, dir, 1);
        if kind != Kind::Invalid && response.dnd_release_payload::<RemoteItem>().is_some() {
            *command = if bridge {
                Some(Command::Request(
                    join(dir, item.path.rsplit('/').next().unwrap_or_default()),
                    Action::Bridge(item),
                ))
            } else {
                transfer_command(&item.path, dir, !copy)
            };
        }
    }
}

struct RowOptions<'a> {
    readonly: bool,
    shell: bool,
    paired: Option<&'a Path>,
    clip: Option<&'a RemoteClipboard>,
}

fn row_menu(
    ui: &mut egui::Ui,
    path: &str,
    e: &Entry,
    options: &RowOptions<'_>,
    command: &mut Option<Command>,
) {
    if menu::Symbol::Open.row(ui, tr!("Open", "Aç")) {
        *command = Some(open(path, e.dir));
    }
    if options.shell && menu::Symbol::Terminal.row(ui, tr!("Open SSH terminal", "SSH terminali aç"))
    {
        *command = Some(Command::Shell(if e.dir {
            path.into()
        } else {
            crate::remote::parent_dir(path).into()
        }));
    }
    if e.dir {
        if menu::Symbol::Download.row(ui, tr!("Download", "İndir"))
            && let Some(folder) = rfd::FileDialog::new()
                .set_title(tr!("Choose destination folder", "Hedef klasörü seçin"))
                .pick_folder()
        {
            *command = Some(Command::Request(
                path.to_owned(),
                Action::DownloadTree(folder),
            ));
        }
    } else {
        if menu::Symbol::Download.row(ui, tr!("Download", "İndir"))
            && let Some(file) = rfd::FileDialog::new().set_file_name(&e.name).save_file()
        {
            *command = Some(Command::Request(path.to_owned(), Action::Download(file)));
        }
        if let Some(dest) = options.paired
            && menu::Symbol::Folder.row(ui, tr!("Local folder", "Yerel klasör"))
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
    if menu::Symbol::Path.row(ui, tr!("Copy path", "Yolu kopyala")) {
        ui.ctx().copy_text(path.to_owned());
    }
    if !options.readonly {
        menu::separator(ui);
        if menu::Symbol::Cut.key(ui, tr!("Cut", "Kes"), "Ctrl+X", true) {
            *command = Some(clipboard_command(path, true));
        }
        if menu::Symbol::Copy.key(ui, tr!("Copy", "Kopyala"), "Ctrl+C", true) {
            *command = Some(clipboard_command(path, false));
        }
        menu::separator(ui);
        folder_menu(
            ui,
            if e.dir { path } else { parent_dir(path) },
            options.clip,
            command,
        );
        menu::separator(ui);
        if let Some(op) = explorer_ui::action_menu(ui) {
            *command = Some(modify(op, path, e));
        }
    }
}

impl Remote {
    pub(super) fn ftp_picker(&mut self, ui: &mut egui::Ui) {
        let mut picked = None;
        let title = tr!("Accounts", "Hesaplar");
        let current = self
            .active
            .as_deref()
            .and_then(|id| self.get(id))
            .map_or(title, |a| a.name.as_str());
        crate::ui_style::controls::Choice::from_id_salt("ftp_accounts")
            .width(ui.available_width().max(35.))
            .truncate()
            .selected_text(current)
            .show_ui(ui, |ui| {
                if ui.selectable_label(self.active.is_none(), title).clicked() {
                    picked.clone_from(&self.active);
                }
                for a in self.accounts.iter().filter(|a| self.ftp_row(a)) {
                    if ui
                        .selectable_label(
                            self.active.as_ref() == Some(&a.id),
                            format!("[{}]  {}", a.protocol.label(), a.name),
                        )
                        .on_hover_text(&a.host)
                        .clicked()
                        && self.active.as_ref() != Some(&a.id)
                    {
                        picked = Some(a.id.clone());
                    }
                }
            })
            .response
            .on_hover_text(title);
        if let Some(id) = picked {
            self.open_panel(id);
        }
    }
    fn account_rows(&mut self, ui: &mut egui::Ui) {
        ui.separator();
        if !self.accounts.iter().any(|a| self.ftp_row(a)) {
            if crate::ui_style::fluent::empty_state(
                ui,
                crate::menu::Symbol::Connect,
                tr!("No connections yet", "Henüz bağlantı yok"),
                Some(tr!("New connection", "Yeni bağlantı")),
            ) {
                self.manager = true;
                self.message.clear();
                self.draft = Some(super::Account::new());
            }
            return;
        }
        let height = if self.active.is_some() {
            (ui.available_height() * 0.32).clamp(58., 204.)
        } else {
            ui.available_height()
        };
        let mut picked = None;
        egui::ScrollArea::vertical()
            .id_salt("ftp_connections")
            .max_height(height)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 1.;
                for (id, name) in self.labels() {
                    let Some(a) = self.get(&id) else {
                        continue;
                    };
                    let expanded = self.active.as_ref() == Some(&id);
                    let text = format!("[{}:{}]", a.protocol.label(), name);
                    let response = account_row(ui, &text, expanded, self.views.contains_key(&id));
                    if response.clicked() {
                        picked = Some(id.clone());
                    }
                    let dest = self
                        .views
                        .get(&id)
                        .map_or_else(|| self.last_dir(a), |v| v.dir.clone());
                    if !a.readonly {
                        let mut action = None;
                        drop_into(ui, &response, &id, &dest, &mut action);
                        if let Some(Command::Request(p, op)) = action {
                            self.enqueue(&id, p, op);
                        }
                    }
                    if crate::remote::rename::key(&response) {
                        self.rename_account = Some(crate::remote::rename::Prompt::new(&id, &name));
                    }
                    menu::context_menu(&response, |ui| {
                        use menu::Symbol;
                        let (icon, label) = if expanded {
                            (Symbol::Disconnect, tr!("Disconnect", "Bağlantıyı kes"))
                        } else {
                            (Symbol::Connect, tr!("Connect", "Bağlan"))
                        };
                        if icon.row(ui, label) {
                            picked = Some(id.clone());
                        }
                        if !expanded
                            && Symbol::Move.row(ui, tr!("Open in second pane", "İkinci panelde aç"))
                        {
                            if !self.views.contains_key(&id) && !self.busy(&id) {
                                self.browse(&id, dest.clone());
                            }
                            self.peer = Some(id.clone());
                        }
                        #[cfg(windows)]
                        if self
                            .get(&id)
                            .is_some_and(crate::remote::Account::shell_enabled)
                            && Symbol::Terminal
                                .row(ui, tr!("Open SSH terminal", "SSH terminali aç"))
                        {
                            self.ssh.open(&id, None, false);
                        }
                        if let Some(action) = self
                            .get(&id)
                            .and_then(|a| super::accounts::account_menu(ui, a))
                        {
                            self.account_action(&id, action, super::Scope::Files);
                        }
                    });
                    response.on_hover_text(format!(
                        "{}\n{}",
                        self.tab_tooltip(&id),
                        if expanded {
                            tr!("Disconnect", "Bağlantıyı kes")
                        } else {
                            tr!("Connect", "Bağlan")
                        }
                    ));
                }
            });
        if let Some(id) = picked {
            if self.peer.as_ref() == Some(&id) {
                self.peer = None;
            }
            self.open_panel(id);
        }
    }
    fn file_toolbar(
        &mut self,
        ui: &mut egui::Ui,
        id: &str,
        dir: &str,
        readonly: bool,
    ) -> Option<Command> {
        let mut command = None;
        let compact = !readonly && ui.available_width() < 185.;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.;
            // Keep the header and the scroll viewport fixed while the server responds.
            // The existing disconnect button also cancels pending work.
            let busy = self.busy(id);
            let refresh = if busy {
                let pending = icon_button(ui, Icon::Refresh, tr!("Loading…", "Yükleniyor…"));
                let rect = pending.rect.shrink(3.);
                ui.painter().hline(
                    rect.x_range(),
                    rect.bottom(),
                    egui::Stroke::new(2., ui.visuals().hyperlink_color),
                );
                false
            } else {
                icon_button(ui, Icon::Refresh, tr!("Refresh", "Yenile")).clicked()
            };
            if refresh {
                self.browse(id, dir.to_owned());
            }
            let collapse = tr!("Collapse all", "Tümünü daralt");
            let upload = tr!("Upload files", "Dosya yükle");
            let folder = tr!("Upload folder", "Klasör yükle");
            let mut fold = !compact && icon_button(ui, Icon::CollapseAll, collapse).clicked();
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
                    self.rename = Some((id.to_owned(), dir.to_owned(), NameMode::Create));
                }
                let (mut files, mut folders) = (false, false);
                if compact {
                    let more = ui
                        .add_sized([24., 24.], egui::Button::new("•••").frame(false))
                        .on_hover_text(tr!("More actions", "Diğer işlemler"));
                    menu::popup_menu(&more).show(|ui| {
                        files = menu::Symbol::Upload.row(ui, upload);
                        folders = menu::Symbol::NewFolder.row(ui, folder);
                        fold = menu::Symbol::Collapse.row(ui, collapse);
                        if files || folders || fold {
                            ui.close();
                        }
                    });
                } else {
                    files = icon_button(ui, Icon::Upload(false), upload).clicked();
                    folders = icon_button(ui, Icon::Upload(true), folder).clicked();
                }
                if files && let Some(paths) = rfd::FileDialog::new().pick_files() {
                    self.upload_selection(id, dir, paths);
                }
                if folders
                    && let Some(path) = rfd::FileDialog::new().pick_folder()
                    && let Ok(name) = local_name(&path)
                {
                    self.enqueue(id, join(dir, name), Action::Upload(path));
                }
            }
            if fold && let Some(v) = self.views.get_mut(id) {
                ui.data_mut(|data| data.remove::<bool>(egui::Id::new(("ftp_parents", id, dir))));
                v.branches.clear();
                v.visible.take();
            }
            ui.add_space((ui.available_width() - 26.).max(0.));
            let close = icon_button(ui, Icon::Close, tr!("Disconnect", "Bağlantıyı kes"));
            let close = if busy {
                close.on_hover_text(tr!("Cancel", "İptal"))
            } else {
                close
            };
            if close.clicked() {
                self.disconnect(id);
            }
        });
        let favorite = self
            .views
            .get(id)
            .map_or(dir, View::favorite_dir)
            .to_owned();
        let path = ui
            .horizontal(|ui| {
                ui.menu_button("★", |ui| {
                    let list = self.desktop.places.remote.entry(id.to_owned()).or_default();
                    favorite_menu(ui, &favorite, list);
                    for p in list.iter() {
                        if menu::Symbol::Favorite.row(ui, p) {
                            command = Some(open(p, true));
                        }
                    }
                })
                .response
                .on_hover_text(format!("{} · {favorite}", tr!("Favorites", "Favoriler")));
                ui.add(
                    egui::Label::new(egui::RichText::new(dir).small().monospace())
                        .truncate()
                        .sense(egui::Sense::click()),
                )
                .on_hover_text(dir)
            })
            .inner;
        if !readonly {
            folder_target(
                ui,
                &path,
                id,
                dir,
                self.views.get(id).and_then(|v| v.clipboard.as_ref()),
                &mut command,
            );
        }
        explorer_ui::folder_widget(
            &path,
            explorer_ui::RefreshTarget::Remote(id.to_owned(), dir.to_owned()),
        );
        menu::context_menu(&path, |ui| {
            if menu::plain_row(
                ui,
                tr!("Compare with local folder…", "Yerel klasörle karşılaştır…"),
                menu::Mark::Action(menu::Symbol::Move),
            ) {
                let mut picker = rfd::FileDialog::new();
                if let Some(a) = self.get(id)
                    && !a.local.is_empty()
                {
                    picker = picker.set_directory(&a.local);
                }
                if let Some(folder) = picker.pick_folder() {
                    command = Some(Command::Request(
                        dir.to_owned(),
                        Action::Compare(folder, false),
                    ));
                }
            }
            let list = self.desktop.places.remote.entry(id.to_owned()).or_default();
            favorite_menu(ui, &favorite, list);
            let address_id = egui::Id::new(("address", id, dir));
            let mut address = ui
                .data(|d| d.get_temp::<String>(address_id))
                .unwrap_or_else(|| dir.to_owned());
            let edit = ui.text_edit_singleline(&mut address);
            if edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                command = Some(open(&address, true));
                ui.close();
            }
            ui.data_mut(|d| d.insert_temp(address_id, address));
            for p in list.iter() {
                if menu::Symbol::Favorite.row(ui, p) {
                    command = Some(open(p, true));
                }
            }
            #[cfg(windows)]
            if self
                .get(id)
                .is_some_and(crate::remote::Account::shell_enabled)
                && menu::plain_row(
                    ui,
                    tr!("Open SSH terminal", "SSH terminali aç"),
                    menu::Mark::Action(menu::Symbol::Terminal),
                )
            {
                self.ssh.open(id, Some(dir.to_owned()), true);
            }
            if menu::Symbol::Path.row(ui, tr!("Copy path", "Yolu kopyala")) {
                ui.ctx().copy_text(dir.to_owned());
            }
            if !readonly {
                folder_menu(
                    ui,
                    dir,
                    self.views.get(id).and_then(|v| v.clipboard.as_ref()),
                    &mut command,
                );
            }
        });
        command
    }
    pub(crate) fn panel(&mut self, ui: &mut egui::Ui) {
        self.drop_target = None;
        self.account_rows(ui);
        if let Some(peer) = self
            .peer
            .clone()
            .filter(|p| Some(p) != self.active.as_ref())
            && let Some(a) = self.get(&peer)
        {
            let title = format!("{} · {}", a.protocol.label(), a.name);
            let mut visible = true;
            egui::Window::new(title)
                .id(egui::Id::new("remote_peer"))
                .open(&mut visible)
                .default_size([310., 490.])
                .show(ui.ctx(), |ui| self.file_pane(ui, peer));
            if !visible {
                self.peer = None;
            }
        }
        let Some(id) = self.active.clone() else {
            return;
        };
        self.file_pane(ui, id);
    }
    fn file_pane(&mut self, ui: &mut egui::Ui, id: String) {
        let Some(a) = self.get(&id) else {
            return;
        };
        let readonly = a.readonly;
        let shell = cfg!(windows) && a.shell_enabled();
        #[cfg(windows)]
        a.copy_fields().footer(ui, &a.name, None);
        let pane_bottom = ui.available_rect_before_wrap().bottom();
        let root = a.root.clone();
        let local = (!a.local.is_empty()).then(|| PathBuf::from(&a.local));
        let dir = self
            .views
            .get(&id)
            .map_or_else(|| root.clone(), |v| v.dir.clone());
        let mut target = dir.clone();
        let mut command = None;
        if readonly {
            badge(ui, tr!("Read only", "Salt okunur"), Mark::Server);
        }
        let top = ui.cursor().top();
        ui.separator();
        ui.scope(|ui| {
            ui.set_width((ui.available_width() - 12.).max(60.));
            ui.horizontal(|ui| {
                ui.add_space(4.);
                ui.vertical(|ui| command = self.file_toolbar(ui, &id, &dir, readonly));
            });
        });
        if self.active.is_none() {
            return;
        }
        let busy = self.busy(&id);
        let expanding = |path: &str| {
            self.running
                .iter()
                .map(|r| &r.job)
                .chain(&self.queue)
                .any(|job| {
                    job.account == id && matches!(job.action, Action::Expand) && job.path == path
                })
        };
        if let Some(view) = self.views.get_mut(&id) {
            let changed = view.filter_bar(ui, &id);
            ui.separator();
            if dir != "/" && !dir.is_empty() {
                Parents {
                    account: &id,
                    dir: &dir,
                    readonly,
                    drag: self.drag_pos,
                    target: &mut target,
                    command: &mut command,
                }
                .show(ui);
            }
            #[cfg(windows)]
            let icons = self
                .type_icons
                .get_or_insert_with(crate::shell_icons::Icons::types);
            #[cfg(windows)]
            icons.prepare(ui.ctx());
            let font = explorer_ui::tree_font(ui);
            let scroll = std::mem::take(&mut view.scroll_to_selection);
            let restore_offset = std::mem::take(&mut view.restore_offset);
            let rows = view.visible.get_or_init(|| view.visible_rows());
            let mut selection = None;
            let mut space = ui.available_rect_before_wrap();
            if rows.is_empty() {
                ui.weak(if busy {
                    tr!("Loading…", "Yükleniyor…")
                } else {
                    view.empty_hint(&dir)
                });
            }
            ui.spacing_mut().item_spacing.y = 0.;
            let height = explorer_ui::row_height(&font);
            space.min.y += height * rows.len() as f32;
            if !readonly && space.is_positive() {
                let blank = ui.interact(
                    space,
                    egui::Id::new(("ftp_blank", &id, &dir)),
                    egui::Sense::click(),
                );
                folder_target(ui, &blank, &id, &dir, view.clipboard.as_ref(), &mut command);
                menu::context_menu(&blank, |ui| {
                    folder_menu(ui, &dir, view.clipboard.as_ref(), &mut command);
                });
            }
            let mut area = egui::ScrollArea::vertical();
            if scroll
                && let Some(index) = rows.iter().position(|row| {
                    row.parent.as_ref() == parent_dir(&view.selected)
                        && row.get(view).is_some_and(|e| {
                            view.selected.rsplit('/').next() == Some(e.name.as_str())
                        })
                })
            {
                let offset =
                    (index as f32).mul_add(height, -(ui.available_height() - height).max(0.) / 2.);
                area = area.vertical_scroll_offset(offset.max(0.));
            } else if changed {
                area = area.vertical_scroll_offset(0.);
            } else if restore_offset {
                area = area.vertical_scroll_offset(view.offset);
            }
            let output = area
                .id_salt((&id, &dir))
                .auto_shrink([false, false])
                .show_rows(
                    ui,
                    explorer_ui::row_height(&font),
                    rows.len(),
                    |ui, range| {
                        crate::remote::drag::scroll(ui);
                        for item in rows.get(range).unwrap_or_default() {
                            let depth = item.depth;
                            let parent = item.parent.as_ref();
                            let Some(e) = item.get(view) else {
                                let (rect, hint) = ui.allocate_exact_size(
                                    egui::vec2(ui.available_width(), height),
                                    egui::Sense::hover(),
                                );
                                if !readonly {
                                    drop_into(ui, &hint, &id, parent, &mut command);
                                }
                                ui.painter().text(
                                    rect.left_center()
                                        + egui::vec2((depth as f32).mul_add(14., 20.), 0.),
                                    egui::Align2::LEFT_CENTER,
                                    view.empty_hint(parent),
                                    font.clone(),
                                    ui.visuals().weak_text_color(),
                                );
                                continue;
                            };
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
                                view.marked(&path),
                                true,
                                &font,
                                icon,
                                widget,
                            );
                            let loading = e.dir && busy && expanding(&path);
                            if !readonly
                                && e.dir
                                && !expanded
                                && !loading
                                && (response.contains_pointer()
                                    || self.drag_pos.is_some_and(|pos| response.rect.contains(pos)))
                                && crate::remote::drag::dwell(
                                    ui,
                                    response.rect,
                                    &format!("{id}:{path}"),
                                )
                            {
                                command = Some(Command::Request(path.clone(), Action::Expand));
                            }
                            if loading {
                                // Paint over the chevron without moving the rows below it.
                                let center = response.rect.left_center()
                                    + egui::vec2((depth as f32).mul_add(14., 14.), 0.);
                                let rect =
                                    egui::Rect::from_center_size(center, egui::Vec2::splat(15.));
                                ui.painter()
                                    .circle_filled(center, 7.5, ui.visuals().panel_fill);
                                egui::Spinner::new().paint_at(ui, rect);
                            }
                            let modifiers = ui.input(|i| i.modifiers);
                            let ctrl = modifiers.ctrl || modifiers.command;
                            let modified = ctrl || modifiers.shift;
                            if response.clicked() {
                                selection = Some((path.clone(), ctrl, modifiers.shift));
                            } else if (response.secondary_clicked() || response.drag_started())
                                && !view.marked(&path)
                            {
                                selection = Some((path.clone(), false, false));
                            }
                            if e.dir {
                                explorer_ui::folder_widget(
                                    &response,
                                    explorer_ui::RefreshTarget::Remote(id.clone(), path.clone()),
                                );
                            }
                            let key = explorer_ui::file_key(&response);
                            if let Some(op) = key
                                && view.marked.len() < 2
                                && !readonly
                            {
                                command = Some(modify(op, &path, e));
                            }
                            if response.drag_started() {
                                response.dnd_set_drag_payload(RemoteItem {
                                    group: view.group_for(&path),
                                    account: id.clone(),
                                    path: path.clone(),
                                    dir: e.dir,
                                });
                            }
                            if !readonly {
                                if let Some(op) = clipboard_key(
                                    &response,
                                    Some(&path),
                                    if e.dir { &path } else { parent },
                                    view.clipboard.as_ref(),
                                ) {
                                    command = Some(op);
                                }
                                if e.dir || egui::DragAndDrop::has_any_payload(ui.ctx()) {
                                    drop_into(
                                        ui,
                                        &response,
                                        &id,
                                        if e.dir { &path } else { parent },
                                        &mut command,
                                    );
                                }
                            }
                            if (response.double_clicked() && !modified)
                                || (response.has_focus()
                                    && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                            {
                                command = Some(open(&path, e.dir));
                            } else if e.dir && response.clicked() && !modified && !loading {
                                command = Some(if expanded {
                                    Command::Collapse(path.clone())
                                } else {
                                    Command::Request(path.clone(), Action::Expand)
                                });
                            }
                            if self.drag_pos.map_or_else(
                                || response.hovered(),
                                |pos| response.rect.intersect(ui.clip_rect()).contains(pos),
                            ) {
                                if ui.input(|i| !i.raw.hovered_files.is_empty()) {
                                    ui.painter().rect_stroke(
                                        response.rect,
                                        3.,
                                        ui.visuals().selection.stroke,
                                        egui::StrokeKind::Inside,
                                    );
                                }
                                target = if e.dir {
                                    path.clone()
                                } else {
                                    parent.to_owned()
                                };
                            }
                            menu::context_menu(&response, |ui| {
                                if let Some(items) = view.group_for(&path) {
                                    let label =
                                        format!("{} ({})", tr!("Download", "İndir"), items.len());
                                    if menu::Symbol::Download.row(ui, &label)
                                        && let Some(folder) = rfd::FileDialog::new().pick_folder()
                                    {
                                        command = Some(Command::Request(
                                            dir.clone(),
                                            Action::DownloadMany(folder, items),
                                        ));
                                    }
                                    return;
                                }
                                let dest = local.as_ref().and_then(|p| {
                                    Path::new(&path).strip_prefix(&root).ok().map(|s| p.join(s))
                                });
                                row_menu(
                                    ui,
                                    &path,
                                    e,
                                    &RowOptions {
                                        readonly,
                                        shell,
                                        paired: dest.as_deref(),
                                        clip: view.clipboard.as_ref(),
                                    },
                                    &mut command,
                                );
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
            view.offset = output.state.offset.y;
            if let Some((path, ctrl, shift)) = selection {
                view.select_row(path, ctrl, shift);
            }
        } else if busy {
            ui.weak(tr!("Loading…", "Yükleniyor…"));
        } else {
            ui.vertical_centered(|ui| {
                if ui.button(tr!("Connect", "Bağlan")).clicked() {
                    self.browse(&id, dir);
                }
            });
        }
        let mut rect = ui.max_rect();
        rect.min.y = top;
        rect.max.y = pane_bottom;
        if self.drop_target.is_none()
            || self
                .drag_pos
                .or_else(|| ui.ctx().pointer_hover_pos())
                .is_some_and(|pos| rect.contains(pos))
        {
            self.drop_target = Some((rect, id.clone(), target.clone()));
        }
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
            Some(Command::Shell(path)) => {
                #[cfg(windows)]
                self.ssh.open(&id, Some(path), true);
                #[cfg(not(windows))]
                drop(path);
            }
            Some(Command::Request(path, Action::Open)) => {
                self.requested_file = Some((id, path));
                ui.ctx().request_repaint();
            }
            Some(Command::Request(path, Action::List)) => {
                let pending = self
                    .queue
                    .iter()
                    .rev()
                    .chain(self.running.iter().map(|r| &r.job))
                    .find(|j| j.account == id && matches!(j.action, Action::List));
                if pending.is_none_or(|j| j.path != path) {
                    self.browse(&id, path);
                }
            }
            Some(Command::Request(path, action)) => self.enqueue(&id, path, action),
            Some(Command::Clipboard(clip)) => {
                if let Some(view) = self.views.get_mut(&id) {
                    ui.ctx().copy_text(clip.source.clone());
                    view.clipboard = Some(clip);
                }
            }
            Some(Command::Name(path, name, mode)) => {
                self.rename = Some((id, path, mode));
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

fn favorite_menu(ui: &mut egui::Ui, dir: &str, list: &mut Vec<String>) {
    let saved = list.iter().any(|p| p == dir);
    ui.add(egui::Label::new(egui::RichText::new(dir).small()).truncate())
        .on_hover_text(dir);
    if menu::plain_row(
        ui,
        if saved {
            tr!("Remove favorite", "Favorilerden kaldır")
        } else {
            tr!("Add favorite", "Favorilere ekle")
        },
        menu::Mark::Action(menu::Symbol::Favorite),
    ) {
        if saved {
            list.retain(|p| p != dir);
        } else {
            list.push(dir.to_owned());
        }
    }
}
fn account_row(ui: &mut egui::Ui, text: &str, expanded: bool, listed: bool) -> egui::Response {
    use egui::{Rect, Stroke, StrokeKind, vec2};
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), 29.), egui::Sense::click());
    let painter = ui.painter();
    let visuals = ui.visuals();
    let accent = crate::ui_style::accent_fill(visuals);
    let surface = rect.shrink2(vec2(5., 1.));
    if expanded || response.hovered() {
        painter.rect_filled(
            surface,
            5.,
            if expanded {
                visuals.selection.bg_fill.gamma_multiply(0.28)
            } else {
                visuals.widgets.hovered.weak_bg_fill
            },
        );
    }
    let mark = surface.left_center() + vec2(10., 0.);
    let pen = Stroke::new(1.45, visuals.weak_text_color());
    let points = if expanded {
        [vec2(-3.5, -2.), vec2(0., 1.5), vec2(3.5, -2.)]
    } else {
        [vec2(-2., -3.5), vec2(1.5, 0.), vec2(-2., 3.5)]
    };
    painter.add(egui::Shape::line(points.map(|p| mark + p).to_vec(), pen));
    let c = mark + vec2(19., 0.);
    let blue = Stroke::new(1.3, accent);
    let display = Rect::from_center_size(c - vec2(1., 1.5), vec2(13., 10.));
    painter.rect_filled(display, 2., accent.gamma_multiply(0.16));
    painter.rect_stroke(display, 2., blue, StrokeKind::Middle);
    painter.line_segment([c - vec2(1., -4.), c - vec2(1., -6.)], blue);
    painter.line_segment([c + vec2(-5., 6.), c + vec2(3., 6.)], blue);
    let dot = c + vec2(5., 3.);
    painter.circle_filled(dot, 4.4, visuals.panel_fill);
    painter.circle_filled(
        dot,
        3.3,
        if listed {
            super::dialog::ink(visuals.dark_mode, Mark::Key)
        } else {
            accent
        },
    );
    let pos = c + vec2(15., 0.);
    let mut job = egui::text::LayoutJob::simple_singleline(
        text.to_owned(),
        explorer_ui::tree_font(ui),
        visuals.text_color(),
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width((surface.right() - pos.x - 5.).max(1.));
    let galley = painter.layout_job(job);
    painter.galley(
        pos - vec2(0., galley.size().y / 2.),
        galley,
        visuals.text_color(),
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

#[cfg(test)]
mod toolbar_tests {
    use super::*;
    use egui::{Event, Modifiers, PointerButton};

    fn entry(name: &str, dir: bool) -> Entry {
        Entry {
            modified: None,
            name: name.into(),
            dir,
            size: 0,
        }
    }

    #[test]
    fn range_skips_empty_placeholders_and_selected_descendants() -> Result<(), &'static str> {
        let mut v = View {
            dir: "/".into(),
            rows: vec![
                entry("a", true),
                entry("b", true),
                entry("c", true),
                entry("d", false),
            ],
            ..Default::default()
        };
        v.expanded("/a", vec![entry("file", false)]);
        v.expanded("/b", Vec::new());
        v.select_row("/c".into(), false, false);
        v.select_row("/a".into(), false, true);
        assert!(v.marked("/a/file"));
        let roots = v.group_for("/a/file").ok_or("no roots")?;
        assert_eq!(
            &*roots,
            &vec![
                ("/a".to_owned(), true),
                ("/b".to_owned(), true),
                ("/c".to_owned(), true)
            ]
        );
        v.select_row("/b".into(), true, false);
        assert!(!v.marked("/b"));
        v.select_row("/d".into(), true, false);
        assert_eq!(v.group_for("/d").ok_or("no group")?.len(), 3);
        v.select_row("/c".into(), false, false);
        assert!(!v.marked("/a") && v.group_for("/c").is_none());
        Ok(())
    }

    #[test]
    fn favorite_uses_current_selection_not_just_the_panel_root() {
        let mut view = View {
            dir: "/".into(),
            rows: vec![entry("site", true)],
            ..View::default()
        };
        view.branches.insert(
            "/site".into(),
            vec![entry("public", true), entry("index.php", false)],
        );
        for (selected, expected) in [
            ("", "/"),
            ("/site", "/site"),
            ("/site/public", "/site/public"),
            ("/site/index.php", "/site"),
            ("/gone", "/"),
        ] {
            selected.clone_into(&mut view.selected);
            assert_eq!(view.favorite_dir(), expected);
        }
    }
    #[test]
    fn matched_folders_show_their_subtrees_and_matching_leaves_keep_their_parents() {
        let mut view = View {
            dir: "/".into(),
            filter: " AKD ".into(),
            rows: vec![entry("akdiltercume.com", true), entry("other", true)],
            ..Default::default()
        };
        view.branches.insert(
            "/akdiltercume.com".into(),
            vec![
                entry("www", true),
                entry("empty", true),
                entry(".env", false),
            ],
        );
        view.branches.insert(
            "/akdiltercume.com/www".into(),
            vec![entry("index.php", false)],
        );
        view.branches
            .insert("/akdiltercume.com/empty".into(), vec![]);
        view.branches
            .insert("/other".into(), vec![entry("unrelated", false)]);
        let names = |v: &View| {
            v.visible_rows()
                .into_iter()
                .map(|r| {
                    (
                        r.depth,
                        r.get(v).map_or_else(String::new, |e| e.name.clone()),
                    )
                })
                .collect::<Vec<_>>()
        };
        let mut expected = vec![
            (0, "akdiltercume.com".into()),
            (1, "www".into()),
            (2, "index.php".into()),
        ];
        expected.extend([(1, "empty".into()), (2, String::new())]);
        assert_eq!(names(&view), expected);
        view.hidden = true;
        expected.push((1, ".env".into()));
        assert_eq!(names(&view), expected);
        view.filter = "index".into();
        assert_eq!(names(&view), expected[..3]);
        view.filter = "missing".into();
        assert!(view.visible_rows().is_empty());
        assert_eq!(view.empty_hint("/"), tr!("No results", "Sonuç yok"));
        assert_eq!(
            view.empty_hint("/akdiltercume.com/empty"),
            tr!("Empty folder", "Klasör boş")
        );
    }

    #[test]
    fn linked_path_has_collapsed_parents_and_a_direct_up_row() -> Result<(), &'static str> {
        let mut h = crate::test_harness::Harness::with_sidebars();
        let mut app = crate::RustdownApp::default();
        let account = crate::remote::Account::new();
        let id = account.id.clone();
        app.remote.accounts.push(account);
        let dir = "/sites/shop/www";
        app.remote.views.insert(
            id.clone(),
            View {
                dir: dir.into(),
                ..Default::default()
            },
        );
        app.remote.open_panel(id.clone());
        app.show_remote_sidebar();
        h.settle(&mut app);
        let row = |path: &str| egui::Id::new(("ftp_parent_row", &id, dir, path));
        let toggle = egui::Id::new(("ftp_parents", &id, dir));
        assert!(h.ctx.read_response(row("/sites")).is_none());
        let button = h
            .ctx
            .read_response(toggle)
            .ok_or("no parents")?
            .rect
            .center();
        h.click(&mut app, button);
        h.settle(&mut app);
        assert!(h.ctx.read_response(row("/sites")).is_some());
        assert!(h.ctx.read_response(row("/")).is_some());
        assert!(app.remote.queue.is_empty());
        let parent = h
            .ctx
            .read_response(row("/sites/shop"))
            .ok_or("no parent")?
            .rect
            .center();
        h.click(&mut app, parent);
        h.click(&mut app, parent);
        assert_eq!(app.remote.queue.len(), 1);
        let job = app.remote.queue.pop_front().ok_or("no navigation")?;
        assert_eq!(job.path, "/sites/shop");
        assert!(matches!(job.action, Action::List));
        app.remote.views.get_mut(&id).ok_or("no view")?.dir = "/".into();
        let output = h.settle(&mut app);
        assert!(crate::test_harness::find_text(&output, "..  Üst klasör  ·  /").is_none());
        Ok(())
    }

    #[test]
    fn filtered_click_expands_and_escape_keeps_the_branch() -> Result<(), &'static str> {
        let mut h = crate::test_harness::Harness::with_sidebars();
        let mut app = crate::RustdownApp::default();
        let account = crate::remote::Account::new();
        let id = account.id.clone();
        app.remote.accounts.push(account);
        app.remote.views.insert(
            id.clone(),
            View {
                dir: "/".into(),
                filter: "akd".into(),
                rows: vec![entry("akdiltercume.com", true), entry("other", true)],
                ..Default::default()
            },
        );
        app.remote.open_panel(id.clone());
        app.show_remote_sidebar();
        h.settle(&mut app);
        let row = |path: &str| egui::Id::new(("ftp_entry", &id, path));
        let path = "/akdiltercume.com";
        let pos = h
            .ctx
            .read_response(row(path))
            .ok_or("missing match")?
            .rect
            .center();
        assert!(h.ctx.read_response(row("/other")).is_none());
        h.click(&mut app, pos);
        let request = app.remote.queue.pop_front().ok_or("missing request")?;
        assert!(matches!(request.action, Action::Expand));
        assert_eq!(request.path, path);
        app.remote
            .views
            .get_mut(&id)
            .ok_or("no view")?
            .expanded(path, vec![entry("www", true), entry("index.php", false)]);
        h.settle(&mut app);
        assert!(h.ctx.read_response(row("/akdiltercume.com/www")).is_some());
        assert!(
            h.ctx
                .read_response(row("/akdiltercume.com/index.php"))
                .is_some()
        );
        assert!(h.ctx.read_response(row("/other")).is_none());
        let field = egui::Id::new(("ftp_search", &id));
        h.ctx.memory_mut(|m| m.request_focus(field));
        h.frame(
            &mut app,
            vec![Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
        );
        h.settle(&mut app);
        assert!(h.ctx.read_response(row("/other")).is_some());
        assert!(h.ctx.read_response(row("/akdiltercume.com/www")).is_some());
        assert!(app.remote.queue.is_empty());
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    fn ftp_drop_area_ends_before_the_connection_footer() -> Result<(), &'static str> {
        let ctx = crate::test_harness::Harness::new().ctx;
        let mut remote = Remote::default();
        let mut account = crate::remote::Account::new();
        account.host = "ftp.invalid".into();
        account.name = "Sample".into();
        let id = account.id.clone();
        remote.accounts.push(account);
        remote.active = Some(id.clone());
        remote.views.insert(id, View::default());
        let output = ctx.run(crate::diagnostics::diagnostics_raw_input(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| remote.panel(ui));
        });
        let address =
            crate::test_harness::find_text(&output, "ftp.invalid:22").ok_or("missing host")?;
        let (area, _, _) = remote.drop_target.ok_or("missing drop area")?;
        assert!(area.is_positive() && area.bottom() < address.top());
        Ok(())
    }

    #[test]
    fn create_menu_targets_clicked_folder_or_blank_area() -> Result<(), &'static str> {
        for blank in [false, true] {
            let driver = crate::test_harness::Harness::new();
            let ctx = &driver.ctx;
            let mut remote = Remote::default();
            let account = crate::remote::Account::new();
            let id = account.id.clone();
            remote.accounts.push(account);
            remote.active = Some(id.clone());
            remote.views.insert(
                id.clone(),
                View {
                    dir: "/www".into(),
                    rows: vec![Entry {
                        modified: None,
                        name: "assets".into(),
                        dir: true,
                        size: 0,
                    }],
                    ..Default::default()
                },
            );
            let mut frame = |events| {
                let mut input = crate::diagnostics::diagnostics_raw_input();
                input.events = events;
                ctx.run(input, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| remote.panel(ui));
                })
            };
            let _ = frame(vec![]);
            let _ = frame(vec![]);
            let widget = if blank {
                egui::Id::new(("ftp_blank", &id, "/www"))
            } else {
                egui::Id::new(("ftp_entry", &id, "/www/assets"))
            };
            let start = ctx
                .read_response(widget)
                .ok_or("missing target")?
                .rect
                .center();
            let pointer = |pos, button, pressed| Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers: Modifiers::NONE,
            };
            let _ = frame(vec![Event::PointerMoved(start)]);
            for pressed in [true, false] {
                let _ = frame(vec![pointer(start, PointerButton::Secondary, pressed)]);
            }
            let _ = frame(vec![]);
            let menu = frame(vec![]);
            let label = if blank {
                tr!("New folder", "Yeni klasör")
            } else {
                tr!("New file", "Yeni dosya")
            };
            let choice = crate::test_harness::find_text(&menu, label)
                .ok_or("missing menu item")?
                .center();
            let _ = frame(vec![Event::PointerMoved(choice)]);
            for pressed in [true, false] {
                let _ = frame(vec![pointer(choice, PointerButton::Primary, pressed)]);
            }
            let (owner, target, mode) = remote.rename.ok_or("missing create dialog")?;
            assert_eq!(owner, id);
            assert_eq!(target, if blank { "/www" } else { "/www/assets" });
            assert!(
                mode == if blank {
                    NameMode::Folder
                } else {
                    NameMode::File
                }
            );
        }
        Ok(())
    }

    #[test]
    fn remote_drag_and_clipboard_use_the_same_destination() -> Result<(), &'static str> {
        let driver = crate::test_harness::Harness::new();
        let ctx = &driver.ctx;
        let mut remote = Remote::default();
        let account = crate::remote::Account::new();
        let id = account.id.clone();
        remote.accounts.push(account);
        remote.active = Some(id.clone());
        remote.views.insert(
            id.clone(),
            View {
                dir: "/www".into(),
                rows: [("folder", true), ("dest", true), ("index.php", false)]
                    .map(|(name, dir)| Entry {
                        modified: None,
                        name: name.into(),
                        dir,
                        size: 0,
                    })
                    .to_vec(),
                ..Default::default()
            },
        );
        let frame = |r: &mut Remote, events, modifiers| {
            let mut input = crate::diagnostics::diagnostics_raw_input();
            input.events = events;
            input.modifiers = modifiers;
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| r.panel(ui));
            });
        };
        let pos = |path: &str| {
            ctx.read_response(egui::Id::new(("ftp_entry", &id, path)))
                .map(|r| r.rect.center())
                .ok_or("row")
        };
        frame(&mut remote, vec![], Modifiers::NONE);
        frame(&mut remote, vec![], Modifiers::NONE);
        let dest = pos("/www/dest")?;
        for (source, mods) in [
            ("/www/folder", Modifiers::NONE),
            ("/www/index.php", Modifiers::CTRL),
        ] {
            let start = pos(source)?;
            let pointer = |pos, pressed| Event::PointerButton {
                pos,
                pressed,
                button: PointerButton::Primary,
                modifiers: mods,
            };
            frame(&mut remote, vec![Event::PointerMoved(start)], mods);
            frame(&mut remote, vec![pointer(start, true)], mods);
            frame(&mut remote, vec![Event::PointerMoved(dest)], mods);
            frame(&mut remote, vec![pointer(dest, false)], mods);
            let job = remote.queue.pop_back().ok_or("missing drag")?;
            assert_eq!(job.path, source);
            assert!(match job.action {
                Action::Copy(to) => mods.ctrl && to == "/www/dest/index.php",
                Action::Move(to) => !mods.ctrl && to == "/www/dest/folder",
                _ => false,
            });
        }
        for event in [Event::Copy, Event::Cut] {
            let cut = matches!(event, Event::Cut);
            for (path, key) in [
                ("/www/index.php", event),
                ("/www/dest", Event::Paste("/www/index.php".into())),
            ] {
                ctx.memory_mut(|m| m.request_focus(egui::Id::new(("ftp_entry", &id, path))));
                frame(&mut remote, vec![key], Modifiers::COMMAND);
            }
            let job = remote.queue.pop_back().ok_or("missing paste")?;
            assert_eq!(job.path, "/www/index.php");
            assert!(matches!(job.action, Action::Move(_)) == cut);
        }
        Ok(())
    }
    #[test]
    fn folder_requests_never_move_existing_rows() -> Result<(), &'static str> {
        use crate::test_harness::Harness;
        let driver = Harness::new();
        let ctx = &driver.ctx;
        let mut remote = Remote::default();
        let mut account = crate::remote::Account::new();
        account.name = "Example".into();
        let id = account.id.clone();
        remote.accounts.push(account);
        remote.active = Some(id.clone());
        let mut view = View {
            dir: "/www".into(),
            ..Default::default()
        };
        view.rows.push(Entry {
            modified: None,
            name: "assets".into(),
            dir: true,
            size: 0,
        });
        view.rows.push(Entry {
            modified: None,
            name: "index.php".into(),
            dir: false,
            size: 100,
        });
        remote.views.insert(id.clone(), view);
        for width in [158., 220., 360.] {
            let frame = |r: &mut Remote| -> Result<_, &'static str> {
                let mut raw = crate::diagnostics::diagnostics_raw_input();
                raw.screen_rect = Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width + 16., 540.),
                ));
                let _ = ctx.run(raw, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        r.panel(ui);
                    });
                });
                let row = |path: &str| {
                    ctx.read_response(egui::Id::new(("ftp_entry", &id, path)))
                        .map(|response| response.rect)
                        .ok_or("missing row")
                };
                Ok((row("/www/assets")?, row("/www/index.php")?))
            };
            let _ = frame(&mut remote)?;
            let before = frame(&mut remote)?;
            assert!((before.0.width() - width).abs() < 1.);
            remote.enqueue(&id, "/www/assets".into(), Action::Expand);
            assert!(remote.busy(&id));
            assert_eq!(frame(&mut remote)?, before);
            remote.queue.clear();
            assert_eq!(frame(&mut remote)?, before);
            remote.browse(&id, "/www".into());
            assert_eq!(frame(&mut remote)?, before);
            remote.queue.clear();
            assert_eq!(frame(&mut remote)?, before);
        }
        Ok(())
    }
    #[test]
    fn actions_and_disconnect_fit_one_row() {
        let ctx = egui::Context::default();
        assert!(crate::ui_style::configure_fonts(&ctx).is_ok());
        let mut remote = Remote::default();
        let _ = ctx.run(crate::diagnostics::diagnostics_raw_input(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                for width in [130., 148., 185., 190., 340.] {
                    ui.scope(|ui| {
                        ui.set_width(width);
                        let top = ui.cursor().top();
                        let _ = remote.file_toolbar(ui, "test", "/", false);
                        let h = ui.min_rect().bottom() - top;
                        assert!(h < 55., "{width} x {h}");
                        assert!(
                            ui.min_rect().width() <= width + 1.,
                            "{width}: {:?}",
                            ui.min_rect()
                        );
                    });
                }
            });
        });
    }
}
