//! Table documents share one detail view, SQL inspector and execution gate.
use super::super::glyph::Glyph;
use super::*;
use designer::Task as T;

#[derive(Default)]
pub(super) struct Studio {
    pub(super) draft: Option<Box<Design>>,
    pub(super) needs_data: bool,
    pub(super) executing: bool,
    pub(super) rename: Option<String>,
    closed: bool,
    pub(super) marked: bool,
    script: String,
}

impl Studio {
    pub(super) const fn has_changes(&self) -> bool {
        self.draft.is_some() && !self.script.is_empty()
    }
}

pub(super) fn section(ui: &mut Ui, symbol: Glyph, name: &str, selected: bool) -> bool {
    let ink = if selected {
        ui.visuals().strong_text_color()
    } else {
        ui.visuals().text_color()
    };
    let accent = ui.visuals().hyperlink_color;
    let font = if selected && crate::ui_style::has_bold_family(ui) {
        egui::FontId::new(13., crate::ui_style::bold_family())
    } else {
        egui::FontId::proportional(13.)
    };
    let galley = ui.painter().layout_no_wrap(name.to_string(), font, ink);
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(galley.size().x + 31., 26.), egui::Sense::click());
    if selected || response.hovered() {
        ui.painter().rect_filled(
            rect,
            2.,
            if selected {
                ui.visuals().extreme_bg_color
            } else {
                accent.gamma_multiply(0.08)
            },
        );
    }
    if selected {
        ui.painter()
            .rect_stroke(rect, 0., (1., accent), egui::StrokeKind::Inside);
    }
    symbol.draw(ui.painter(), rect.left_center() + egui::vec2(11., 0.), ink);
    ui.painter().galley(
        rect.left_center() + egui::vec2(23., -galley.size().y / 2.),
        galley,
        ink,
    );
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

fn schema_tool(ui: &mut Ui, label: &str, op: &str, enabled: bool) -> bool {
    use crate::menu::Symbol;
    let icon = match op {
        "DROP" => Some(Symbol::Delete),
        "RENAME" => Some(Symbol::Rename),
        "TYPE" | "MODIFY" => Some(Symbol::Edit),
        _ => None,
    };
    let extra = if icon.is_some() { 20. } else { 0. };
    let ink = if enabled {
        ui.visuals().text_color()
    } else {
        ui.visuals().weak_text_color()
    };
    let text = ui
        .painter()
        .layout_no_wrap(label.into(), egui::FontId::proportional(13.), ink);
    let (r, b) = ui.allocate_exact_size(
        egui::vec2(text.size().x + 12. + extra, 23.),
        if enabled {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        },
    );
    if b.hovered() && enabled {
        ui.painter()
            .rect_filled(r, 1., ui.visuals().widgets.hovered.bg_fill);
    }
    if let Some(s) = icon {
        let tint = if op == "DROP" && enabled {
            ui.visuals().error_fg_color
        } else {
            ink
        };
        s.draw(ui.painter(), r.left_center() + egui::vec2(13., 0.), tint);
    }
    ui.painter().galley(
        r.left_center() + egui::vec2(6. + extra, -text.size().y / 2.),
        text,
        ink,
    );
    b.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
    enabled && b.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}
fn display_sql(ui: &mut Ui, script: &str) {
    egui::ScrollArea::vertical()
        .id_salt("definition")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let r = ui.available_rect_before_wrap().intersect(ui.clip_rect());
            ui.painter()
                .rect_filled(r, 0., ui.visuals().extreme_bg_color);
            let gutter = r.left() + 18.;
            ui.painter()
                .vline(gutter, r.y_range(), grid::schema::line(ui));
            ui.painter()
                .hline(r.x_range(), r.top() + 0.5, grid::schema::line(ui));
            ui.add_space(3.);
            ui.scope_builder(
                egui::UiBuilder::new().max_rect(egui::Rect::from_min_max(
                    ui.next_widget_position() + egui::vec2(25., 0.),
                    ui.max_rect().max,
                )),
                |ui| {
                    if let Some(job) = (script.len() < 512 * 1024)
                        .then(|| {
                            crate::md::highlight::highlighted(
                                ui.ctx(),
                                script,
                                "sql",
                                14.,
                                ui.visuals().text_color(),
                            )
                        })
                        .flatten()
                    {
                        ui.add(egui::Label::new(job).wrap().selectable(true));
                    } else {
                        ui.add(
                            egui::Label::new(RichText::new(script).monospace())
                                .wrap()
                                .selectable(true),
                        );
                    }
                },
            );
        });
}

