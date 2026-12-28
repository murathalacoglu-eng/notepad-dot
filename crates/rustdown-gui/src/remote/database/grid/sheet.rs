//! Data-only controls. Selecting or editing a cell never changes the space
//! reserved for the toolbar, headings or record navigator.
use super::*;
use egui::{Key, Modifiers as M, vec2};

fn tool(ui: &mut Ui, label: &str, hint: &str, enabled: bool) -> bool {
    ui.add_enabled(
        enabled,
        egui::Button::new(RichText::new(label).size(16.))
            .frame(false)
            .min_size(vec2(24., 24.)),
    )
    .on_hover_text(hint)
    .on_disabled_hover_text(hint)
    .clicked()
}

impl Browser {
    pub(super) fn total(&self) -> usize {
        self.data.rows.len() + self.changes.added
    }
    pub(super) fn can_edit_cell(&self, r: usize, c: usize) -> bool {
        self.saving != Some((r, c))
            && r < self.total()
            && self.table.columns.get(c).is_some_and(|col| !col.generated)
            && !self.changes.deleted.contains(&r)
    }
    fn select_cell(&mut self, r: usize, c: usize) {
        self.finish();
        self.selected = Some((r, c));
        self.reveal = true;
    }
    pub(super) fn visible_cols(&self) -> Vec<usize> {
        self.order
            .iter()
            .filter(|i| !self.hidden.contains(i))
            .copied()
            .collect()
    }
    fn move_cell(&mut self, key: Key, shift: bool) {
        let cols = self.visible_cols();
        let Some((row, c)) = self.selected else {
            return;
        };
        let Some(i) = cols.iter().position(|&v| v == c) else {
            return;
        };
        let last = self.total().saturating_sub(1);
        let end = cols.len() - 1;
        let (r, j) = match (key, shift) {
            (Key::ArrowUp, _) | (Key::Enter, true) => (row.saturating_sub(1), i),
            (Key::ArrowDown, _) | (Key::Enter, false) => ((row + 1).min(last), i),
            (Key::Tab, false) if i == end && row < last => (row + 1, 0),
            (Key::Tab, true) if i == 0 && row > 0 => (row - 1, end),
            (Key::ArrowLeft, _) | (Key::Tab, true) => (row, i.saturating_sub(1)),
            (Key::ArrowRight, _) | (Key::Tab, false) => (row, (i + 1).min(end)),
            (Key::Home, _) => (row, 0),
            (Key::End, _) => (row, end),
            _ => return,
        };
        self.select_cell(r, cols[j]);
    }
    // Non-transactional tables cannot roll back the first of two writes.
    pub(super) fn allow_row(&mut self, r: usize) -> bool {
        if !self.table.myisam()
            || (!self.save_failed
                && self.changes.added == 0
                && self.changes.deleted.is_empty()
                && self
                    .changes
                    .cells
                    .keys()
                    .all(|k| self.autosave.contains(k) || self.saving == Some(*k)))
        {
            return true;
        }
        if (self.changes.added > 0 && r != self.data.rows.len())
            || self.changes.cells.keys().any(|&(row, _)| row != r)
            || self.changes.deleted.iter().any(|&row| row != r)
        {
            self.error = tr!(
                "MyISAM · Save the previous record first (Ctrl+S)",
                "MyISAM · Önceki kaydı kaydedin (Ctrl+S)"
            )
            .into();
            return false;
        }
        self.error.clear();
        true
    }
    pub(in crate::remote::database) fn toggle_deleted(&mut self, r: usize) {
        if r >= self.data.rows.len() || self.saving.is_some() {
            return;
        }
        self.finish();
        if !self.allow_row(r) {
            return;
        }
        self.checkpoint();
        if !self.changes.deleted.remove(&r) {
            self.changes.deleted.insert(r);
        }
    }
    pub(super) fn append(&mut self) {
        self.finish();
        let cols = self.visible_cols();
        let Some(c) = cols.into_iter().find(|&c| !self.table.columns[c].generated) else {
            return;
        };
        if !self.allow_row(self.total()) {
            return;
        }
        self.checkpoint();
        self.changes.added += 1;
        self.selected = Some((self.total() - 1, c));
        self.scroll_to_end = true;
        self.reveal = true;
    }

