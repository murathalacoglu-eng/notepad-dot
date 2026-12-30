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
struct GroupDrag(usize);
fn item_menu(
    ui: &mut Ui,
    board: &Board,
    slot: Slot,
    link: &Link,
    count: usize,
    action: &mut Option<Action>,
) {
    if count > 1 {
        ui.strong(format!("{count} {}", tr!("selected", "seçili")));
        menu::separator(ui);
        menu::submenu(ui, tr!("Move to group", "Gruba taşı"), |ui| {
            super::tools::move_menu(ui, board, slot, true, action);
        });
        if Symbol::Delete.row(ui, tr!("Remove selection", "Seçilenleri kaldır")) {
            *action = Some(Action::Remove(slot));
        }
        return;
    }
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
        super::tools::move_menu(ui, board, slot, false, action);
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
#[derive(Clone, Copy)]
struct Appearance {
    list: bool,
    check: Option<bool>,
    kind: Option<super::Kind>,
    icon: Option<egui::TextureId>,
    missing: bool,
    highlight: bool,
}
fn check_rect(rect: Rect, list: bool) -> Rect {
    Rect::from_center_size(
        if list {
            pos2(rect.left() + 16., rect.center().y)
        } else {
            rect.min + vec2(13., 13.)
        },
        vec2(16., 16.),
    )
}
fn tile(ui: &Ui, rect: Rect, slot: Slot, link: &Link, appearance: Appearance) -> egui::Response {
    let Appearance {
        list,
        check,
        kind,
        icon,
        missing,
        highlight,
    } = appearance;
    let selected = check == Some(true);
    let r = ui
        .interact(rect, ui.id().with(&link.path), Sense::click_and_drag())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let active = selected
        || r.hovered()
        || r.has_focus()
        || highlight
        || r.dnd_hover_payload::<Slot>().is_some();
    let painter = ui.painter_at(rect);
    let accent = ui.visuals().hyperlink_color;
    let fill = crate::ui_style::fluent::row_fill(ui.visuals(), selected, active, false);
    painter.rect_filled(rect, 7., fill);
    if !active && !missing && !list {
        painter.rect_stroke(
            rect,
            7.,
            ui.visuals().widgets.noninteractive.bg_stroke,
            egui::StrokeKind::Inside,
        );
    }
    if active || missing {
        painter.rect_stroke(
            rect,
            7.,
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
    let center = if list {
        pos2(rect.left() + 48., rect.center().y)
    } else {
        pos2(rect.center().x, rect.top() + 28.)
    };
    if r.hovered() || check.is_some() || list {
        let mark = check_rect(rect, list);
        painter.rect(
            mark,
            4.,
            if selected {
                accent
            } else {
                ui.visuals().panel_fill
            },
            Stroke::new(
                1.,
                if selected {
                    accent
                } else {
                    ui.visuals().weak_text_color()
                },
            ),
            StrokeKind::Inside,
        );
        if selected {
            let m = mark.center();
            let pen = Stroke::new(1.8, Color32::WHITE);
            painter.line_segment([m + vec2(-4., 0.), m + vec2(-1., 3.)], pen);
            painter.line_segment([m + vec2(-1., 3.), m + vec2(5., -4.)], pen);
        }
    }
    if let Some(icon) = icon {
        painter.image(
            icon,
            Rect::from_center_size(center, egui::Vec2::splat(if list { 28. } else { 36. })),
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            Color32::WHITE,
        );
    } else {
        Symbol::Open.draw(&painter, center, ui.visuals().weak_text_color());
    }
    let label_width = if list {
        (rect.width() - 186.).max(64.)
    } else {
        rect.width() - 10.
    };
    let label =
        egui::WidgetText::from(RichText::new(&link.label).size(if list { 14. } else { 13. }))
            .into_galley(
                ui,
                Some(egui::TextWrapMode::Truncate),
                label_width,
                egui::TextStyle::Body,
            );
    let start = if list {
        rect.min + vec2(73., 4.)
    } else {
        pos2(center.x - label.size().x / 2., rect.bottom() - 23.)
    };
    painter.galley(start, label, ui.visuals().text_color());
    if list {
        let path =
            egui::WidgetText::from(RichText::new(link.path.to_string_lossy()).size(12.).weak())
                .into_galley(
                    ui,
                    Some(egui::TextWrapMode::Truncate),
                    label_width,
                    egui::TextStyle::Body,
                );
        painter.galley(start + vec2(0., 19.), path, ui.visuals().weak_text_color());
        if rect.width() > 305.
            && let Some(k) = kind
        {
            painter.text(
                rect.right_center() - vec2(14., 0.),
                Align2::RIGHT_CENTER,
                k.title(),
                FontId::proportional(12.),
                ui.visuals().weak_text_color(),
            );
        }
    }
    r.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), &link.label)
    });
    if r.drag_started() {
        r.dnd_set_drag_payload(slot);
    }
    r.on_hover_ui(|ui| {
        ui.strong(&link.label);
        if let Some(k) = kind {
            ui.weak(k.title());
        }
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
            .on_hover_ui(|ui| {
                let key = crate::shortcuts::mapped(ui.ctx(), super::SHORTCUT);
                ui.label(format!(
                    "{}   {}",
                    title(),
                    crate::shortcuts::display(ui.ctx(), key)
                ));
            })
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
            if field.changed() {
                self.clear_selection();
                self.filter = None;
                self.message.clear();
            }
            if std::mem::take(&mut self.focus_search) {
                field.request_focus();
            }
            if !self.query.is_empty()
                && (ui.small_button("×").clicked() || ui.input(|i| i.key_pressed(Key::Escape)))
            {
                self.query.clear();
                self.clear_selection();
                self.filter = None;
                field.request_focus();
            }
            if field.lost_focus()
                && ui.input(|i| i.key_pressed(Key::Enter))
                && !self.query.trim().is_empty()
                && let Some(first) = self.filtered().first()
            {
                *action = Some(Action::Launch(*first));
            }
            changed |= self.search_controls(ui);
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
            self.controls(ui, action);
        });
        changed
    }

    pub(super) fn filtered(&self) -> Vec<Slot> {
        self.filter_results(self.search_results())
    }
    pub(super) fn filter_results(&self, mut items: Vec<Slot>) -> Vec<Slot> {
        if let Some(kind) = self.filter {
            items.retain(|s| self.board.link(*s).and_then(|l| self.catalog.kind(l)) == Some(kind));
        }
        items
    }
    pub(super) fn search_results(&self) -> Vec<Slot> {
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
                .any(|s| crate::explorer_ui::name_matches(s, &needle))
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
                        let r = ui.add(
                            egui::Button::selectable(
                                selected,
                                RichText::new(label).size(13.).color(if selected {
                                    ui.visuals().selection.stroke.color
                                } else {
                                    ui.visuals().text_color()
                                }),
                            )
                            .sense(Sense::click_and_drag()),
                        );
                        if r.drag_started() {
                            r.dnd_set_drag_payload(GroupDrag(i));
                        }
                        self.targets.push((r.rect.intersect(ui.clip_rect()), i));
                        if crate::explorer_ui::rename_key(&r) {
                            *action = Some(Action::Rename(Rename::Group(i)));
                        } else if r.clicked() {
                            *action = Some(Action::Select(i));
                        }
                        if r.dnd_hover_payload::<GroupDrag>().is_some()
                            || r.dnd_hover_payload::<Slot>().is_some()
                            || dragging(ui) && pointer.is_some_and(|p| r.rect.contains(p))
                        {
                            use crate::remote::{desktop::Kind, drag};
                            let slot = r.dnd_hover_payload::<Slot>();
                            let shifting = r.dnd_hover_payload::<GroupDrag>().is_some();
                            let n = slot
                                .as_ref()
                                .filter(|s| self.selected.contains(s.as_ref()))
                                .map_or(1, |_| self.selected.len());
                            let hint = if shifting {
                                Some(tr!("Reorder group", "Grubu sırala"))
                            } else {
                                None
                            };
                            drag::feedback(
                                ui,
                                r.rect,
                                if shifting || slot.is_some() {
                                    Kind::Move
                                } else {
                                    Kind::Link
                                },
                                group.title(i),
                                n,
                                hint,
                            );
                        }
                        if DragAndDrop::has_payload_of_type::<GroupDrag>(ui.ctx()) {
                            if let Some(from) = r.dnd_release_payload::<GroupDrag>() {
                                *action = Some(Action::ShiftGroup(from.0, i));
                            }
                        } else if let Some(from) = r.dnd_release_payload::<Slot>() {
                            *action = Some(Action::Move(*from, Slot(i, usize::MAX)));
                        }
                        menu::context_menu(&r, |ui| {
                            if Symbol::Rename.key(ui, tr!("Rename", "Yeniden adlandır"), "F2", true)
                            {
                                *action = Some(Action::Rename(Rename::Group(i)));
                            }
                            if self.board.groups.len() > 2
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
        ui.add_space((ui.available_height() * 0.03).min(26.));
        let mut area = ui.available_rect_before_wrap();
        area.min.x = area.center().x - width / 2.;
        area.max.x = area.min.x + width;
        ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
            ui.vertical(|ui| {
                ui.set_width(width);
                changed = self.header(ui, &mut action);
                ui.add_space(10.);
                changed |= ui
                    .add_enabled_ui(!self.selecting && self.edit.is_none(), |ui| {
                        self.usage_strip(ui, &mut action)
                    })
                    .inner;
                self.groups(ui, pointer, &mut action);
                ui.add_space(3.);
                ui.separator();
                let items = self.actions(ui, &mut action);
                let list = self.board.list;
                let mut pick = None;
                let mut reset = false;
                let hint = if dropping
                    || items.is_empty() && self.query.is_empty() && self.filter.is_none()
                {
                    tr!(
                        "Drop shortcuts, files or folders here",
                        "Kısayolları, dosyaları veya klasörleri buraya bırakın"
                    )
                } else if items.is_empty() {
                    tr!("No results", "Sonuç yok")
                } else {
                    ""
                };
                if !hint.is_empty() {
                    ui.add(egui::Label::new(RichText::new(hint).weak()).truncate())
                        .on_hover_text(hint);
                }
                let gap = if list { 3. } else { 9. };
                let cols = if list {
                    1
                } else {
                    ((ui.available_width() / 111.) as usize).max(1)
                };
                let step = (ui.available_width() - 12.) / cols as f32;
                let height = if list { 48. } else { 87. };
                let board = &self.board;
                let scroll = egui::ScrollArea::vertical()
                    .id_salt((
                        "access_tiles",
                        board.current,
                        self.query.is_empty(),
                        list,
                        self.filter.map(|k| k as u8),
                    ))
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
                    let end_index =
                        (((view.bottom() / height).ceil() as usize + 1) * cols).min(items.len());
                    for (index, &slot) in items.iter().enumerate().take(end_index).skip(first) {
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
                            Appearance {
                                list,
                                kind: self.catalog.kind(link),
                                icon: self.icons.get(&link.path),
                                missing: self.missing.as_ref() == Some(&link.path),
                                highlight: self.highlight == Some(slot),
                                check: self.selecting.then(|| self.selected.contains(&slot)),
                            },
                        );
                        if r.clicked() {
                            let mods = ui.input(|i| i.modifiers);
                            let checkbox = r
                                .interact_pointer_pos()
                                .is_some_and(|p| check_rect(rect, list).expand(4.).contains(p));
                            if self.selecting || mods.ctrl || mods.shift || checkbox {
                                pick = Some((slot, mods.shift, mods.ctrl));
                            } else {
                                action = Some(Action::Launch(slot));
                            }
                        }
                        if r.secondary_clicked() && !self.selected.contains(&slot) {
                            reset = true;
                        }
                        if r.dnd_hover_payload::<Slot>().is_some() {
                            let after = pointer.is_some_and(|p| {
                                if list {
                                    p.y > rect.center().y
                                } else {
                                    p.x > rect.center().x
                                }
                            });
                            let pen = Stroke::new(3., ui.visuals().hyperlink_color);
                            if list {
                                ui.painter().hline(
                                    rect.x_range(),
                                    if after { rect.bottom() } else { rect.top() },
                                    pen,
                                );
                            } else {
                                ui.painter().vline(
                                    if after { rect.right() } else { rect.left() },
                                    rect.y_range(),
                                    pen,
                                );
                            }
                            if let Some(source) = r.dnd_release_payload::<Slot>() {
                                action = Some(Action::Move(
                                    *source,
                                    Slot(slot.0, slot.1 + usize::from(after)),
                                ));
                            }
                        }
                        let count = if self.selected.contains(&slot) {
                            self.selected.len()
                        } else {
                            1
                        };
                        menu::context_menu(&r, |ui| {
                            item_menu(ui, board, slot, link, count, &mut action);
                        });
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
                if reset {
                    self.clear_selection();
                }
                if let Some((s, shift, ctrl)) = pick {
                    self.pick(s, &items, shift, ctrl);
                    self.grid_focus = true;
                    self.message.clear();
                }
                self.highlight = None;
            });
        });
        if let Some(from) = DragAndDrop::payload::<Slot>(ui.ctx())
            && let Some(pos) = pointer
            && !self.targets.iter().any(|(r, _)| r.contains(pos))
        {
            let n = if self.selected.contains(&from) {
                self.selected.len()
            } else {
                1
            };
            let label = format!("{}  ·  {n}", tr!("Move", "Taşı"));
            let overlay = ui.ctx().layer_painter(egui::LayerId::new(
                egui::Order::Tooltip,
                Id::new("access_drag"),
            ));
            let rect = Rect::from_min_size(pos + vec2(12., 14.), vec2(96., 28.));
            overlay.rect_filled(rect, 6., Color32::from_rgb(0, 100, 186));
            overlay.text(
                rect.center(),
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(13.),
                Color32::WHITE,
            );
        }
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
