use super::*;
mod actions;
mod choices;
mod memo;
mod records;
mod refresh;
pub(super) mod schema;
mod sheet;
use std::fmt::Write as _;
#[derive(Clone, Default)]
struct Changes {
    cells: BTreeMap<(usize, usize), Option<String>>,
    deleted: BTreeSet<usize>,
    added: usize,
}
impl Changes {
    fn count(&self, base: usize) -> usize {
        self.added
            + self
                .cells
                .keys()
                .map(|(r, _)| *r)
                .filter(|r| *r < base)
                .chain(self.deleted.iter().copied())
                .collect::<BTreeSet<_>>()
                .len()
    }
}
#[derive(Default, Clone)]
struct Filter {
    col: usize,
    op: usize,
    value: String,
    end: String,
}
const OPS: [&str; 10] = [
    "=",
    "≠",
    "LIKE",
    ">",
    "<",
    "≥",
    "≤",
    "BETWEEN",
    "IS NULL",
    "IS NOT NULL",
];
impl Filter {
    fn expr(&self, e: Engine, table: &Table) -> String {
        let col = e.ident(&table.columns[self.col].name);
        let v = sql::literal(e, &self.value);
        match self.op {
            1 => format!("{col} <> {v}"),
            2 => format!(
                "{col} LIKE {}",
                sql::literal(e, &format!("%{}%", self.value))
            ),
            5 => format!("{col} >= {v}"),
            6 => format!("{col} <= {v}"),
            7 => format!("{col} BETWEEN {v} AND {}", sql::literal(e, &self.end)),
            8 | 9 => format!("{col} {}", OPS[self.op]),
            _ => format!("{col} {} {v}", OPS[self.op]),
        }
    }
}
struct Interaction {
    sheet: egui::Id,
    next: Option<(usize, usize)>,
    expand: Option<egui::Rect>,
}
impl Interaction {
    const fn new(sheet: egui::Id) -> Self {
        Self {
            sheet,
            next: None,
            expand: None,
        }
    }
}
#[derive(Default)]
pub struct Browser {
    pub table: Table,
    pub data: Arc<Grid>,
    pub view: usize,
    pub column: Option<usize>,
    pub(super) column_action: Option<usize>,
    pub(super) focus_cell: bool,
    pub(super) show_ddl: bool,
    reveal: bool,
    changes: Changes,
    undo: Vec<Changes>,
    redo: Vec<Changes>,
    filter: Filter,
    filters: Vec<Filter>,
    sort: Vec<(usize, bool)>,
    pub limit: usize,
    offset: usize,
    after: Vec<Row>,
    order: Vec<usize>,
    hidden: BTreeSet<usize>,
    widths: BTreeMap<usize, f32>,
    fit_widths: Vec<f32>,
    selected: Option<(usize, usize)>,
    editing: Option<(usize, usize, String)>,
    focus: bool,
    memo: Option<egui::Rect>,
    autosave: std::collections::VecDeque<(usize, usize)>,
    pub(super) saving: Option<(usize, usize)>,
    pub(super) save_failed: bool,
    pasted: Option<(usize, usize)>,
    scroll_to_end: bool,
    cards: bool,
    paste_records_until: Option<f64>,
    pub review: bool,
    review_part: usize,
    pub confirmation: String,
    pub reload: bool,
    pub(super) refresh: bool,
    bookmark: Option<refresh::Bookmark>,
    pub input: Option<Grid>,
    pub error: String,
    pub related: Option<(String, String, String, String)>,
    pub template: Option<String>,
    pub comparison: Option<Arc<Grid>>,
    pub(super) schema: schema::Inspector,
}
impl Browser {
    #[cfg(test)]
    pub(super) const fn selection(&self) -> Option<(usize, usize)> {
        self.selected
    }
    pub fn reset_schema(&mut self) {
        let view = self.view;
        *self = Self::default();
        self.view = view;
    }
    pub fn selected_reset(&mut self) {
        self.fit_widths = (0..self.table.columns.len())
            .map(|c| self.fit_width(c))
            .collect();
        self.selected = None;
        self.editing = None;
        self.memo = None;
        self.reveal = false;
    }
    pub fn navigate(&mut self, (name, value): (String, String)) {
        if let Some(col) = self.table.columns.iter().position(|c| c.name == name) {
            self.filters = vec![Filter {
                col,
                value,
                ..Filter::default()
            }];
            self.view = 0;
            self.offset = 0;
            self.after.clear();
        }
    }
    pub fn init(&mut self, t: Table, filter: Option<(String, String)>) {
        if self.limit != 0 {
            self.reconcile(t);
            return;
        }
        self.order = (0..t.columns.len()).collect();
        self.limit = 1000;

        if let Some((name, value)) = filter
            && let Some(col) = t.columns.iter().position(|c| c.name == name)
        {
            self.filters.push(Filter {
                col,
                value,
                ..Filter::default()
            });
        }
        self.table = t;
    }
    pub fn pending(&self) -> bool {
        self.changes.count(self.data.rows.len()) != 0
            || self
                .editing
                .as_ref()
                .is_some_and(|(r, c, v)| self.value(*r, *c).unwrap_or_default() != v)
            || self.input.is_some()
    }
    fn checkpoint(&mut self) {
        if self.undo.len() >= 32 {
            self.undo.remove(0);
        }
        self.confirmation.clear();
        self.review_part = 0;
        self.undo.push(self.changes.clone());
        self.redo.clear();
        self.review = false;
    }
    pub fn undo(&mut self, redo: bool) {
        if self.editing.is_some() || self.saving.is_some() {
            return;
        }
        let (a, b) = if redo {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        if let Some(old) = a.pop() {
            b.push(std::mem::replace(&mut self.changes, old));
            self.review = false;
            self.selected = None;
        }
    }
    pub fn clear(&mut self) {
        if self.saving.is_some() {
            return;
        }
        self.memo = None;
        self.autosave.clear();
        self.pasted = None;
        self.save_failed = false;
        self.confirmation.clear();
        self.changes = Changes::default();
        self.undo.clear();
        self.redo.clear();
        self.editing = None;
        self.review = false;
        self.selected = None;
        self.comparison = None;
        self.input = None;
        self.error.clear();
    }
    fn keys(&self) -> Vec<usize> {
        self.table
            .columns
            .iter()
            .enumerate()
            .filter_map(|(i, c)| c.key.then_some(i))
            .collect()
    }
    fn reset(&mut self) {
        self.offset = 0;
        self.after.clear();
        self.reload = true;
    }
    pub(super) fn page(&mut self, next: bool) {
        if next {
            let keys = self.keys();
            if self.sort.is_empty()
                && !keys.is_empty()
                && let Some(row) = self.data.rows.last()
                && row.len() == self.table.columns.len()
            {
                self.after
                    .push(keys.iter().map(|i| row[*i].clone()).collect());
            }
            self.offset += self.data.rows.len();
        } else {
            self.after.pop();
            self.offset = self.offset.saturating_sub(self.limit);
        }
        self.reload = true;
    }
    pub fn export_cursor(&self) -> Box<Self> {
        Box::new(Self {
            table: self.table.clone(),
            limit: 1000,
            sort: self.sort.clone(),
            filters: self.filters.clone(),
            ..Self::default()
        })
    }
    pub fn select(&self, e: Engine, o: &Object, all: bool) -> String {
        let mut query = format!("SELECT * FROM {}", o.path(e));
        let keys = self.keys();
        let mut order = self.sort.clone();
        for &i in &keys {
            if !order.iter().any(|x| x.0 == i) {
                order.push((i, false));
            }
        }
        let col = |i: usize| e.ident(&self.table.columns[i].name);
        let mut filters = self
            .filters
            .iter()
            .map(|f| f.expr(e, &self.table))
            .collect::<Vec<_>>();
        let anchor = self
            .after
            .last()
            .filter(|v| !all && v.iter().all(Option::is_some));
        if let Some(last) = anchor {
            let cols = keys.iter().copied().map(col).collect::<Vec<_>>().join(", ");
            let vals = last
                .iter()
                .flatten()
                .map(|s| sql::literal(e, s))
                .collect::<Vec<_>>()
                .join(", ");
            filters.push(format!("({cols}) > ({vals})"));
        }
        if !filters.is_empty() {
            let _ = write!(query, " WHERE {}", filters.join(" AND "));
        }
        if !order.is_empty() {
            let _ = write!(
                query,
                " ORDER BY {}",
                order
                    .iter()
                    .map(|&(i, desc)| format!("{} {}", col(i), if desc { "DESC" } else { "ASC" }))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
        if !all {
            let _ = write!(
                query,
                " LIMIT {} OFFSET {}",
                self.limit + 1,
                if anchor.is_some() { 0 } else { self.offset }
            );
        }
        query
    }
    fn value(&self, r: usize, c: usize) -> Option<&str> {
        match self.changes.cells.get(&(r, c)) {
            Some(v) => v.as_deref(),
            None => self.data.rows.get(r)?.get(c)?.as_deref(),
        }
    }
    pub(super) fn set(&mut self, r: usize, c: usize, v: Option<String>) {
        if self.data.rows.get(r).and_then(|row| row.get(c)) == Some(&v) {
            self.changes.cells.remove(&(r, c));
        } else {
            self.changes.cells.insert((r, c), v);
        }
    }
    fn begin(&mut self, r: usize, c: usize) {
        if !self.can_edit_cell(r, c) || !self.allow_row(r) {
            return;
        }
        self.selected = Some((r, c));
        self.editing = Some((r, c, self.value(r, c).unwrap_or_default().into()));
        self.focus = true;
    }
    pub fn finish(&mut self) {
        self.memo = None;
        if let Some((r, c)) = self.pasted.take() {
            self.queue_cell(r, c);
        }
        if let Some((r, c, v)) = self.editing.take()
            // An untouched NULL or DEFAULT is not an explicit empty string.
            && self.value(r, c).unwrap_or_default() != v
        {
            self.checkpoint();
            self.set(r, c, Some(v));
            self.queue_cell(r, c);
        }
    }
    pub fn editable(&self) -> bool {
        self.table.editable()
            && !self.data.binary
            && self
                .table
                .columns
                .iter()
                .map(|c| &c.name)
                .eq(&self.data.names)
    }
    pub fn plan(&self, e: Engine, o: &Object) -> Result<Vec<Query>> {
        self.plan_for(e, o, None)
    }
    fn plan_for(&self, e: Engine, o: &Object, only: Option<(usize, usize)>) -> Result<Vec<Query>> {
        if !self.editable() {
            return Err(invalid());
        }
        if o.kind != Kind::Table || (self.table.myisam() && !e.mysql()) {
            return Err(invalid());
        }
        if only.is_none() && self.table.myisam() && self.changes.count(self.data.rows.len()) > 1 {
            return Err(tr!(
                "MyISAM · Save one record at a time",
                "MyISAM · Her kaydı ayrı kaydedin"
            )
            .into());
        }
        let path = o.path(e);
        let mut result = vec![];
        let base = self.data.rows.len();
        let keyed = self.has_key();
        let rows = only.map_or(0..base + self.changes.added, |(row, _)| row..row + 1);
        for r in rows {
            let insert = r >= base;
            let delete = self.changes.deleted.contains(&r);
            if only.is_some() && (delete || insert) {
                return Err(invalid());
            }
            let mut params = vec![];
            let mut cols = vec![];
            let mut args = vec![];
            let mut conditions = vec![];
            if !delete {
                for (&(_, i), v) in self.changes.cells.range((r, 0)..=(r, usize::MAX)) {
                    if only.is_some_and(|(_, col)| col != i) {
                        continue;
                    }
                    let c = &self.table.columns[i];
                    if c.generated || (!c.nullable && v.is_none()) {
                        return Err(format!("#{} · {} · NULL", r + 1, c.name));
                    }
                    if let Some(v) = v
                        && (c.ty.eq_ignore_ascii_case("json") || c.ty.eq_ignore_ascii_case("jsonb"))
                    {
                        serde_json::from_str::<serde_json::Value>(v)
                            .map_err(|ex| format!("#{} · {} · {ex}", r + 1, c.name))?;
                    }
                    if let Some(v) = v {
                        let ty =
                            c.ty.split(['(', ' '])
                                .next()
                                .unwrap_or_default()
                                .to_ascii_lowercase();
                        if (matches!(
                            ty.as_str(),
                            "int"
                                | "integer"
                                | "smallint"
                                | "mediumint"
                                | "tinyint"
                                | "bigint"
                                | "int2"
                                | "int4"
                                | "int8"
                        ) && v.parse::<i128>().is_err())
                            || v.contains('\0')
                        {
                            return Err(format!("#{} · {} · {}", r + 1, c.name, c.ty));
                        }
                    }
                    cols.push(e.ident(&c.name));
                    params.push(v.clone());
                    args.push(e.placeholder(params.len()));
                }
                if !insert && cols.is_empty() {
                    continue;
                }
            }
            let text = if insert {
                if cols.is_empty() {
                    return Err(tr!("Empty row", "Boş satır").into());
                }
                format!(
                    "INSERT INTO {path} ({}) VALUES ({})",
                    cols.join(", "),
                    args.join(", ")
                )
            } else {
                let start = params.len();
                if self.data.rows[r].len() != self.table.columns.len() {
                    return Err(invalid());
                }
                for (i, c) in self.table.columns.iter().enumerate() {
                    // For a keyed update compare only the primary key and the
                    // original values being edited. Unrelated concurrent
                    // changes must neither be overwritten nor cause a conflict.
                    if keyed
                        && !delete
                        && !c.key
                        && (only.is_some_and(|(_, col)| col != i)
                            || !self.changes.cells.contains_key(&(r, i)))
                    {
                        continue;
                    }
                    let name = e.ident(&c.name);
                    let old = &self.data.rows[r][i];
                    if old.is_some() {
                        params.push(old.clone());
                        let arg = e.placeholder(params.len());
                        conditions.push(if e.mysql() {
                            // Compare in the connection encoding even for latin1 columns.
                            format!("BINARY CONVERT({name} USING utf8mb4) = BINARY {arg}")
                        } else if e == Engine::PostgreSQL {
                            format!("CAST({name} AS text) = {arg}")
                        } else {
                            format!("{name} COLLATE BINARY = {arg}")
                        });
                    } else if c.key {
                        return Err(invalid());
                    } else {
                        conditions.push(format!("{name} IS NULL"));
                    }
                }
                let mut clause = conditions.join(" AND ");
                // Materialize at most two matches in the SAME statement. An
                // affected-row check after the write cannot undo MyISAM changes.
                if e.mysql() && !keyed {
                    params.extend_from_within(start..);
                    clause = format!(
                        "({clause}) AND 1 = (SELECT COUNT(*) FROM (SELECT 1 FROM {path} WHERE {clause} LIMIT 2) AS np_matches) LIMIT 1"
                    );
                }
                if delete {
                    format!("DELETE FROM {path} WHERE {clause}")
                } else {
                    let set = cols
                        .iter()
                        .zip(args)
                        .map(|(c, v)| format!("{c} = {v}"))
                        .collect::<Vec<_>>()
                        .join(", ");
                    format!("UPDATE {path} SET {set} WHERE {clause}")
                }
            };
            result.push(Query { text, params });
        }
        Ok(result)
    }
    pub fn preview(&mut self, ui: &mut Ui, e: Engine, o: &Object, live: bool) -> bool {
        let commands = self.plan(e, o);
        let mut yes = false;
        if self.table.myisam() {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                tr!(
                    "MyISAM · Changes cannot be rolled back.",
                    "MyISAM · Kaydedilen değişiklik geri alınamaz."
                ),
            );
        }
        ui.horizontal_wrapped(|ui| {
            ui.strong(format!(
                "{} · {}",
                o.name,
                self.changes.count(self.data.rows.len())
            ));
            let critical = live && !self.changes.deleted.is_empty();
            if critical {
                ui.label(tr!(
                    "Type the table name to delete",
                    "Silmek için tablo adını yazın"
                ));
                ui.text_edit_singleline(&mut self.confirmation);
            }
            if ui
                .add_enabled(
                    (!critical || self.confirmation == o.name)
                        && commands.as_ref().is_ok_and(|q| !q.is_empty()),
                    egui::Button::new(tr!("Apply & commit", "Uygula ve kaydet")),
                )
                .clicked()
            {
                yes = true;
            }
            if ui.button(tr!("Back", "Geri")).clicked() {
                self.review = false;
            }
        });
        if let Err(msg) = &commands {
            ui.colored_label(ui.visuals().error_fg_color, msg);
        }
        let pages = self
            .changes
            .cells
            .len()
            .max(self.changes.deleted.len())
            .max(commands.as_ref().map_or(0, Vec::len))
            .div_ceil(100)
            .max(1);
        self.review_part = self.review_part.min(pages - 1);
        if pages > 1 {
            ui.horizontal(|ui| {
                if ui.button("‹").clicked() {
                    self.review_part = self.review_part.saturating_sub(1);
                }
                ui.label(format!("{} / {}", self.review_part + 1, pages));
                if ui.button("›").clicked() {
                    self.review_part = (self.review_part + 1).min(pages - 1);
                }
            });
        }
        let start = self.review_part * 100;
        egui::ScrollArea::both()
            .id_salt(("db_review", start))
            .show(ui, |ui| {
                for (&(r, c), v) in self.changes.cells.iter().skip(start).take(100) {
                    let old = self
                        .data
                        .rows
                        .get(r)
                        .map_or("DEFAULT", |row| row[c].as_deref().unwrap_or("NULL"));
                    ui.label(format!(
                        "#{} · {}    {old}  →  {}",
                        r + 1,
                        self.table.columns[c].name,
                        v.as_deref().unwrap_or("NULL")
                    ));
                }
                for r in self.changes.deleted.iter().skip(start).take(100) {
                    ui.colored_label(
                        ui.visuals().error_fg_color,
                        format!("− #{}  {:?}", r + 1, self.data.rows[*r]),
                    );
                }
                if let Some(grid) = &self.comparison {
                    ui.strong(tr!("Current server values", "Sunucudaki güncel değerler"));
                    for row in &grid.rows {
                        ui.monospace(format!("{row:?}"));
                    }
                }
                if let Ok(q) = commands {
                    ui.collapsing("SQL", |ui| {
                        for statement in q.into_iter().skip(start).take(100) {
                            ui.monospace(statement.text);
                        }
                    });
                }
            });
        yes
    }
    pub(super) fn has_key(&self) -> bool {
        self.table.columns.iter().any(|c| c.key)
    }
    pub fn conflict_query(&self, e: Engine, o: &Object) -> String {
        let keys = self.keys();
        let mut cond = vec![];
        for (r, row) in self.data.rows.iter().enumerate() {
            if self.changes.deleted.contains(&r)
                || self
                    .changes
                    .cells
                    .range((r, 0)..=(r, usize::MAX))
                    .next()
                    .is_some()
            {
                cond.push(format!(
                    "({})",
                    keys.iter()
                        .map(|&i| format!(
                            "{}={}",
                            e.ident(&self.table.columns[i].name),
                            sql::literal(e, row[i].as_deref().unwrap_or(""))
                        ))
                        .collect::<Vec<_>>()
                        .join(" AND ")
                ));
            }
        }
        format!(
            "SELECT * FROM {} WHERE {}",
            o.path(e),
            if cond.is_empty() {
                "1=0".into()
            } else {
                cond.join(" OR ")
            }
        )
    }
    fn filter_ui(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            let f = &mut self.filter;
            crate::ui_style::controls::Choice::from_id_salt("column")
                .selected_text(&self.table.columns[f.col].name)
                .show_ui(ui, |ui| {
                    for (i, c) in self.table.columns.iter().enumerate() {
                        ui.selectable_value(&mut f.col, i, &c.name);
                    }
                });
            crate::ui_style::controls::Choice::from_id_salt("op")
                .width(54.)
                .selected_text(OPS[f.op])
                .show_ui(ui, |ui| {
                    for (i, op) in OPS.iter().enumerate() {
                        ui.selectable_value(&mut f.op, i, *op);
                    }
                });
            let enter = f.op < 8
                && ui
                    .add(
                        TextEdit::singleline(&mut f.value)
                            .hint_text(tr!("Filter", "Filtrele"))
                            .desired_width(125.),
                    )
                    .lost_focus()
                && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if f.op == 7 {
                ui.add(TextEdit::singleline(&mut f.end).desired_width(98.));
            }
            if enter || ui.button(tr!("Filter", "Filtrele")).clicked() {
                self.filters.push(f.clone());
                self.reset();
            }
            let mut remove = None;
            for (i, f) in self.filters.iter().enumerate() {
                if ui
                    .button(format!(
                        "{} {} {} {} ×",
                        self.table.columns[f.col].name, OPS[f.op], f.value, f.end
                    ))
                    .clicked()
                {
                    remove = Some(i);
                }
            }
            if let Some(i) = remove {
                self.filters.remove(i);
                self.reset();
            }
        });
    }
    fn stage(&mut self, ui: &mut Ui) {
        let Some(input) = &mut self.input else { return };
        ui.strong(format!(
            "{} · {} × {}",
            tr!("Map columns · append", "Sütun eşleştir · sona ekle"),
            input.rows.len(),
            input.names.len()
        ));
        let mut add = false;
        let mut cancel = false;
        ui.horizontal(|ui| {
            add = ui.button(tr!("Stage rows", "Satırları hazırla")).clicked();
            cancel = ui.button(tr!("Cancel", "İptal")).clicked();
        });
        egui::ScrollArea::both().max_height(230.).show(ui, |ui| {
            egui::Grid::new("mapping").show(ui, |ui| {
                for (i, name) in input.names.iter_mut().enumerate() {
                    crate::ui_style::controls::Choice::from_id_salt(i)
                        .selected_text(&*name)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(name, String::new(), "—");
                            for c in self.table.columns.iter().filter(|c| !c.generated) {
                                ui.selectable_value(name, c.name.clone(), &c.name);
                            }
                        });
                }
                ui.end_row();
                for r in input.rows.iter().take(6) {
                    for v in r {
                        ui.label(v.as_deref().unwrap_or("NULL"));
                    }
                    ui.end_row();
                }
            });
        });
        if add {
            if self.table.myisam() && input.rows.len() > 1 {
                self.error = tr!(
                    "MyISAM · Save one record at a time",
                    "MyISAM · Her kaydı ayrı kaydedin"
                )
                .into();
                self.input = None;
                return;
            }
            let mapping = input
                .names
                .iter()
                .map(|s| {
                    self.table
                        .columns
                        .iter()
                        .position(|c| !c.generated && c.name == *s)
                })
                .collect::<Vec<_>>();
            if mapping.iter().flatten().collect::<BTreeSet<_>>().len()
                != mapping.iter().flatten().count()
                || mapping.iter().all(Option::is_none)
                || mapping
                    .iter()
                    .zip(&input.names)
                    .any(|(m, n)| m.is_none() && !n.is_empty())
            {
                self.error = tr!("Check column mapping", "Sütun eşlemesini kontrol edin").into();
                return;
            }
            let rows = std::mem::take(&mut input.rows);
            self.checkpoint();
            for row in rows {
                let r = self.data.rows.len() + self.changes.added;
                self.changes.added += 1;
                for (i, v) in row.into_iter().enumerate() {
                    if let Some(Some(c)) = mapping.get(i) {
                        self.set(r, *c, v);
                    }
                }
            }
            self.review = true;
        }
        if add || cancel {
            self.input = None;
        }
    }
    fn paint_value(
        &mut self,
        ui: &mut Ui,
        interaction: &mut Interaction,
        row: usize,
        c: usize,
        width: f32,
        edit: bool,
    ) {
        let added = row >= self.data.rows.len();
        let del = self.changes.deleted.contains(&row);
        let line = schema::line(ui);
        if !ui.is_rect_visible(egui::Rect::from_min_size(
            ui.next_widget_position(),
            egui::vec2(width, 22.),
        )) {
            ui.allocate_space(egui::vec2(width, 22.));
            return;
        }
        if self.memo.is_none()
            && let Some((r, k, v)) = &mut self.editing
            && (*r, *k) == (row, c)
        {
            let id = interaction.sheet.with(("cell", row, c));
            let focus = std::mem::take(&mut self.focus);
            if focus {
                ui.memory_mut(|m| m.request_focus(id));
            }
            let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 22.), egui::Sense::hover());
            let paint = ui.painter_at(rect);
            paint.rect_filled(rect, 0., ui.visuals().extreme_bg_color);
            let response = ui.place(
                rect,
                TextEdit::singleline(v)
                    .id(id)
                    .frame(false)
                    .margin(egui::vec2(5., 1.))
                    .desired_width(width)
                    .clip_text(true),
            );
            paint.rect_stroke(
                rect,
                0.,
                (1.5, ui.visuals().hyperlink_color),
                egui::StrokeKind::Inside,
            );
            if !focus && response.lost_focus() {
                self.finish();
            }
            return;
        }
        let changed = self.changes.cells.contains_key(&(row, c));
        let value = self.value(row, c);
        let mut txt = RichText::new(value.map_or_else(
            || {
                if added && !changed {
                    "DEFAULT".into()
                } else {
                    "NULL".into()
                }
            },
            |s| {
                s.chars()
                    .take(180)
                    .collect::<String>()
                    .replace(['\n', '\r'], " ")
            },
        ));
        if value.is_none() {
            txt = txt.italics().weak();
        }
        if del {
            txt = txt.strikethrough().color(ui.visuals().error_fg_color);
        } else if added || changed {
            txt = txt
                .color(if added {
                    Color32::from_rgb(25, 157, 111)
                } else {
                    ui.visuals().hyperlink_color
                })
                .strong();
        }
        let (rect, b) = ui.allocate_exact_size(egui::vec2(width, 22.), egui::Sense::click());
        let paint = ui.painter_at(rect);
        let active = self.selected == Some((row, c));
        txt = txt.size(13.);
        if active && self.memo.is_some() {
            self.memo = Some(rect);
        }
        let fill = schema::paper(
            ui,
            active,
            self.selected.is_some_and(|(r, _)| r == row),
            b.hovered(),
        );
        paint.rect_filled(rect, 0., fill);
        paint.hline(rect.x_range(), rect.bottom() - 0.5, line);
        paint.vline(rect.right() - 0.5, rect.y_range(), line);
        if active {
            paint.rect_stroke(
                rect,
                0.,
                egui::Stroke::new(1., ui.visuals().hyperlink_color),
                egui::StrokeKind::Inside,
            );
        }
        let galley = egui::WidgetText::from(txt).into_galley(
            ui,
            Some(egui::TextWrapMode::Truncate),
            width - 10.,
            egui::TextStyle::Body,
        );
        let right = numeric(&self.table.columns[c].ty);
        let x = if right {
            rect.right() - 5. - galley.size().x
        } else {
            rect.left() + 5.
        };
        paint.galley(
            egui::pos2(x, galley.size().y.mul_add(-0.5, rect.center().y)),
            galley,
            ui.visuals().text_color(),
        );
        let eligible = edit && self.can_edit_cell(row, c);
        let choice = eligible && choices::supports(&self.table.columns[c].ty);
        let long = eligible && self.is_memo(c);
        let arrow = egui::Rect::from_min_max(
            egui::pos2(rect.right() - 20., rect.top()),
            rect.right_bottom(),
        );
        if (long || choice) && (active || b.hovered()) {
            paint.rect_filled(arrow.shrink(1.), 1., ui.visuals().hyperlink_color);
            paint.text(
                arrow.center(),
                egui::Align2::CENTER_CENTER,
                "▾",
                egui::FontId::proportional(15.),
                Color32::WHITE,
            );
        }
        if b.clicked() || b.secondary_clicked() {
            self.finish();
            self.selected = Some((row, c));
        }
        let open = eligible
            && ui.is_enabled()
            && (b.double_clicked()
                || ((long || choice)
                    && b.clicked()
                    && b.interact_pointer_pos().is_some_and(|p| arrow.contains(p))));
        if choice && self.choices(&b, row, c, open) {
            return;
        }
        if open {
            if long {
                interaction.expand = Some(rect);
            }
            interaction.next = Some((row, c));
        }
        crate::menu::context_menu(&b, |ui| {
            let v = self.value(row, c).map(str::to_owned);
            crate::menu::popup_style(ui.style_mut());
            use crate::menu::Symbol as S;
            if S::Refresh.key(ui, tr!("Refresh", "Yenile"), "F5", !self.pending()) {
                self.refresh = true;
                ui.close();
            }
            ui.separator();
            if S::Copy.key(ui, tr!("Copy", "Kopyala"), "Ctrl+C", true) {
                ui.ctx()
                    .copy_text(v.clone().unwrap_or_else(|| "NULL".into()));
                ui.close();
            }
            if S::Duplicate.row(ui, tr!("Copy row", "Satırı kopyala")) {
                self.copy_record(ui, row, false);
                ui.close();
            }
            if S::SelectAll.key(
                ui,
                tr!("Copy row with headers", "Satırı başlıklarla kopyala"),
                "Ctrl+Shift+C",
                true,
            ) {
                self.copy_record(ui, row, true);
                ui.close();
            }
            self.record_actions(ui, row, c, edit);
            if edit && S::Add.key(ui, tr!("Append record", "Kayıt ekle"), "Insert", true) {
                self.append();
                ui.close();
            }
            if edit
                && !added
                && ui
                    .button(if del {
                        tr!("Undo deletion", "Silmeyi geri al")
                    } else {
                        tr!("Mark row for deletion", "Satırı silmek için işaretle")
                    })
                    .clicked()
            {
                self.toggle_deleted(row);
                ui.close();
            }
            if edit && self.can_edit_cell(row, c) {
                if crate::menu::Symbol::Edit.key(ui, tr!("Edit", "Düzenle"), "F2", true) {
                    interaction.next = Some((row, c));
                    ui.close();
                }
                if ui
                    .add_enabled(
                        self.table.columns[c].nullable,
                        egui::Button::new("NULL").shortcut_text("Ctrl+0"),
                    )
                    .clicked()
                {
                    self.pick(row, c, None);
                    ui.close();
                }
                let number = numeric(&self.table.columns[c].ty);
                if ui
                    .button(if number {
                        tr!("Set to zero", "Sıfır ata")
                    } else {
                        tr!("Empty text", "Boş metin")
                    })
                    .clicked()
                {
                    self.pick(
                        row,
                        c,
                        Some(if number {
                            "0".to_owned()
                        } else {
                            String::new()
                        }),
                    );
                    ui.close();
                }
                if added && ui.button("DEFAULT").clicked() {
                    self.checkpoint();
                    self.changes.cells.remove(&(row, c));
                    ui.close();
                }
            }
            ui.separator();
            self.layout_menu(ui);
            if !self.pending() {
                self.filter_actions(ui, row, c);
                if let Some((_, s, t, k)) = self
                    .table
                    .links
                    .iter()
                    .find(|l| l.0 == self.table.columns[c].name)
                    && let Some(v) = v
                    && ui
                        .button(tr!("Go to related row", "İlişkili kayda git"))
                        .clicked()
                {
                    self.related = Some((s.clone(), t.clone(), k.clone(), v));
                    ui.close();
                }
            }
        });
    }
    fn draw(&mut self, ui: &mut Ui, edit: bool) {
        if self.cards {
            self.draw_cards(ui, edit);
            return;
        }

        let base = self.data.rows.len();
        let total = base + self.changes.added;
        let cols = self.visible_cols();
        let widths: Vec<_> = cols.iter().map(|&c| self.width(c)).collect();
        let reveal = std::mem::take(&mut self.reveal);
        let gutter = 34.;
        ui.spacing_mut().interact_size.y = 22.;
        let line = schema::line(ui);
        let mut interaction = Interaction::new(ui.id());
        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
        let (heading, _) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 35.), egui::Sense::hover());
        let salt = ui.id().with("data_cells");
        let mut scroll = egui::ScrollArea::both()
            .id_salt(salt)
            .auto_shrink([false, false]);
        if reveal
            && let Some((r, c)) = self.selected
            && let Some(i) = cols.iter().position(|k| *k == c)
        {
            let offset = egui::scroll_area::State::load(ui.ctx(), ui.make_persistent_id(salt))
                .unwrap_or_default()
                .offset;
            let x = gutter + widths[..i].iter().sum::<f32>();
            let y = r as f32 * 22.;
            let view = ui.available_size() - egui::vec2(14., 14.);
            let target = egui::vec2(
                offset.x.min(x).max(x + widths[i] - view.x),
                offset.y.min(y).max(y + 22. - view.y),
            );
            scroll = scroll.scroll_offset(target);
        }
        if std::mem::take(&mut self.scroll_to_end) {
            scroll = scroll
                .vertical_scroll_offset((total + 1) as f32 * (22. + ui.spacing().item_spacing.y));
        }
        let output = scroll.show_rows(ui, 22., total, |ui, range| {
            ui.set_min_width(gutter + widths.iter().sum::<f32>());
            for row in range {
                let index = row + 1;
                ui.horizontal(|ui| {
                    let del = self.changes.deleted.contains(&row);
                    let added = row >= base;
                    let mark = if del {
                        format!("− {index}")
                    } else if added {
                        format!("+ {index}")
                    } else {
                        (self.offset + index).to_string()
                    };
                    let resp = ui.add_sized(
                        [gutter, 22.],
                        egui::Button::new(RichText::new(mark).size(12.)).frame(false),
                    );
                    let bounds = resp.rect;
                    ui.painter()
                        .vline(bounds.right() - 0.5, bounds.y_range(), line);
                    ui.painter()
                        .hline(bounds.x_range(), bounds.bottom() - 0.5, line);
                    if resp.clicked()
                        && let Some(&first) = cols.first()
                    {
                        self.finish();
                        self.selected = Some((row, first));
                    }
                    for (&c, &width) in cols.iter().zip(&widths) {
                        self.paint_value(ui, &mut interaction, row, c, width, edit);
                    }
                });
            }
        });
        let mut head = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("data_headers")
                .max_rect(heading.translate(egui::vec2(-output.state.offset.x, 0.)))
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        head.shrink_clip_rect(heading);
        let ui = &mut head;
        ui.add_sized([gutter, 35.], egui::Label::new("#"));
        for (&c, &width) in cols.iter().zip(&widths) {
            let col = &self.table.columns[c];
            let arrow = self
                .sort
                .iter()
                .find(|s| s.0 == c)
                .map_or("", |s| if s.1 { " ↓" } else { " ↑" });
            let filtered = self.filters.iter().any(|f| f.col == c);
            let label = format!(
                "{}{}{arrow}",
                if filtered {
                    "● "
                } else if col.key {
                    "◆ "
                } else {
                    ""
                },
                col.name
            );
            let (rect, b) = ui.allocate_exact_size(egui::vec2(width, 35.), egui::Sense::click());
            let painter = ui.painter_at(rect);
            painter.rect_filled(
                rect,
                0.,
                if b.hovered() {
                    ui.visuals().widgets.hovered.bg_fill
                } else {
                    ui.visuals().panel_fill
                },
            );
            painter.text(
                rect.left_top() + egui::vec2(5., 2.),
                egui::Align2::LEFT_TOP,
                label,
                egui::FontId::proportional(13.),
                ui.visuals().strong_text_color(),
            );
            painter.text(
                rect.left_bottom() + egui::vec2(5., -2.),
                egui::Align2::LEFT_BOTTOM,
                &col.ty,
                egui::FontId::proportional(11.),
                ui.visuals().weak_text_color(),
            );
            painter.vline(rect.right() - 0.5, rect.y_range(), line);
            painter.hline(rect.x_range(), rect.bottom() - 0.5, line);
            let handle = ui
                .interact(
                    egui::Rect::from_center_size(
                        rect.right_center(),
                        egui::vec2(7., rect.height()),
                    ),
                    ui.id().with(("size", c)),
                    egui::Sense::click_and_drag(),
                )
                .on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
            if handle.dragged() {
                self.widths
                    .insert(c, (width + handle.drag_delta().x).clamp(64., 900.));
            }
            if handle.double_clicked() {
                self.widths.remove(&c);
            }
            painter.hline(rect.x_range(), rect.bottom() - 0.5, line);
            let b = b.on_hover_text(format!("{} · {} · Shift", col.name, col.ty));
            if b.clicked() && !handle.hovered() && !self.pending() {
                let old = self.sort.iter().find(|s| s.0 == c).copied();
                if !ui.input(|i| i.modifiers.shift) {
                    self.sort.clear();
                }
                self.sort.retain(|s| s.0 != c);
                if !old.is_some_and(|s| s.1) {
                    self.sort.push((c, old.is_some()));
                }
                self.reset();
            }
            crate::menu::context_menu(&b, |ui| self.header_actions(ui, c));
        }
        self.complete_interaction(ui, &interaction);
    }
    fn complete_interaction(&mut self, ui: &Ui, interaction: &Interaction) {
        if let Some((r, c)) = interaction.next {
            self.finish();
            self.begin(r, c);
            if self.editing.is_some() {
                self.memo = interaction.expand;
            }
        }
        self.show_memo(ui);
    }
    fn columns_grid(
        &mut self,
        ui: &mut Ui,
        e: Engine,
        mut draft: Option<&mut Design>,
        writable: bool,
    ) {
        use designer::Cell;
        let edit = draft.as_ref().and_then(|d| d.cell);
        let open = edit.is_some();
        let add = edit == Some(Cell::Add);
        let before = draft.as_ref().and_then(|d| d.insert_position());
        let len = self.table.columns.len();
        let can_start = writable && !open;
        if can_start
            && self.column.is_some()
            && !ui.ctx().wants_keyboard_input()
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F2))
        {
            self.column_action = Some(1);
        }
        let my = e.mysql();
        let can_key = e != Engine::SQLite && !self.table.columns.iter().any(|c| c.key);
        let fixed = if my { 629. } else { 557. };
        let fill = (ui.available_width() - fixed - 1.).max(150.);
        let widths = [
            29.,
            143.,
            147.,
            72.,
            53.,
            68.,
            if my { 117. } else { 117. + fill },
            fill,
        ];
        let labels = [
            "PK",
            tr!("Name", "Ad"),
            tr!("Data type", "Veri tipi"),
            "Unsigned",
            "Auto",
            "Not Null",
            tr!("Default", "Varsayılan"),
            "Collation",
        ];
        let line = schema::line(ui);
        let ink = ui.visuals().text_color();
        let accent = ui.visuals().hyperlink_color;
        let font = egui::FontId::proportional(13.);
        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
        ui.spacing_mut().interact_size.y = 22.;
        let jump = self.schema.jump.take();
        let mut row = |ui: &mut Ui, index: Option<usize>, cells: [&str; 8]| {
            let top = ui.next_widget_position().y;
            let reveal = self.focus_cell
                && if add {
                    index == Some(len)
                } else {
                    index == self.column
                };
            let height = if index.is_some() { 22. } else { 24. };
            let hover = ui.rect_contains_pointer(egui::Rect::from_min_size(
                ui.next_widget_position(),
                egui::vec2(ui.available_width(), height),
            ));
            let row_rect = egui::Rect::from_min_size(
                ui.next_widget_position(),
                egui::vec2(ui.available_width(), height),
            );

            if jump.is_some() && index == jump {
                ui.scroll_to_rect(row_rect, Some(egui::Align::Center));
            }
            if !reveal && !ui.is_rect_visible(row_rect) {
                ui.add_space(height);
                return;
            }
            ui.push_id(index, |ui| {
                ui.horizontal(|ui| {
                    for (i, (&width, text)) in widths.iter().zip(cells).enumerate() {
                        if !my && (i == 3 || i == 7) {
                            continue;
                        }
                        let (rect, resp) = ui.allocate_exact_size(
                            egui::vec2(width, height),
                            if open {
                                egui::Sense::hover()
                            } else {
                                egui::Sense::click()
                            },
                        );
                        let paint = ui.painter_at(rect);
                        let fill = index.map_or_else(
                            || ui.visuals().panel_fill.lerp_to_gamma(accent, 0.045),
                            |idx| schema::paper(ui, false, self.column == Some(idx), hover),
                        );
                        paint.rect_filled(rect, 0., fill);
                        paint.hline(rect.x_range(), rect.bottom() - 0.5, line);
                        paint.vline(rect.right() - 0.5, rect.y_range(), line);
                        if i == 0 && index.is_some() && self.column == index {
                            paint.vline(
                                rect.left() + 1.5,
                                top + 2.0..=rect.bottom() - 2.,
                                (3., accent),
                            );
                        }
                        if let Some(idx) = index {
                            if edit == Some(Cell::Drop(idx)) {
                                paint.rect_filled(
                                    rect,
                                    0.,
                                    ui.visuals().error_fg_color.gamma_multiply(0.15),
                                );
                                paint.hline(
                                    rect.x_range(),
                                    rect.center().y,
                                    (1., ui.visuals().error_fg_color),
                                );
                            }
                            if reveal
                                && !ui.clip_rect().contains_rect(rect.shrink(1.))
                                && draft.as_ref().is_some_and(|d| match d.cell {
                                    Some(Cell::Rename(_) | Cell::Add) => i == 1,
                                    Some(Cell::Type(_)) => i == 2,
                                    Some(Cell::Default(_)) => i == 6,
                                    _ => false,
                                })
                            {
                                ui.scroll_to_rect(rect, None);
                            }
                            if let Some(d) = draft.as_deref_mut()
                                && d.column_cell(ui, rect, idx, i, cells[1], &mut self.focus_cell)
                            {
                                continue;
                            }
                            if idx == len {
                                continue;
                            }
                        }
                        let flag = matches!(i, 0 | 3 | 4 | 5);
                        let font = if index.is_none() && crate::ui_style::has_bold_family(ui) {
                            egui::FontId::new(13., crate::ui_style::bold_family())
                        } else {
                            font.clone()
                        };
                        if index.is_none() && i == 0 {
                            super::glyph::Glyph::Key.draw(&paint, rect.center(), ink);
                            resp.on_hover_text(tr!("Primary key", "Birincil anahtar"));
                            continue;
                        }
                        if index.is_some() && flag {
                            let check =
                                egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(12.));
                            paint.rect_filled(check, 0., ui.visuals().extreme_bg_color);
                            paint.rect_stroke(check, 1., line, egui::StrokeKind::Inside);
                            let flipped = index.is_some_and(|n| edit == Some(Cell::Flag(n, i)));
                            if flipped {
                                paint.rect_stroke(
                                    rect,
                                    0.,
                                    (1.5, accent),
                                    egui::StrokeKind::Inside,
                                );
                            }
                            if (text == "1") != flipped {
                                paint.text(
                                    rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    "✓",
                                    font.clone(),
                                    accent,
                                );
                            }
                        } else {
                            let align = if flag {
                                egui::Align2::CENTER_CENTER
                            } else {
                                egui::Align2::LEFT_CENTER
                            };
                            let pos = if flag {
                                rect.center()
                            } else {
                                rect.left_center() + egui::vec2(6., 0.)
                            };
                            paint.text(
                                pos,
                                align,
                                text,
                                font.clone(),
                                if i == 2 && index.is_some() && resp.hovered() {
                                    accent
                                } else {
                                    ink
                                },
                            );
                        }
                        if let Some(idx) = index {
                            let picker =
                                can_start && i == 2 && e != Engine::SQLite && resp.hovered();
                            if picker {
                                let pos = rect.right_center() - egui::vec2(10., 0.);
                                let button =
                                    egui::Rect::from_center_size(pos, egui::vec2(18., height - 2.));
                                paint.rect_filled(button, 0., accent);
                                paint.text(
                                    pos,
                                    egui::Align2::CENTER_CENTER,
                                    "▾",
                                    egui::FontId::proportional(14.),
                                    Color32::WHITE,
                                );
                                if resp.clicked()
                                    && resp
                                        .interact_pointer_pos()
                                        .is_some_and(|p| button.contains(p))
                                {
                                    self.column_action = Some(i);
                                }
                            }
                            if !open {
                                if resp.secondary_clicked() {
                                    self.column = index;
                                }
                                crate::menu::context_menu(&resp, |ui| {
                                    self.schema
                                        .column_menu(ui, e, idx, len, cells[1], can_start);
                                });
                            }
                            if resp.clicked() && !open {
                                self.column = index;
                                if can_start
                                    && ((i == 0 && can_key)
                                        || (i == 5 && e != Engine::SQLite)
                                        || (my && matches!(i, 3 | 4)))
                                {
                                    self.column_action = Some(i);
                                }
                            }
                            if can_start
                                && resp.double_clicked()
                                && (i == 1 || (matches!(i, 2 | 6) && e != Engine::SQLite))
                            {
                                self.column = Some(idx);
                                self.column_action = Some(i);
                            }
                            if !flag {
                                resp.on_hover_text(text);
                            } else if i == 0 && can_key {
                                resp.on_hover_text(tr!("Set primary key", "Birincil anahtar yap"));
                            }
                        }
                    }
                })
            });
        };
        row(ui, None, labels);
        let bit = |b| if b { "1" } else { "0" };
        for (i, c) in self.table.columns.iter().enumerate() {
            if before == Some(i) {
                row(ui, Some(len), [""; 8]);
            }
            row(
                ui,
                Some(i),
                [
                    bit(c.key),
                    &c.name,
                    &c.ty,
                    bit(c.ty.to_ascii_lowercase().contains("unsigned")),
                    bit(c.auto),
                    bit(!c.nullable),
                    c.default.as_deref().unwrap_or("NULL"),
                    &c.collation,
                ],
            );
        }
        if add && before.is_none() {
            row(ui, Some(len), [""; 8]);
        }
    }

    pub fn structure(
        &mut self,
        ui: &mut Ui,
        profile: &Profile,
        o: &Object,
        compare: &mut Option<(String, Table)>,
        draft: Option<&mut Design>,
    ) {
        let e = profile.engine;
        let writable =
            !profile.readonly && o.kind == Kind::Table && !self.pending() && ui.is_enabled();
        self.inspector(ui, o);
        egui::ScrollArea::both()
            .id_salt(("object_grid", self.view))
            .show(ui, |ui| match self.view {
                1 => {
                    self.columns_grid(ui, e, draft, writable);
                    if let Some((name, other)) = compare {
                        ui.separator();
                        ui.strong(format!("{name} → {} / {}", profile.name, o.path(e)));
                        for a in &other.columns {
                            if let Some(b) = self.table.columns.iter().find(|b| b.name == a.name) {
                                if a != b {
                                    ui.monospace(format!("~ {a:?}\n   {b:?}"));
                                }
                            } else {
                                ui.monospace(format!("− {a:?}"));
                            }
                        }
                        for b in &self.table.columns {
                            if !other.columns.iter().any(|a| a.name == b.name) {
                                ui.monospace(format!("+ {b:?}"));
                            }
                        }
                        for idx in &other.indexes {
                            if !self.table.indexes.contains(idx) {
                                ui.monospace(format!("− {idx}"));
                            }
                        }
                        for idx in &self.table.indexes {
                            if !other.indexes.contains(idx) {
                                ui.monospace(format!("+ {idx}"));
                            }
                        }
                    }
                }
                2 => self.constraints_grid(ui),
                4 => self.index_grid(ui, draft, writable),
                5 => self.options_grid(ui, o),
                6 | 7 => self.details_grid(ui),
                _ => {
                    if ui.button(tr!("Open in SQL", "SQL sekmesinde aç")).clicked() {
                        self.template = Some(self.table.ddl.clone());
                    }
                    ui.monospace(&self.table.ddl);
                }
            });
    }
}

