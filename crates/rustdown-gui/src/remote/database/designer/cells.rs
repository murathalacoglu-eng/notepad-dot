//! In-place schema edits share the table document's preview and confirmation.
use super::*;
use Task as T;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::remote::database) enum Cell {
    Rename(usize),
    Type(usize),
    Add,
    Move(usize, bool),
    Drop(usize),
    Flag(usize, usize),
    Primary,
    Comment,
    Index,
    Default(usize),
}

impl Design {
    pub(in crate::remote::database) const fn comment_text(&mut self) -> &mut String {
        &mut self.input.other
    }
    pub(in crate::remote::database) fn pick_index(&mut self, name: &str) {
        name.clone_into(&mut self.input.name);
    }
    pub(in crate::remote::database) const fn before_column(&mut self, i: usize) {
        self.input.mode = i + 1;
    }
    pub(in crate::remote::database) fn insert_position(&self) -> Option<usize> {
        if self.cell == Some(Cell::Add) && self.p.engine.mysql() {
            self.input.mode.checked_sub(1)
        } else {
            None
        }
    }

    pub(in crate::remote::database) fn prepare_cells(
        &mut self,
        table: &Table,
        row: Option<usize>,
        op: &str,
        view: usize,
    ) {
        let selected = row.filter(|i| *i < table.columns.len());
        if let Some(c) = selected.and_then(|i| table.columns.get(i)) {
            if matches!(self.task, T::Column | T::Convert)
                && matches!(op, "DROP" | "RENAME" | "TYPE" | "MODIFY")
            {
                self.pick(&c.name, &c.ty);
            } else if matches!(self.task, T::Index | T::Key) && op != "DROP" {
                self.select_key(&c.name);
            }
        }
        self.cell = match (view, self.task, op) {
            (1, T::Column, "ADD") => {
                self.input.mode = 0;
                self.input.other = types(self.p.engine)[0].into();
                Some(Cell::Add)
            }
            (1, T::Column, "RENAME") => selected.map(Cell::Rename),
            (1, T::Column, "DROP") => selected.map(Cell::Drop),
            (1, T::Convert, "MODIFY" | "TYPE") => selected.map(Cell::Type),
            (1, T::Key, "PRIMARY KEY") => Some(Cell::Primary),
            (4, T::Index, _) => Some(Cell::Index),
            _ => None,
        };
    }
    pub(in crate::remote::database) fn cell_sql(&self, table: &Table) -> Option<String> {
        let engine = self.p.engine;
        let object = self.o.as_ref()?;
        let path = object.path(engine);
        let input = &self.input;
        let name = engine.ident(&input.name);
        let valid = |s: &str| !s.trim().is_empty() && !s.contains(['\0', '\r', '\n']);
        let fresh = |s: &str| valid(s) && !table.columns.iter().any(|c| c.name == s);
        match self.cell? {
            Cell::Comment if engine.mysql() => {
                let before = table
                    .storage
                    .iter()
                    .find(|(k, _)| k == "COMMENT")
                    .map_or("", |(_, v)| v.as_str());
                let after = &input.other;
                if before == after || after.chars().count() > 2048 || after.contains(['\0', '\\']) {
                    return None;
                }
                Some(format!(
                    "ALTER TABLE {path} COMMENT = '{}';",
                    after.replace('\'', "''")
                ))
            }
            Cell::Rename(i) if fresh(&input.other) => {
                let old = &table.columns.get(i)?.name;
                if engine.mysql() {
                    change_column(table, &path, old, &input.other, true)
                } else {
                    Some(format!(
                        "ALTER TABLE {path} RENAME COLUMN {} TO {};",
                        engine.ident(old),
                        engine.ident(&input.other)
                    ))
                }
            }
            Cell::Type(i) if valid_type(engine, &input.other) => {
                let c = table.columns.get(i)?;
                if c.ty.eq_ignore_ascii_case(&input.other) {
                    return None;
                }
                if engine.mysql() {
                    change_column(table, &path, &c.name, &input.other, false)
                } else if engine == Engine::PostgreSQL {
                    Some(format!(
                        "ALTER TABLE {path} ALTER COLUMN {} TYPE {};",
                        engine.ident(&c.name),
                        input.other
                    ))
                } else {
                    None
                }
            }
            Cell::Add if fresh(&input.name) && valid_type(engine, &input.other) => {
                let position = match self.insert_position() {
                    Some(0) => " FIRST".to_owned(),
                    Some(i) => format!(" AFTER {}", engine.ident(&table.columns.get(i - 1)?.name)),
                    None => String::new(),
                };
                Some(format!(
                    "ALTER TABLE {path} ADD COLUMN {name} {}{position};",
                    input.other
                ))
            }
            Cell::Move(i, down) if engine.mysql() => {
                let c = table.columns.get(i)?;
                if !down && i == 0 {
                    return None;
                }
                let position = if !down && i == 1 {
                    "FIRST".into()
                } else {
                    let prev = if down { i + 1 } else { i.checked_sub(2)? };
                    format!("AFTER {}", engine.ident(&table.columns.get(prev)?.name))
                };
                let base = change_column(table, &path, &c.name, &c.ty, false)?;
                Some(format!("{} {position};", base.strip_suffix(';')?))
            }
            Cell::Drop(i) => Some(format!(
                "ALTER TABLE {path} DROP COLUMN {};",
                engine.ident(&table.columns.get(i)?.name)
            )),
            Cell::Flag(i, flag) => toggle_sql(table, &path, table.columns.get(i)?, engine, flag),
            Cell::Primary if !input.selected.is_empty() && !table.columns.iter().any(|c| c.key) => {
                Some(format!(
                    "ALTER TABLE {path} ADD PRIMARY KEY ({});",
                    list(engine, &input.selected)
                ))
            }
            Cell::Default(i) => {
                let c = table.columns.get(i)?;
                if c.generated || c.auto || engine == Engine::SQLite {
                    return None;
                }
                let action = match input.mode {
                    0 if !input.other.is_empty() && !input.other.contains('\0') => {
                        // Only literal values here. Never interpret the text as an expression.
                        let v = if engine.mysql() {
                            if input.other.contains('\\') {
                                return None;
                            }
                            format!("'{}'", input.other.replace('\'', "''"))
                        } else {
                            sql::literal(engine, &input.other)
                        };
                        format!("SET DEFAULT {v}")
                    }
                    1 if c.nullable => "SET DEFAULT NULL".into(),
                    2 => "DROP DEFAULT".into(),
                    3 => "SET DEFAULT ''".into(),
                    _ => return None,
                };
                Some(format!(
                    "ALTER TABLE {path} ALTER COLUMN {} {action};",
                    engine.ident(&c.name)
                ))
            }
            Cell::Index if input.mode == 2 && table.index_names.contains(&input.name) => {
                if engine.mysql() {
                    Some(format!("DROP INDEX {name} ON {path};"))
                } else {
                    Some(format!(
                        "DROP INDEX {};",
                        engine.table(&object.schema, &input.name)
                    ))
                }
            }
            Cell::Index
                if input.mode != 2
                    && !input.selected.is_empty()
                    && valid(&input.name)
                    && !table.index_labels.contains(&input.name) =>
            {
                let (idx, on) = if engine == Engine::SQLite {
                    (
                        engine.table(&object.schema, &input.name),
                        engine.ident(&object.name),
                    )
                } else {
                    (name, path)
                };
                let unique = if input.mode == 1 { "UNIQUE " } else { "" };
                let fields = input
                    .selected
                    .iter()
                    .map(|key| {
                        let col = table.columns.iter().find(|c| c.name == *key)?;
                        let quoted = engine.ident(key);
                        match input.prefixes.get(key).copied().unwrap_or_default() {
                            0 => Some(quoted),
                            n if engine.mysql() && prefix_limit(col) >= n => {
                                Some(format!("{quoted}({n})"))
                            }
                            _ => None,
                        }
                    })
                    .collect::<Option<Vec<_>>>()?;
                Some(format!(
                    "CREATE {unique}INDEX {idx} ON {on} ({});",
                    fields.join(", ")
                ))
            }
            _ => None,
        }
    }
    pub(in crate::remote::database) fn column_cell(
        &mut self,
        ui: &mut Ui,
        rect: egui::Rect,
        row: usize,
        field: usize,
        column: &str,
        focus: &mut bool,
    ) -> bool {
        let Some(edit) = self.cell else { return false };
        let input = &mut self.input;
        let ty = matches!(edit,Cell::Type(r) if r==row) && field == 2
            || edit == Cell::Add && field == 2 && column.is_empty();
        let rename = edit == Cell::Rename(row) && field == 1;
        let add = edit == Cell::Add && field == 1 && column.is_empty();
        let default = edit == Cell::Default(row) && field == 6;
        if edit == Cell::Primary && field == 0 {
            let mut on = input.selected.iter().any(|s| s == column);
            if ui
                .place(
                    rect,
                    crate::ui_style::controls::Check::without_text(&mut on),
                )
                .changed()
            {
                if on {
                    input.selected.push(column.into());
                } else {
                    input.selected.retain(|s| s != column);
                }
            }
            return true;
        }
        if !(ty || rename || add || default) {
            return false;
        }
        let id = ui.id().with(("schema_editor", row, field));
        let accent = ui.visuals().hyperlink_color;
        let paint = ui.painter_at(rect);
        paint.rect_filled(rect, 0., ui.visuals().extreme_bg_color);
        let mut text_rect = rect.shrink2(egui::vec2(3., 1.));
        if ty || default {
            text_rect.max.x -= 22.;
            let button = egui::Rect::from_min_max(
                egui::pos2(text_rect.max.x, rect.top()),
                rect.right_bottom(),
            );
            let response = ui.place(button, egui::Button::new("▾").frame(false));
            let popup = egui::Popup::menu(&response)
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
            if ty && *focus && edit != Cell::Add {
                egui::Popup::open_id(ui.ctx(), popup.get_id());
            }
            popup.show(|ui| {
                if ty {
                    type_picker(ui, self.p.engine, &mut input.other);
                } else {
                    for (i, s) in [
                        tr!("Value", "Değer"),
                        "NULL",
                        tr!("Drop default", "Varsayılanı kaldır"),
                        tr!("Empty text", "Boş metin"),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        if ui.selectable_value(&mut input.mode, i, s).clicked() {
                            ui.close();
                        }
                    }
                }
            });
        }
        if default && input.mode != 0 {
            ui.place(
                text_rect,
                egui::Label::new(match input.mode {
                    1 => "NULL",
                    3 => "''",
                    _ => "—",
                }),
            );
        } else {
            let v = if add {
                &mut input.name
            } else {
                &mut input.other
            };
            let start = *focus && !(ty && edit == Cell::Add);
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(text_rect)
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            child.shrink_clip_rect(text_rect);
            if start {
                ui.memory_mut(|m| m.request_focus(id));
            }
            let mut out = TextEdit::singleline(&mut *v)
                .id(id)
                .hint_text(if add { tr!("Name", "Ad") } else { "" })
                .desired_width(text_rect.width())
                .frame(false)
                .show(&mut child);
            if start {
                // Toolbar clicks may still own pointer focus until the next frame.
                *focus = ui.input(|i| i.pointer.any_released());
                if *focus {
                    ui.ctx().request_repaint();
                }
                out.state
                    .cursor
                    .set_char_range(Some(egui::text::CCursorRange::two(
                        egui::text::CCursor::new(0),
                        egui::text::CCursor::new(v.chars().count()),
                    )));
                out.state.store(ui.ctx(), id);
            }
        }
        paint.rect_stroke(rect, 0., (1.5, accent), egui::StrokeKind::Inside);
        true
    }
    pub(in crate::remote::database) fn index_row(&mut self, ui: &mut Ui, table: &Table) {
        let d = &mut self.input;
        if d.mode == 2 {
            selectors::combo(
                ui,
                "drop_index",
                &mut d.name,
                table.index_names.iter().map(String::as_str),
                false,
            );
            ui.colored_label(
                ui.visuals().error_fg_color,
                tr!("Remove index", "İndeksi kaldır"),
            );
        } else {
            let old = default_index(self.o.as_ref(), &d.selected);
            let auto = d.name.is_empty() || d.name == old;
            ui.add(
                TextEdit::singleline(&mut d.name)
                    .desired_width(170.)
                    .hint_text(tr!("Index name", "İndeks adı")),
            );
            ui.horizontal(|ui| {
                selectors::multi(ui, &mut d.selected, table.columns.iter().map(|c| &c.name));
            });
            if auto && (d.name.is_empty() || d.name == old) && !d.selected.is_empty() {
                d.name = default_index(self.o.as_ref(), &d.selected);
            }
            ui.vertical(|ui| {
                ui.strong(if d.mode == 1 { "UNIQUE" } else { "INDEX" });
                if !d.selected.is_empty() {
                    for i in 0..d.selected.len() {
                        ui.horizontal(|ui| {
                            if ui.add_enabled(i > 0, egui::Button::new("↑")).clicked() {
                                d.selected.swap(i, i - 1);
                            }
                            if ui
                                .add_enabled(i + 1 < d.selected.len(), egui::Button::new("↓"))
                                .clicked()
                            {
                                d.selected.swap(i, i + 1);
                            }
                            let name = &d.selected[i];
                            ui.label(name);
                            if self.p.engine.mysql()
                                && let Some(col) = table.columns.iter().find(|c| c.name == *name)
                            {
                                let limit = prefix_limit(col);
                                if limit > 0 {
                                    let prefix = d.prefixes.entry(name.clone()).or_default();
                                    ui.small(tr!("Prefix", "Ön ek"));
                                    ui.add(egui::DragValue::new(prefix).range(0..=limit))
                                        .on_hover_text(tr!("0 = whole column", "0 = tüm sütun"));
                                }
                            }
                        });
                    }
                    if auto {
                        d.name = default_index(self.o.as_ref(), &d.selected);
                    }
                }
            });
        }
        ui.end_row();
    }
}

