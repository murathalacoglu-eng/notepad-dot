//! Draft DDL only. All scripts go through the console's explicit execution gate.
use super::*;
use crate::ui_style::controls::Controls as _;
mod cells;
mod layout;
pub(super) use cells::Cell;
pub(super) mod selectors;
pub(super) use selectors::Options;
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Task {
    Table,
    Database,
    Schema,
    View,
    Column,
    Index,
    Key,
    Convert,
    Manage,
    Code,
    Users,
    Monitor,
    Check,
}

#[cfg(test)]
pub(super) fn test_table(p: &Profile, name: &str) -> Result<String> {
    let mut d = Design::new(p.clone(), None);
    d.cols[0].auto = true;
    d.cols.push(Draft {
        name: "title".into(),
        ty: if p.engine.mysql() {
            "VARCHAR(120)"
        } else {
            "TEXT"
        }
        .into(),
        unique: true,
        ..Draft::default()
    });
    d.change(1, Change::Copy);
    assert_eq!(d.cols[2].name, "title_2");
    d.change(2, Change::Up);
    assert_eq!(d.cols[1].name, "title_2");
    d.change(1, Change::Down);
    d.cols[2].name = "title".into();
    assert!(d.fields().is_err());
    d.change(2, Change::Remove);
    Ok(format!(
        "CREATE TABLE {} ({})",
        p.engine.ident(name),
        d.fields()?
    ))
}
impl Task {
    fn title(self) -> &'static str {
        match self {
            Self::Table => tr!("New table", "Yeni tablo"),
            Self::Database => tr!("Database", "Veritabanı"),
            Self::Schema => tr!("Schema", "Şema"),
            Self::View => tr!("View", "Görünüm"),
            Self::Column => tr!("Column", "Sütun"),
            Self::Index => tr!("Index", "İndeks"),
            Self::Key => tr!("Constraint", "Kısıt"),
            Self::Convert => tr!("Conversion", "Dönüşüm"),
            Self::Manage => tr!("Object", "Nesne"),
            Self::Code => tr!("Routine / Trigger", "Rutin / Tetikleyici"),
            Self::Users => tr!("Accounts & grants", "Hesap ve yetki"),
            Self::Monitor => tr!("Server", "Sunucu"),
            Self::Check => tr!("Integrity", "Bütünlük"),
        }
    }
}
#[derive(Default, Clone)]
struct Draft {
    name: String,
    ty: String,
    key: bool,
    nullable: bool,
    default: String,
    auto: bool,
    unique: bool,
    unsigned: bool,
    indexed: bool,
    collation: String,
}
impl Draft {
    fn auto_type(&self, e: Engine) -> bool {
        let ty = self.ty.trim().to_ascii_uppercase();
        match e {
            Engine::SQLite => ty == "INTEGER",
            Engine::PostgreSQL => matches!(ty.as_str(), "SMALLINT" | "INTEGER" | "BIGINT" | "INT"),
            _ => matches!(
                ty.as_str(),
                "SMALLINT" | "INT" | "INTEGER" | "TINYINT" | "MEDIUMINT" | "BIGINT"
            ),
        }
    }
}
#[derive(Clone, Copy)]
enum Change {
    Up,
    Down,
    Copy,
    Remove,
}
pub struct Design {
    pub(super) p: Profile,
    o: Option<Object>,
    pub(super) task: Task,
    embedded: bool,
    pub(super) cell: Option<Cell>,
    input: Inputs,
    drafts: HashMap<Task, Inputs>,
    missing: Option<&'static str>,
    cols: Vec<Draft>,
    opts: Box<Options>,
    loading: Option<Worker>,
    fetched: bool,
    warning: String,
}
struct Inputs {
    name: String,
    other: String,
    scope: String,
    mode: usize,
    body: String,
    charset: String,
    collation: String,
    storage: String,
    owner: String,
    role: String,
    permission: String,
    selected: Vec<String>,
    prefixes: HashMap<String, u32>,
}
const fn types(e: Engine) -> &'static [&'static str] {
    match e {
        Engine::SQLite => &["INTEGER", "TEXT", "REAL", "NUMERIC", "BLOB"],
        Engine::PostgreSQL => &[
            "integer",
            "bigint",
            "boolean",
            "text",
            "varchar(255)",
            "numeric(18,2)",
            "timestamptz",
            "date",
            "uuid",
            "jsonb",
            "bytea",
            "double precision",
            "smallint",
            "real",
            "char(1)",
            "time",
            "timestamp",
            "interval",
            "json",
            "inet",
            "xml",
        ],
        _ => &[
            "INT",
            "BIGINT",
            "TINYINT",
            "VARCHAR(255)",
            "VARCHAR(100)",
            "CHAR(2)",
            "SMALLINT",
            "MEDIUMINT",
            "MEDIUMTEXT",
            "LONGTEXT",
            "BOOLEAN",
            "TEXT",
            "DECIMAL(18,2)",
            "DATETIME",
            "TIMESTAMP",
            "DATE",
            "JSON",
            "BLOB",
            "DOUBLE",
            "ENUM('a','b')",
            "SET('a','b')",
            "TIME",
            "YEAR",
            "TINYTEXT",
            "FLOAT",
            "BIT(1)",
            "BINARY(16)",
            "VARBINARY(255)",
            "TINYBLOB",
            "MEDIUMBLOB",
            "LONGBLOB",
        ],
    }
}
fn choices(ui: &mut Ui, mode: &mut usize, options: &[&str]) {
    if *mode >= options.len() {
        *mode = 0;
    }
    ui.horizontal_wrapped(|ui| {
        for (i, label) in options.iter().enumerate() {
            let caption = match *label {
                "CREATE" => tr!("Create", "Oluştur"),
                "DROP" => tr!("Drop", "Kaldır"),
                "RENAME" => tr!("Rename", "Adını değiştir"),
                "ADD" => tr!("Add", "Ekle"),
                "COPY" => tr!("Copy structure", "Yapıyı kopyala"),
                "COPY + DATA" => tr!("Copy with data", "Verilerle kopyala"),
                "DELETE" => tr!("Delete rows", "Satırları sil"),
                "LIST" => tr!("List", "Listele"),
                "PASSWORD" => tr!("Password", "Parola"),
                "GRANT" => tr!("Grant", "Yetki ver"),
                "REVOKE" => tr!("Revoke", "Yetki kaldır"),
                "LOCK" => tr!("Lock", "Kilitle"),
                "UNLOCK" => tr!("Unlock", "Kilidi aç"),
                "DDL" => tr!("Definition", "Tanım"),
                _ => label,
            };
            let text = if matches!(*label, "DROP" | "DELETE" | "TRUNCATE") {
                RichText::new(caption).color(ui.visuals().error_fg_color)
            } else {
                RichText::new(caption)
            };
            ui.selectable_value(mode, i, text).on_hover_text(*label);
        }
    });
}
fn suffix(k: &str, v: &str) -> String {
    if v.trim().is_empty() {
        String::new()
    } else {
        format!(" {k} {}", v.trim())
    }
}
fn qualified(e: Engine, s: &str) -> String {
    s.split('.')
        .map(|n| e.ident(n.trim()))
        .collect::<Vec<_>>()
        .join(".")
}
fn list(e: Engine, s: &[String]) -> String {
    s.iter().map(|n| e.ident(n)).collect::<Vec<_>>().join(", ")
}
impl Inputs {
    fn new(p: &Profile) -> Self {
        Self {
            name: String::new(),
            other: String::new(),
            body: String::new(),
            scope: if p.engine.mysql() {
                p.database.clone()
            } else {
                p.schema.clone()
            },
            mode: 0,
            charset: "utf8mb4".into(),
            collation: String::new(),
            storage: "InnoDB".into(),
            owner: "localhost".into(),
            role: String::new(),
            permission: "SELECT".into(),
            selected: vec![],
            prefixes: HashMap::new(),
        }
    }
}
impl Design {
    pub fn new(p: Profile, o: Option<Object>) -> Self {
        let ty = types(p.engine)[0].into();
        let task = if o.as_ref().is_some_and(|o| !o.kind.container()) {
            Task::Manage
        } else if p.engine.mysql() && p.database.is_empty() {
            Task::Database
        } else {
            Task::Table
        };
        Self {
            input: Inputs::new(&p),
            embedded: false,
            cell: None,
            opts: Box::default(),
            loading: None,
            fetched: false,
            warning: String::new(),
            drafts: HashMap::new(),
            missing: None,
            p,
            o,
            task,
            cols: vec![Draft {
                name: "id".into(),
                ty,
                key: true,
                ..Draft::default()
            }],
        }
    }
    pub(super) fn operation(mut self, task: Task, op: &str) -> Self {
        self.switch(task);
        self.input.mode = self
            .operations()
            .iter()
            .position(|s| *s == op)
            .unwrap_or_default();
        if let Some(o) = &self.o
            && (task == Task::Database && op == "ALTER" || task == Task::Convert && op == "DEFAULT")
            && !o.info.charset.is_empty()
        {
            self.input.charset.clone_from(&o.info.charset);
            self.input.collation.clone_from(&o.info.collation);
        }
        if let Some(o) = &self.o
            && task == Task::Convert
            && op == "ENGINE"
            && !o.extra.is_empty()
        {
            self.input.storage.clone_from(&o.extra);
        }
        if task == Task::Database && op != "CREATE" {
            self.input.name.clone_from(&self.p.database);
        }
        self
    }
    pub(super) fn account(&mut self, user: &str, host: &str) {
        user.clone_into(&mut self.input.name);
        host.clone_into(&mut self.input.owner);
    }
    fn change(&mut self, i: usize, action: Change) {
        match action {
            Change::Up if i > 0 => self.cols.swap(i, i - 1),
            Change::Down if i + 1 < self.cols.len() => self.cols.swap(i, i + 1),
            Change::Copy => {
                let mut copy = self.cols[i].clone();
                copy.auto = false;
                copy.key = false;
                let base = copy.name.clone();
                for n in 2..=self.cols.len() + 2 {
                    copy.name = format!("{base}_{n}");
                    if !self
                        .cols
                        .iter()
                        .any(|c| c.name.eq_ignore_ascii_case(&copy.name))
                    {
                        break;
                    }
                }
                self.cols.insert(i + 1, copy);
            }
            Change::Remove => {
                self.cols.remove(i);
            }
            _ => {}
        }
    }
    fn preset(&mut self, base: &str) {
        let e = self.p.engine;
        let (ty, default) = match base {
            "created_at" => (
                match e {
                    Engine::SQLite => "TEXT",
                    Engine::PostgreSQL => "timestamptz",
                    _ => "TIMESTAMP",
                },
                "CURRENT_TIMESTAMP",
            ),
            "active" => {
                if e == Engine::SQLite {
                    ("INTEGER", "1")
                } else {
                    ("BOOLEAN", "TRUE")
                }
            }
            "price" => ("DECIMAL(18,2)", "0"),
            _ => (if e.mysql() { "VARCHAR(255)" } else { "TEXT" }, ""),
        };
        let mut name = base.to_string();
        for n in 2..=self.cols.len() + 2 {
            if !self
                .cols
                .iter()
                .any(|c| c.name.trim().eq_ignore_ascii_case(&name))
            {
                break;
            }
            name = format!("{base}_{n}");
        }
        self.cols.push(Draft {
            name,
            ty: ty.into(),
            default: default.into(),
            nullable: default.is_empty(),
            ..Draft::default()
        });
    }
    fn columns(&mut self, ui: &mut Ui) -> String {
        let e = self.p.engine;
        let mut action = None;
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr!("＋ Column", "＋ Sütun")).clicked() {
                self.cols.push(Draft {
                    ty: "TEXT".into(),
                    nullable: true,
                    ..Draft::default()
                });
            }
            for (label, key) in [
                (tr!("＋ Name", "＋ Ad"), "name"),
                (tr!("＋ Email", "＋ E-posta"), "email"),
                (tr!("＋ Price", "＋ Fiyat"), "price"),
                (tr!("＋ Date", "＋ Tarih"), "created_at"),
                (tr!("＋ Active", "＋ Aktif"), "active"),
            ] {
                if ui.small_button(label).on_hover_text(key).clicked() {
                    self.preset(key);
                }
            }
        });
        ui.weak(format!(
            "{}  ·  {}",
            self.cols.len(),
            tr!(
                "PK = primary key   ·   Auto = generated number",
                "PK = birincil anahtar   ·   Oto = otomatik numara"
            )
        ));

        egui::ScrollArea::horizontal()
            .id_salt("db_fields_scroll")
            .show(ui, |ui| {
                egui::Grid::new("db_fields")
                    .striped(true)
                    .min_col_width(16.)
                    .spacing(egui::vec2(7., 5.))
                    .show(ui, |ui| {
                        for label in [
                            tr!("Name", "Ad"),
                            tr!("Type", "Tip"),
                            "PK",
                            tr!("Auto", "Oto"),
                            "Not Null",
                            tr!("Unique", "Benzersiz"),
                            tr!("Index", "İndeks"),
                            "DEFAULT · SQL",
                            "",
                        ] {
                            ui.weak(label);
                        }
                        if e.mysql() {
                            ui.weak("Unsigned");
                            ui.weak("Collation");
                        }
                        ui.end_row();
                        let len = self.cols.len();
                        for (i, c) in self.cols.iter_mut().enumerate() {
                            ui.add_sized([116., 24.], TextEdit::singleline(&mut c.name));
                            ui.horizontal(|ui| {
                                ui.add(TextEdit::singleline(&mut c.ty).desired_width(110.));
                                ui.menu_button("▾", |ui| {
                                    for t in types(e) {
                                        if ui.button(*t).clicked() {
                                            c.ty = (*t).into();
                                            ui.close();
                                        }
                                    }
                                });
                            });
                            if ui.check(&mut c.key, "").changed() && !c.key {
                                c.auto = false;
                            }
                            if ui
                                .add_enabled(
                                    c.auto || c.auto_type(e),
                                    crate::ui_style::controls::Check::new(&mut c.auto, ""),
                                )
                                .on_hover_text(tr!(
                                    "Auto-number a single integer primary key",
                                    "Tek tamsayı anahtarı otomatik numaralandır"
                                ))
                                .changed()
                                && c.auto
                            {
                                c.key = true;
                            }
                            if c.key {
                                c.nullable = false;
                            }
                            let mut required = !c.nullable;
                            if ui
                                .add_enabled(
                                    !c.key,
                                    crate::ui_style::controls::Check::new(&mut required, ""),
                                )
                                .changed()
                            {
                                c.nullable = !required;
                            }
                            ui.check(&mut c.unique, "");
                            if c.unique || c.key {
                                c.indexed = false;
                            }
                            ui.add_enabled(
                                !c.unique && !c.key,
                                crate::ui_style::controls::Check::new(&mut c.indexed, ""),
                            );
                            ui.add(TextEdit::singleline(&mut c.default).desired_width(122.));
                            ui.menu_button("⋯", |ui| {
                                for (label, op, enabled) in [
                                    (tr!("↑ Move up", "↑ Yukarı taşı"), Change::Up, i > 0),
                                    (
                                        tr!("↓ Move down", "↓ Aşağı taşı"),
                                        Change::Down,
                                        i + 1 < len,
                                    ),
                                    (tr!("Duplicate column", "Sütunu çoğalt"), Change::Copy, true),
                                    (
                                        tr!("Remove column", "Sütunu kaldır"),
                                        Change::Remove,
                                        len > 1,
                                    ),
                                ] {
                                    if ui.add_enabled(enabled, egui::Button::new(label)).clicked() {
                                        action = Some((i, op));
                                        ui.close();
                                    }
                                }
                            });
                            if e.mysql() {
                                let unsigned = c.auto_type(e) || c.ty.starts_with("DECIMAL");
                                if !unsigned {
                                    c.unsigned = false;
                                }
                                ui.add_enabled(
                                    unsigned,
                                    crate::ui_style::controls::Check::new(&mut c.unsigned, ""),
                                );
                                let text = c.ty.to_ascii_uppercase();
                                let char_type = [
                                    "CHAR",
                                    "VARCHAR",
                                    "TEXT",
                                    "MEDIUMTEXT",
                                    "LONGTEXT",
                                    "ENUM",
                                    "TINYTEXT",
                                ]
                                .iter()
                                .any(|k| text.starts_with(k));
                                if !char_type {
                                    c.collation.clear();
                                }
                                ui.add_enabled_ui(char_type, |ui| {
                                    self.opts.collation(
                                        ui,
                                        ("field", i),
                                        &self.input.charset,
                                        &mut c.collation,
                                    );
                                });
                            }
                            ui.end_row();
                        }
                    });
            });
        if let Some((i, op)) = action {
            self.change(i, op);
        }
        match self.fields() {
            Ok(s) => s,
            Err(msg) => {
                ui.colored_label(ui.visuals().error_fg_color, msg);
                String::new()
            }
        }
    }
    fn fields(&self) -> Result<String> {
        let mut names = BTreeSet::new();
        let mut parts = Vec::new();
        let e = self.p.engine;
        let keys = self
            .cols
            .iter()
            .filter(|c| c.key)
            .map(|c| e.ident(c.name.trim()))
            .collect::<Vec<_>>();
        for (idx, c) in self.cols.iter().enumerate() {
            let name = c.name.trim();
            if name.is_empty() || c.ty.trim().is_empty() {
                return Err(format!(
                    "#{} · {}",
                    idx + 1,
                    tr!("Enter column name and type", "Sütun adı ve tipi girin")
                ));
            }
            if !names.insert(name.to_lowercase()) {
                return Err(format!(
                    "{} · {name}",
                    tr!("Duplicate column name", "Sütun adı tekrarlanıyor")
                ));
            }
            if c.auto
                && (!c.key || keys.len() != 1 || !c.auto_type(e) || !c.default.trim().is_empty())
            {
                return Err(format!(
                    "{name} · {}",
                    tr!(
                        "Auto requires one integer primary key and no default.",
                        "Oto için tek tamsayı anahtar seçin ve varsayılan değeri boş bırakın."
                    )
                ));
            }
            let auto = if c.auto {
                match e {
                    Engine::SQLite => " PRIMARY KEY AUTOINCREMENT",
                    Engine::PostgreSQL => " GENERATED BY DEFAULT AS IDENTITY",
                    _ => " AUTO_INCREMENT",
                }
            } else {
                ""
            };
            parts.push(format!(
                "{} {}{}{}{}{}{}{}",
                e.ident(name),
                c.ty.trim(),
                if e.mysql() && c.unsigned {
                    " UNSIGNED"
                } else {
                    ""
                },
                if e.mysql() {
                    suffix("COLLATE", &c.collation)
                } else {
                    String::new()
                },
                auto,
                if c.nullable { "" } else { " NOT NULL" },
                if c.unique { " UNIQUE" } else { "" },
                suffix("DEFAULT", &c.default)
            ));
        }
        if !(keys.is_empty() || e == Engine::SQLite && self.cols.iter().any(|c| c.auto)) {
            parts.push(format!("PRIMARY KEY ({})", keys.join(", ")));
        }
        Ok(parts.join(",\n  "))
    }
    fn generate(&mut self, ui: &mut Ui) -> String {
        let e = self.p.engine;
        let my = e.mysql();
        let pg = e == Engine::PostgreSQL;
        let object = self.o.as_ref().map(|o| o.path(e)).unwrap_or_default();
        let ops = self.operations();
        let options = self.inputs(ui, &ops);
        let name = e.ident(&self.input.name);
        let target = e.table(&self.input.scope, &self.input.name);
        let extra = e.ident(&self.input.other);
        match self.task{
Task::Table=>{
let fields=self.columns(ui);
if fields.is_empty(){return String::new();}
let mut sql=format!("CREATE TABLE {target} (\n  {fields}\n){}{options};",if my{suffix("ENGINE =",&self.input.storage)}else{String::new()});
 for c in self.cols.iter().filter(|c|c.indexed&&!c.key&&!c.unique){
 let idx=format!("idx_{}_{}",self.input.name,c.name.trim());
 let (idx,on)=if e==Engine::SQLite{(e.table(&self.input.scope,&idx),name.clone())}else{(e.ident(&idx),target.clone())};
 use std::fmt::Write as _;
let _=write!(sql,"\nCREATE INDEX {idx} ON {on} ({});",e.ident(c.name.trim()));
 }
 sql
}
Task::Database=>{
match self.input.mode{0 if pg=>format!("CREATE DATABASE {name} WITH TEMPLATE template0 ENCODING 'UTF8'{};",if self.input.other.is_empty(){String::new()}else{format!(" OWNER {extra}")}),
0=>format!("CREATE DATABASE {name}{options};"),
1 if pg=>format!("ALTER DATABASE {name} OWNER TO {extra};"),
1=>format!("ALTER DATABASE {name}{options};"),
3=>format!("ALTER DATABASE {name} RENAME TO {extra};"),
_=>format!("DROP DATABASE {name};")}}
Task::Schema=>{
match self.input.mode{0=>format!("CREATE SCHEMA {name};"),
1=>format!("ALTER SCHEMA {name} RENAME TO {extra};"),
2=>format!("ALTER SCHEMA {name} OWNER TO {extra};"),
3=>format!("DROP SCHEMA {name};"),
4=>format!("CREATE SEQUENCE {name};"),
5=>format!("CREATE EXTENSION {name};"),
6=>format!("CREATE DOMAIN {name} AS {};",self.input.other),
_=>format!("CREATE TYPE {name} AS ENUM ({});",self.input.other)}}
Task::Check=>"PRAGMA integrity_check;\nPRAGMA foreign_key_check;\nPRAGMA encoding;\nPRAGMA journal_mode;".into(),
Task::View=>{

crate::ui_style::paste::literal(&ui.add(TextEdit::multiline(&mut self.input.body).code_editor().hint_text("SELECT …").desired_width(f32::INFINITY)));
format!("CREATE {}VIEW {target} AS\n{};",["","OR REPLACE ","MATERIALIZED "][self.input.mode],self.input.body.trim_end_matches(';'))
}
Task::Manage=>{
let Some(o)=&self.o else{return String::new()};

let path=if o.kind.container(){e.ident(&o.name)}else{object};
match ops[self.input.mode]{
"RENAME"=>format!("ALTER TABLE {path} RENAME TO {name};"),
"COPY" if my=>format!("CREATE TABLE {target} LIKE {path};"),
"COPY" if pg=>format!("CREATE TABLE {target} (LIKE {path} INCLUDING ALL);"),
"COPY"=>format!("CREATE TABLE {target} AS SELECT * FROM {path} WHERE 1=0;"),
"COPY + DATA"=>format!("CREATE TABLE {target} AS SELECT * FROM {path};"),
"DELETE"=>format!("DELETE FROM {path};"),
"SET SCHEMA"=>format!("ALTER TABLE {path} SET SCHEMA {name};"),
"TRUNCATE"=>format!("TRUNCATE TABLE {path};"),
"REFRESH"=>format!("REFRESH MATERIALIZED VIEW {path};"),
"DROP"=>format!("DROP {} {path};",o.kind.sql()),
_ if o.kind.container()=>if my{format!("SHOW CREATE DATABASE {path};")}else{"SELECT current_database(),current_schema(),current_user,version();".into()},
_=>catalog::definition(e,o)
}}
Task::Column=>{
match self.input.mode{0=>format!("ALTER TABLE {object} ADD COLUMN {name} {};",self.input.other),
1 if my=>self.mysql_change(ui,&object,true),
1=>format!("ALTER TABLE {object} RENAME COLUMN {name} TO {extra};"),
_=>format!("ALTER TABLE {object} DROP COLUMN {name};")}}
Task::Index=>{
let cols=list(e,&self.input.selected);
match self.input.mode{2 if my=>format!("DROP INDEX {name} ON {object};"),
2=>format!("DROP INDEX {};",e.table(&self.input.scope,&self.input.name)),
_=>{
let (idx,on)=if e==Engine::SQLite{(e.table(&self.input.scope,&self.input.name),self.o.as_ref().map(|o|e.ident(&o.name)).unwrap_or_default())}else{(name,object)};
format!("CREATE {}INDEX {idx} ON {on} ({cols});",if self.input.mode==1{"UNIQUE "}else{""})
}}}
Task::Key if e==Engine::SQLite=>format!("PRAGMA foreign_key_list({});\nPRAGMA foreign_key_check;",e.ident(self.o.as_ref().map(|o|o.name.as_str()).unwrap_or_default())),
Task::Key=>{
if self.input.mode>=2{ui.add(TextEdit::singleline(&mut self.input.body).hint_text(if self.input.mode==2{"table(id) ON DELETE CASCADE"}else{"price >= 0"}));}
let cols=list(e,&self.input.selected);
let constraint=match self.input.mode{0=>format!("PRIMARY KEY ({cols})"),
1=>format!("UNIQUE ({cols})"),
2=>format!("FOREIGN KEY ({cols}) REFERENCES {}",self.input.body),
_=>format!("CHECK ({})",self.input.body)};
if my&&self.input.mode==0{format!("ALTER TABLE {object} ADD {constraint};")}else{format!("ALTER TABLE {object} ADD CONSTRAINT {name} {constraint};")}}
Task::Convert=>{
ui.colored_label(ui.visuals().warn_fg_color,tr!("Back up first. Conversion can lock the table, change indexes or lose values. Inspect all rows.","Önce yedekleyin. Dönüşüm tabloyu kilitleyebilir, indeksleri değiştirebilir veya veri kaybettirebilir. Tüm satırları denetleyin."));
if e==Engine::SQLite{return format!("SELECT type, name, sql FROM sqlite_schema WHERE tbl_name={} OR type='view';\nPRAGMA foreign_key_check;",sql::literal(e,&self.o.as_ref().map(|o|o.name.clone()).unwrap_or_default()))}

match self.input.mode{
0=>format!("SELECT COUNT(*) AS total, COUNT(*)-COUNT({name}) AS nulls, MAX(LENGTH(CAST({name} AS {}))) AS max_length FROM {object};\nSELECT {name}, COUNT(*) FROM {object} GROUP BY {name} HAVING COUNT(*) > 1 LIMIT 100;",if my{"CHAR"}else{"text"}),
1 if pg=>{ui.add(TextEdit::singleline(&mut self.input.body).hint_text("USING …"));
format!("ALTER TABLE {object} ALTER COLUMN {name} TYPE {}{};",self.input.other,suffix("USING",&self.input.body))}
1=>self.mysql_change(ui,&object,false),
2=>format!("ALTER TABLE {object} DEFAULT{options};"),
3=>format!("ALTER TABLE {object} CONVERT TO{options};"),
4=>format!("ALTER TABLE {object} ENGINE = {};",self.input.storage),
_=>"SHOW ENGINES;\nSHOW CHARACTER SET;\nSHOW COLLATION;".into()
}}
Task::Code=>{

if self.input.mode<3{crate::ui_style::paste::literal(&ui.add(TextEdit::multiline(&mut self.input.body).code_editor().hint_text("RETURNS … / BEGIN … END / AFTER INSERT ON …").desired_width(f32::INFINITY)));}
let kind=ops[self.input.mode];
let args=if self.input.mode==0{String::new()}else{format!("({})",self.input.other)};
if self.input.mode>=3{return format!("{kind} {target}{args};")}
let routine=if self.input.mode==0{if pg||e==Engine::SQLite{name}else{target}}else{target};
let stmt=format!("CREATE {kind} {routine}{args}\n{}",self.input.body);
if my{format!("DELIMITER //\n{stmt}//\nDELIMITER ;")}else{format!("{stmt};")}
}
Task::Monitor=>if pg{"SELECT pid,usename,datname,state,wait_event,query_start,query FROM pg_stat_activity ORDER BY query_start;\nSELECT * FROM pg_locks WHERE NOT granted;\nSELECT version();".into()}else{"SHOW FULL PROCESSLIST;\nSHOW ENGINE INNODB STATUS;\nSHOW ENGINES;\nSHOW CHARACTER SET;\nSHOW COLLATION;\nSELECT version();".into()},
Task::Users=>{
ui.weak(tr!("Check remaining administrator access. Add any new password only in the SQL tab.","Diğer yönetici erişimini doğrulayın. Yeni parolayı sadece SQL sekmesinde girin."));

let a=if my{format!("{}@{}",name,e.ident(&self.input.owner))}else{name};
let obj=if self.o.as_ref().is_some_and(|o|o.kind==Kind::Table){object}else if my{format!("{}.*",e.ident(&self.input.scope))}else{format!("TABLE {}",qualified(e,&self.input.scope))};
let role=e.ident(&self.input.role);
match self.input.mode{
0 if my=>"SELECT User,Host FROM mysql.user;\nSHOW GRANTS;".into(),
0=>"SELECT rolname,rolcanlogin,rolsuper,rolvaliduntil FROM pg_roles;\nSELECT * FROM pg_auth_members;\nSELECT * FROM information_schema.role_table_grants;".into(),
1 if my=>format!("CREATE USER {a} IDENTIFIED BY <password>;"),
1=>format!("CREATE ROLE {a} LOGIN PASSWORD <password>;"),
2 if my=>format!("ALTER USER {a} IDENTIFIED BY <password>;"),
2=>format!("ALTER ROLE {a} PASSWORD <password>;"),
3|4 if my=>format!("ALTER USER {a} ACCOUNT {};",if self.input.mode==3{"LOCK"}else{"UNLOCK"}),
3|4=>format!("ALTER ROLE {a} {};",if self.input.mode==3{"NOLOGIN"}else{"LOGIN"}),
5=>format!("GRANT {} ON {obj} TO {a};",self.input.permission),
6=>format!("REVOKE {} ON {obj} FROM {a};",self.input.permission),
7=>format!("DROP USER {a};"),
8=>format!("GRANT {role} TO {a};"),
9=>format!("REVOKE {role} FROM {a};"),
_=>format!("CREATE ROLE {role};")
}}
}
    }
    fn mysql_change(&self, ui: &mut Ui, object: &str, rename: bool) -> String {
        let d = &self.input;
        if d.other.trim().is_empty() || d.name.is_empty() {
            return String::new();
        }
        let Some(query) = change_column(&self.opts.table, object, &d.name, &d.other, rename) else {
            if self.loading.is_none() {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    tr!(
                        "Cannot preserve this definition automatically. Check the original DDL.",
                        "Sütun tanımı otomatik korunamıyor. Mevcut SQL tanımını kontrol edin."
                    ),
                );
            }
            return String::new();
        };
        query
    }

    pub(super) fn pick(&mut self, name: &str, ty: &str) {
        name.clone_into(&mut self.input.name);
        if self.task == Task::Convert {
            ty.clone_into(&mut self.input.other);
        }
        if self.task == Task::Column && self.input.mode == 1 {
            name.clone_into(&mut self.input.other);
        }
    }

    pub(super) fn select_key(&mut self, name: &str) {
        self.input.selected = vec![name.to_owned()];
    }

    pub(super) fn caption(&self) -> &'static str {
        self.task.title()
    }

    pub(super) fn created(&self) -> Option<Object> {
        (self.task == Task::Table).then(|| Object {
            kind: Kind::Table,
            name: self.input.name.clone(),
            schema: self.input.scope.clone(),
            db: if self.p.engine.mysql() {
                self.input.scope.clone()
            } else {
                self.p.database.clone()
            },
            extra: self.input.storage.clone(),
            info: catalog::Info {
                charset: self.input.charset.clone(),
                collation: self.input.collation.clone(),
                bytes: None,
            },
        })
    }

    pub(super) fn inline(&mut self, ui: &mut Ui, accounts: &[Account]) -> String {
        self.embedded = true;
        self.load_options(ui, accounts);
        let code = self.generate(ui);
        if (self.task == Task::View
            || self.task == Task::Code && self.input.mode < 3
            || self.task == Task::Key && self.input.mode >= 2)
            && self.input.body.trim().is_empty()
        {
            self.missing = Some(tr!("Enter the SQL expression", "SQL ifadesini girin"));
        }
        if let Some(msg) = self.missing {
            ui.weak(msg);
            String::new()
        } else {
            code
        }
    }

    pub fn show(&mut self, ui: &mut Ui, accounts: &[Account]) -> Option<Open> {
        self.load_options(ui, accounts);
        target_bar(ui, &self.p, self.o.as_ref());
        self.navigation(ui);
        ui.separator();
        let code = egui::ScrollArea::vertical()
            .id_salt(("design_body", self.task))
            .max_height((ui.available_height() - 62.).max(90.))
            .show(ui, |ui| {
                let mut code = String::new();
                dialog::card(ui, |ui| {
                    ui.push_id(self.task, |ui| {
                        code = self.generate(ui);
                    });
                });
                if (self.task == Task::View
                    || self.task == Task::Code && self.input.mode < 3
                    || self.task == Task::Key && self.input.mode >= 2)
                    && self.input.body.trim().is_empty()
                    && self.missing.is_none()
                {
                    self.missing = Some(tr!("Enter the SQL expression", "SQL ifadesini girin"));
                }
                if let Some(hint) = self.missing {
                    ui.weak(format!(
                        "{}  ·  {hint}",
                        tr!("SQL preview", "SQL önizlemesi")
                    ));
                    code.clear();
                } else if !code.is_empty() {
                    ui.horizontal(|ui| {
                        ui.strong(tr!("SQL preview", "SQL önizlemesi"));
                        if ui.small_button(tr!("Copy SQL", "SQL kopyala")).clicked() {
                            ui.ctx().copy_text(code.clone());
                        }
                    });
                    egui::Frame::new()
                        .inner_margin(10)
                        .corner_radius(7.)
                        .fill(ui.visuals().extreme_bg_color)
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.add(
                                egui::Label::new(RichText::new(&code).monospace())
                                    .selectable(true)
                                    .wrap(),
                            );
                        });
                }
                code
            })
            .inner;
        ui.horizontal_wrapped(|ui| {
            let review = strong(
                ui,
                tr!("Review in SQL editor", "SQL editöründe incele"),
                !code.is_empty(),
            );
            ui.weak(tr!("Nothing sent yet", "Henüz çalıştırılmadı"));
            if review {
                Some(Open::Sql(self.p.clone(), code))
            } else if !self.p.locked()
                && !code.contains("<password>")
                && !code.is_empty()
                && ui.button(tr!("Apply…", "Uygula…")).clicked()
            {
                Some(Open::Review(self.p.clone(), code))
            } else {
                None
            }
        })
        .inner
    }
}

