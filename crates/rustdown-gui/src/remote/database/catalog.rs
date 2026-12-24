use super::*;
use driver::Db;
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Kind {
    Database,
    Schema,
    Table,
    View,
    Materialized,
    Function,
    Procedure,
    Trigger,
    Sequence,
    Type,
    Event,
}

/// Metadata only. `PostgreSQL` catalogs are scoped to the database of this connection.
pub(super) fn search(db: &mut Db, term: &str) -> Result<Vec<Object>> {
    let e = db.engine;
    let q = match e {
        Engine::SQLite => {
            "SELECT '', 'main',s.name, p.name, s.type,'' FROM sqlite_schema s JOIN pragma_table_xinfo(s.name) p WHERE s.type IN ('table','view') AND s.name NOT LIKE 'sqlite_%'"
        }
        Engine::PostgreSQL => {
            "SELECT current_database(),c.table_schema,c.table_name,c.column_name,t.table_type,'' FROM information_schema.columns c JOIN information_schema.tables t USING (table_catalog,table_schema,table_name) WHERE c.table_schema NOT IN ('pg_catalog','information_schema')"
        }
        _ => {
            "SELECT c.TABLE_SCHEMA,c.TABLE_SCHEMA,c.TABLE_NAME,c.COLUMN_NAME,t.TABLE_TYPE,coalesce(t.ENGINE,'') FROM information_schema.COLUMNS c JOIN information_schema.TABLES t USING (TABLE_SCHEMA,TABLE_NAME) WHERE c.TABLE_SCHEMA NOT IN ('mysql','information_schema','performance_schema','sys')"
        }
    };
    let g = db.query(q, 100_000)?.remove(0);
    if g.truncated {
        return Err(tr!("Catalog exceeds limit", "Katalog sınırı aşıldı").into());
    }
    let mut found = BTreeSet::new();
    for i in 0..g.rows.len() {
        if (1..=3).any(|k| folded(g.val(i, k)).contains(term)) {
            found.insert(Object {
                db: g.val(i, 0).into(),
                schema: g.val(i, 1).into(),
                name: g.val(i, 2).into(),
                kind: if g.val(i, 4).eq_ignore_ascii_case("view") {
                    Kind::View
                } else {
                    Kind::Table
                },
                extra: g.val(i, 5).into(),
            });
        }
    }
    Ok(found.into_iter().collect())
}
impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Database => tr!("Databases", "Veritabanları"),
            Self::Schema => tr!("Schemas", "Şemalar"),
            Self::Table => tr!("Tables", "Tablolar"),
            Self::View => tr!("Views", "Görünümler"),
            Self::Materialized => tr!("Materialized views", "Materyalize görünümler"),
            Self::Function => tr!("Functions", "Fonksiyonlar"),
            Self::Procedure => tr!("Procedures", "Prosedürler"),
            Self::Trigger => tr!("Triggers", "Tetikleyiciler"),
            Self::Sequence => tr!("Sequences", "Sıralar"),
            Self::Type => tr!("Types", "Tipler"),
            Self::Event => tr!("Events", "Olaylar"),
        }
    }
    pub const fn sql(self) -> &'static str {
        match self {
            Self::Database => "DATABASE",
            Self::Schema => "SCHEMA",
            Self::Table => "TABLE",
            Self::View => "VIEW",
            Self::Materialized => "MATERIALIZED VIEW",
            Self::Function => "FUNCTION",
            Self::Procedure => "PROCEDURE",
            Self::Trigger => "TRIGGER",
            Self::Sequence => "SEQUENCE",
            Self::Type => "TYPE",
            Self::Event => "EVENT",
        }
    }
    pub const fn container(self) -> bool {
        matches!(self, Self::Database | Self::Schema)
    }
    pub const fn readable(self) -> bool {
        matches!(self, Self::Table | Self::View | Self::Materialized)
    }
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Object {
    pub db: String,
    pub schema: String,
    pub name: String,
    pub kind: Kind,
    pub extra: String,
}
impl Object {
    pub fn path(&self, e: Engine) -> String {
        e.table(&self.schema, &self.name)
    }
    pub fn key(&self) -> String {
        format!("{self:?}")
    }
    pub fn target(&self, p: &Profile) -> Profile {
        let mut profile = p.clone();
        if !self.db.is_empty() {
            profile.database.clone_from(&self.db);
        }
        if !self.schema.is_empty() && !p.engine.mysql() {
            profile.schema.clone_from(&self.schema);
        }
        profile
    }
}
#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub(super) struct Column {
    pub name: String,
    pub ty: String,
    pub nullable: bool,
    pub default: Option<String>,
    pub key: bool,
    pub generated: bool,
}
#[derive(Default, Clone, Debug)]
pub(super) struct Table {
    pub columns: Vec<Column>,
    pub ddl: String,
    pub links: Vec<(String, String, String, String)>,
    pub indexes: Vec<String>,
    pub transactional: bool,
}
impl Table {
    pub fn editable(&self) -> bool {
        self.transactional && self.columns.iter().any(|c| c.key)
    }
}
fn strings(g: &Grid) -> impl Iterator<Item = &str> {
    g.rows.iter().filter_map(|r| r.first()?.as_deref())
}
pub(super) fn list(db: &mut Db, parent: Option<&Object>) -> Result<Vec<Object>> {
    let e = db.engine;
    let mut objects = Vec::new();
    if parent.is_none() && e != Engine::SQLite {
        let q = if e.mysql() {
            "SHOW DATABASES"
        } else {
            "SELECT datname FROM pg_database WHERE datallowconn AND NOT datistemplate AND has_database_privilege(datname,'CONNECT') ORDER BY datname"
        };
        for name in strings(&db.one(q)?) {
            objects.push(Object {
                db: name.into(),
                schema: if e.mysql() {
                    name.into()
                } else {
                    String::new()
                },
                name: name.into(),
                kind: Kind::Database,
                extra: String::new(),
            });
        }
        return Ok(objects);
    }
    if let Some(parent) = parent
        && parent.kind == Kind::Database
        && e == Engine::PostgreSQL
    {
        for name in strings(&db.one("SELECT schema_name FROM information_schema.schemata WHERE schema_name NOT LIKE 'pg_toast%' AND schema_name NOT LIKE 'pg_temp%' ORDER BY schema_name")?){
objects.push(Object{db:parent.db.clone(),schema:name.into(),name:name.into(),kind:Kind::Schema,extra:String::new()});
}
        return Ok(objects);
    }
    let schema = parent.map_or("main", |p| &p.schema);
    let lit = sql::literal(e, schema);
    let query=match e{
Engine::SQLite=>"SELECT type,name,'' FROM sqlite_schema WHERE type IN ('table','view','trigger') AND name NOT LIKE 'sqlite_%' ORDER BY name".to_string(),
Engine::PostgreSQL=>format!("SELECT CASE c.relkind WHEN 'v' THEN 'view' WHEN 'm' THEN 'materialized' WHEN 'S' THEN 'sequence' ELSE 'table' END,c.relname::text,'' FROM pg_class c JOIN pg_namespace n ON n.oid=c.relnamespace WHERE n.nspname={lit} AND c.relkind IN ('r','p','v','m','S','f')
UNION ALL SELECT CASE WHEN p.prokind='p' THEN 'procedure' ELSE 'function' END,p.proname::text,p.oid::text FROM pg_proc p JOIN pg_namespace n ON n.oid=p.pronamespace WHERE n.nspname={lit} AND p.prokind IN ('f','p')
UNION ALL SELECT 'trigger',t.tgname::text,t.oid::text FROM pg_trigger t JOIN pg_class c ON c.oid=t.tgrelid JOIN pg_namespace n ON n.oid=c.relnamespace WHERE NOT t.tgisinternal AND n.nspname={lit}
UNION ALL SELECT 'type',t.typname::text,'' FROM pg_type t JOIN pg_namespace n ON n.oid=t.typnamespace WHERE n.nspname={lit} AND t.typtype IN ('e','d') ORDER BY 2"),
_=>format!("SELECT IF(TABLE_TYPE='VIEW','view','table'),TABLE_NAME,COALESCE(ENGINE,'') FROM information_schema.TABLES WHERE TABLE_SCHEMA={lit}
UNION ALL SELECT LOWER(ROUTINE_TYPE),ROUTINE_NAME,'' FROM information_schema.ROUTINES WHERE ROUTINE_SCHEMA={lit}
UNION ALL SELECT 'trigger',TRIGGER_NAME,'' FROM information_schema.TRIGGERS WHERE TRIGGER_SCHEMA={lit}
UNION ALL SELECT 'event',EVENT_NAME,'' FROM information_schema.EVENTS WHERE EVENT_SCHEMA={lit} ORDER BY 2"),
};
    let rows = db.query(&query, 100_000)?.remove(0);
    if rows.truncated {
        return Err(tr!("Catalog exceeds limit", "Katalog sınırı aşıldı").into());
    }
    for i in 0..rows.rows.len() {
        let kind = match rows.val(i, 0) {
            "table" => Kind::Table,
            "view" => Kind::View,
            "materialized" => Kind::Materialized,
            "function" => Kind::Function,
            "procedure" => Kind::Procedure,
            "trigger" => Kind::Trigger,
            "sequence" => Kind::Sequence,
            "type" => Kind::Type,
            "event" => Kind::Event,
            _ => continue,
        };
        objects.push(Object {
            kind,
            name: rows.val(i, 1).into(),
            extra: rows.val(i, 2).into(),
            schema: schema.into(),
            db: parent.map_or_else(String::new, |p| p.db.clone()),
        });
    }
    objects.sort();
    Ok(objects)
}
pub(super) fn definition(e: Engine, o: &Object) -> String {
    let path = o.path(e);
    match e {
        Engine::SQLite => format!(
            "SELECT sql FROM sqlite_schema WHERE name={}",
            sql::literal(e, &o.name)
        ),
        Engine::PostgreSQL => {
            let oid = o.extra.parse::<u32>().unwrap_or_default();
            match o.kind {
                Kind::View | Kind::Materialized => format!(
                    "SELECT pg_get_viewdef({}::regclass,true)",
                    sql::literal(e, &path)
                ),
                Kind::Trigger => format!("SELECT pg_get_triggerdef({oid})"),
                Kind::Function | Kind::Procedure => format!("SELECT pg_get_functiondef({oid})"),
                Kind::Sequence => format!("SELECT * FROM {path}"),
                _ => format!(
                    "SELECT * FROM pg_type WHERE typname={}",
                    sql::literal(e, &o.name)
                ),
            }
        }
        _ => format!("SHOW CREATE {} {path}", o.kind.sql()),
    }
}
pub(super) fn describe(db: &mut Db, o: &Object) -> Result<Table> {
    let e = db.engine;
    let schema = sql::literal(e, &o.schema);
    let name = sql::literal(e, &o.name);
    let path = o.path(e);
    let reg = sql::literal(e, &path);
    let (cols, fks, idx) = match e {
        Engine::SQLite => (
            format!(
                "SELECT name,type,\"notnull\"=0,dflt_value,pk>0,hidden>0 FROM pragma_table_xinfo({name}) WHERE hidden<>1 ORDER BY cid"
            ),
            format!("SELECT \"from\",'main',\"table\",\"to\" FROM pragma_foreign_key_list({name})"),
            format!(
                "SELECT coalesce(sql,name) FROM sqlite_schema WHERE type='index' AND tbl_name={name}"
            ),
        ),
        Engine::PostgreSQL => (
            format!(
                "SELECT a.attname,format_type(a.atttypid,a.atttypmod),NOT a.attnotnull,pg_get_expr(d.adbin,d.adrelid), EXISTS(SELECT 1 FROM pg_index i WHERE i.indrelid=a.attrelid AND i.indisprimary AND a.attnum=ANY(i.indkey)),a.attgenerated<>'' OR a.attidentity='a' FROM pg_attribute a LEFT JOIN pg_attrdef d ON d.adrelid=a.attrelid AND d.adnum=a.attnum WHERE a.attrelid={reg}::regclass AND a.attnum>0 AND NOT a.attisdropped ORDER BY a.attnum"
            ),
            format!(
                "SELECT a.attname,n.nspname,c.relname,b.attname FROM pg_constraint k JOIN pg_class c ON c.oid=k.confrelid JOIN pg_namespace n ON n.oid=c.relnamespace JOIN pg_attribute a ON a.attrelid=k.conrelid AND a.attnum=k.conkey[1] JOIN pg_attribute b ON b.attrelid=k.confrelid AND b.attnum=k.confkey[1] WHERE k.contype='f' AND k.conrelid={reg}::regclass AND array_length(k.conkey,1)=1"
            ),
            format!(
                "SELECT indexdef FROM pg_indexes WHERE schemaname={schema} AND tablename={name}"
            ),
        ),
        _ => (
            format!(
                "SELECT COLUMN_NAME,COLUMN_TYPE,IS_NULLABLE='YES',COLUMN_DEFAULT,COLUMN_KEY='PRI',EXTRA LIKE '%GENERATED%' AND EXTRA NOT LIKE '%DEFAULT_GENERATED%' FROM information_schema.COLUMNS WHERE TABLE_SCHEMA={schema} AND TABLE_NAME={name} ORDER BY ORDINAL_POSITION"
            ),
            format!(
                "SELECT COLUMN_NAME,REFERENCED_TABLE_SCHEMA,REFERENCED_TABLE_NAME,REFERENCED_COLUMN_NAME FROM information_schema.KEY_COLUMN_USAGE WHERE TABLE_SCHEMA={schema} AND TABLE_NAME={name} AND REFERENCED_TABLE_NAME IS NOT NULL"
            ),
            format!(
                "SELECT CONCAT(INDEX_NAME,' (',GROUP_CONCAT(COLUMN_NAME ORDER BY SEQ_IN_INDEX),')') FROM information_schema.STATISTICS WHERE TABLE_SCHEMA={schema} AND TABLE_NAME={name} GROUP BY INDEX_NAME"
            ),
        ),
    };
    let mut t = Table {
        transactional: o.kind == Kind::Table
            && (!e.mysql() || o.extra.eq_ignore_ascii_case("innodb")),
        ..Table::default()
    };
    let g = db.one(&cols)?;
    for i in 0..g.rows.len() {
        let yes = |n| matches!(g.val(i, n), "t" | "1" | "true");
        t.columns.push(Column {
            name: g.val(i, 0).into(),
            ty: g.val(i, 1).into(),
            nullable: yes(2),
            default: g.rows[i].get(3).cloned().flatten(),
            key: yes(4),
            generated: yes(5),
        });
    }
    if t.columns.is_empty() {
        return Err(tr!("No accessible columns", "Erişilebilir sütun yok").into());
    }
    if let Ok(links) = db.one(&fks) {
        for i in 0..links.rows.len() {
            t.links.push((
                links.val(i, 0).into(),
                links.val(i, 1).into(),
                links.val(i, 2).into(),
                links.val(i, 3).into(),
            ));
        }
    }
    if let Ok(indexes) = db.one(&idx) {
        t.indexes = strings(&indexes).map(str::to_owned).collect();
    }
    if e == Engine::PostgreSQL && o.kind == Kind::Table {
        let parts = db.one(&format!(
            "SELECT pg_get_constraintdef(oid) FROM pg_constraint WHERE conrelid={reg}::regclass"
        ))?;
        let mut fields = t
            .columns
            .iter()
            .map(|c| {
                format!(
                    "{} {}{}{}",
                    e.ident(&c.name),
                    c.ty,
                    if c.nullable { "" } else { " NOT NULL" },
                    c.default
                        .as_ref()
                        .map(|v| format!(" DEFAULT {v}"))
                        .unwrap_or_default()
                )
            })
            .collect::<Vec<_>>();
        fields.extend(strings(&parts).map(str::to_string));
        t.ddl = format!(
            "-- {}\nCREATE TABLE {path} (\n  {}\n);",
            tr!("Structure preview", "Yapı önizlemesi"),
            fields.join(",\n  ")
        );
    } else if let Ok(def) = db.one(&definition(e, o)) {
        t.ddl = def.val(0, usize::from(e.mysql())).into();
    }
    Ok(t)
}
