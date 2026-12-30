use super::{
    Dialog, Kind, Path, Resize, Result, Sheet, letter,
    model::{MAX_COLS, MAX_ROWS, number},
    ui::tint,
};
use crate::menu::{self, Symbol};
use eframe::egui::{
    self, Align2, Color32, FontId, Key, Rect, Sense, StrokeKind, TextEdit, Ui, pos2, vec2,
};

#[derive(Clone, Copy)]
enum Action {
    Pick(usize, usize, bool),
    Select(bool, usize),
    All,
    Column(usize),
    Change(bool, usize, bool),
    Move(bool, usize, usize),
    Width(usize, u16),
    Fit(usize),
    Sort(usize, bool),
    CycleSort(usize),
    Copy,
    Paste,
    Clear,
    Fill(usize, usize),
}

impl Sheet {
    fn action(&mut self, ui: &Ui, path: &Path, action: Action) -> Result<()> {
        match action {
            Action::Pick(y, c, edit) => {
                ui.memory_mut(|m| {
                    if let Some(id) = m.focused() {
                        m.surrender_focus(id);
                    }
                });
                self.select((y, c), ui.input(|i| i.modifiers.shift));
                if edit {
                    self.edit(path, None)?;
                }
            }
            Action::Select(row, n) => {
                if row {
                    self.select_row(n);
                } else {
                    self.select_column(n);
                }
            }
            Action::All => self.select_all(),
            Action::Change(row, n, insert) => self.structure(path, row, n, insert)?,
            Action::Column(c) => self.dialog = Some(Dialog::Column(c, self.data.column(c))),
            Action::Move(row, from, to) => {
                let mut next = self.data.clone();
                if row {
                    next.swap_rows(from, to);
                } else {
                    next.swap_columns(from, to)?;
                }
                self.commit(path, next)?;
                self.select(if row { (to, 0) } else { (0, to) }, false);
                self.reveal = true;
            }
            Action::Width(c, w) => self.size_column(path, c, w)?,
            Action::Fit(c) => self.auto_fit(ui, path, c)?,
            Action::Sort(c, desc) => self.sorted(c, desc),
            Action::CycleSort(c) => {
                self.sort = match self.sort {
                    Some((i, false)) if i == c => Some((c, true)),
                    Some((i, true)) if i == c => None,
                    _ => Some((c, false)),
                };
                self.rebuild();
                self.reveal = true;
            }
            Action::Copy => ui.ctx().copy_text(self.copy()?),
            Action::Paste => {
                self.grid_focus = true;
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::RequestPaste);
            }
            Action::Clear => self.paint_range(path, None)?,
            Action::Fill(y, x) => self.fill_range(path, y, x)?,
        }
        Ok(())
    }
    pub(super) fn fill_range(&mut self, path: &Path, y: usize, x: usize) -> Result<()> {
        let (ys, xs) = self.range();
        let (top, left) = (*ys.start(), *xs.start());
        let (bottom, right) = (*ys.end(), *xs.end());
        if y <= bottom && x <= right {
            return Ok(());
        }
        let mut next = self.data.clone();
        next.ensure(self.row(y).max(self.row(bottom)), x.max(right))?;
        for row in top..=y.max(bottom) {
            for col in left..=x.max(right) {
                if row > bottom || col > right {
                    let src = (
                        self.row(top + (row - top) % (bottom - top + 1)),
                        left + (col - left) % (right - left + 1),
                    );
                    next.fill(src, (self.row(row), col))?;
                }
            }
        }
        self.commit(path, next)?;
        self.select((top, left), false);
        self.anchor = (y.max(bottom), x.max(right));
        Ok(())
    }
    pub(super) fn grid(
        &mut self,
        ui: &mut Ui,
        path: &Path,
        profiles: &[(String, String)],
        open: &mut Option<String>,
    ) -> Result<()> {
        let height = 29.;
        let gutter = 48.;
        let mut left = vec![gutter];
        let mut width = gutter;
        let count = self.data.cols.len();
        for (c, col) in self.data.cols.iter().enumerate() {
            let w = self
                .resize
                .filter(|r| r.column == c)
                .map_or(col.width, |r| r.width);
            width += f32::from(w);
            left.push(width);
        }
        let paper = ui.visuals().extreme_bg_color;
        let head = ui.visuals().widgets.inactive.bg_fill;
        let border = ui.visuals().widgets.noninteractive.bg_stroke.color;
        let selected_head = ui.visuals().widgets.hovered.bg_fill;
        let accent = crate::ui_style::accent_fill(ui.visuals());
        let ink = ui.visuals().text_color();
        let font = FontId::proportional(13.);
        let header_font = font.clone();
        let (ys, xs) = self.range();
        let mut action = None;
        let mut drag = None;
        let mut finish = false;
        let mut cancel = false;
        let mut advance = None;
        let reveal = std::mem::take(&mut self.reveal);
        let rows = if self.search.is_empty() {
            MAX_ROWS
        } else {
            self.view.len()
        };
        let body = ui.available_rect_before_wrap();
        ui.painter().rect_filled(body, 0., paper);
        egui::ScrollArea::both()
            .auto_shrink([false, false])
            .show_viewport(ui, |ui, area| {
                let origin = ui.cursor().min;
                ui.set_min_size(vec2(width, (rows + 1) as f32 * height));
                let top = origin.y + area.top();
                let west = origin.x + area.left();
                let clip =
                    Rect::from_min_max(pos2(west + gutter, top + height), ui.clip_rect().max);
                let mut visible_edit = false;
                if reveal {
                    let (y, c) = self.selected;
                    ui.scroll_to_rect(
                        Rect::from_min_max(
                            origin + vec2(left[c] - gutter, y as f32 * height),
                            origin + vec2(left[c + 1], (y + 2) as f32 * height),
                        ),
                        None,
                    );
                }
                let cols: Vec<_> = (0..count)
                    .filter(|&c| left[c + 1] > area.left() + gutter && left[c] < area.right())
                    .collect();
                let start = (area.top() / height).floor() as usize;
                let end = rows.min((area.bottom() / height).ceil() as usize);
                let p = ui.painter().with_clip_rect(clip);
                let cell_rect = |y: usize, c: usize| {
                    Rect::from_min_size(
                        pos2(
                            origin.x + left[c],
                            ((y + 1) as f32).mul_add(height, origin.y),
                        ),
                        vec2(left[c + 1] - left[c], height),
                    )
                };
                for y in start..end {
                    let r = self.row(y);
                    for &c in &cols {
                        let rect = cell_rect(y, c);
                        let kind = self.data.kind(c);
                        let cell = self.data.cell(r, c);
                        let raw = self.data.raw(r, c);
                        let mut value = if kind.linked() && !raw.is_empty() {
                            profiles.iter().find(|(id, _)| id == raw).map_or_else(
                                || "Kayıt bulunamadı".to_string(),
                                |(_, label)| label.clone(),
                            )
                        } else {
                            self.data.display(r, c, self.day)
                        };
                        let color = if kind == Kind::Days
                            && let Ok(days) = value.parse::<i64>()
                        {
                            if days < 0 {
                                3
                            } else if days <= 30 {
                                1
                            } else {
                                2
                            }
                        } else {
                            cell.map_or(0, |v| v.color)
                        };
                        if color > 0 {
                            p.rect_filled(rect, 0., tint(color).gamma_multiply(0.25));
                        }
                        if ys.contains(&y) && xs.contains(&c) && self.selected != (y, c) {
                            p.rect_filled(rect, 0., accent.gamma_multiply(0.16));
                        }
                        p.rect_stroke(rect, 0., (1., border), StrokeKind::Inside);
                        if let Some(e) = self.editor.as_mut().filter(|e| e.r == r && e.c == c) {
                            visible_edit = true;
                            cancel = ui.input(|i| i.key_pressed(Key::Escape));
                            advance = ui.input(|i| {
                                [Key::Enter, Key::Tab]
                                    .into_iter()
                                    .find(|k| i.key_pressed(*k))
                                    .map(|k| (k, i.modifiers.shift))
                            });
                            if advance.is_some() {
                                ui.input_mut(|i| {
                                    i.events.retain(|e| {
                                        !matches!(
                                            e,
                                            egui::Event::Key {
                                                key: Key::Tab | Key::Enter,
                                                ..
                                            }
                                        )
                                    });
                                });
                            }
                            let resp = ui.place(
                                rect.shrink(1.),
                                TextEdit::singleline(&mut e.text)
                                    .font(font.clone())
                                    .lock_focus(true)
                                    .id(ui.id().with(("edit", r, c)))
                                    .desired_width(rect.width())
                                    .margin(egui::Margin::symmetric(3, 0)),
                            );
                            if std::mem::take(&mut e.focus) {
                                resp.request_focus();
                                ui.memory_mut(|m| {
                                    m.set_focus_lock_filter(
                                        resp.id,
                                        egui::EventFilter {
                                            tab: true,
                                            horizontal_arrows: true,
                                            vertical_arrows: true,
                                            escape: true,
                                        },
                                    );
                                });
                            }
                            finish =
                                resp.lost_focus() || advance.is_some() || resp.clicked_elsewhere();
                            if cancel || finish {
                                resp.surrender_focus();
                            }
                            continue;
                        }
                        if !value.is_empty() {
                            value = value.replace(['\n', '\r'], " ");
                            let style = cell.map_or(0, |v| v.style);
                            let align = match (style >> 3) & 3 {
                                1 => Align2::LEFT_CENTER,
                                2 => Align2::CENTER_CENTER,
                                3 => Align2::RIGHT_CENTER,
                                _ if kind.numeric()
                                    || (number(&value).is_some() && !value.starts_with('0')) =>
                                {
                                    Align2::RIGHT_CENTER
                                }
                                _ => Align2::LEFT_CENTER,
                            };
                            let text_color = if kind.linked() {
                                ui.visuals().hyperlink_color
                            } else {
                                ink
                            };
                            let paint =
                                p.with_clip_rect(clip.intersect(rect.shrink2(vec2(3., 0.))));
                            let mut text = egui::RichText::new(value)
                                .font(font.clone())
                                .color(text_color);
                            if style & 1 != 0 {
                                text = text.strong();
                            }
                            if style & 2 != 0 {
                                text = text.italics();
                            }
                            if style & 4 != 0 {
                                text = text.underline();
                            }
                            let galley = egui::WidgetText::from(text).into_galley(
                                ui,
                                Some(egui::TextWrapMode::Extend),
                                f32::INFINITY,
                                egui::TextStyle::Body,
                            );
                            let pos = align
                                .align_size_within_rect(galley.size(), rect.shrink2(vec2(5., 0.)))
                                .min;
                            if style & 1 != 0 {
                                paint.galley(pos + vec2(0.7, 0.), galley.clone(), text_color);
                            }
                            paint.galley(pos, galley, text_color);
                        }
                        let hit = ui.interact(
                            rect.intersect(clip),
                            ui.id().with(("cell", y, c)),
                            Sense::click_and_drag(),
                        );
                        if hit.clicked()
                            || hit.double_clicked()
                            || hit.drag_started()
                            || hit.secondary_clicked() && !(ys.contains(&y) && xs.contains(&c))
                        {
                            action = Some(Action::Pick(
                                y,
                                c,
                                hit.double_clicked() && self.selected == (y, c)
                                    || hit.clicked() && kind == Kind::Check,
                            ));
                        }
                        if hit.contains_pointer()
                            && self.resize.is_none()
                            && ui.input(|i| {
                                i.pointer.primary_down() && i.pointer.is_decidedly_dragging()
                            })
                        {
                            drag = Some((y, c));
                        }
                        menu::context_menu(&hit, |ui| {
                            if Symbol::Copy.key(ui, "Kopyala", "Ctrl+C", true) {
                                action = Some(Action::Copy);
                            }
                            if Symbol::Paste.key(ui, "Yapıştır", "Ctrl+V", true) {
                                action = Some(Action::Paste);
                            }
                            if Symbol::Edit.key(ui, "Düzenle", "F2", true) {
                                action = Some(Action::Pick(y, c, true));
                            }
                            if kind == Kind::Connect
                                && !raw.is_empty()
                                && Symbol::Connect.row(ui, "Bağlan")
                            {
                                *open = Some(raw.to_string());
                            }
                            menu::separator(ui);
                            if Symbol::Add.row(ui, "Sütun ekle") {
                                action = Some(Action::Change(false, c, true));
                            }
                            if Symbol::Add.row(ui, "Satır ekle") {
                                action = Some(Action::Change(true, y, true));
                            }
                            if Symbol::Settings.row(ui, "Sütun ayarları") {
                                action = Some(Action::Column(c));
                            }
                            if Symbol::Delete.key(ui, "İçeriği temizle", "Del", true) {
                                action = Some(Action::Clear);
                            }
                        });
                    }
                    let rect = Rect::from_min_size(
                        pos2(west, cell_rect(y, 0).top()),
                        vec2(gutter, height),
                    );
                    let hp = ui.painter_at(rect);
                    hp.rect_filled(rect, 0., if ys.contains(&y) { selected_head } else { head });
                    hp.rect_stroke(rect, 0., (1., border), StrokeKind::Inside);
                    hp.text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        (y + 1).to_string(),
                        header_font.clone(),
                        if ys.contains(&y) { accent } else { ink },
                    );
                    let hit = ui.interact(rect, ui.id().with(("row", y)), Sense::click());
                    if hit.clicked() || hit.secondary_clicked() {
                        action = Some(Action::Select(true, y));
                    }
                    menu::context_menu(&hit, |ui| {
                        if Symbol::Add.row(ui, "Satır ekle") {
                            action = Some(Action::Change(true, y, true));
                        }
                        if Symbol::Delete.row(ui, "Satırı sil") {
                            action = Some(Action::Change(true, y, false));
                        }
                        let movable =
                            self.sort.is_none() && self.search.is_empty() && y < self.view.len();
                        if Symbol::Move.key(ui, "Yukarı taşı", "", movable && y > 0) {
                            action = Some(Action::Move(true, y, y.saturating_sub(1)));
                        }
                        if Symbol::Move.key(
                            ui,
                            "Aşağı taşı",
                            "",
                            movable && y + 1 < self.view.len(),
                        ) {
                            action = Some(Action::Move(true, y, y + 1));
                        }
                    });
                }
                if self.editor.is_some() && !visible_edit && !reveal {
                    finish = true;
                }
                let selection = Rect::from_min_max(
                    cell_rect(*ys.start(), *xs.start()).min,
                    cell_rect(*ys.end(), *xs.end()).max,
                );
                p.rect_stroke(selection, 0., (2., accent), StrokeKind::Inside);
                let corner = Rect::from_center_size(selection.max, vec2(6., 6.));
                p.rect_filled(corner, 0., accent);
                if clip.intersects(corner) {
                    let handle = ui
                        .interact(corner.expand(2.), ui.id().with("fill"), Sense::drag())
                        .on_hover_cursor(egui::CursorIcon::Crosshair);
                    if (handle.dragged() || handle.drag_stopped())
                        && let Some(pos) = ui.input(|i| i.pointer.latest_pos())
                    {
                        drag = None;
                        let y = (((pos.y - origin.y) / height) as usize)
                            .saturating_sub(1)
                            .min(rows.saturating_sub(1));
                        let x = left
                            .partition_point(|v| *v < pos.x - origin.x)
                            .saturating_sub(1)
                            .min(count - 1);
                        let (bottom, right) = (*ys.end(), *xs.end());
                        let (to_y, to_x) = if y > bottom {
                            (y, right)
                        } else {
                            (bottom, x.max(right))
                        };
                        let preview = Rect::from_min_max(selection.min, cell_rect(to_y, to_x).max);
                        p.rect_stroke(preview, 0., (1., accent), StrokeKind::Inside);
                        if handle.drag_stopped() {
                            action = Some(Action::Fill(to_y, to_x));
                        }
                    }
                }
                let header_clip =
                    Rect::from_min_max(pos2(west + gutter, top), pos2(clip.right(), top + height));
                for &c in &cols {
                    let rect = Rect::from_min_size(
                        pos2(origin.x + left[c], top),
                        vec2(left[c + 1] - left[c], height),
                    );
                    let hp = ui.painter_at(rect.intersect(header_clip));
                    hp.rect_filled(rect, 0., if xs.contains(&c) { selected_head } else { head });
                    hp.rect_stroke(rect, 0., (1., border), StrokeKind::Inside);
                    let mut label = letter(c);
                    let col = &self.data.cols[c];
                    let named = col.name != label;
                    if named {
                        label.push_str("   ");
                        label.push_str(&col.name);
                    }
                    if let Some((i, desc)) = self.sort
                        && i == c
                    {
                        label.push_str(if desc { " ▼" } else { " ▲" });
                    }
                    hp.text(
                        if named {
                            rect.left_center() + vec2(7., 0.)
                        } else {
                            rect.center()
                        },
                        if named {
                            Align2::LEFT_CENTER
                        } else {
                            Align2::CENTER_CENTER
                        },
                        label,
                        header_font.clone(),
                        if xs.contains(&c) { accent } else { ink },
                    );
                    if xs.contains(&c) {
                        hp.line_segment([rect.left_bottom(), rect.right_bottom()], (3., accent));
                    }
                    let hit = ui.interact(
                        rect.shrink2(vec2(4., 0.)).intersect(header_clip),
                        ui.id().with(("column", c)),
                        Sense::click(),
                    );
                    if hit.double_clicked() {
                        action = Some(Action::Column(c));
                    } else if hit.clicked() && !col.kind.linked() {
                        action = Some(Action::CycleSort(c));
                    } else if hit.clicked() || hit.secondary_clicked() {
                        action = Some(Action::Select(false, c));
                    }
                    menu::context_menu(&hit, |ui| {
                        if Symbol::Add.key(ui, "Sola sütun ekle", "", count < MAX_COLS) {
                            action = Some(Action::Change(false, c, true));
                        }
                        if Symbol::Add.key(ui, "Sağa sütun ekle", "", count < MAX_COLS) {
                            action = Some(Action::Change(false, c + 1, true));
                        }
                        if Symbol::Delete.key(ui, "Sütunu sil", "", count > 1) {
                            action = Some(Action::Change(false, c, false));
                        }
                        menu::separator(ui);
                        if Symbol::Settings.row(ui, "Sütun ayarları") {
                            action = Some(Action::Column(c));
                        }
                        if Symbol::Expand.row(ui, "Genişliği otomatik sığdır") {
                            action = Some(Action::Fit(c));
                        }
                        if Symbol::Move.key(ui, "Sola taşı", "", c > 0) {
                            action = Some(Action::Move(false, c, c.saturating_sub(1)));
                        }
                        if Symbol::Move.key(ui, "Sağa taşı", "", c + 1 < count) {
                            action = Some(Action::Move(false, c, c + 1));
                        }
                        menu::separator(ui);
                        if Symbol::Download.row(ui, "Artan sırala") {
                            action = Some(Action::Sort(c, false));
                        }
                        if Symbol::Upload.row(ui, "Azalan sırala") {
                            action = Some(Action::Sort(c, true));
                        }
                    });
                    hit.on_hover_text("Tıkla → Sırala   Sağ tık → Ayarlar");
                    let edge = Rect::from_center_size(rect.right_center(), vec2(8., height));
                    let grip = ui
                        .interact(
                            edge.intersect(header_clip),
                            ui.id().with(("grip", c)),
                            Sense::click_and_drag(),
                        )
                        .on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
                    if grip.double_clicked() {
                        action = Some(Action::Fit(c));
                    }
                    if grip.dragged()
                        && let Some(pos) = grip.interact_pointer_pos()
                    {
                        let w = (pos.x - rect.left()).round().clamp(24., 900.) as u16;
                        self.resize = Some(Resize {
                            column: c,
                            width: w,
                        });
                        ui.painter().line_segment(
                            [rect.right_top(), pos2(rect.right(), clip.bottom())],
                            (1., accent),
                        );
                    }
                }
                let rect = Rect::from_min_size(pos2(west, top), vec2(gutter, height));
                ui.painter().rect_filled(rect, 0., head);
                ui.painter()
                    .rect_stroke(rect, 0., (1., border), StrokeKind::Inside);
                ui.painter().add(egui::Shape::convex_polygon(
                    vec![
                        rect.max - vec2(4., 4.),
                        rect.max - vec2(4., 15.),
                        rect.max - vec2(15., 4.),
                    ],
                    Color32::GRAY,
                    egui::Stroke::NONE,
                ));
                if ui
                    .interact(rect, ui.id().with("all"), Sense::click())
                    .clicked()
                {
                    action = Some(Action::All);
                }
            });
        if !ui.input(|i| i.pointer.primary_down())
            && let Some(s) = self.resize.take()
        {
            action = Some(Action::Width(s.column, s.width));
        }
        if cancel {
            self.editor = None;
            self.error.clear();
        } else if (finish || action.is_some() || advance.is_some()) && !self.finish(path) {
            return Ok(());
        }
        if let Some((key, shift)) = advance {
            self.step(key, shift, false);
        }
        if let Some(a) = action {
            self.action(ui, path, a)?;
        }
        if let Some(cell) = drag {
            self.select(cell, true);
        }
        Ok(())
    }
}
