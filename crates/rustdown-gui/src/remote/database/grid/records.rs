//! The record cards and the sheet use one selection, one editor and one undo stack.
use super::super::glyph::Glyph;
use super::*;
use crate::menu::Symbol;
use egui::{Align2, FontId, Rect, Sense, StrokeKind, vec2};

impl Browser {
    fn change_layout(&mut self, cards: bool) {
        if self.cards != cards {
            self.finish();
            self.cards = cards;
            self.reveal = true;
        }
    }
    pub(super) fn layout_buttons(&mut self, ui: &mut Ui) {
        for (cards, icon, hint) in [
            (false, Glyph::Data, tr!("Grid view", "Izgara görünümü")),
            (true, Glyph::Cards, tr!("Card view", "Kart görünümü")),
        ] {
            let (rect, r) = ui.allocate_exact_size(vec2(24., 24.), Sense::click());
            let chosen = self.cards == cards;
            if chosen || r.hovered() {
                ui.painter()
                    .rect_filled(rect, 0., schema::paper(ui, false, chosen, r.hovered()));
                ui.painter().rect_stroke(
                    rect,
                    0.,
                    (1., ui.visuals().hyperlink_color),
                    StrokeKind::Inside,
                );
            }
            icon.draw(ui.painter(), rect.center(), ui.visuals().text_color());
            r.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::WidgetType::SelectableLabel,
                    ui.is_enabled(),
                    chosen,
                    hint,
                )
            });
            if r.on_hover_text(hint).clicked() {
                self.change_layout(cards);
            }
        }
    }
    pub(super) fn layout_menu(&mut self, ui: &mut Ui) {
        ui.menu_button(tr!("Data layout", "Veri yerleşimi"), |ui| {
            for (cards, title) in [
                (false, tr!("Grid view", "Izgara görünümü")),
                (true, tr!("Card view", "Kart görünümü")),
            ] {
                if ui.selectable_label(self.cards == cards, title).clicked() {
                    self.change_layout(cards);
                    ui.close();
                }
            }
        });
        ui.menu_button(tr!("Visible columns", "Görünür sütunlar"), |ui| {
            self.choose_columns(ui);
        });
    }

    pub(super) fn draw_cards(&mut self, ui: &mut Ui, edit: bool) {
        let cols = self.visible_cols();
        let count = self.total();
        let available = (ui.available_width() - 16.).max(182.);
        let across = ((available / 325.).floor() as usize).clamp(1, 6);
        let width = (available / across as f32 - 8.).min(490.);
        let key_width = (width * 0.38).min(164.);
        let pitch = 22.;
        let height = ((cols.len() + 1) as f32).mul_add(pitch, 8.);
        let mut interaction = Interaction::new(ui.id());
        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
        ui.spacing_mut().interact_size.y = pitch;
        let id = ui.id().with("record_cards");
        let mut scroll = egui::ScrollArea::both()
            .auto_shrink([false, false])
            .id_salt(id);
        if std::mem::take(&mut self.reveal)
            && let Some((r, c)) = self.selected
        {
            let from = egui::scroll_area::State::load(ui.ctx(), ui.make_persistent_id(id))
                .unwrap_or_default()
                .offset
                .y;
            let y = (r / across) as f32 * height;
            let target = if height <= ui.available_height() {
                from.min(y).max(y + height - ui.available_height())
            } else {
                let field =
                    y + pitch * (1 + cols.iter().position(|k| *k == c).unwrap_or_default()) as f32;
                from.min(field).max(field + pitch - ui.available_height())
            };
            scroll = scroll.vertical_scroll_offset(target.max(0.));
        }
        self.scroll_to_end = false;
        scroll.show_rows(ui, height, count.div_ceil(across), |ui, lines| {
            for line in lines {
                let (area, _) = ui.allocate_exact_size(vec2(available, height), Sense::hover());
                for j in 0..across {
                    let row = line * across + j;
                    if row >= count {
                        break;
                    }
                    let card = Rect::from_min_size(
                        area.min + vec2((width + 8.) * j as f32, 3.),
                        vec2(width, height - 8.),
                    );
                    let active = self.selected.is_some_and(|(r, _)| r == row);
                    let mut view = ui.new_child(
                        egui::UiBuilder::new()
                            .id_salt(("card", row))
                            .max_rect(card)
                            .layout(egui::Layout::top_down(egui::Align::Min)),
                    );
                    let (title, b) = view.allocate_exact_size(vec2(width, pitch), Sense::click());
                    let accent = ui.visuals().hyperlink_color;
                    let border = if active {
                        egui::Stroke::new(1., accent)
                    } else {
                        schema::line(ui)
                    };
                    let state = if self.changes.deleted.contains(&row) {
                        "− "
                    } else if row >= self.data.rows.len() {
                        "+ "
                    } else {
                        ""
                    };
                    ui.painter().rect_filled(
                        title,
                        0.,
                        schema::paper(ui, false, active, b.hovered()),
                    );
                    ui.painter().text(
                        title.center(),
                        Align2::CENTER_CENTER,
                        format!(
                            "{state}{}  {}",
                            tr!("Record", "Kayıt"),
                            self.offset + row + 1
                        ),
                        FontId::proportional(13.),
                        if active {
                            accent
                        } else {
                            ui.visuals().strong_text_color()
                        },
                    );
                    if b.clicked()
                        && let Some(c) = cols.first()
                    {
                        self.finish();
                        self.selected = Some((row, *c));
                    }
                    for &c in &cols {
                        view.horizontal(|ui| {
                            let (label, resp) =
                                ui.allocate_exact_size(vec2(key_width, pitch), Sense::click());
                            let paint = ui.painter_at(label);
                            paint.rect_filled(label, 0., ui.visuals().panel_fill);
                            paint.text(
                                label.left_center() + vec2(6., 0.),
                                Align2::LEFT_CENTER,
                                &self.table.columns[c].name,
                                FontId::proportional(12.),
                                ui.visuals().text_color(),
                            );
                            paint.hline(label.x_range(), label.bottom() - 0.5, schema::line(ui));
                            paint.vline(label.right() - 0.5, label.y_range(), schema::line(ui));
                            if resp
                                .on_hover_text(format!(
                                    "{} · {}",
                                    self.table.columns[c].name, self.table.columns[c].ty
                                ))
                                .clicked()
                            {
                                self.finish();
                                self.selected = Some((row, c));
                            }
                            self.paint_value(ui, &mut interaction, row, c, width - key_width, edit);
                        });
                    }
                    ui.painter()
                        .rect_stroke(card, 0., border, StrokeKind::Inside);
                }
            }
        });
        self.complete_interaction(ui, &interaction);
    }

    fn duplicate(&mut self, row: usize) {
        self.finish();
        let first = self.total();
        if !self.allow_row(first) {
            return;
        }
        let fields: Vec<_> = self
            .table
            .columns
            .iter()
            .enumerate()
            .filter(|(_, col)| !col.generated && !col.auto && !col.key)
            .map(|(c, _)| c)
            .collect();
        if fields.is_empty() {
            return;
        }
        self.checkpoint();
        self.changes.added += 1;
        for c in fields {
            if row < self.data.rows.len() || self.changes.cells.contains_key(&(row, c)) {
                self.set(first, c, self.value(row, c).map(str::to_owned));
            }
        }
        self.selected = self
            .visible_cols()
            .into_iter()
            .find(|&c| {
                self.can_edit_cell(first, c)
                    && !self.table.columns[c].auto
                    && !self.table.columns[c].key
            })
            .map(|c| (first, c));
        self.reveal = true;
        self.scroll_to_end = true;
    }

    pub(super) fn record_actions(&mut self, ui: &mut Ui, row: usize, c: usize, edit: bool) {
        ui.menu_button(tr!("Copy row as", "Satırı farklı kopyala"), |ui| {
            if ui.button("JSON").clicked() {
                let value: serde_json::Map<_, _> = self
                    .visible_cols()
                    .into_iter()
                    .map(|k| {
                        (
                            self.table.columns[k].name.clone(),
                            serde_json::Value::from(self.value(row, k)),
                        )
                    })
                    .collect();
                ui.ctx()
                    .copy_text(serde_json::Value::Object(value).to_string());
                ui.close();
            }
            if ui.button("CSV").clicked() {
                let line = self
                    .visible_cols()
                    .into_iter()
                    .map(|k| {
                        self.value(row, k)
                            .map_or_else(String::new, |s| format!("\"{}\"", s.replace('"', "\"\"")))
                    })
                    .collect::<Vec<_>>()
                    .join(",");
                ui.ctx().copy_text(line);
                ui.close();
            }
        });
        ui.separator();
        if !edit {
            return;
        }
        if self.can_edit_cell(row, c)
            && Symbol::Paste.key(ui, tr!("Paste", "Yapıştır"), "Ctrl+V", true)
        {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::RequestPaste);
            ui.close();
        }
        if Symbol::Paste.key(
            ui,
            tr!("Paste as new records", "Yeni kayıt olarak yapıştır"),
            "",
            !self.pending() && self.saving.is_none(),
        ) {
            self.paste_records_until = Some(ui.input(|i| i.time) + 1.);
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::RequestPaste);
            ui.close();
        }
        if Symbol::Duplicate.key(
            ui,
            tr!("Duplicate record", "Kaydı çoğalt"),
            "",
            !self.changes.deleted.contains(&row),
        ) {
            self.duplicate(row);
            ui.close();
        }
        ui.separator();
    }

    pub(super) fn handle_paste_records(&mut self, ui: &Ui, edit: bool) {
        let Some(until) = self.paste_records_until.take() else {
            return;
        };
        if !edit || self.pending() || !ui.is_enabled() || ui.input(|i| i.time > until) {
            return;
        }
        let pasted = ui.input_mut(|i| {
            let k = i
                .events
                .iter()
                .position(|e| matches!(e, egui::Event::Paste(_)))?;
            match i.events.remove(k) {
                egui::Event::Paste(v) => Some(v),
                _ => None,
            }
        });
        if let Some(text) = pasted {
            match self.records(&text) {
                Ok(data) => self.input = Some(data),
                Err(msg) => self.error = msg,
            }
        } else {
            self.paste_records_until = Some(until);
        }
    }

    fn records(&self, text: &str) -> Result<Grid> {
        if text.len() > 16 * 1024 * 1024 || text.contains('\0') {
            return Err(invalid());
        }
        let mut reader = csv::ReaderBuilder::new()
            .delimiter(b'\t')
            .has_headers(false)
            .from_reader(text.as_bytes());
        let mut rows = reader.records();
        let first = rows.next().ok_or_else(invalid)?.map_err(driver::err)?;
        if first.len() > 512 || first.is_empty() {
            return Err(invalid());
        }
        let mut data = Grid::default();
        let visible = self.visible_cols();
        let header = first
            .iter()
            .all(|s| self.table.columns.iter().any(|col| col.name == s));
        let eligible = |c: &catalog::Column| !c.auto && !c.generated;
        data.names = if header {
            first
                .iter()
                .map(|s| {
                    self.table
                        .columns
                        .iter()
                        .find(|c| c.name == s && eligible(c))
                        .map(|c| c.name.clone())
                        .unwrap_or_default()
                })
                .collect()
        } else {
            let all = first.len() == visible.len();
            let mut fields = visible
                .iter()
                .map(|&k| &self.table.columns[k])
                .filter(|c| all || eligible(c));
            (0..first.len())
                .map(|_| {
                    fields
                        .next()
                        .filter(|c| eligible(c))
                        .map(|c| c.name.clone())
                        .unwrap_or_default()
                })
                .collect()
        };
        let mut add =
            |r: &csv::StringRecord| data.push(r.iter().map(|s| Some(s.to_owned())).collect(), 5000);
        if !header {
            add(&first);
        }
        for row in rows.take(5001) {
            add(&row.map_err(driver::err)?);
        }
        if data.truncated || data.rows.is_empty() || (self.table.myisam() && data.rows.len() > 1) {
            return Err(tr!(
                "Check the number of records and storage engine",
                "Kayıt sayısını ve depolama motorunu kontrol edin"
            )
            .into());
        }
        Ok(data)
    }
}

#[test]
fn paste_skips_server_fields_and_preserves_text() -> Result<()> {
    let mut b = Browser::default();
    let mut t = Table::default();
    for name in ["id", "name", "price", "total"] {
        t.columns.push(catalog::Column {
            name: name.into(),
            auto: name == "id",
            generated: name == "total",
            ..Default::default()
        });
    }
    b.init(t, None);
    let data = b.records("id\tname\tprice\ttotal\r\n7\t\"İğne\nÖlçü\"\t2\t4")?;
    assert_eq!(data.names, ["", "name", "price", ""]);
    assert_eq!(data.val(0, 1), "İğne\nÖlçü");
    let data = b.records("A\t1\nB\t2")?;
    assert_eq!(data.names, ["name", "price"]);
    assert!(b.records("A\t2\nB").is_err());
    Ok(())
}
