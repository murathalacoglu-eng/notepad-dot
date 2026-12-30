//! Compact table designer. Row actions prepare a draft, never execute DDL.
use super::*;
use crate::menu::Symbol as S;
use egui::{Key, Modifiers as M};

#[derive(Default)]
pub(in crate::remote::database) struct Inspector {
    pub(super) jump: Option<usize>,
    pub(in crate::remote::database) action: Option<Action>,
    pub(in crate::remote::database) index: String,
    relation: usize,
    detail: [usize; 2],
    find: bool,
    focus: bool,
    term: String,
}
#[derive(Clone, Copy)]
pub(in crate::remote::database) enum Action {
    Add,
    Before,
    Up,
    Down,
    Rename,
    Drop,
    Index,
    Unique,
    DropIndex,
    Refresh,
}
pub(in crate::remote::database) fn line(ui: &Ui) -> egui::Stroke {
    egui::Stroke::new(
        1.,
        ui.visuals().extreme_bg_color.lerp_to_gamma(
            ui.visuals().text_color(),
            if ui.visuals().dark_mode { 0.27 } else { 0.235 },
        ),
    )
}
pub(super) fn paper(ui: &Ui, active: bool, selected: bool, hover: bool) -> Color32 {
    let v = ui.visuals();
    v.extreme_bg_color.lerp_to_gamma(
        v.hyperlink_color,
        if active {
            0.24
        } else if selected {
            0.14
        } else if hover {
            0.055
        } else {
            0.
        },
    )
}

impl Inspector {
    fn find_column(&mut self) {
        self.find = true;
        self.focus = true;
        self.term.clear();
    }
    pub(super) fn column_menu(
        &mut self,
        ui: &mut Ui,
        e: Engine,
        i: usize,
        len: usize,
        name: &str,
        enabled: bool,
    ) {
        use Action as A;
        crate::menu::popup_style(ui.style_mut());
        if S::Add.key(ui, tr!("New column", "Yeni sütun"), "Insert", enabled) {
            self.action = Some(A::Add);
        }
        if e.mysql()
            && S::NewFolder.key(
                ui,
                tr!("Insert column before", "Önüne sütun ekle"),
                "",
                enabled,
            )
        {
            self.action = Some(A::Before);
        }
        if S::Rename.key(ui, tr!("Rename", "Adını değiştir"), "F2", enabled) {
            self.action = Some(A::Rename);
        }
        if S::Search.key(ui, tr!("Find column", "Sütun bul"), "Ctrl+F", true) {
            self.find_column();
            ui.close();
        }
        if S::Copy.row(ui, tr!("Copy column name", "Sütun adını kopyala")) {
            ui.ctx().copy_text(name.to_owned());
            ui.close();
        }
        ui.separator();
        if e.mysql() {
            if S::Upload.key(
                ui,
                tr!("Move column up", "Sütunu yukarı taşı"),
                "Ctrl+↑",
                enabled && i > 0,
            ) {
                self.action = Some(A::Up);
            }
            if S::Download.key(
                ui,
                tr!("Move column down", "Sütunu aşağı taşı"),
                "Ctrl+↓",
                enabled && i + 1 < len,
            ) {
                self.action = Some(A::Down);
            }
            ui.separator();
        }
        if S::Delete.key(
            ui,
            tr!("Drop column…", "Sütunu kaldır…"),
            "Ctrl+Del",
            enabled,
        ) {
            self.action = Some(A::Drop);
        }
        if S::Refresh.key(ui, tr!("Refresh", "Yenile"), "F5", true) {
            self.action = Some(A::Refresh);
        }
        if self.action.is_some() {
            ui.close();
        }
    }