    fn paste_cells(&mut self, r: usize, c: usize, text: &str) {
        let cols = self.visible_cols();
        let Some(start) = cols.iter().position(|i| *i == c) else {
            return;
        };
        let lines: Vec<_> = text.lines().take(5001).collect();
        if lines.is_empty() {
            return;
        }
        let width = lines[0].split('\t').count();
        if lines.len() > 5000
            || width > 512
            || start + width > cols.len()
            || r + lines.len() > self.total()
            || lines.iter().enumerate().any(|(y, line)| {
                line.split('\t').count() != width
                    || cols[start..start + width]
                        .iter()
                        .any(|&k| !self.can_edit_cell(r + y, k))
            })
        {
            self.error = tr!(
                "Paste does not fit the editable cells",
                "Yapıştırılan alan düzenlenebilir hücrelere sığmıyor"
            )
            .into();
            return;
        }
        if self.table.myisam() && lines.len() > 1 {
            self.error = tr!(
                "MyISAM · Save one record at a time",
                "MyISAM · Her kaydı ayrı kaydedin"
            )
            .into();
            return;
        }
        if !self.allow_row(r) {
            return;
        }
        self.error.clear();
        self.checkpoint();
        self.pasted = (width == 1 && lines.len() == 1).then_some((r, c));
        for (y, line) in lines.iter().enumerate() {
            for (x, value) in line.split('\t').enumerate() {
                self.set(r + y, cols[start + x], Some(value.into()));
            }
        }
    }
    // Tab normally sends focus to the first focusable panel control before
    // the grid is drawn. Keep it in the sheet while a cell is active.
    pub(in crate::remote::database) fn keep_tab_focus(&self, ctx: &egui::Context) {
        if self.view == 0
            && self.selected.is_some()
            && self.input.is_none()
            && (self.editing.is_some() || !ctx.wants_keyboard_input())
            && ctx.input(|i| i.key_pressed(Key::Tab))
        {
            ctx.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
        }
    }
    fn keyboard(&mut self, ui: &Ui, edit: bool) {
        if edit
            && self.editing.is_none()
            && !ui.ctx().wants_keyboard_input()
            && ui.is_enabled()
            && ui.input_mut(|i| i.consume_key(M::NONE, Key::Insert))
        {
            self.append();
            return;
        }
        let Some((r, c)) = self.selected else {
            return;
        };
        if r >= self.total()
            || c >= self.table.columns.len()
            || self.hidden.contains(&c)
            || !ui.is_enabled()
        {
            return;
        }
        if self.memo.is_some() {
            return;
        }
        let editing = self.editing.is_some();
        if !editing && ui.ctx().wants_keyboard_input() {
            return;
        }
        let take = |key| ui.input_mut(|i| i.consume_key(M::NONE, key));
        if editing && take(Key::Escape) {
            self.editing = None;
            ui.memory_mut(|m| m.surrender_focus(ui.id().with(("cell", r, c))));
            return;
        }
        for k in [
            Key::Enter,
            Key::Tab,
            Key::ArrowUp,
            Key::ArrowDown,
            Key::ArrowLeft,
            Key::ArrowRight,
            Key::Home,
            Key::End,
        ] {
            if editing && matches!(k, Key::ArrowLeft | Key::ArrowRight | Key::Home | Key::End) {
                continue;
            }
            let shift = ui.input(|i| i.modifiers.shift);
            if ui.input_mut(|i| i.consume_key(if shift { M::SHIFT } else { M::NONE }, k)) {
                if editing {
                    ui.memory_mut(|m| m.surrender_focus(ui.id().with(("cell", r, c))));
                }
                ui.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
                self.move_cell(k, shift);
                return;
            }
        }
        if editing {
            return;
        }
        if ui.input_mut(|i| i.consume_key(M::CTRL | M::SHIFT, Key::C)) {
            self.copy_record(ui, r, true);
            return;
        }
        if !self.pending() && ui.input_mut(|i| i.consume_key(M::CTRL, Key::Q)) {
            self.quick_filter(r, c, 0);
            return;
        }
        if ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy))) {
            ui.ctx()
                .copy_text(self.value(r, c).unwrap_or("NULL").to_owned());
        }
        if !edit {
            return;
        }
        if ui.input_mut(|i| i.consume_key(M::CTRL, Key::Delete)) {
            self.toggle_deleted(r);
            return;
        }
        if !self.can_edit_cell(r, c) {
            return;
        }
        if take(Key::F2) {
            self.begin(r, c);
            return;
        }
        if ui.input_mut(|i| i.consume_key(M::CTRL, Key::Num0))
            && self.table.columns[c].nullable
            && self.allow_row(r)
        {
            self.checkpoint();
            self.set(r, c, None);
            self.pasted = Some((r, c));
            return;
        }
        if let Some(text) = ui.input(|i| {
            i.events.iter().find_map(|e| {
                if let egui::Event::Paste(s) = e {
                    Some(s.clone())
                } else {
                    None
                }
            })
        }) {
            self.paste_cells(r, c, &text);
            return;
        }
        // Request focus before TextEdit processes this frame, preserving the
        // first typed character. F2 uses the existing value instead.
        let typed = ui.input(|i| {
            i.events.iter().any(|e| {
                matches!(e, egui::Event::Text(s)
                if !s.is_empty() && !s.contains(['\n','\r','\t']))
            })
        });
        if take(Key::Backspace) || take(Key::Delete) || typed {
            self.begin(r, c);
            if let Some((_, _, v)) = &mut self.editing {
                v.clear();
            }
            self.reveal = true;
        }
    }
    pub(in crate::remote::database) fn toolbar(&mut self, ui: &mut Ui) {
        let ready = !self.pending();
        ui.spacing_mut().item_spacing.x = 2.;
        if tool(ui, "↻", tr!("Refresh  F5", "Yenile  F5"), ready) {
            self.refresh = true;
        }
        ui.separator();
        if tool(
            ui,
            "|‹",
            tr!("First page", "İlk sayfa"),
            ready && self.offset > 0,
        ) {
            self.reset();
        }
        if tool(
            ui,
            "‹",
            tr!("Previous page", "Önceki sayfa"),
            ready && self.offset > 0,
        ) {
            self.page(false);
        }
        ui.add_enabled_ui(ready, |ui| {
            crate::ui_style::controls::Choice::from_id_salt("page_size")
                .width(66.)
                .selected_text(self.limit.to_string())
                .show_ui(ui, |ui| {
                    for n in [50, 200, 500, 1000] {
                        if ui
                            .selectable_value(&mut self.limit, n, n.to_string())
                            .changed()
                        {
                            self.reset();
                        }
                    }
                })
                .response
                .on_hover_text(tr!("Rows per page", "Sayfa başına kayıt"));
        });
        if tool(
            ui,
            "›",
            tr!("Next page", "Sonraki sayfa"),
            ready && self.data.truncated && !self.data.rows.is_empty(),
        ) {
            self.page(true);
        }
        ui.separator();
        self.layout_buttons(ui);
        ui.separator();
        let n = self.filters.len();
        let label = tr!("Filter", "Filtre");
        let caption = if n == 0 {
            format!("{label} ▾")
        } else {
            format!("{label} ({n})")
        };
        let config = egui::containers::menu::MenuConfig::new()
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
        egui::containers::menu::MenuButton::new(caption)
            .config(config)
            .ui(ui, |ui| {
                ui.set_width(365.);
                ui.add_enabled_ui(ready, |ui| self.filter_ui(ui));
                if self.reload {
                    ui.close();
                }
            });
        if n > 0 && tool(ui, "×", tr!("Clear filters", "Filtreleri temizle"), ready) {
            self.filters.clear();
            self.reset();
        }
        self.column_menu(ui);
        if tool(ui, "↔", tr!("Fit columns", "Sütunları sığdır"), true) {
            self.widths.clear();
        }
        ui.separator();
        if ui
            .selectable_label(self.show_ddl, "DDL")
            .on_hover_text(tr!("SQL definition", "SQL tanımı"))
            .clicked()
        {
            self.show_ddl = !self.show_ddl;
        }
    }
    fn navigator(&mut self, ui: &mut Ui, edit: bool) {
        let base = self.data.rows.len();
        let total = self.total();
        let (r, c) = self.selected.unwrap_or((0, 0));
        let count = self.changes.count(base);
        ui.spacing_mut().item_spacing.x = 2.;
        ui.spacing_mut().button_padding = vec2(4., 2.);
        let wide = ui.available_width() >= 555.;
        if wide && tool(ui, "|‹", tr!("First record", "İlk kayıt"), r > 0) {
            self.select_cell(0, c);
        }
        if tool(ui, "‹", tr!("Previous record", "Önceki kayıt"), r > 0) {
            self.select_cell(r - 1, c);
        }
        let caption = format!(
            "{} {} / {}{}",
            tr!("Record", "Kayıt"),
            self.offset + if total == 0 { 0 } else { r + 1 },
            self.offset + total,
            if self.data.truncated { "+" } else { "" }
        );
        ui.add_sized(
            [if wide { 136. } else { 108. }, 23.],
            egui::Label::new(caption.as_str()).truncate(),
        )
        .on_hover_text(&caption);
        if tool(ui, "›", tr!("Next record", "Sonraki kayıt"), r + 1 < total) {
            self.select_cell(r + 1, c);
        }
        if wide && tool(ui, "›|", tr!("Last record", "Son kayıt"), r + 1 < total) {
            self.select_cell(total - 1, c);
        }
        ui.separator();
        if edit && self.saving.is_some() {
            ui.spinner();
            ui.weak(tr!("Saving…", "Kaydediliyor…"));
        } else if edit {
            if tool(ui, "＋", tr!("Add row  Insert", "Satır ekle  Insert"), true) {
                self.append();
            }
            let del = self.changes.deleted.contains(&r);
            if tool(
                ui,
                if del { "↶" } else { "−" },
                if del {
                    tr!("Undo deletion", "Silmeyi geri al")
                } else {
                    tr!("Delete row  Ctrl+Del", "Satırı sil  Ctrl+Del")
                },
                self.selected.is_some() && r < base,
            ) {
                self.toggle_deleted(r);
            }
            if tool(
                ui,
                "↶",
                "Ctrl+Z",
                !self.undo.is_empty() || self.editing.is_some(),
            ) {
                self.finish();
                self.undo(false);
            }
            if tool(ui, "↷", "Ctrl+Y", !self.redo.is_empty()) {
                self.undo(true);
            }
            ui.separator();
            let pending = self.pending();
            if tool(
                ui,
                "✓",
                tr!("Review changes  Ctrl+S", "Değişiklikleri incele  Ctrl+S"),
                pending,
            ) {
                self.finish();
                self.review = self.pending();
            }
            if tool(
                ui,
                "×",
                tr!("Discard changes", "Değişikliklerden vazgeç"),
                pending,
            ) {
                self.clear();
            }
            if count > 0 {
                ui.colored_label(ui.visuals().hyperlink_color, format!("· {count}"));
            }
            if !self.has_key() || self.table.myisam() {
                ui.colored_label(ui.visuals().warn_fg_color, "⚠")
                    .on_hover_text(if self.table.myisam() {
                        tr!(
                            "MyISAM · Save one record at a time",
                            "MyISAM · Her kaydı ayrı kaydedin"
                        )
                    } else {
                        tr!(
                            "No primary key · All original values must match",
                            "Birincil anahtar yok · Eski değerlerin tamamı eşleşmeli"
                        )
                    });
            }
        } else {
            ui.weak(tr!("Read only", "Salt okunur")).on_hover_text(tr!(
                "Check write access, table type and binary fields",
                "Yazma iznini, tablo türünü ve ikili alanları kontrol edin"
            ));
        }
        if !self.error.is_empty() {
            if ui.button("×").clicked() {
                self.error.clear();
            }
            ui.add(
                egui::Label::new(RichText::new(&self.error).color(ui.visuals().error_fg_color))
                    .truncate(),
            )
            .on_hover_text(&self.error);
        } else if let Some(s) = self.value(r, c)
            && let Some(candidate) = repair_preview(s)
            && ui
                .small_button(tr!("Check encoding", "Kodlamayı kontrol edin"))
                .on_hover_text(&candidate)
                .clicked()
        {
            ui.ctx().copy_text(candidate);
        }
    }

    pub(in crate::remote::database) fn show(&mut self, ui: &mut Ui, write: bool) {
        let edit = write && self.editable();
        self.handle_paste_records(ui, edit);
        if self.input.is_some() {
            self.stage(ui);
            return;
        }
        egui::TopBottomPanel::bottom(ui.id().with("grid_nav"))
            .exact_height(28.)
            .show_inside(ui, |ui| {
                ui.horizontal_centered(|ui| self.navigator(ui, edit));
            });
        self.keyboard(ui, edit);
        self.draw(ui, edit);
    }

    pub(super) fn width(&self, c: usize) -> f32 {
        self.widths
            .get(&c)
            .or_else(|| self.fit_widths.get(c))
            .copied()
            .unwrap_or(120.)
    }
    pub(super) fn fit_width(&self, c: usize) -> f32 {
        let col = &self.table.columns[c];
        let chars = self
            .data
            .rows
            .iter()
            .take(64)
            .filter_map(|r| r.get(c)?.as_deref())
            .map(|v| v.chars().take(36).count())
            .max()
            .unwrap_or(0);
        let width = (chars.max(col.name.chars().count()) as f32).mul_add(8., 26.);
        width
            .max((col.ty.chars().count() as f32).mul_add(6.5, 16.))
            .clamp(62., 290.)
    }
}
