use super::{Action, Board, Launcher, Link, Rename, Slot, title};
use crate::menu::{self, Symbol};
use egui::{
    Align, Align2, Color32, DragAndDrop, FontId, Id, Key, Pos2, Rect, RichText, Sense, Stroke,
    StrokeKind, Ui, pos2, vec2,
};
use std::path::PathBuf;

fn grid_icon(ui: &Ui, center: Pos2, size: f32) {
    for (x, y, color) in [
        (-1., -1., [31, 115, 220]),
        (1., -1., [74, 164, 252]),
        (-1., 1., [36, 179, 162]),
        (1., 1., [70, 107, 211]),
    ] {
        ui.painter().rect_filled(
            Rect::from_center_size(center + vec2(x, y) * (size * 0.27), vec2(size, size) * 0.43),
            (size * 0.10) as u8,
            Color32::from_rgb(color[0], color[1], color[2]),
        );
    }
}
fn dragging(ui: &Ui) -> bool {
    ui.input(|i| !i.raw.hovered_files.is_empty())
        || DragAndDrop::has_payload_of_type::<PathBuf>(ui.ctx())
}
fn item_menu(ui: &mut Ui, board: &Board, slot: Slot, link: &Link, action: &mut Option<Action>) {
    if Symbol::Open.row(ui, tr!("Open", "Aç")) {
        *action = Some(Action::Launch(slot));
    }
    if Symbol::Folder.row(ui, tr!("Show in folder", "Klasörde göster")) {
        let _ = crate::explorer_fs::reveal_in_file_explorer(&link.path);
    }
    if Symbol::Path.row(ui, tr!("Copy path", "Yolu kopyala")) {
        ui.ctx().copy_text(link.path.display().to_string());
    }
    menu::separator(ui);
    if Symbol::Rename.row(ui, tr!("Rename", "Yeniden adlandır")) {
        *action = Some(Action::Rename(Rename::Item(slot)));
    }
    menu::submenu(ui, tr!("Move to group", "Gruba taşı"), |ui| {
        for (i, g) in board.groups.iter().enumerate() {
            if i != slot.0 && Symbol::Folder.row(ui, g.title(i)) {
                *action = Some(Action::Move(slot, Slot(i, usize::MAX)));
            }
        }
    });
    menu::submenu(ui, tr!("Change target", "Hedefi değiştir"), |ui| {
        if Symbol::Open.row(ui, tr!("File", "Dosya")) {
            *action = Some(Action::Repair(slot, false));
        }
        if Symbol::Folder.row(ui, tr!("Folder", "Klasör")) {
            *action = Some(Action::Repair(slot, true));
        }
    });
    menu::separator(ui);
    if Symbol::Close.row(
        ui,
        tr!("Remove from Quick Access", "Hızlı Erişim’den kaldır"),
    ) {
        *action = Some(Action::Remove(slot));
    }
}
fn tile(
    ui: &Ui,
    rect: Rect,
    slot: Slot,
    link: &Link,
    icon: Option<egui::TextureId>,
    missing: bool,
    highlight: bool,
) -> egui::Response {
    let r = ui
        .interact(rect, ui.id().with(&link.path), Sense::click_and_drag())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let active =
        r.hovered() || r.has_focus() || highlight || r.dnd_hover_payload::<Slot>().is_some();
    let painter = ui.painter_at(rect);
    let accent = ui.visuals().hyperlink_color;
    let fill = if active {
        accent.gamma_multiply(0.12)
    } else {
        ui.visuals().faint_bg_color
    };
    painter.rect_filled(rect, 10., fill);
    if active || missing {
        painter.rect_stroke(
            rect,
            10.,
            Stroke::new(
                1.,
                if missing {
                    ui.visuals().error_fg_color
                } else {
                    accent.gamma_multiply(0.6)
                },
            ),
            StrokeKind::Inside,
        );
    }
    let center = pos2(rect.center().x, rect.top() + 28.);
    if let Some(icon) = icon {
        painter.image(
            icon,
            Rect::from_center_size(center, vec2(36., 36.)),
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            Color32::WHITE,
        );
    } else {
        Symbol::Open.draw(&painter, center, ui.visuals().weak_text_color());
    }
    let label = egui::WidgetText::from(RichText::new(&link.label).size(13.)).into_galley(
        ui,
        Some(egui::TextWrapMode::Truncate),
        rect.width() - 10.,
        egui::TextStyle::Body,
    );
    painter.galley(
        pos2(center.x - label.size().x / 2., rect.bottom() - 23.),
        label,
        ui.visuals().text_color(),
    );
    r.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), &link.label)
    });
    if r.drag_started() {
        r.dnd_set_drag_payload(slot);
    }
    r.on_hover_ui(|ui| {
        ui.strong(&link.label);
        ui.weak(link.path.to_string_lossy());
    })
}

