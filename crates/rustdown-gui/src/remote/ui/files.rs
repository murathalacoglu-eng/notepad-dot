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
    Shell(String),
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
    shell: bool,
    paired: Option<&Path>,
    command: &mut Option<Command>,
) {
    use menu::{Mark::None as Plain, plain_row};
    menu::hide_lead_column(ui);
    if plain_row(ui, tr!("Open", "Aç"), Plain) {
        *command = Some(open(path, e.dir));
    }
    if shell && plain_row(ui, tr!("Open SSH terminal", "SSH terminali aç"), Plain) {
        *command = Some(Command::Shell(if e.dir {
            path.into()
        } else {
            crate::remote::parent_dir(path).into()
        }));
    }
    if e.dir {
        if plain_row(ui, tr!("Download", "İndir"), Plain)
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
    pub(crate) fn panel_header(&mut self, ui: &mut egui::Ui) {
        ui.spacing_mut().item_spacing.x = 3.;
        let mut picked = None;
        let title = tr!("Accounts", "Hesaplar");
        let current = self
            .active
            .as_deref()
            .and_then(|id| self.get(id))
            .map_or(title, |a| a.name.as_str());
        egui::ComboBox::from_id_salt("ftp_accounts")
            .width((ui.available_width() - 59.).max(55.))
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
        if icon_button(ui, Icon::Add, tr!("New connection", "Yeni bağlantı")).clicked() {
            self.manager = true;
            self.message.clear();
            self.draft = Some(super::Account::new());
        }
        if icon_button(
            ui,
            Icon::Accounts,
            tr!("Manage accounts", "Hesapları yönet"),
        )
        .clicked()
        {
            self.manager = true;
            self.message.clear();
        }
    }
    fn account_rows(&mut self, ui: &mut egui::Ui) {
        ui.separator();
        if !self.accounts.iter().any(|a| self.ftp_row(a)) {
            ui.vertical_centered(|ui| {
                ui.add_space(14.);
                if ui.button(tr!("New connection", "Yeni bağlantı")).clicked() {
                    self.manager = true;
                    self.message.clear();
                    self.draft = Some(super::Account::new());
                }
            });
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
                    if let Some(path) = response.dnd_release_payload::<PathBuf>() {
                        self.drop_local(&id, &path);
                    }
                    menu::context_menu(&response, |ui| {
                        #[cfg(windows)]
                        if self
                            .get(&id)
                            .is_some_and(crate::remote::Account::shell_enabled)
                            && menu::plain_row(
                                ui,
                                tr!("Open SSH terminal", "SSH terminali aç"),
                                menu::Mark::None,
                            )
                        {
                            self.ssh.open(&id, None, false);
                        }
                        if menu::plain_row(
                            ui,
                            if expanded {
                                tr!("Disconnect", "Bağlantıyı kes")
                            } else {
                                tr!("Connect", "Bağlan")
                            },
                            menu::Mark::None,
                        ) {
                            picked = Some(id.clone());
                        }
                        if menu::plain_row(
                            ui,
                            tr!("Edit connection", "Bağlantıyı düzenle"),
                            menu::Mark::None,
                        ) {
                            self.draft = self.get(&id).cloned();
                            self.manager = true;
                            self.message.clear();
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
            self.open_panel(id);
        }
    }
    fn file_toolbar(&mut self, ui: &mut egui::Ui, id: &str, dir: &str, readonly: bool) {
        let compact = !readonly && ui.available_width() < 185.;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.;
            let up = icon_button(ui, Icon::Up, tr!("Parent folder", "Üst klasör")).clicked();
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
            if up || refresh {
                self.browse(id, if up { parent_dir(dir) } else { dir }.to_owned());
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
                    self.rename = Some((id.to_owned(), dir.to_owned()));
                }
                let (mut files, mut folders) = (false, false);
                if compact {
                    let more = ui
                        .add_sized([24., 24.], egui::Button::new("•••").frame(false))
                        .on_hover_text(tr!("More actions", "Diğer işlemler"));
                    menu::popup_menu(&more).show(|ui| {
                        files = menu::plain_row(ui, upload, menu::Mark::None);
                        folders = menu::plain_row(ui, folder, menu::Mark::None);
                        fold = menu::plain_row(ui, collapse, menu::Mark::None);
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
                v.branches.clear();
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
        let path = ui
            .add(egui::Label::new(egui::RichText::new(dir).small().monospace()).truncate())
            .on_hover_text(dir);
        explorer_ui::folder_widget(
            &path,
            explorer_ui::RefreshTarget::Remote(id.to_owned(), dir.to_owned()),
        );
        menu::context_menu(&path, |ui| {
            #[cfg(windows)]
            if self
                .get(id)
                .is_some_and(crate::remote::Account::shell_enabled)
                && menu::plain_row(
                    ui,
                    tr!("Open SSH terminal", "SSH terminali aç"),
                    menu::Mark::None,
                )
            {
                self.ssh.open(id, Some(dir.to_owned()), true);
            }
            if menu::plain_row(ui, tr!("Copy path", "Yolu kopyala"), menu::Mark::None) {
                ui.ctx().copy_text(dir.to_owned());
            }
        });
    }
    pub(crate) fn panel(&mut self, ui: &mut egui::Ui) {
        self.drop_target = None;
        self.account_rows(ui);
        let Some(id) = self.active.clone() else {
            return;
        };
        let Some(a) = self.get(&id) else {
            return;
        };
        let readonly = a.readonly;
        let shell = cfg!(windows) && a.shell_enabled();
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
                ui.vertical(|ui| self.file_toolbar(ui, &id, &dir, readonly));
            });
        });
        if self.active.is_none() {
            return;
        }
        let busy = self.busy(&id);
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
            let scroll = std::mem::take(&mut view.scroll_to_selection);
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
            let height = explorer_ui::row_height(&font);
            let mut area = egui::ScrollArea::vertical();
            if scroll
                && let Some(index) = rows.iter().position(|(_, parent, entry)| {
                    !entry.dir
                        && *parent == parent_dir(&view.selected)
                        && view.selected.rsplit('/').next() == Some(entry.name.as_str())
                })
            {
                let offset =
                    (index as f32).mul_add(height, -(ui.available_height() - height).max(0.) / 2.);
                area = area.vertical_scroll_offset(offset.max(0.));
            }
            area.id_salt((&id, &dir))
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
                            if e.dir {
                                explorer_ui::folder_widget(
                                    &response,
                                    explorer_ui::RefreshTarget::Remote(id.clone(), path.clone()),
                                );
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
                                row_menu(
                                    ui,
                                    &path,
                                    e,
                                    readonly,
                                    shell,
                                    dest.as_deref(),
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
        let mut rect = ui.max_rect();
        rect.min.y = top;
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
            name: "assets".into(),
            dir: true,
            size: 0,
        });
        view.rows.push(Entry {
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
                        remote.file_toolbar(ui, "test", "/", false);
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
