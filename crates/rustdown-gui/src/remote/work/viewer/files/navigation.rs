use super::{
    browser::Pane,
    egui::{self, Key, Ui},
    panes::Cmd,
};
use crate::{menu::Symbol, remote::work::sessions::action};
pub(super) fn display(s: &str) -> String {
    if s == "/" {
        return tr!("Drives", "Sürücüler").into();
    }
    let mut text = s.trim_start_matches('/').replace('/', "\\");
    if text.ends_with(':') {
        text.push('\\');
    }
    text
}
pub(super) fn select_text(ui: &Ui, r: &egui::Response, end: usize) {
    use egui::text::{CCursor, CCursorRange};
    r.request_focus();
    if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), r.id) {
        state
            .cursor
            .set_char_range(Some(CCursorRange::two(CCursor::new(0), CCursor::new(end))));
        state.store(ui.ctx(), r.id);
    }
}
impl Pane {
    fn places(&mut self, ui: &mut Ui, right: bool) -> Option<Cmd> {
        let mut cmd = None;
        crate::menu::popup_style(ui.style_mut());
        let mark = self.view.favorites.contains(&self.path);
        if Symbol::Favorite.row(
            ui,
            if mark {
                tr!("Remove from favorites", "Favorilerden kaldır")
            } else {
                tr!("Add current folder", "Bu klasörü favorilere ekle")
            },
        ) {
            self.star(self.path.clone());
            ui.close();
        }
        crate::menu::separator(ui);
        let mut places = Vec::new();
        if right {
            if Symbol::View.row(ui, tr!("Desktop (automatic)", "Masaüstü (otomatik)")) {
                cmd = Some(Cmd::Desktop);
                ui.close();
            }
            if self.path.len() > 1
                && Symbol::Folder.row(
                    ui,
                    if self.view.startup == self.path {
                        tr!("Reset start folder", "Açılış klasörünü sıfırla")
                    } else {
                        tr!("Start here", "Açılış klasörü yap")
                    },
                )
            {
                if self.view.startup == self.path {
                    self.view.startup.clear();
                } else {
                    self.view.startup.clone_from(&self.path);
                }
                ui.close();
            }
            places.push(("/".to_string(), display("/")));
        } else {
            for (path, label) in [
                (dirs::desktop_dir(), tr!("Desktop", "Masaüstü")),
                (dirs::download_dir(), tr!("Downloads", "İndirilenler")),
                (dirs::document_dir(), tr!("Documents", "Belgeler")),
            ] {
                if let Some(p) = path {
                    places.push((p.display().to_string(), label.to_string()));
                }
            }
            for d in crate::win_ffi::logical_drives() {
                places.push((d.clone(), d));
            }
            if Symbol::Open.row(ui, tr!("Browse…", "Gözat…")) {
                ui.close();
                if let Some(folder) = rfd::FileDialog::new()
                    .set_directory(&self.path)
                    .pick_folder()
                {
                    self.address = folder.display().to_string();
                    cmd = Some(Cmd::Go);
                }
            }
        }
        egui::ScrollArea::vertical()
            .max_height(345.)
            .show(ui, |ui| {
                for (path, label) in places {
                    if Symbol::Folder.row(ui, &label) {
                        self.address = path;
                        cmd = Some(Cmd::Go);
                        ui.close();
                    }
                }
                for (title, items, icon) in [
                    (
                        tr!("Favorites", "Favoriler"),
                        &self.view.favorites,
                        Symbol::Favorite,
                    ),
                    (
                        tr!("Recent folders", "Son klasörler"),
                        &self.view.recent,
                        Symbol::Clock,
                    ),
                ] {
                    if items.is_empty() {
                        continue;
                    }
                    crate::menu::separator(ui);
                    ui.weak(title);
                    for path in items {
                        if icon.row(ui, &display(path)) {
                            self.address.clone_from(path);
                            cmd = Some(Cmd::Go);
                            ui.close();
                        }
                    }
                }
            });
        cmd
    }
    pub fn edit_box(&mut self, filter: bool) {
        self.mode = Some(filter);
        self.focus_edit = true;
        if !filter {
            self.address = display(&self.path);
        }
    }
    fn crumbs(&mut self, ui: &mut Ui, width: f32) -> Option<Cmd> {
        let (r, click) = ui.allocate_exact_size(egui::vec2(width, 25.), egui::Sense::click());
        ui.painter().rect(
            r,
            4.,
            ui.visuals().extreme_bg_color,
            ui.visuals().widgets.noninteractive.bg_stroke,
            egui::StrokeKind::Inside,
        );
        let mut parts = Vec::new();
        let mut at = self.path.trim_end_matches(['\\', '/']);
        while !at.is_empty() {
            let (parent, label) = at.rsplit_once(['\\', '/']).unwrap_or(("", at));
            if !label.is_empty() {
                parts.push((at, label));
            }
            at = parent;
        }
        let font = egui::FontId::proportional(13.);
        let mut remain = width - 12.;
        let mut shown = Vec::new();
        for (path, name) in &parts {
            let w = ui
                .painter()
                .layout_no_wrap(name.to_string(), font.clone(), ui.visuals().text_color())
                .size()
                .x
                + 14.;
            if w > remain && !shown.is_empty() {
                break;
            }
            shown.push((*path, *name, w.min(remain.max(0.))));
            remain -= w;
        }
        let painter = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
        let mut x = r.left() + 4.;
        if parts.is_empty() {
            painter.text(
                r.left_center() + egui::vec2(6., 0.),
                egui::Align2::LEFT_CENTER,
                display(&self.path),
                font.clone(),
                ui.visuals().text_color(),
            );
        }
        let mut jump = None;
        for (path, name, w) in shown.iter().rev() {
            let cell =
                egui::Rect::from_min_size(egui::pos2(x, r.top()), egui::vec2(*w, r.height()));
            let hover = ui.rect_contains_pointer(cell);
            let last = *path == parts[0].0;
            if hover && !last {
                painter.rect_filled(cell, 3., ui.visuals().widgets.hovered.bg_fill);
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                if click.clicked() {
                    jump = Some(display(path));
                }
            }
            painter.text(
                cell.left_center() + egui::vec2(3., 0.),
                egui::Align2::LEFT_CENTER,
                *name,
                font.clone(),
                ui.visuals().text_color(),
            );
            if !last {
                painter.text(
                    cell.right_center(),
                    egui::Align2::RIGHT_CENTER,
                    "›",
                    font.clone(),
                    ui.visuals().weak_text_color(),
                );
            }
            x += *w;
        }
        if let Some(dest) = jump {
            self.address = dest;
            return Some(Cmd::Go);
        }
        if click.clicked() {
            self.edit_box(false);
        }
        click.on_hover_text(display(&self.path));
        None
    }
    pub fn nav(&mut self, ui: &mut Ui, right: bool) -> Option<Cmd> {
        let mut cmd = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.;
            ui.spacing_mut().button_padding = egui::vec2(3., 2.);
            let wide = ui.available_width() > 285.;
            if self.mode.is_none() {
                for (label, tip, c, on) in [
                    ("←", tr!("Back", "Geri"), Cmd::Back, !self.back.is_empty()),
                    (
                        "→",
                        tr!("Forward", "İleri"),
                        Cmd::Forward,
                        !self.forward.is_empty(),
                    ),
                    (
                        "↑",
                        tr!("Parent", "Üst klasör"),
                        Cmd::Up,
                        self.parent(right).is_some(),
                    ),
                ] {
                    if (wide || c == Cmd::Up)
                        && ui
                            .add_enabled(
                                on,
                                egui::Button::new(egui::RichText::new(label).size(17.))
                                    .min_size(egui::vec2(26., 26.))
                                    .frame(false),
                            )
                            .on_hover_text(tip)
                            .clicked()
                    {
                        cmd = Some(c);
                    }
                }
                if wide && action(ui, Symbol::Refresh, tr!("Refresh", "Yenile"), true).clicked() {
                    cmd = Some(Cmd::Refresh);
                }
                ui.menu_button(
                    if self.view.favorites.contains(&self.path) {
                        "★"
                    } else {
                        "☆"
                    },
                    |ui| {
                        if let Some(c) = self.places(ui, right) {
                            cmd = Some(c);
                        }
                    },
                )
                .response
                .on_hover_text(tr!("Favorites and drives", "Favoriler ve sürücüler"));
                let width = (ui.available_width() - 32.).max(36.);
                if let Some(c) = self.crumbs(ui, width) {
                    cmd = Some(c);
                }
                if action(
                    ui,
                    Symbol::Search,
                    tr!("Find · Ctrl+F", "Ara · Ctrl+F"),
                    true,
                )
                .clicked()
                {
                    self.edit_box(true);
                }
            } else {
                let search = self.mode == Some(true);
                let text = if search {
                    &mut self.filter
                } else {
                    &mut self.address
                };
                let width = (ui.available_width() - 32.).max(35.);
                let r = ui.add_sized(
                    [width, 25.],
                    egui::TextEdit::singleline(text)
                        .id_salt(("location", search))
                        .hint_text(if search {
                            tr!("Find · *.pdf", "Ara · *.pdf")
                        } else {
                            tr!("Path", "Yol")
                        }),
                );
                if std::mem::take(&mut self.focus_edit) {
                    select_text(ui, &r, text.chars().count());
                }
                if search && r.changed() {
                    self.order();
                }
                let enter = ui.input(|i| i.key_pressed(Key::Enter));
                let escape = ui.input(|i| i.key_pressed(Key::Escape));
                if action(ui, Symbol::Close, tr!("Close", "Kapat"), true).clicked() || escape {
                    self.mode = None;
                    if search {
                        self.filter.clear();
                        self.order();
                    }
                } else if !search && r.lost_focus() {
                    if enter {
                        cmd = Some(Cmd::Go);
                    }
                    self.mode = None;
                }
            }
        });
        cmd
    }
}