impl Launcher {
    pub(crate) fn footer(&mut self, ui: &mut Ui, id: u64) -> bool {
        let text = if ui.available_width() < 135. {
            ""
        } else {
            title()
        };
        let galley = ui.painter().layout_no_wrap(
            text.to_owned(),
            FontId::proportional(12.),
            ui.visuals().text_color(),
        );
        let (rect, r) = ui.allocate_exact_size(vec2(galley.size().x + 32., 22.), Sense::click());
        self.button = Some(rect);
        if r.hovered() || self.active(id) || dragging(ui) {
            ui.painter().rect_filled(
                rect,
                5.,
                ui.visuals().selection.bg_fill.gamma_multiply(0.18),
            );
        }
        grid_icon(ui, pos2(rect.left() + 14., rect.center().y), 14.);
        ui.painter().galley(
            pos2(rect.left() + 26., rect.center().y - galley.size().y / 2.),
            galley,
            ui.visuals().text_color(),
        );
        r.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), title())
        });
        r.on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(title())
            .clicked()
    }

    fn header(&mut self, ui: &mut Ui, action: &mut Option<Action>) -> bool {
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            let (logo, _) = ui.allocate_exact_size(vec2(31., 36.), Sense::hover());
            grid_icon(ui, logo.center(), 26.);
            ui.label(RichText::new(title()).size(19.).strong());
            ui.add_space(6.);
            if let Some((_, text, focus)) = &mut self.edit {
                let mut output = egui::TextEdit::singleline(text)
                    .id(Id::new("access_name"))
                    .desired_width(190.)
                    .margin(vec2(8., 6.))
                    .hint_text(tr!("Name", "Ad"))
                    .show(ui);
                if std::mem::take(focus) {
                    output.response.request_focus();
                    output
                        .state
                        .cursor
                        .set_char_range(Some(egui::text::CCursorRange::two(
                            egui::text::CCursor::new(0),
                            egui::text::CCursor::new(text.chars().count()),
                        )));
                    output.state.store(ui.ctx(), output.response.id);
                }
                let save = ui
                    .add_enabled(
                        !text.trim().is_empty(),
                        egui::Button::new(tr!("Save", "Kaydet")),
                    )
                    .clicked()
                    || output.response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                if ui.button(tr!("Cancel", "İptal")).clicked()
                    || ui.input(|i| i.key_pressed(Key::Escape))
                {
                    self.edit = None;
                } else if save && let Some((what, name, _)) = self.edit.take() {
                    changed = self.rename(what, &name);
                    if !changed {
                        self.edit = Some((what, name, true));
                    }
                }
                return;
            }
            let field = ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .id(Id::new("access_filter"))
                    .hint_text(tr!("Search all groups", "Tüm gruplarda ara"))
                    .desired_width(200.)
                    .margin(vec2(9., 6.)),
            );
            if std::mem::take(&mut self.focus_search) {
                field.request_focus();
            }
            if !self.query.is_empty()
                && (ui.small_button("×").clicked() || ui.input(|i| i.key_pressed(Key::Escape)))
            {
                self.query.clear();
                field.request_focus();
            }
            if field.lost_focus()
                && ui.input(|i| i.key_pressed(Key::Enter))
                && !self.query.trim().is_empty()
                && let Some(first) = self.filtered().first()
            {
                *action = Some(Action::Launch(*first));
            }
            ui.menu_button(tr!("＋ Add", "＋ Ekle"), |ui| {
                if Symbol::Open.row(ui, tr!("Files and shortcuts", "Dosyalar ve kısayollar")) {
                    *action = Some(Action::Add(false));
                }
                if Symbol::Folder.row(ui, tr!("Folder", "Klasör")) {
                    *action = Some(Action::Add(true));
                }
            });
            if ui.button(tr!("＋ Group", "＋ Grup")).clicked() {
                *action = Some(Action::Rename(Rename::New));
            }
            if self.undo.is_some() && ui.button(tr!("Undo", "Geri al")).clicked() {
                *action = Some(Action::Undo);
            }
        });
        changed
    }

    fn filtered(&self) -> Vec<Slot> {
        let needle = crate::explorer_ui::fold_name(self.query.trim());
        let b = &self.board;
        if needle.is_empty() {
            return (0..b.groups[b.current].links.len())
                .map(|i| Slot(b.current, i))
                .collect();
        }
        b.slots()
            .filter_map(|(slot, l)| {
                [
                    l.label.as_str(),
                    l.path.to_str().unwrap_or_default(),
                    b.groups[slot.0].title(slot.0),
                ]
                .iter()
                .any(|s| crate::explorer_ui::fold_name(s).contains(&needle))
                .then_some(slot)
            })
            .collect()
    }
    fn groups(&mut self, ui: &mut Ui, pointer: Option<Pos2>, action: &mut Option<Action>) {
        self.targets.clear();
        egui::ScrollArea::horizontal()
            .id_salt("access_groups")
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().button_padding = vec2(11., 6.);
                    for (i, group) in self.board.groups.iter().enumerate() {
                        let selected = self.board.current == i && self.query.is_empty();
                        let label = format!("{}   {}", group.title(i), group.links.len());
                        let r =
                            ui.selectable_label(selected, RichText::new(label).strong().size(13.));
                        self.targets.push((r.rect.intersect(ui.clip_rect()), i));
                        if r.clicked() {
                            *action = Some(Action::Select(i));
                        }
                        if r.dnd_hover_payload::<Slot>().is_some()
                            || dragging(ui) && pointer.is_some_and(|p| r.rect.contains(p))
                        {
                            ui.painter().rect_stroke(
                                r.rect,
                                5.,
                                Stroke::new(2., ui.visuals().hyperlink_color),
                                StrokeKind::Inside,
                            );
                        }
                        if let Some(from) = r.dnd_release_payload::<Slot>() {
                            *action = Some(Action::Move(*from, Slot(i, usize::MAX)));
                        }
                        menu::context_menu(&r, |ui| {
                            if Symbol::Rename.row(ui, tr!("Rename", "Yeniden adlandır")) {
                                *action = Some(Action::Rename(Rename::Group(i)));
                            }
                            if i >= 2
                                && group.links.is_empty()
                                && Symbol::Close.row(ui, tr!("Remove", "Kaldır"))
                            {
                                *action = Some(Action::DropGroup(i));
                            }
                        });
                    }
                });
            });
    }
    pub(super) fn draw(&mut self, ui: &mut Ui, pointer: Option<Pos2>) -> bool {
        self.icons.prepare_size(ui.ctx(), 36.);
        let mut action = None;
        let mut changed = false;
        let dropping = dragging(ui) && pointer.is_some_and(|p| ui.max_rect().contains(p));
        let width = ui.available_width().clamp(100., 1080.);
        ui.add_space((ui.available_height() * 0.06).min(44.));
        let mut area = ui.available_rect_before_wrap();
        area.min.x = area.center().x - width / 2.;
        area.max.x = area.min.x + width;
        ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
            ui.vertical(|ui| {
                ui.set_width(width);
                changed = self.header(ui, &mut action);
                ui.add_space(10.);
                self.groups(ui, pointer, &mut action);
                ui.add_space(3.);
                ui.separator();
                let items = self.filtered();
                let hint = if dropping || items.is_empty() && self.query.is_empty() {
                    tr!(
                        "Drop shortcuts, files or folders here",
                        "Kısayolları, dosyaları veya klasörleri buraya bırakın"
                    )
                } else if items.is_empty() {
                    tr!("No results", "Sonuç yok")
                } else if !self.message.is_empty() {
                    &self.message
                } else {
                    ""
                };
                if !hint.is_empty() {
                    ui.add(egui::Label::new(RichText::new(hint).weak()).truncate())
                        .on_hover_text(hint);
                }
                let gap = 9.;
                let cols = ((ui.available_width() / 111.) as usize).max(1);
                let step = (ui.available_width() - 12.) / cols as f32;
                let height = 87.;
                let board = &self.board;
                let scroll = egui::ScrollArea::vertical()
                    .id_salt(("access_tiles", board.current, self.query.is_empty()))
                    .auto_shrink([false, false]);
                scroll.show_viewport(ui, |ui, view| {
                    let origin = ui.min_rect().min;
                    let rows = items.len().div_ceil(cols);
                    ui.set_min_height(rows as f32 * height);
                    if let Some(index) = self
                        .highlight
                        .and_then(|s| items.iter().position(|k| *k == s))
                    {
                        ui.scroll_to_rect(
                            Rect::from_min_size(
                                origin + vec2(0., (index / cols) as f32 * height),
                                vec2(2., height),
                            ),
                            Some(Align::Center),
                        );
                    }
                    let first = (view.top().max(0.) / height) as usize * cols;
                    let last =
                        (((view.bottom() / height).ceil() as usize + 1) * cols).min(items.len());
                    for (index, &slot) in items.iter().enumerate().take(last).skip(first) {
                        let Some(link) = board.link(slot) else {
                            continue;
                        };
                        let rect = Rect::from_min_size(
                            origin
                                + vec2(
                                    ((index % cols) as f32).mul_add(step, gap / 2.),
                                    ((index / cols) as f32).mul_add(height, 4.),
                                ),
                            vec2((step - gap).max(30.), height - gap),
                        );
                        let r = tile(
                            ui,
                            rect,
                            slot,
                            link,
                            self.icons.get(&link.path),
                            self.missing.as_ref() == Some(&link.path),
                            self.highlight == Some(slot),
                        );
                        if r.clicked() {
                            action = Some(Action::Launch(slot));
                        }
                        if let Some(source) = r.dnd_release_payload::<Slot>() {
                            action = Some(Action::Move(*source, slot));
                        }
                        menu::context_menu(&r, |ui| item_menu(ui, board, slot, link, &mut action));
                    }
                    if items.is_empty() && ui.available_height() > 116. {
                        let center = origin + vec2(width / 2., 82.);
                        grid_icon(ui, center, 42.);
                        ui.painter().text(
                            center + vec2(0., 46.),
                            Align2::CENTER_CENTER,
                            if self.query.is_empty() {
                                tr!("＋ Add", "＋ Ekle")
                            } else {
                                tr!("No results", "Sonuç yok")
                            },
                            FontId::proportional(15.),
                            ui.visuals().weak_text_color(),
                        );
                        if self.query.is_empty()
                            && ui
                                .interact(
                                    Rect::from_center_size(
                                        center + vec2(0., 15.),
                                        vec2(140., 108.),
                                    ),
                                    ui.id().with("add"),
                                    Sense::click(),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                        {
                            action = Some(Action::Add(false));
                        }
                    }
                });
                self.highlight = None;
            });
        });
        if dropping {
            ui.painter().rect_stroke(
                ui.max_rect().shrink(2.),
                10.,
                Stroke::new(2., ui.visuals().hyperlink_color),
                StrokeKind::Inside,
            );
        }
        if let Some(cmd) = action {
            changed |= self.apply(ui.ctx(), cmd);
            ui.ctx().request_repaint();
        }
        changed
    }
}