    fn index_menu(&mut self, ui: &mut Ui, name: &str, enabled: bool, can_drop: bool) {
        crate::menu::popup_style(ui.style_mut());
        if S::Add.key(ui, tr!("New index", "Yeni indeks"), "Insert", enabled) {
            self.action = Some(Action::Index);
        }
        if S::Favorite.key(ui, tr!("Unique index", "Benzersiz indeks"), "", enabled) {
            self.action = Some(Action::Unique);
        }
        ui.separator();
        if !name.is_empty() && S::Copy.row(ui, tr!("Copy index name", "İndeks adını kopyala")) {
            ui.ctx().copy_text(name.to_owned());
            ui.close();
        }
        if S::Delete.key(
            ui,
            tr!("Remove index…", "İndeks kaldır…"),
            "Ctrl+Del",
            enabled && can_drop,
        ) {
            self.action = Some(Action::DropIndex);
        }
        if S::Refresh.key(ui, tr!("Refresh", "Yenile"), "F5", true) {
            self.action = Some(Action::Refresh);
        }
        if self.action.is_some() {
            ui.close();
        }
    }
}

fn group(ui: &mut Ui, title: &str, body: impl FnOnce(&mut Ui)) {
    let id = ui.make_persistent_id(("prop_group", title));
    let open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(true);
    let (r, response) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 22.), egui::Sense::click());
    let paint = ui.painter_at(r);
    paint.rect_filled(
        r,
        0.,
        ui.visuals().panel_fill.lerp_to_gamma(
            ui.visuals().hyperlink_color,
            if response.hovered() { 0.16 } else { 0.07 },
        ),
    );
    paint.hline(r.x_range(), r.bottom() - 0.5, line(ui));
    let at = r.left_center() + egui::vec2(11., 0.);
    paint.rect_stroke(
        egui::Rect::from_center_size(at, egui::Vec2::splat(10.)),
        0.,
        (1., ui.visuals().weak_text_color()),
        egui::StrokeKind::Inside,
    );
    paint.hline(
        at.x - 3. ..=at.x + 3.,
        at.y,
        (1., ui.visuals().text_color()),
    );
    if !open {
        paint.vline(
            at.x,
            at.y - 3. ..=at.y + 3.,
            (1., ui.visuals().text_color()),
        );
    }
    paint.text(
        at + egui::vec2(11., 0.),
        egui::Align2::LEFT_CENTER,
        title,
        egui::FontId::proportional(13.),
        ui.visuals().strong_text_color(),
    );
    if response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
    {
        ui.data_mut(|d| d.insert_temp(id, !open));
    }
    if open {
        body(ui);
    }
}
pub(in crate::remote::database) fn pair(ui: &mut Ui, name: &str, value: &str) {
    let (r, b) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 22.), egui::Sense::click());
    let mid = r.width().min(260.).mul_add(0.43, r.left());
    let paint = ui.painter_at(r);
    let mut left = r;
    left.max.x = mid;
    paint.rect_filled(r, 0., ui.visuals().extreme_bg_color);
    paint.rect_filled(left, 0., ui.visuals().panel_fill);
    paint.hline(r.x_range(), r.bottom() - 0.5, line(ui));
    paint.vline(mid, r.y_range(), line(ui));
    for (x, end, label) in [(r.left(), mid, name), (mid, r.right(), value)] {
        let mut rect = r;
        rect.min.x = x;
        rect.max.x = end;
        ui.painter_at(rect).text(
            rect.left_center() + egui::vec2(5., 0.),
            egui::Align2::LEFT_CENTER,
            label,
            egui::FontId::proportional(12.),
            ui.visuals().text_color(),
        );
    }
    if b.double_clicked() {
        ui.ctx().copy_text(value.to_owned());
    }
    crate::menu::context_menu(&b, |ui| {
        if S::Copy.row(ui, tr!("Copy value", "Değeri kopyala")) {
            ui.ctx().copy_text(value.to_owned());
            ui.close();
        }
    });
    b.on_hover_text(format!("{name} · {value}"));
}
pub(in crate::remote::database) fn field_row(
    ui: &mut Ui,
    cells: &[(&str, f32)],
    heading: bool,
    selected: bool,
) -> egui::Response {
    let width = cells.iter().map(|c| c.1).sum();
    let (rect, b) = ui.allocate_exact_size(
        egui::vec2(width, 22.),
        if heading {
            egui::Sense::hover()
        } else {
            egui::Sense::click()
        },
    );
    let paint = ui.painter_at(rect);
    paint.rect_filled(
        rect,
        0.,
        if heading {
            ui.visuals().panel_fill
        } else {
            paper(ui, false, selected, b.hovered())
        },
    );
    let mut x = rect.left();
    for &(label, w) in cells {
        let r = egui::Rect::from_min_size(egui::pos2(x, rect.top()), egui::vec2(w, rect.height()));
        ui.painter_at(r).text(
            r.left_center() + egui::vec2(6., 0.),
            egui::Align2::LEFT_CENTER,
            label,
            egui::FontId::proportional(13.),
            ui.visuals().text_color(),
        );
        paint.vline(r.right() - 0.5, r.y_range(), line(ui));
        x += w;
    }
    paint.hline(rect.x_range(), rect.bottom() - 0.5, line(ui));
    b
}