fn prefix_limit(col: &catalog::Column) -> u32 {
    let kind = col
        .ty
        .split(['(', ' '])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if matches!(
        kind.as_str(),
        "varchar"
            | "char"
            | "text"
            | "tinytext"
            | "mediumtext"
            | "longtext"
            | "binary"
            | "varbinary"
            | "blob"
            | "tinyblob"
            | "mediumblob"
            | "longblob"
    ) {
        col.length
            .parse::<u64>()
            .ok()
            .or_else(|| col.ty.split_once('(')?.1.split_once(')')?.0.parse().ok())
            .unwrap_or(3072)
            .min(3072) as u32
    } else {
        0
    }
}

fn default_index(o: Option<&Object>, columns: &[String]) -> String {
    format!(
        "idx_{}_{}",
        o.map_or("", |obj| obj.name.as_str()),
        columns.join("_")
    )
}

fn type_picker(ui: &mut Ui, engine: Engine, value: &mut String) {
    ui.set_min_width(185.);
    if let Some((base, args)) = value.split_once('(')
        && let Some((parameters, suffix)) = args.split_once(')')
        && !base.eq_ignore_ascii_case("enum")
        && !base.eq_ignore_ascii_case("set")
    {
        let (len, scale) = parameters
            .split_once(',')
            .map_or((parameters, None), |(n, s)| (n, Some(s)));
        if let Ok(mut n) = len.trim().parse::<u32>() {
            let mut decimals = scale.and_then(|s| s.trim().parse::<u32>().ok());
            let changed = ui
                .horizontal(|ui| {
                    let name = if decimals.is_some() {
                        tr!("Precision", "Hassasiyet")
                    } else {
                        tr!("Length", "Uzunluk")
                    };
                    ui.label(name);
                    let mut change = ui
                        .add(egui::DragValue::new(&mut n).range(1..=65535))
                        .changed();
                    if let Some(d) = decimals.as_mut() {
                        ui.label(tr!("Scale", "Ondalık"));
                        change |= ui.add(egui::DragValue::new(d).range(0..=n)).changed();
                    }
                    change
                })
                .inner;
            if changed {
                let tail = decimals
                    .map(|d| format!(",{}", d.min(n)))
                    .unwrap_or_default();
                *value = format!("{base}({n}{tail}){suffix}");
            }
            ui.separator();
        }
    }
    egui::ScrollArea::vertical()
        .max_height(255.)
        .show(ui, |ui| {
            for &s in types(engine) {
                if ui
                    .selectable_label(value.eq_ignore_ascii_case(s), s)
                    .clicked()
                {
                    s.clone_into(value);
                    ui.close();
                }
            }
        });
}
fn valid_type(e: Engine, s: &str) -> bool {
    if types(e).iter().any(|t| s.eq_ignore_ascii_case(t)) {
        return true;
    }
    let s = s.trim().to_ascii_uppercase();
    let s = s
        .strip_suffix(" UNSIGNED")
        .filter(|_| e.mysql())
        .unwrap_or(&s);
    let (base, args) = s
        .split_once('(')
        .map_or((s, None), |(base, args)| (base, Some(args)));
    if !types(e).iter().any(|t| {
        t.split('(')
            .next()
            .is_some_and(|v| v.eq_ignore_ascii_case(base))
    }) {
        return false;
    }
    args.is_none_or(|args| {
        args.strip_suffix(')').is_some_and(|s| {
            let mut params = s.split(',');
            params
                .next()
                .is_some_and(|n| n.trim().parse::<u32>().is_ok())
                && params
                    .next()
                    .is_none_or(|n| n.trim().parse::<u32>().is_ok())
                && params.next().is_none()
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cell_scripts_preserve_attributes_and_reject_invalid_edits() -> Result<()> {
        let t=Table{
            columns:vec![catalog::Column{name:"admin_id".into(),ty:"int(11)".into(),auto:true,key:true,..Default::default()}, catalog::Column{name:"adi".into(),ty:"varchar(50)".into(),nullable:true,..Default::default()}],
            ddl:"CREATE TABLE account (\n  `admin_id` int(11) NOT NULL AUTO_INCREMENT,\n  `adi` varchar(50) COLLATE utf8_turkish_ci DEFAULT NULL COMMENT 'isim',\n  PRIMARY KEY (admin_id)\n)".into(),
            ..Default::default()
        };
        for engine in Engine::ALL {
            let o = Object {
                kind: Kind::Table,
                db: String::new(),
                schema: "sample".into(),
                name: "account".into(),
                extra: String::new(),
                info: catalog::Info::default(),
            };
            let profile = Profile {
                engine,
                ..Default::default()
            };
            if engine.mysql() {
                let mut d = Design::new(profile.clone(), Some(o.clone()));
                d.cell = Some(Cell::Comment);
                *d.comment_text() = "İzmir'in ürünleri".into();
                assert!(
                    d.cell_sql(&t)
                        .ok_or_else(invalid)?
                        .ends_with("COMMENT = 'İzmir''in ürünleri';")
                );
                *d.comment_text() = "x\\y".into();
                assert!(d.cell_sql(&t).is_none());
                let mut d =
                    Design::new(profile.clone(), Some(o.clone())).operation(T::Index, "ADD");
                d.cell = Some(Cell::Index);
                d.input.name = "ix_ad".into();
                d.input.selected = vec!["adi".into(), "admin_id".into()];
                d.input.prefixes.insert("adi".into(), 12);
                let stmt = d.cell_sql(&t).ok_or_else(invalid)?;
                assert!(stmt.contains(&format!(
                    "{}(12), {}",
                    engine.ident("adi"),
                    engine.ident("admin_id")
                )));
                d.input.prefixes.insert("adi".into(), 51);
                assert!(d.cell_sql(&t).is_none());
            }
            let mut d = Design::new(profile, Some(o)).operation(T::Column, "RENAME");
            d.prepare_cells(&t, Some(0), "RENAME", 1);
            assert!(d.cell_sql(&t).is_none());
            d.input.other = "adi".into();
            assert!(d.cell_sql(&t).is_none());
            d.input.other = "yeni_id".into();
            let sql = d.cell_sql(&t).ok_or_else(invalid)?;
            if engine.mysql() {
                assert!(sql.contains(
                    "CHANGE COLUMN `admin_id` `yeni_id` int(11) NOT NULL AUTO_INCREMENT;"
                ));
            } else {
                assert!(sql.contains("RENAME COLUMN \"admin_id\" TO \"yeni_id\""));
            }
            d.cell = Some(Cell::Type(1));
            d.input.other = "varchar(128)".into();
            if engine.mysql() {
                assert!(d.cell_sql(&t).ok_or_else(invalid)?.ends_with(
                    "varchar(128) COLLATE utf8_turkish_ci DEFAULT NULL COMMENT 'isim';"
                ));
            } else if engine == Engine::PostgreSQL {
                assert!(
                    d.cell_sql(&t)
                        .ok_or_else(invalid)?
                        .ends_with("TYPE varchar(128);")
                );
            } else {
                assert!(d.cell_sql(&t).is_none());
            }
            d.input.other = "INTEGER); DROP TABLE sample; --".into();
            assert!(d.cell_sql(&t).is_none());
        }
        Ok(())
    }
}