fn numeric(ty: &str) -> bool {
    let kind = ty.split([' ', '(']).next().unwrap_or("");
    [
        "int",
        "integer",
        "tinyint",
        "mediumint",
        "smallint",
        "bigint",
        "float",
        "double",
        "real",
        "decimal",
        "numeric",
        "money",
    ]
    .iter()
    .any(|k| kind.eq_ignore_ascii_case(k))
}
// Only suggest a reversible reinterpretation. Never mutate query results or edit buffers.
fn repair_preview(s: &str) -> Option<String> {
    if s.len() > 16384 || !s.contains(['ý', 'þ', 'ð', 'Ý', 'Þ', 'Ð', 'Ã', 'Ä', 'Å', 'Â', 'â'])
    {
        return None;
    }
    let (bytes, _, bad) = encoding_rs::WINDOWS_1252.encode(s);
    if bad {
        return None;
    }
    if let Ok(text) = std::str::from_utf8(&bytes)
        && text != s
    {
        return Some(text.into());
    }
    if s.contains(['ý', 'þ', 'ð', 'Ý', 'Þ', 'Ð']) {
        let text = encoding_rs::WINDOWS_1254
            .decode_without_bom_handling_and_without_replacement(&bytes)?;
        if text != s {
            return Some(text.into_owned());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legacy_preview_keeps_original_text() {
        for (s, target) in [
            ("Konuþma", "Konuşma"),
            ("Isýtýcý", "Isıtıcı"),
            ("Ä°zmir", "İzmir"),
            ("TÃ¼rkÃ§e", "Türkçe"),
        ] {
            assert_eq!(repair_preview(s).as_deref(), Some(target));
        }
        for s in ["İğne 🧿", "Iıiİ ÇöşÜĞ", "e\\u{301}", "你好", ""] {
            assert!(repair_preview(s).is_none());
        }
    }
}