impl Page {
    pub(super) fn object_heading(&mut self, ui: &mut Ui, o: &Object) {
        let ink = if self.p.environment == Environment::Live {
            ui.visuals().error_fg_color
        } else {
            ui.visuals().hyperlink_color
        };
        let ready = !self.locked
            && self.worker.started.is_none()
            && self.prompt.is_none()
            && !self.browser.pending();
        let comment = self
            .browser
            .table
            .storage
            .iter()
            .find(|(k, _)| k == "COMMENT")
            .map_or("", |(_, v)| v.as_str());
        let database = if o.db.is_empty() { &self.p.name } else { &o.db };
        let w = ui.available_width();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            egui::Frame::new()
                .inner_margin(egui::Margin::symmetric(6, 2))
                .fill(ink.gamma_multiply(0.09))
                .show(ui, |ui| {
                    ui.colored_label(ink, self.p.environment.title())
                        .on_hover_text(&self.p.name);
                });
            ui.separator();
            let remaining = ui.available_width();
            let space = remaining - if w > 540. { 154. } else { 85. };
            let mut field = |label: &str, value: &str, width: f32| {
                ui.small(label);
                let (rect, b) =
                    ui.allocate_exact_size(egui::vec2(width.max(55.), 21.), egui::Sense::click());
                let painter = ui.painter_at(rect);
                painter.rect_filled(rect, 0., ui.visuals().extreme_bg_color);
                painter.rect_stroke(rect, 0., grid::schema::line(ui), egui::StrokeKind::Inside);
                painter.text(
                    rect.left_center() + egui::vec2(5., 0.),
                    egui::Align2::LEFT_CENTER,
                    value,
                    egui::FontId::proportional(13.),
                    ui.visuals().text_color(),
                );
                if b.double_clicked() {
                    ui.ctx().copy_text(value.to_owned());
                }
                b.on_hover_text(value);
            };
            field(
                tr!("Name", "Ad"),
                &o.name,
                space * if w > 540. { 0.29 } else { 0.5 },
            );
            field("DB", database, space * if w > 540. { 0.28 } else { 0.45 });
            if w > 540.
                || self
                    .studio
                    .draft
                    .as_ref()
                    .is_some_and(|d| d.cell == Some(designer::Cell::Comment))
            {
                if !self.p.engine.mysql() || self.p.readonly {
                    field(tr!("Comment", "Açıklama"), comment, space * 0.43);
                } else {
                    ui.small(tr!("Comment", "Açıklama"));
                    let width = (space * 0.43).max(60.);
                    if let Some(d) = self
                        .studio
                        .draft
                        .as_mut()
                        .filter(|d| d.cell == Some(designer::Cell::Comment))
                    {
                        let r = ui.add_enabled(
                            ready,
                            TextEdit::singleline(d.comment_text())
                                .desired_width(width - 8.)
                                .char_limit(2048),
                        );
                        if std::mem::take(&mut self.browser.focus_cell) {
                            r.request_focus();
                        }
                        if d.comment_text().contains('\\') {
                            r.on_hover_text(tr!(
                                "Backslash is not supported here",
                                "Ters eğik çizgi desteklenmiyor"
                            ));
                        }
                    } else {
                        let label = if comment.is_empty() { "—" } else { comment };
                        let button = egui::Button::new(label)
                            .truncate()
                            .fill(ui.visuals().extreme_bg_color)
                            .stroke(grid::schema::line(ui))
                            .corner_radius(0.)
                            .min_size(egui::vec2(width, 21.));
                        let r = ui
                            .allocate_ui(egui::vec2(width, 21.), |ui| {
                                ui.add_enabled(ready && self.studio.draft.is_none(), button)
                            })
                            .inner;
                        if r.on_hover_text(format!(
                            "{comment}\n{}",
                            tr!("Edit table comment", "Tablo açıklamasını düzenle")
                        ))
                        .clicked()
                        {
                            let mut draft = Design::new(self.p.clone(), Some(o.clone()))
                                .operation(T::Column, "CELL");
                            draft.cell = Some(designer::Cell::Comment);
                            comment.clone_into(draft.comment_text());
                            self.browser.focus_cell = true;
                            self.studio.draft = Some(Box::new(draft));
                        }
                    }
                }
            }
        });
    }

    pub(super) fn section_tabs(&mut self, ui: &mut Ui) {
        let edge = ui.available_rect_before_wrap();
        ui.painter().rect_filled(
            egui::Rect::from_min_size(edge.min, egui::vec2(edge.width(), 26.)),
            0.,
            ui.visuals().panel_fill,
        );
        ui.add_enabled_ui(self.studio.draft.is_none(), |ui| {
            egui::ScrollArea::horizontal()
                .id_salt("table_sections")
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(1., 1.);
                        for (i, s, name) in [
                            (1, Glyph::Columns, tr!("Columns", "Sütunlar")),
                            (2, Glyph::Key, tr!("Constraints", "Kısıtlar")),
                            (4, Glyph::Index, tr!("Indexes", "İndeksler")),
                            (5, Glyph::Settings, tr!("Options", "Seçenekler")),
                            (6, Glyph::Bolt, tr!("Triggers", "Tetikleyiciler")),
                            (7, Glyph::Parts, tr!("Partitions", "Bölümler")),
                            (0, Glyph::Data, tr!("Data", "Veri")),
                        ] {
                            if i == 7 && self.p.engine == Engine::SQLite {
                                continue;
                            }
                            if section(ui, s, name, self.browser.view == i) {
                                self.browser.finish();
                                self.browser.view = i;
                            }
                        }
                    })
                });
        });
    }

    pub(super) fn designed(&mut self) {
        let Some(d) = self.studio.draft.take() else {
            return;
        };
        self.studio.script.clear();
        self.catalog_change = Some(if d.task == T::Database {
            Kind::Database
        } else {
            Kind::Table
        });
        if let Some(obj) = d.created() {
            self.studio.rename = Some(format!("{}  ·  {}", obj.name, self.p.name));
            self.object = Some(obj);
            self.browser.view = 1;
        }
        if self.object.is_some() {
            self.browser.reset_schema();
            self.reload();
        } else {
            self.studio.rename = Some(format!("SQL  ·  {}", self.p.name));
            self.message = tr!("Database updated", "Veritabanı güncellendi").into();
        }
    }

    fn tools(&mut self, ui: &mut Ui, idle: bool, db: &mut Workspace) {
        let Some(o) = self.object.as_ref() else {
            return;
        };
        let e = self.p.engine;
        let view = self.browser.view;
        let enabled =
            idle && !self.p.readonly && o.kind == Kind::Table && self.studio.draft.is_none();
        use grid::schema::Action as A;
        self.browser.schema_keys(ui, enabled, e.mysql());
        let pending = self.browser.schema.action.take();
        if matches!(pending, Some(A::Refresh)) {
            self.refresh_requested = true;
            ui.ctx().request_repaint();
        }
        let action = self.browser.column_action.take().filter(|_| enabled);
        let mut picked = if let Some(a) = pending.filter(|_| enabled) {
            match a {
                A::Add | A::Before => Some((T::Column, "ADD")),
                A::Up | A::Down => Some((T::Column, "MOVE")),
                A::Drop => Some((T::Column, "DROP")),
                A::Rename => Some((T::Column, "RENAME")),
                A::Index => Some((T::Index, "INDEX")),
                A::Unique => Some((T::Index, "UNIQUE")),
                A::DropIndex => Some((T::Index, "DROP")),
                A::Refresh => None,
            }
        } else {
            match action {
                Some(0) => Some((T::Key, "PRIMARY KEY")),
                Some(1) => Some((T::Column, "RENAME")),
                Some(2) => Some((T::Convert, if e.mysql() { "MODIFY" } else { "TYPE" })),
                Some(3..=6) => Some((T::Column, "CELL")),
                _ => None,
            }
        };
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().interact_size.y = 22.;
            ui.spacing_mut().item_spacing.x = 4.;
            ui.visuals_mut().button_frame = false;
            if view != 0 {
                if view == 1 {
                    self.browser.search_columns(ui);
                    ui.menu_button(
                        format!(
                            "{} {} ▾",
                            self.browser.table.columns.len(),
                            tr!("columns", "sütun")
                        ),
                        |ui| {
                            ui.menu_button(tr!("Generate SQL", "SQL oluştur"), |ui| {
                                for (key, code) in sql::substitutions(e, o, &self.browser.table) {
                                    if ui.button(key).clicked() {
                                        self.browser.template = Some(code);
                                        ui.close();
                                    }
                                }
                            });
                            if ui
                                .button(tr!("Pin for comparison", "Karşılaştırmak için sabitle"))
                                .clicked()
                            {
                                db.compare = Some((
                                    format!("{} / {}", self.p.name, o.path(e)),
                                    self.browser.table.clone(),
                                ));
                                ui.close();
                            }
                            if db.compare.is_some()
                                && ui
                                    .button(tr!("Clear comparison", "Karşılaştırmayı kapat"))
                                    .clicked()
                            {
                                db.compare = None;
                                ui.close();
                            }
                        },
                    );
                }
                if e.mysql() {
                    if view == 1 {
                        ui.separator();
                    }
                    let (engine, collation) = self
                        .browser
                        .table
                        .mysql_options
                        .as_ref()
                        .map_or((&o.extra, &o.info.collation), |(a, b)| (a, b));
                    for (label, value, op) in [
                        ("Engine", engine, "ENGINE"),
                        ("Charset", &o.info.charset, "DEFAULT"),
                        ("Collation", collation, "DEFAULT"),
                    ] {
                        if value.is_empty() {
                            continue;
                        }

                        if label == "Engine" {
                            ui.small("Engine");
                        }
                        if ui
                            .add_enabled(enabled, egui::Button::new(format!("{value}  ▾")))
                            .on_hover_text(label)
                            .clicked()
                        {
                            picked = Some((T::Convert, op));
                        }
                    }
                }
            }
            if o.kind != Kind::Table || self.p.readonly {
                return;
            }
            if view == 1 || (view != 0 && e.mysql()) {
                ui.separator();
            }
            ui.add_enabled_ui(enabled, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let mut option = |name: &str, task: T, op: &'static str| {
                        let needs_row =
                            task != T::Index && matches!(op, "RENAME" | "TYPE" | "MODIFY" | "DROP");
                        if schema_tool(ui, name, op, !needs_row || self.browser.column.is_some()) {
                            picked = Some((task, op));
                        }
                    };
                    match view {
                        1 => {
                            option(tr!("＋ Column", "＋ Sütun"), T::Column, "ADD");
                            option(tr!("Rename", "Adını değiştir"), T::Column, "RENAME");
                            if e != Engine::SQLite {
                                option(
                                    tr!("Change type", "Tipi değiştir"),
                                    T::Convert,
                                    if e.mysql() { "MODIFY" } else { "TYPE" },
                                );
                            }
                            option(tr!("Drop column…", "Sütunu kaldır…"), T::Column, "DROP");
                        }
                        2 if e != Engine::SQLite => {
                            if !self.browser.table.columns.iter().any(|c| c.key) {
                                option(
                                    tr!("Primary key", "Birincil anahtar"),
                                    T::Key,
                                    "PRIMARY KEY",
                                );
                            }
                            option(tr!("Unique", "Benzersiz"), T::Key, "UNIQUE");
                            option(tr!("Foreign key", "Yabancı anahtar"), T::Key, "REFERENCES");
                            option("CHECK", T::Key, "CHECK");
                        }
                        4 => {
                            option(tr!("＋ Index", "＋ İndeks"), T::Index, "INDEX");
                            option(
                                tr!("＋ Unique index", "＋ Benzersiz indeks"),
                                T::Index,
                                "UNIQUE",
                            );
                            if !self.browser.table.index_names.is_empty() {
                                option(tr!("Remove index…", "İndeks kaldır…"), T::Index, "DROP");
                            }
                        }
                        5 if e.mysql() => {
                            option(
                                tr!("Storage engine", "Depolama motoru"),
                                T::Convert,
                                "ENGINE",
                            );
                            option(
                                tr!("Default encoding", "Varsayılan kodlama"),
                                T::Convert,
                                "DEFAULT",
                            );
                            option(
                                tr!("Convert existing text…", "Mevcut metinleri dönüştür…"),
                                T::Convert,
                                "CONVERT",
                            );
                        }
                        6 => option(tr!("＋ Trigger", "＋ Tetikleyici"), T::Code, "TRIGGER"),
                        _ => (),
                    }
                });
            });
        });
        if let Some((task, op)) = picked {
            self.start_design(task, op, action);
            if let Some(d) = self.studio.draft.as_mut() {
                if task == T::Index
                    && op == "DROP"
                    && self
                        .browser
                        .table
                        .index_names
                        .contains(&self.browser.schema.index)
                {
                    d.pick_index(&self.browser.schema.index);
                }
                if let Some(i) = self.browser.column {
                    match pending {
                        Some(A::Before) => d.before_column(i),
                        Some(A::Up | A::Down) => {
                            d.cell =
                                Some(designer::Cell::Move(i, matches!(pending, Some(A::Down))));
                            if d.cell_sql(&self.browser.table).is_none() {
                                self.message = tr!(
                                    "Cannot safely move this column.",
                                    "Bu sütun güvenle taşınamıyor."
                                )
                                .into();
                                self.studio.draft = None;
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    pub(super) fn start_design(&mut self, task: T, op: &str, action: Option<usize>) {
        use designer::Cell;
        let Some(o) = self.object.as_ref() else {
            return;
        };
        let mut d = Design::new(self.p.clone(), Some(o.clone())).operation(task, op);
        if self.browser.column.is_none() && task == T::Column && op == "RENAME" {
            if self.browser.table.columns.is_empty() {
                return;
            }
            self.browser.column = Some(0);
        }
        let row = self.browser.column;
        d.prepare_cells(&self.browser.table, row, op, self.browser.view);
        if let (Some(i), Some(flag @ 3..=6)) = (row, action) {
            d.cell = Some(if flag == 6 {
                Cell::Default(i)
            } else {
                Cell::Flag(i, flag)
            });
            let col = &self.browser.table.columns[i];
            if flag == 6 && (col.generated || col.auto)
                || flag != 6 && d.cell_sql(&self.browser.table).is_none()
            {
                self.message = tr!(
                    "This attribute cannot be changed automatically.",
                    "Bu özellik otomatik değiştirilemiyor."
                )
                .into();
                return;
            }
        }
        self.browser.focus_cell = matches!(
            d.cell,
            Some(Cell::Rename(_) | Cell::Add | Cell::Type(_) | Cell::Default(_))
        );
        self.studio.script.clear();
        self.message.clear();
        self.studio.draft = Some(Box::new(d));
    }

    pub(super) fn studio_body(
        &mut self,
        ui: &mut Ui,
        id: u64,
        accounts: &[Account],
        db: &mut Workspace,
    ) {
        let idle =
            self.worker.started.is_none() && !self.browser.pending() && self.prompt.is_none();
        if self.object.is_some() && self.browser.view != 0 {
            self.tools(ui, idle, db);
        }
        let editing = self.studio.draft.is_some();
        let in_cell = self.studio.draft.as_ref().is_some_and(|d| d.cell.is_some());
        let standalone = self.object.is_none();
        let mut apply = false;
        let mut script = false;
        let mut discard = false;
        let mut copy = false;
        let show_data = self.browser.view == 0 && !editing;
        let ready = editing && !self.studio.script.is_empty() && idle;
        if !show_data {
            egui::TopBottomPanel::bottom(egui::Id::new(("object_actions", id)))
                .exact_height(34.)
                .show_inside(ui, |ui| {
                    ui.horizontal_centered(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.;
                        ui.visuals_mut().button_frame = false;
                        if !standalone
                            && ui
                                .add_enabled(
                                    idle && !editing,
                                    egui::Button::new(tr!("↻ Refresh object", "↻ Nesneyi yenile")),
                                )
                                .on_hover_text("F5")
                                .clicked()
                        {
                            self.cmd = Some(Command::Refresh);
                        }
                        if !standalone {
                            ui.separator();
                        }
                        apply = strong(
                            ui,
                            tr!("Apply changes", "Değişiklikleri uygula"),
                            ready && !self.locked,
                        );
                        script = ui
                            .add_enabled(
                                ready,
                                egui::Button::new(tr!("Script changes", "Değişiklik betiği")),
                            )
                            .clicked();
                        if !self.message.is_empty() && !standalone && !editing {
                            if ui.small_button("×").clicked() {
                                self.message.clear();
                            }
                            ui.add(egui::Label::new(&self.message).truncate())
                                .on_hover_text(&self.message);
                        }
                        if editing && !standalone {
                            discard = ui
                                .add_enabled(idle, egui::Button::new(tr!("Cancel", "İptal")))
                                .clicked();
                            if !self.message.is_empty() {
                                ui.add(egui::Label::new(&self.message).truncate())
                                    .on_hover_text(&self.message);
                            }
                        }
                    });
                });
        }
        let closed = self.studio.closed;
        let height = ui.available_height().max(90.);
        let split =
            crate::split::remember(ui.ctx(), egui::Id::new(("db_sql_inspector", id, closed)));
        let panel = egui::TopBottomPanel::bottom(split.id)
            .resizable(!closed)
            .default_height(if closed { 30. } else { height * 0.36 })
            .min_height(34.)
            .max_height(if closed {
                34.
            } else {
                (height * 0.62).max(30.)
            });
        panel.show_inside(ui, |ui| {
            let sql = if editing {
                &self.studio.script
            } else {
                &self.browser.table.ddl
            };
            ui.horizontal(|ui| {
                ui.visuals_mut().button_frame = false;
                ui.spacing_mut().interact_size.y = 21.;
                let label = if closed {
                    tr!("▸ SQL definition", "▸ SQL tanımı")
                } else {
                    tr!("▾ SQL definition", "▾ SQL tanımı")
                };
                if ui
                    .selectable_label(false, RichText::new(label).strong())
                    .clicked()
                {
                    self.studio.closed = !closed;
                }
                if editing {
                    ui.colored_label(
                        ui.visuals().hyperlink_color,
                        tr!("Pending changes", "Bekleyen değişiklikler"),
                    );
                }
                copy = ui
                    .add_enabled(!sql.is_empty(), egui::Button::new(tr!("Copy", "Kopyala")))
                    .clicked();
                if !editing
                    && ui
                        .small_button(tr!("Open in SQL", "SQL sekmesinde aç"))
                        .clicked()
                {
                    script = true;
                }
            });
            if !closed {
                display_sql(
                    ui,
                    if editing {
                        sql
                    } else {
                        self.browser.table.ddl_preview.as_deref().unwrap_or(sql)
                    },
                );
            }
        });
        if let Some(o) = self.object.as_ref()
            && !show_data
        {
            let enabled =
                self.worker.started.is_none() && self.prompt.is_none() && (!editing || in_cell);
            ui.add_enabled_ui(enabled, |ui| {
                self.browser.structure(
                    ui,
                    &self.p,
                    o,
                    &mut db.compare,
                    self.studio.draft.as_deref_mut(),
                );
            });
        }
        if let Some(d) = self.studio.draft.as_mut() {
            let mut current = String::new();
            if in_cell {
                current = d.cell_sql(&self.browser.table).unwrap_or_default();
                if idle
                    && self.prompt.is_none()
                    && !egui::Popup::is_any_open(ui.ctx())
                    && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
                {
                    discard = true;
                }
            } else if standalone {
                ui.strong(d.caption());
                current = egui::ScrollArea::vertical()
                    .id_salt(("ddl_fields", id, d.task))
                    .show(ui, |ui| {
                        ui.add_enabled_ui(idle, |ui| d.inline(ui, accounts)).inner
                    })
                    .inner;
            } else {
                // Multi-field operations float above the unchanged table.
                let mut open = true;
                egui::Window::new(d.caption())
                    .id(egui::Id::new(("schema_dialog", id)))
                    .default_width(510.)
                    .collapsible(false)
                    .open(&mut open)
                    .vscroll(true)
                    .max_height(ui.ctx().content_rect().height() * 0.55)
                    .default_pos(ui.ctx().content_rect().center() - egui::vec2(255., 140.))
                    .show(ui.ctx(), |ui| {
                        crate::dialog::form(ui);
                        current = ui.add_enabled_ui(idle, |ui| d.inline(ui, accounts)).inner;
                        ui.separator();
                        ui.horizontal(|ui| {
                            apply |= strong(
                                ui,
                                tr!("Apply changes", "Değişiklikleri uygula"),
                                idle && !self.locked && !current.is_empty(),
                            );
                            discard |= ui
                                .add_enabled(idle, egui::Button::new(tr!("Cancel", "İptal")))
                                .clicked();
                        });
                    });
                discard |= !open && idle;
            }
            if self.studio.script != current {
                self.studio.script = current;
                ui.ctx().request_repaint();
            }
            if matches!(self.cmd.take(), Some(Command::Save)) {
                apply = idle && !self.locked;
            }
        }
        let sql = if editing {
            &self.studio.script
        } else {
            &self.browser.table.ddl
        };
        if copy {
            ui.ctx().copy_text(sql.clone());
        }
        if script && !sql.is_empty() {
            db.open = Some(Open::Sql(self.p.clone(), sql.clone()));
        }
        if discard {
            self.studio.draft = None;
            self.browser.focus_cell = false;
            self.studio.script.clear();
        } else if apply && !sql.is_empty() {
            match sql::split(self.p.engine, sql, None) {
                Ok(stmts) => self.run(stmts),
                Err(msg) => self.message = msg,
            }
        }
    }
}

impl Page {
    pub(super) fn sheet_toolbar(&mut self, ui: &mut Ui, id: u64, db: &mut Workspace, o: &Object) {
        let busy = self.worker.started.is_some();
        egui::Frame::new()
            .fill(ui.visuals().panel_fill)
            .inner_margin(egui::Margin::symmetric(4, 2))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                egui::ScrollArea::horizontal()
                    .id_salt(("sheet_commands", id))
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.set_height(26.);
                            ui.spacing_mut().item_spacing.x = 4.;
                            ui.add_enabled_ui(
                                !busy && !self.browser.review && self.browser.limit > 0,
                                |ui| {
                                    ui.horizontal(|ui| self.browser.toolbar(ui));
                                },
                            );
                            if self.locked
                                && !self.p.readonly
                                && ui
                                    .add_enabled(
                                        !busy,
                                        egui::Button::new(tr!("Enable writes", "Yazmayı aç")),
                                    )
                                    .clicked()
                            {
                                self.check.clear();
                                self.prompt = Some(Prompt::Unlock);
                            }
                            let live = self.p.environment == Environment::Live;
                            let ink = if live {
                                ui.visuals().error_fg_color
                            } else {
                                ui.visuals().text_color()
                            };
                            if live {
                                ui.colored_label(ink, self.p.environment.title());
                            }
                            if ui.button("＋ SQL").clicked() {
                                db.open = Some(Open::Sql(self.p.clone(), String::new()));
                            }
                            ui.add_enabled_ui(!busy, |ui| {
                                ui.menu_button("•••", |ui| {
                                    if self.p.engine != Engine::SQLite
                                        && ui.button(tr!("Accounts", "Yetkiler")).clicked()
                                    {
                                        db.open =
                                            Some(Open::Security(self.p.clone(), Some(o.clone())));
                                        ui.close();
                                    }
                                    self.menu(ui);
                                });
                            });
                            if busy {
                                ui.spinner();
                                if ui.button(tr!("Stop", "Durdur")).clicked() {
                                    self.worker.cancel();
                                    self.stop_requested = true;
                                }
                            } else if !self.message.is_empty() {
                                if ui.small_button("×").clicked() {
                                    self.message.clear();
                                }
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(
                                            self.message.lines().next().unwrap_or_default(),
                                        )
                                        .color(ink),
                                    )
                                    .truncate(),
                                )
                                .on_hover_text(&self.message);
                            } else {
                                let path = o.path(self.p.engine);
                                ui.menu_button(
                                    RichText::new(format!("{path}  ▾")).color(ink),
                                    |ui| {
                                        let Some(tree) = db.trees.get(&self.p.id) else {
                                            ui.weak(tr!("No connection", "Bağlantı yok"));
                                            return;
                                        };
                                        let list = tree.siblings(o);
                                        if list.is_empty() {
                                            ui.weak(tr!(
                                                "Expand the schema in DB",
                                                "DB panelinde şemayı açın"
                                            ));
                                            return;
                                        }
                                        ui.set_min_width(180.);
                                        egui::ScrollArea::vertical().max_height(320.).show_rows(
                                            ui,
                                            22.,
                                            list.len(),
                                            |ui, rows| {
                                                for row in rows {
                                                    let item = list[row];
                                                    if ui
                                                        .selectable_label(
                                                            item.same_object(o),
                                                            &item.name,
                                                        )
                                                        .clicked()
                                                    {
                                                        if !item.same_object(o) {
                                                            db.open = Some(Open::Launch(
                                                                item.target(&self.p),
                                                                Some(item.clone()),
                                                                Launch::View(0),
                                                            ));
                                                        }
                                                        ui.close();
                                                    }
                                                }
                                            },
                                        );
                                    },
                                )
                                .response
                                .on_hover_text(format!(
                                    "{} · {path} · {} ms",
                                    self.p.name,
                                    self.worker.elapsed.as_millis()
                                ));
                            }
                        })
                    });
            });
    }
    pub(super) fn sheet_preview(&mut self, ui: &Ui, id: u64, o: &Object) {
        let idle = self.worker.started.is_none();
        let dialog = crate::dialog::movable(ui.ctx(), egui::Id::new(("sheet_save", id))).show(
            ui.ctx(),
            |ui| {
                let area = ui.ctx().content_rect();
                ui.set_width((area.width() - 80.).clamp(240., 640.));
                ui.set_max_height((area.height() - 100.).clamp(180., 440.));
                let title = ui.heading(tr!("Review changes", "Değişiklikleri incele"));
                crate::dialog::drag_title(ui, title.rect);
                if !self.message.is_empty() {
                    ui.label(&self.message);
                }
                if !idle {
                    ui.spinner();
                    if ui.button(tr!("Stop", "Durdur")).clicked() {
                        self.worker.cancel();
                    }
                }
                ui.add_enabled_ui(idle, |ui| {
                    if self.browser.has_key()
                        && ui
                            .small_button(tr!(
                                "Compare with current server values",
                                "Sunucudaki değerlerle karşılaştır"
                            ))
                            .clicked()
                    {
                        self.comparing = true;
                        self.send(Job::Run(
                            vec![self.browser.conflict_query(self.p.engine, o)],
                            1000,
                        ));
                    }
                    if self.browser.preview(
                        ui,
                        self.p.engine,
                        o,
                        self.p.environment == Environment::Live,
                    ) && !self.locked
                        && self.worker.started.is_none()
                        && let Ok(queries) = self.browser.plan(self.p.engine, o)
                    {
                        self.applying = true;
                        self.send(Job::Apply(queries));
                    }
                });
            },
        );
        if dialog.should_close() && idle {
            self.browser.review = false;
        }
    }
}
