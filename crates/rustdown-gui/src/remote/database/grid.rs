use super::*;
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
#[derive(Default)]
pub struct Browser {
    pub table: Table,
    pub data: Arc<Grid>,
    pub view: usize,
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
    selected: Option<(usize, usize)>,
    editing: Option<(usize, usize, String)>,
    focus: bool,
    scroll_to_end: bool,
    pub review: bool,
    review_part: usize,
    pub confirmation: String,
    pub reload: bool,
    pub input: Option<Grid>,
    pub error: String,
    pub related: Option<(String, String, String, String)>,
    pub template: Option<String>,
    pub comparison: Option<Arc<Grid>>,
    zoom: f32,
}
impl Browser {
    pub const fn selected_reset(&mut self) {
        self.selected = None;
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
        self.order = (0..t.columns.len()).collect();
        self.limit = 200;
        self.zoom = 1.;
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
            || self.editing.is_some()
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
        if self.editing.is_some() {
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
        if self.table.columns[c].generated || self.changes.deleted.contains(&r) {
            return;
        }
        self.editing = Some((r, c, self.value(r, c).unwrap_or_default().into()));
        self.focus = true;
    }
    pub fn finish(&mut self) {
        if let Some((r, c, v)) = self.editing.take()
            // An untouched NULL or DEFAULT is not an explicit empty string.
            && self.value(r, c).unwrap_or_default() != v
        {
            self.checkpoint();
            self.set(r, c, Some(v));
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
        if !self.editable() {
            return Err(invalid());
        }
        let path = o.path(e);
        let mut result = vec![];
        let base = self.data.rows.len();
        for r in 0..base + self.changes.added {
            let insert = r >= base;
            let delete = self.changes.deleted.contains(&r);
            let mut params = vec![];
            let mut cols = vec![];
            let mut args = vec![];
            let mut conditions = vec![];
            if !delete {
                for (&(_, i), v) in self.changes.cells.range((r, 0)..=(r, usize::MAX)) {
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
                for (i, c) in self.table.columns.iter().enumerate() {
                    let name = e.ident(&c.name);
                    let old = &self.data.rows[r][i];
                    if old.is_some() {
                        params.push(old.clone());
                        let arg = e.placeholder(params.len());
                        conditions.push(if e.mysql() {
                            format!("BINARY {name} = BINARY {arg}")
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
                let clause = conditions.join(" AND ");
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
                    for statement in q.into_iter().skip(start).take(100) {
                        ui.monospace(statement.text);
                    }
                }
            });
        yes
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
            egui::ComboBox::from_id_salt("column")
                .selected_text(&self.table.columns[f.col].name)
                .show_ui(ui, |ui| {
                    for (i, c) in self.table.columns.iter().enumerate() {
                        ui.selectable_value(&mut f.col, i, &c.name);
                    }
                });
            egui::ComboBox::from_id_salt("op")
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
            ui.menu_button(tr!("Columns", "Sütunlar"), |ui| {
                for (i, c) in self.table.columns.iter().enumerate() {
                    let mut on = !self.hidden.contains(&i);
                    if ui.checkbox(&mut on, &c.name).changed() {
                        if on {
                            self.hidden.remove(&i);
                        } else {
                            self.hidden.insert(i);
                        }
                    }
                }
            });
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
                    egui::ComboBox::from_id_salt(i)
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
    pub fn show(&mut self, ui: &mut Ui, write: bool) {
        if !self.error.is_empty() {
            ui.colored_label(ui.visuals().error_fg_color, &self.error);
        }
        if self.input.is_some() {
            self.stage(ui);
            return;
        }
        let edit = write && self.editable() && ui.is_enabled();
        let base = self.data.rows.len();
        let count = self.changes.count(base);
        ui.add_enabled_ui(!self.pending(), |ui| self.filter_ui(ui));
        ui.horizontal_wrapped(|ui|{
if edit{
if ui.button(tr!("＋ Row","＋ Satır")).clicked(){self.finish();
self.checkpoint();
self.changes.added+=1;
self.selected=Some((base+self.changes.added-1,0));
self.scroll_to_end=true;
}
if ui.button("↶").on_hover_text("Ctrl+Z").clicked(){self.undo(false)}
if ui.button("↷").on_hover_text("Ctrl+Y").clicked(){self.undo(true)}
if count>0{
if ui.button(format!("{} · {}  Ctrl+S",count,tr!("Review","İncele"))).clicked(){self.finish();
self.review=true;
}
if ui.button(tr!("Discard","Vazgeç")).clicked(){self.clear();}
}
}else{ui.weak(tr!("Read only · editing needs a writable transactional table, primary key and complete values","Salt okunur · düzenlemek için yazılabilir tablo, işlem desteği, tam değerler ve birincil anahtar gerekir"));
}
ui.add_enabled_ui(!self.pending(),|ui|{ui.horizontal(|ui|{
if ui.add_enabled(self.offset>0,egui::Button::new("‹")).clicked(){self.page(false);}
ui.label(format!("{}–{}",self.offset+usize::from(base>0),self.offset+base));
if ui.add_enabled(self.data.truncated&&base>0,egui::Button::new("›")).clicked(){self.page(true);
}
egui::ComboBox::from_id_salt("page_size").width(62.).selected_text(self.limit.to_string()).show_ui(ui,|ui|{for n in [50,200,500,1000]{if ui.selectable_value(&mut self.limit,n,n.to_string()).changed(){self.reset();
}}});
if self.keys().is_empty(){ui.weak(tr!("Unstable order","Sıra değişebilir"));}
});});
});
        if edit
            && !ui.ctx().wants_keyboard_input()
            && let Some((r, c)) = self.selected
        {
            if ui.input(|i| i.key_pressed(egui::Key::F2)) {
                self.begin(r, c);
            }
            if let Some(text) = ui.input(|i| {
                i.events.iter().find_map(|event| {
                    if let egui::Event::Paste(s) = event {
                        Some(s.clone())
                    } else {
                        None
                    }
                })
            }) {
                if text.contains(['\t', '\n']) {
                    let mut grid = Grid::default();
                    for line in text.lines() {
                        grid.push(line.split('\t').map(|s| Some(s.into())).collect(), 5000);
                    }
                    let len = grid.rows.iter().map(Vec::len).max().unwrap_or_default();
                    if grid.truncated || len > 512 {
                        self.error = "5000 × 512".into();
                    } else {
                        grid.names = (c..c + len)
                            .map(|i| {
                                self.table
                                    .columns
                                    .get(i)
                                    .map(|c| c.name.clone())
                                    .unwrap_or_default()
                            })
                            .collect();
                        self.input = Some(grid);
                    }
                } else if !self.table.columns[c].generated {
                    self.checkpoint();
                    self.set(r, c, Some(text));
                }
            }
        }
        self.draw(ui, edit);
    }
    fn draw(&mut self, ui: &mut Ui, edit: bool) {
        let base = self.data.rows.len();
        let total = base + self.changes.added;
        let cols = self
            .order
            .iter()
            .filter(|i| !self.hidden.contains(i))
            .copied()
            .collect::<Vec<_>>();
        let mut next = None;
        let mut scroll = egui::ScrollArea::both().auto_shrink([false, false]);
        if std::mem::take(&mut self.scroll_to_end) {
            scroll = scroll
                .vertical_scroll_offset((total + 1) as f32 * (24. + ui.spacing().item_spacing.y));
        }
        scroll.show_rows(ui, 24., total + 1, |ui, range| {
            for index in range {
                ui.horizontal(|ui| {
                    let row = index.saturating_sub(1);
                    let del = self.changes.deleted.contains(&row);
                    let added = row >= base;
                    let mark = if index == 0 {
                        "#".into()
                    } else if del {
                        format!("− {index}")
                    } else if added {
                        format!("+ {index}")
                    } else {
                        (self.offset + index).to_string()
                    };
                    let resp = ui.add_sized([58., 24.], egui::Button::new(mark).frame(false));
                    if edit
                        && index > 0
                        && !added
                        && resp
                            .on_hover_text(tr!("Toggle delete", "Silme işaretini değiştir"))
                            .clicked()
                    {
                        self.checkpoint();
                        if !self.changes.deleted.remove(&row) {
                            self.changes.deleted.insert(row);
                        }
                    }
                    for &c in &cols {
                        let width = *self.widths.get(&c).unwrap_or(&145.);
                        if !ui.is_rect_visible(egui::Rect::from_min_size(
                            ui.next_widget_position(),
                            egui::vec2(width, 24.),
                        )) {
                            ui.allocate_space(egui::vec2(width, 24.));
                            continue;
                        }
                        if index == 0 {
                            let col = &self.table.columns[c];
                            let arrow = self
                                .sort
                                .iter()
                                .find(|s| s.0 == c)
                                .map_or("", |s| if s.1 { " ↓" } else { " ↑" });
                            let label =
                                format!("{}{}{arrow}", if col.key { "◆ " } else { "" }, col.name);
                            let b = ui
                                .add_sized(
                                    [width, 24.],
                                    egui::Button::new(RichText::new(label).strong()).truncate(),
                                )
                                .on_hover_text(format!("{} · {} · Shift", col.name, col.ty));
                            if b.clicked() && !self.pending() {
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
                            b.context_menu(|ui| {
                                ui.add(
                                    egui::DragValue::new(self.widths.entry(c).or_insert(width))
                                        .range(64.0..=900.0),
                                );
                                if ui.button(tr!("Move to front", "Başa taşı")).clicked() {
                                    self.order.retain(|i| *i != c);
                                    self.order.insert(0, c);
                                    ui.close();
                                }
                                if ui.button(tr!("Hide", "Gizle")).clicked() {
                                    self.hidden.insert(c);
                                    ui.close();
                                }
                            });
                            continue;
                        }
                        if let Some((r, k, v)) = &mut self.editing
                            && (*r, *k) == (row, c)
                        {
                            let response = ui.add_sized([width, 24.], TextEdit::singleline(v));
                            if std::mem::take(&mut self.focus) {
                                response.request_focus();
                            } else if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                self.editing = None;
                            } else if response.lost_focus()
                                || ui.input(|i| {
                                    i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Tab)
                                })
                            {
                                if ui.input(|i| i.key_pressed(egui::Key::Tab)) {
                                    let pos = cols.iter().position(|k| *k == c).unwrap_or(0);
                                    next = Some((
                                        row,
                                        cols[(pos
                                            + if ui.input(|i| i.modifiers.shift) {
                                                cols.len() - 1
                                            } else {
                                                1
                                            })
                                            % cols.len()],
                                    ));
                                }
                                self.finish();
                            }
                            continue;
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
                        let b = ui.add_sized(
                            [width, 24.],
                            egui::Button::new(txt)
                                .frame(false)
                                .selected(self.selected == Some((row, c)))
                                .truncate(),
                        );
                        if b.clicked() {
                            self.selected = Some((row, c));
                        }
                        if b.double_clicked() && edit {
                            next = Some((row, c));
                        }
                        b.context_menu(|ui| {
                            let v = self.value(row, c).map(str::to_owned);
                            if ui.button(tr!("Copy", "Kopyala")).clicked() {
                                ui.ctx()
                                    .copy_text(v.clone().unwrap_or_else(|| "NULL".into()));
                                ui.close();
                            }
                            if ui.button(tr!("Copy row", "Satırı kopyala")).clicked() {
                                ui.ctx().copy_text(
                                    (0..self.data.names.len())
                                        .map(|i| self.value(row, i).unwrap_or("NULL"))
                                        .collect::<Vec<_>>()
                                        .join("\t"),
                                );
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
                                self.checkpoint();
                                if del {
                                    self.changes.deleted.remove(&row);
                                } else {
                                    self.changes.deleted.insert(row);
                                }
                                ui.close();
                            }
                            if edit && !self.table.columns[c].generated && !del {
                                if ui.button(tr!("Edit   F2", "Düzenle   F2")).clicked() {
                                    next = Some((row, c));
                                    ui.close();
                                }
                                if ui.button("NULL").clicked() {
                                    self.checkpoint();
                                    self.set(row, c, None);
                                    ui.close();
                                }
                                if ui.button(tr!("Empty text", "Boş metin")).clicked() {
                                    self.checkpoint();
                                    self.set(row, c, Some(String::new()));
                                    ui.close();
                                }
                                if added && ui.button("DEFAULT").clicked() {
                                    self.checkpoint();
                                    self.changes.cells.remove(&(row, c));
                                    ui.close();
                                }
                            }
                            if !self.pending() {
                                for (i, label) in [
                                    tr!("Filter by value", "Bu değere göre filtrele"),
                                    tr!("Exclude value", "Değeri hariç tut"),
                                ]
                                .iter()
                                .enumerate()
                                {
                                    if ui.button(*label).clicked() {
                                        self.filters.push(Filter {
                                            col: c,
                                            op: i + if v.is_none() { 8 } else { 0 },
                                            value: v.clone().unwrap_or_default(),
                                            end: String::new(),
                                        });
                                        self.reset();
                                        ui.close();
                                    }
                                }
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
                });
            }
        });
        if let Some((r, c)) = next {
            self.finish();
            self.begin(r, c);
        }
    }
    pub fn structure(
        &mut self,
        ui: &mut Ui,
        e: Engine,
        o: &Object,
        compare: &mut Option<(String, Table)>,
        title: &str,
    ) {
        ui.horizontal_wrapped(|ui| {
            for (key, code) in sql::substitutions(e, o, &self.table) {
                if ui.button(key).clicked() {
                    self.template = Some(code);
                }
            }
            if ui
                .button(tr!("Pin for comparison", "Karşılaştırmak için sabitle"))
                .clicked()
            {
                *compare = Some((title.into(), self.table.clone()));
            }
        });
        egui::ScrollArea::both().show(ui, |ui| match self.view {
            1 => {
                ui.strong(title);
                egui::Grid::new("schema").striped(true).show(ui, |ui| {
                    for c in &self.table.columns {
                        ui.label(if c.key { "◆" } else { "" });
                        ui.strong(&c.name);
                        ui.monospace(&c.ty);
                        ui.label(if c.nullable { "NULL" } else { "NOT NULL" });
                        ui.label(c.default.as_deref().unwrap_or(""));
                        if c.generated {
                            ui.weak("GENERATED");
                        }
                        ui.end_row();
                    }
                });
                for idx in &self.table.indexes {
                    ui.monospace(idx);
                }
                if let Some((name, other)) = compare {
                    ui.separator();
                    ui.strong(format!("{name} → {title}"));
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
            2 => {
                ui.add(egui::Slider::new(&mut self.zoom, 0.7..=2.0).suffix("×"));
                for (a, s, t, b) in &self.table.links {
                    ui.horizontal(|ui| {
                        for label in [
                            format!("{}.{}", o.name, a),
                            "────→".into(),
                            format!("{s}.{t}.{b}"),
                        ] {
                            ui.group(|ui| {
                                ui.label(RichText::new(label).size(15. * self.zoom));
                            });
                        }
                    });
                }
                if self.table.links.is_empty() {
                    ui.weak(tr!(
                        "No outgoing foreign keys",
                        "Dışa giden yabancı anahtar yok"
                    ));
                }
            }
            _ => {
                if ui.button(tr!("Open in SQL", "SQL sekmesinde aç")).clicked() {
                    self.template = Some(self.table.ddl.clone());
                }
                ui.monospace(&self.table.ddl);
            }
        });
    }
}