impl Browser {
    pub(in crate::remote::database) fn schema_keys(&mut self, ui: &Ui, edit: bool, my: bool) {
        if ui.ctx().wants_keyboard_input() || egui::Popup::is_any_open(ui.ctx()) {
            return;
        }
        let take = |key, mods| ui.input_mut(|i| i.consume_key(mods, key));
        let s = &mut self.schema;
        if self.view == 1 && take(Key::F, M::CTRL) {
            s.find_column();
        }
        if !edit {
            return;
        }
        if self.view == 1 {
            if take(Key::Insert, M::NONE) {
                s.action = Some(Action::Add);
            }
            if let Some(i) = self.column {
                if take(Key::Delete, M::CTRL) {
                    s.action = Some(Action::Drop);
                }
                if my && i > 0 && take(Key::ArrowUp, M::CTRL) {
                    s.action = Some(Action::Up);
                }
                if my && i + 1 < self.table.columns.len() && take(Key::ArrowDown, M::CTRL) {
                    s.action = Some(Action::Down);
                }
            }
        } else if self.view == 4 {
            if take(Key::Insert, M::NONE) {
                s.action = Some(Action::Index);
            }
            if self.table.index_names.contains(&s.index) && take(Key::Delete, M::CTRL) {
                s.action = Some(Action::DropIndex);
            }
        }
    }

    pub(in crate::remote::database) fn search_columns(&mut self, ui: &mut Ui) {
        if ui
            .small_button(tr!("Find…", "Bul…"))
            .on_hover_text("Ctrl+F")
            .clicked()
        {
            self.schema.find_column();
        }
        if !self.schema.find {
            return;
        }
        let mut close = false;
        egui::Window::new(tr!("Find column", "Sütun bul"))
            .id(ui.id().with("find_column"))
            .collapsible(false)
            .resizable(false)
            .default_width(280.)
            .open(&mut self.schema.find)
            .show(ui.ctx(), |ui| {
                crate::dialog::form(ui);
                let entry = ui.text_edit_singleline(&mut self.schema.term);
                if std::mem::take(&mut self.schema.focus) {
                    entry.request_focus();
                }
                let term = folded(self.schema.term.trim());
                let mut first = true;
                let enter = entry.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                egui::ScrollArea::vertical()
                    .max_height(235.)
                    .show(ui, |ui| {
                        for (i, c) in self
                            .table
                            .columns
                            .iter()
                            .enumerate()
                            .filter(|(_, c)| folded(&c.name).contains(&term))
                        {
                            if ui
                                .selectable_label(
                                    self.column == Some(i),
                                    format!("{}    ·    {}", c.name, c.ty),
                                )
                                .clicked()
                                || (first && enter)
                            {
                                self.column = Some(i);
                                self.schema.jump = Some(i);
                                close = true;
                            }
                            first = false;
                        }
                        if first {
                            ui.weak(tr!("No matches", "Eşleşme yok"));
                        }
                    });
                close |= ui.input(|i| i.key_pressed(Key::Escape));
            });
        if close {
            self.schema.find = false;
        }
    }