// Limit automatic flag edits to declarations whose attributes can be
// preserved without interpreting expressions, quoted defaults or comments.
pub(super) fn toggle_sql(
    table: &Table,
    object: &str,
    c: &catalog::Column,
    e: Engine,
    flag: usize,
) -> Option<String> {
    let name = e.ident(&c.name);
    if c.generated || c.key && flag == 5 || c.auto && flag != 4 {
        return None;
    }
    if e == Engine::PostgreSQL && flag == 5 {
        let op = if c.nullable { "SET" } else { "DROP" };
        return Some(format!(
            "ALTER TABLE {object} ALTER COLUMN {name} {op} NOT NULL;"
        ));
    }
    if !e.mysql() {
        return None;
    }
    let ty = c.ty.to_ascii_lowercase();
    let numeric = matches!(
        ty.split(['(', ' ']).next()?,
        "int" | "integer" | "tinyint" | "smallint" | "mediumint" | "bigint"
    );
    let sql = change_column(table, object, &c.name, &c.ty, false)?;
    let start = format!("ALTER TABLE {object} MODIFY COLUMN {name} ");
    let tail = sql.strip_prefix(&start)?.strip_prefix(&c.ty)?;
    let new = match flag {
        3 if numeric && !ty.contains("zerofill") => {
            let next = ty
                .strip_suffix(" unsigned")
                .map_or_else(|| format!("{ty} UNSIGNED"), str::to_string);
            format!("{start}{next}{tail}")
        }
        4 if c.key
            && numeric
            && !c.nullable
            && table.columns.iter().filter(|x| x.key).count() == 1 =>
        {
            if c.auto {
                format!(
                    "{start}{} NOT NULL{}",
                    c.ty,
                    tail.strip_prefix(" NOT NULL AUTO_INCREMENT")?
                )
            } else if c.default.is_none() && !table.columns.iter().any(|col| col.auto) {
                format!(
                    "{start}{} NOT NULL AUTO_INCREMENT{}",
                    c.ty,
                    tail.strip_prefix(" NOT NULL")?
                )
            } else {
                return None;
            }
        }
        5 => {
            let mut attrs = tail;
            for token in [" CHARACTER SET ", " COLLATE "] {
                if let Some(rest) = attrs.strip_prefix(token) {
                    attrs =
                        &rest[rest.find(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')?..];
                }
            }
            let prefix = sql.get(..sql.len() - attrs.len())?;
            if c.nullable {
                let rest = attrs.strip_prefix(" NULL").unwrap_or(attrs);
                let rest = rest.strip_prefix(" DEFAULT NULL").unwrap_or(rest);
                format!("{prefix} NOT NULL{rest}")
            } else {
                format!("{prefix} NULL{}", attrs.strip_prefix(" NOT NULL")?)
            }
        }
        _ => return None,
    };
    Some(new)
}

// MySQL 5.7 needs CHANGE for renames. Retain the server's original
// column attributes verbatim, including comments and SQL expressions.
pub(super) fn change_column(
    table: &Table,
    object: &str,
    old: &str,
    next: &str,
    rename: bool,
) -> Option<String> {
    let column = table
        .columns
        .iter()
        .find(|c| c.name == old && !c.generated)?;
    let e = Engine::MySQL;
    let name = e.ident(old);
    let prefix = format!("{name} ");
    let mut lines = table
        .ddl
        .lines()
        .filter_map(|s| s.trim_start().strip_prefix(&prefix));
    let raw = lines.next()?.trim_end_matches(',');
    if lines.next().is_some()
        || raw.is_empty()
        || old.contains(['\n', '\r'])
        || table.ddl.lines().skip(1).any(|line| {
            !line.starts_with("  ") && !line.starts_with(')') && !line.starts_with("/*!")
        })
    {
        return None;
    }
    if rename {
        return Some(format!(
            "ALTER TABLE {object} CHANGE COLUMN {name} {} {raw};",
            e.ident(next)
        ));
    }
    let ty = &column.ty;
    if !raw.get(..ty.len())?.eq_ignore_ascii_case(ty) {
        return None;
    }
    let tail = raw.get(ty.len()..)?;
    if !tail.is_empty() && !tail.starts_with(' ') {
        return None;
    }
    let unsigned = if ty.to_ascii_lowercase().ends_with(" unsigned")
        && !next.to_ascii_lowercase().contains("unsigned")
    {
        " UNSIGNED"
    } else {
        ""
    };
    Some(format!(
        "ALTER TABLE {object} MODIFY COLUMN {name} {next}{unsigned}{tail};"
    ))
}

#[cfg(test)]
pub(super) fn verify_index(
    p: &Profile,
    o: &Object,
    options: Options,
    db: &mut driver::Db,
) -> Result<()> {
    if p.engine.mysql() {
        assert!(
            options
                .engines
                .iter()
                .any(|s| s.eq_ignore_ascii_case("innodb"))
        );
        assert!(options.collations["utf8mb4"].contains(&"utf8mb4_turkish_ci".to_string()));
        assert_eq!(o.info.charset, "utf8mb4");
        assert!(o.info.bytes.is_some());
        assert!(options.collations["latin5"].contains(&"latin5_turkish_ci".to_owned()));
        let mut selected = "latin5_turkish_ci".to_owned();
        let check = crate::test_harness::Harness::new().ctx;
        let _ = check.run(crate::diagnostics::diagnostics_raw_input(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                options.collation(ui, "test", "utf8mb4", &mut selected);
            });
        });
        assert!(selected.is_empty());
    }
    let mut design = Design::new(p.clone(), Some(o.clone())).operation(Task::Index, "INDEX");
    *design.opts = options;
    design.input.scope.clone_from(&o.schema);
    design.input.name = "idx_şirket".into();
    design.input.selected = vec!["part".into(), "id".into()];
    let ctx = crate::test_harness::Harness::new().ctx;
    let mut code = String::new();
    let _ = ctx.run(crate::diagnostics::diagnostics_raw_input(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            code = design.generate(ui);
        });
    });
    assert!(design.missing.is_none(), "{:?}", design.missing);
    assert!(code.contains(&list(p.engine, &design.input.selected)));
    db.one(&code)?;
    let t = catalog::describe(db, o)?;
    assert!(t.index_names.iter().any(|n| n == "idx_şirket"));
    design.input.mode = 2;
    design.opts.table = t;
    let _ = ctx.run(crate::diagnostics::diagnostics_raw_input(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            code = design.generate(ui);
        });
    });
    db.one(&code)?;
    assert!(
        !catalog::describe(db, o)?
            .index_names
            .iter()
            .any(|n| n == "idx_şirket")
    );
    Ok(())
}