    pub(super) fn inspector(&mut self, ui: &mut Ui, o: &Object) {
        if self.view == 4 && !self.table.index_labels.contains(&self.schema.index) {
            self.schema.index = self.table.index_labels.first().cloned().unwrap_or_default();
        }
        if !matches!(self.view, 1 | 2 | 4)
            || ui.available_width() < if self.view == 1 { 1100. } else { 820. }
        {
            return;
        }
        let split = crate::split::remember(ui.ctx(), ui.id().with(("inspector", self.view)));
        egui::SidePanel::right(split.id)
            .default_width(286.)
            .min_width(205.)
            .max_width(415.)
            .show_inside(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.;
                let yes = |v| if v { "✓" } else { "—" };
                egui::ScrollArea::vertical().show(ui, |ui| match self.view {
                    1 => {
                        if let Some(c) = self.table.columns.get(self.column.unwrap_or(0)) {
                            group(ui, tr!("Column properties", "Sütun özellikleri"), |ui| {
                                pair(ui, tr!("Name", "Ad"), &c.name);
                                pair(ui, "Primary key", yes(c.key));
                                pair(
                                    ui,
                                    "Unique",
                                    yes(self.table.index_details.values().any(|idx| {
                                        idx.unique
                                            && idx.columns.len() == 1
                                            && idx.columns[0] == c.name
                                    })),
                                );
                                for (name, idx) in &self.table.index_details {
                                    if idx.columns.contains(&c.name) {
                                        pair(ui, tr!("Index", "İndeks"), name);
                                    }
                                }
                            });
                            group(ui, tr!("Data type", "Veri tipi"), |ui| {
                                pair(ui, tr!("Type", "Tür"), &c.ty);
                                for (k, v) in [
                                    (tr!("Length", "Uzunluk"), &c.length),
                                    (tr!("Precision", "Hassasiyet"), &c.precision),
                                    (tr!("Scale", "Ondalık hane"), &c.scale),
                                    ("Charset", &c.charset),
                                    ("Collation", &c.collation),
                                ] {
                                    if !v.is_empty() {
                                        pair(ui, k, v);
                                    }
                                }
                            });
                            if c.generated || !c.expression.is_empty() {
                                group(ui, tr!("Generated", "Hesaplanan"), |ui| {
                                    pair(ui, tr!("Expression", "İfade"), &c.expression);
                                    pair(ui, tr!("Storage", "Depolama"), &c.extra);
                                });
                            }
                            group(ui, tr!("Options", "Seçenekler"), |ui| {
                                pair(ui, "Not null", yes(!c.nullable));
                                pair(ui, "Auto increment", yes(c.auto));
                                if self.table.mysql_options.is_some() && numeric(&c.ty) {
                                    for flag in ["Unsigned", "Zerofill"] {
                                        pair(
                                            ui,
                                            flag,
                                            yes(c
                                                .ty
                                                .split_whitespace()
                                                .any(|s| s.eq_ignore_ascii_case(flag))),
                                        );
                                    }
                                }
                                pair(
                                    ui,
                                    tr!("Default", "Varsayılan"),
                                    c.default.as_deref().unwrap_or("—"),
                                );
                                if !c.comment.is_empty() {
                                    pair(ui, tr!("Comment", "Açıklama"), &c.comment);
                                }
                            });
                        }
                    }
                    4 => {
                        let name = &self.schema.index;
                        if let Some(idx) = self.table.index_details.get(name) {
                            group(ui, tr!("Index", "İndeks"), |ui| {
                                pair(ui, tr!("Name", "Ad"), name);
                                pair(ui, tr!("Type", "Tür"), &idx.method);
                                pair(ui, "Unique", yes(idx.unique));
                            });
                            group(ui, tr!("Index columns", "İndeks sütunları"), |ui| {
                                for (i, key) in idx.columns.iter().enumerate() {
                                    let col = self.table.columns.iter().find(|c| &c.name == key);
                                    pair(
                                        ui,
                                        &format!("{}. {}", i + 1, key),
                                        col.map_or("", |c| c.ty.as_str()),
                                    );
                                    if let Some(c) = col {
                                        pair(ui, "Not null", yes(!c.nullable));
                                    }
                                    if let Some((len, dir)) = idx.keys.get(i) {
                                        if !dir.is_empty() {
                                            pair(ui, tr!("Order", "Sıralama"), dir);
                                        }
                                        if !len.is_empty() {
                                            pair(ui, tr!("Prefix length", "Ön ek uzunluğu"), len);
                                        }
                                    }
                                }
                            });
                        }
                    }
                    _ => {
                        ui.strong(tr!("Relationship", "İlişki"));
                        pair(ui, tr!("Table", "Tablo"), &o.name);
                        if let Some((a, s, t, b)) = self.table.links.get(self.schema.relation) {
                            pair(ui, tr!("Column", "Sütun"), a);
                            pair(ui, tr!("Target", "Hedef"), &format!("{s}.{t}.{b}"));
                            if let Some((name, del, upd)) =
                                self.table.link_rules.get(self.schema.relation)
                            {
                                pair(ui, tr!("Name", "Ad"), name);
                                pair(ui, "ON DELETE", del);
                                pair(ui, "ON UPDATE", upd);
                            }
                        }
                    }
                });
            });
    }
    pub(super) fn index_grid(&mut self, ui: &mut Ui, draft: Option<&mut Design>, writable: bool) {
        let editing = draft.is_some();
        ui.spacing_mut().item_spacing.y = 0.;
        let w = (ui.available_width() - 343.).max(205.);
        field_row(
            ui,
            &[
                (tr!("Index name", "İndeks adı"), 190.),
                (tr!("Columns", "Sütunlar"), w),
                ("Unique", 60.),
                (tr!("Type", "Tür"), 92.),
            ],
            true,
            false,
        );
        if let Some(d) = draft.filter(|d| d.cell == Some(designer::Cell::Index)) {
            egui::Grid::new("index_draft")
                .min_col_width(170.)
                .show(ui, |ui| d.index_row(ui, &self.table));
        }
        for (i, name) in self.table.index_labels.iter().enumerate() {
            let Some(idx) = self.table.index_details.get(name) else {
                continue;
            };
            let fields = idx.columns.join(", ");
            let b = field_row(
                ui,
                &[
                    (name, 190.),
                    (&fields, w),
                    (if idx.unique { "✓" } else { "—" }, 60.),
                    (&idx.method, 92.),
                ],
                false,
                self.schema.index == *name,
            );
            if b.clicked() || b.secondary_clicked() {
                self.schema.index.clone_from(name);
            }
            let can_drop = self.table.index_names.contains(name);
            crate::menu::context_menu(&b, |ui| {
                self.schema
                    .index_menu(ui, name, writable && !editing, can_drop);
            });
            if let Some(detail) = self.table.indexes.get(i) {
                b.on_hover_text(detail);
            }
        }
        if self.table.index_labels.is_empty() && !editing {
            let rect = egui::Rect::from_min_size(
                ui.next_widget_position(),
                egui::vec2(ui.available_width(), 80.),
            );
            let area = ui.allocate_rect(rect, egui::Sense::click());
            crate::menu::context_menu(&area, |ui| self.schema.index_menu(ui, "", writable, false));
        }
    }
    pub(super) fn constraints_grid(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 0.;
        let w = 200.;
        field_row(
            ui,
            &[
                (tr!("Name", "Ad"), 155.),
                (tr!("Column", "Sütun"), 155.),
                (tr!("Type", "Tür"), 112.),
                (tr!("Target", "Hedef"), w),
                ("ON DELETE", 100.),
                ("ON UPDATE", 100.),
            ],
            true,
            false,
        );
        let keys = self
            .table
            .columns
            .iter()
            .filter(|c| c.key)
            .map(|c| c.name.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        if !keys.is_empty() {
            field_row(
                ui,
                &[
                    ("PRIMARY", 155.),
                    (&keys, 155.),
                    ("Primary key", 112.),
                    ("", w),
                    ("", 100.),
                    ("", 100.),
                ],
                false,
                false,
            );
        }
        for (i, (a, s, t, b)) in self.table.links.iter().enumerate() {
            let Some((name, del, upd)) = self.table.link_rules.get(i) else {
                continue;
            };
            let target = format!("{s}.{t}.{b}");
            let r = field_row(
                ui,
                &[
                    (name, 155.),
                    (a, 155.),
                    ("Foreign key", 112.),
                    (&target, w),
                    (del, 100.),
                    (upd, 100.),
                ],
                false,
                self.schema.relation == i,
            );
            if r.clicked() || r.secondary_clicked() {
                self.schema.relation = i;
            }
            crate::menu::context_menu(&r, |ui| {
                if S::Copy.row(ui, tr!("Copy reference", "İlişkiyi kopyala")) {
                    ui.ctx().copy_text(format!("{a} → {target}"));
                    ui.close();
                }
                if S::Refresh.key(ui, tr!("Refresh", "Yenile"), "F5", true) {
                    self.refresh = true;
                    ui.close();
                }
            });
        }
    }
    pub(super) fn details_grid(&mut self, ui: &mut Ui) {
        let triggers = self.view == 6;
        let items = if triggers {
            &self.table.triggers
        } else {
            &self.table.partitions
        };
        let selected = &mut self.schema.detail[usize::from(!triggers)];
        if *selected >= items.len() {
            *selected = 0;
        }
        ui.spacing_mut().item_spacing.y = 0.;
        let extended = items.iter().any(|r| !r[1].is_empty() || !r[2].is_empty());
        let wide = (ui.available_width() - if extended { 420. } else { 200. }).max(300.);
        let cells = |ui: &mut Ui, fields: [&str; 4], head: bool, on: bool| {
            let [a, b, c, d] = fields;
            if extended {
                field_row(ui, &[(a, 200.), (b, 110.), (c, 110.), (d, wide)], head, on)
            } else {
                field_row(ui, &[(a, 200.), (d, wide)], head, on)
            }
        };
        let labels = if triggers {
            [
                tr!("Trigger", "Tetikleyici"),
                tr!("Timing", "Zaman"),
                tr!("Event", "Olay"),
                tr!("Statement", "İfade"),
            ]
        } else {
            [
                tr!("Partition", "Bölüm"),
                tr!("Method", "Yöntem"),
                tr!("Rows (est.)", "Satır (tah.)"),
                tr!("Definition", "Tanım"),
            ]
        };
        cells(ui, labels, true, false);
        for (i, row) in items.iter().enumerate() {
            let preview = row[3]
                .lines()
                .next()
                .unwrap_or("")
                .chars()
                .take(160)
                .collect::<String>();
            let b = cells(
                ui,
                [&row[0], &row[1], &row[2], &preview],
                false,
                *selected == i,
            );
            if b.clicked() || b.secondary_clicked() {
                *selected = i;
            }
            if b.double_clicked() && triggers && !row[3].is_empty() {
                self.template = Some(row[3].clone());
            }
            crate::menu::context_menu(&b, |ui| {
                if S::Copy.row(ui, tr!("Copy name", "Adı kopyala")) {
                    ui.ctx().copy_text(row[0].clone());
                    ui.close();
                }
                if !row[3].is_empty() && S::Copy.row(ui, tr!("Copy definition", "Tanımı kopyala"))
                {
                    ui.ctx().copy_text(row[3].clone());
                    ui.close();
                }
                if S::Refresh.key(ui, tr!("Refresh", "Yenile"), "F5", true) {
                    self.refresh = true;
                    ui.close();
                }
            });
        }
        if let Some(row) = items.get(*selected) {
            if !row[3].is_empty() {
                ui.add_space(6.);
                ui.add(
                    egui::Label::new(RichText::new(&row[3]).monospace())
                        .selectable(true)
                        .wrap(),
                );
            }
        } else {
            ui.weak(tr!("No visible entries", "Görüntülenebilir kayıt yok"));
        }
    }
    pub(super) fn options_grid(&self, ui: &mut Ui, o: &Object) {
        ui.set_max_width(615.);
        ui.spacing_mut().item_spacing.y = 0.;
        pair(ui, tr!("Name", "Ad"), &o.name);
        pair(ui, tr!("Schema", "Şema"), &o.schema);
        if let Some((engine, collation)) = &self.table.mysql_options {
            pair(ui, "Engine", engine);
            pair(ui, "Charset", &o.info.charset);
            pair(ui, "Collation", collation);
        }
        if !self.table.storage.is_empty() {
            group(ui, tr!("Storage", "Depolama"), |ui| {
                for (k, v) in &self.table.storage {
                    pair(ui, k, v);
                }
            });
        }
        for (label, n) in [
            (tr!("Columns", "Sütunlar"), self.table.columns.len()),
            (tr!("Indexes", "İndeksler"), self.table.indexes.len()),
            (tr!("References", "İlişkiler"), self.table.links.len()),
            (tr!("Triggers", "Tetikleyiciler"), self.table.triggers.len()),
        ] {
            pair(ui, label, &n.to_string());
        }
    }
}
