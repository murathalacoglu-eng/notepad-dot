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
            "SELECT c.TABLE_SCHEMA,c.TABLE_SCHEMA,c.TABLE_NAME,c.COLUMN_NAME,t.TABLE_TYPE,coalesce(t.ENGINE,''),t.DATA_LENGTH+t.INDEX_LENGTH,t.TABLE_COLLATION,SUBSTRING_INDEX(t.TABLE_COLLATION,'_',1) FROM information_schema.COLUMNS c JOIN information_schema.TABLES t USING (TABLE_SCHEMA,TABLE_NAME) WHERE c.TABLE_SCHEMA NOT IN ('mysql','information_schema','performance_schema','sys')"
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
                info: Info {
                    bytes: g.val(i, 6).parse().ok(),
                    collation: g.val(i, 7).into(),
                    charset: g.val(i, 8).into(),
                },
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
    pub info: Info,
}
#[derive(Default, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Info {
    pub bytes: Option<u64>,
    pub collation: String,
    pub charset: String,
}
impl Object {
    pub fn same_object(&self, other: &Self) -> bool {
        self.kind == other.kind
            && self.db == other.db
            && self.schema == other.schema
            && self.name == other.name
    }
    pub fn path(&self, e: Engine) -> String {
        e.table(&self.schema, &self.name)
    }
    pub fn key(&self) -> String {
        format!(
            "{:?}",
            (&self.kind, &self.db, &self.schema, &self.name, &self.extra)
        )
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
    pub collation: String,
    pub auto: bool,
    pub charset: String,
    pub length: String,
    pub precision: String,
    pub scale: String,
    pub comment: String,
    pub extra: String,
    pub expression: String,
}
#[derive(Default, Clone, Debug)]
pub(super) struct IndexInfo {
    pub columns: Vec<String>,
    pub method: String,
    pub unique: bool,
    pub keys: Vec<(String, String)>,
}
#[derive(Default, Clone, Debug)]
pub(super) struct Table {
    pub columns: Vec<Column>,
    pub storage: Vec<(String, String)>,
    pub ddl: String,
    pub ddl_preview: Option<String>,
    pub links: Vec<(String, String, String, String)>,
    pub indexes: Vec<String>,
    pub index_details: BTreeMap<String, IndexInfo>,
    pub link_rules: Vec<(String, String, String)>,
    pub index_names: Vec<String>,
    /// Display names include constraint-backed indexes that cannot be dropped separately.
    pub index_labels: Vec<String>,
    pub triggers: Vec<[String; 4]>,
    pub partitions: Vec<[String; 4]>,
    pub transactional: bool,
    pub mysql_options: Option<(String, String)>,
}
impl Table {
    pub fn editable(&self) -> bool {
        !self.columns.is_empty() && (self.transactional || self.myisam())
    }
    pub fn myisam(&self) -> bool {
        self.mysql_options
            .as_ref()
            .is_some_and(|(name, _)| name.eq_ignore_ascii_case("MyISAM"))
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
            "SELECT SCHEMA_NAME,DEFAULT_COLLATION_NAME,DEFAULT_CHARACTER_SET_NAME FROM information_schema.SCHEMATA ORDER BY SCHEMA_NAME"
        } else {
            "SELECT datname FROM pg_database WHERE datallowconn AND NOT datistemplate AND has_database_privilege(datname,'CONNECT') ORDER BY datname"
        };
        let schemas = db.one(q)?;
        for (i, name) in strings(&schemas).enumerate() {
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
                info: Info {
                    bytes: None,
                    collation: schemas.val(i, 1).into(),
                    charset: schemas.val(i, 2).into(),
                },
            });
        }
        return Ok(objects);
    }
    if let Some(parent) = parent
        && parent.kind == Kind::Database
        && e == Engine::PostgreSQL
    {
        for name in strings(&db.one("SELECT schema_name FROM information_schema.schemata WHERE schema_name NOT LIKE 'pg_toast%' AND schema_name NOT LIKE 'pg_temp%' ORDER BY schema_name")?){
objects.push(Object{db:parent.db.clone(),schema:name.into(),name:name.into(),kind:Kind::Schema,extra:String::new(),info: Info::default()});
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
_=>format!("SELECT IF(TABLE_TYPE='VIEW','view','table'),TABLE_NAME,COALESCE(ENGINE,''),DATA_LENGTH+INDEX_LENGTH,TABLE_COLLATION,SUBSTRING_INDEX(TABLE_COLLATION,'_',1) FROM information_schema.TABLES WHERE TABLE_SCHEMA={lit}
UNION ALL SELECT LOWER(ROUTINE_TYPE),ROUTINE_NAME,'',NULL,NULL,NULL FROM information_schema.ROUTINES WHERE ROUTINE_SCHEMA={lit}
UNION ALL SELECT 'trigger',TRIGGER_NAME,'',NULL,NULL,NULL FROM information_schema.TRIGGERS WHERE TRIGGER_SCHEMA={lit}
UNION ALL SELECT 'event',EVENT_NAME,'',NULL,NULL,NULL FROM information_schema.EVENTS WHERE EVENT_SCHEMA={lit} ORDER BY 2"),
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
            info: Info {
                bytes: rows.val(i, 3).parse().ok(),
                collation: rows.val(i, 4).into(),
                charset: rows.val(i, 5).into(),
            },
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
            format!(
                "SELECT \"from\",'main',\"table\",\"to\",'FK '||id,on_delete,on_update FROM pragma_foreign_key_list({name}) ORDER BY id,seq"
            ),
            format!(
                "SELECT coalesce(s.sql,i.name),CASE WHEN s.sql IS NOT NULL THEN i.name END,i.name, x.name,i.\"unique\",'BTREE'  ,NULL,CASE WHEN x.\"desc\" THEN 'D' ELSE 'A' END FROM pragma_index_list({name}) i JOIN pragma_index_xinfo(i.name) x ON x.\"key\" LEFT JOIN sqlite_schema s ON s.type='index' AND s.name=i.name ORDER BY i.name,x.seqno"
            ),
        ),
        Engine::PostgreSQL => (
            format!(
                "SELECT a.attname,format_type(a.atttypid,a.atttypmod),NOT a.attnotnull,pg_get_expr(d.adbin,d.adrelid), EXISTS(SELECT 1 FROM pg_index i WHERE i.indrelid=a.attrelid AND i.indisprimary AND a.attnum=ANY(i.indkey)),a.attgenerated<>'' OR a.attidentity='a' FROM pg_attribute a LEFT JOIN pg_attrdef d ON d.adrelid=a.attrelid AND d.adnum=a.attnum WHERE a.attrelid={reg}::regclass AND a.attnum>0 AND NOT a.attisdropped ORDER BY a.attnum"
            ),
            format!(
                "SELECT a.attname,n.nspname,c.relname,b.attname,k.conname,k.confdeltype::text,k.confupdtype::text FROM pg_constraint k CROSS JOIN LATERAL generate_subscripts(k.conkey,1) pos JOIN pg_class c ON c.oid=k.confrelid JOIN pg_namespace n ON n.oid=c.relnamespace JOIN pg_attribute a ON a.attrelid=k.conrelid AND a.attnum=k.conkey[pos] JOIN pg_attribute b ON b.attrelid=k.confrelid AND b.attnum=k.confkey[pos] WHERE k.contype='f' AND k.conrelid={reg}::regclass ORDER BY k.conname,pos"
            ),
            format!(
                "SELECT pg_get_indexdef(i.indexrelid),CASE WHEN NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conindid=i.indexrelid) THEN c.relname END,c.relname,a.attname,i.indisunique,am.amname,NULL,CASE WHEN pg_index_column_has_property(i.indexrelid,part.pos::int,'desc') THEN 'D' WHEN pg_index_column_has_property(i.indexrelid,part.pos::int,'asc') THEN 'A' END FROM pg_index i JOIN pg_class c ON c.oid=i.indexrelid JOIN pg_am am ON am.oid=c.relam CROSS JOIN LATERAL unnest(i.indkey) WITH ORDINALITY AS part(num,pos) LEFT JOIN pg_attribute a ON a.attrelid=i.indrelid AND a.attnum=part.num WHERE i.indrelid={reg}::regclass ORDER BY c.relname,part.pos"
            ),
        ),
        _ => (
            format!(
                "SELECT COLUMN_NAME,COLUMN_TYPE,IS_NULLABLE='YES',COLUMN_DEFAULT,COLUMN_KEY='PRI',EXTRA LIKE '%GENERATED%' AND EXTRA NOT LIKE '%DEFAULT_GENERATED%',COLLATION_NAME,EXTRA LIKE '%auto_increment%',(SELECT ENGINE FROM information_schema.TABLES WHERE TABLE_SCHEMA={schema} AND TABLE_NAME={name}),(SELECT TABLE_COLLATION FROM information_schema.TABLES WHERE TABLE_SCHEMA={schema} AND TABLE_NAME={name}),CHARACTER_SET_NAME,CHARACTER_MAXIMUM_LENGTH,NUMERIC_PRECISION,NUMERIC_SCALE,COLUMN_COMMENT,EXTRA,GENERATION_EXPRESSION FROM information_schema.COLUMNS WHERE TABLE_SCHEMA={schema} AND TABLE_NAME={name} ORDER BY ORDINAL_POSITION"
            ),
            format!(
                "SELECT k.COLUMN_NAME,k.REFERENCED_TABLE_SCHEMA,k.REFERENCED_TABLE_NAME,k.REFERENCED_COLUMN_NAME,k.CONSTRAINT_NAME,r.DELETE_RULE,r.UPDATE_RULE FROM information_schema.KEY_COLUMN_USAGE k LEFT JOIN information_schema.REFERENTIAL_CONSTRAINTS r ON r.CONSTRAINT_SCHEMA=k.CONSTRAINT_SCHEMA AND r.TABLE_NAME=k.TABLE_NAME AND r.CONSTRAINT_NAME=k.CONSTRAINT_NAME WHERE k.TABLE_SCHEMA={schema} AND k.TABLE_NAME={name} AND k.REFERENCED_TABLE_NAME IS NOT NULL ORDER BY k.CONSTRAINT_NAME,k.ORDINAL_POSITION"
            ),
            format!(
                "SELECT INDEX_NAME,NULLIF(INDEX_NAME,'PRIMARY'),INDEX_NAME,COLUMN_NAME,NON_UNIQUE=0,INDEX_TYPE,SUB_PART,COLLATION FROM information_schema.STATISTICS WHERE TABLE_SCHEMA={schema} AND TABLE_NAME={name} ORDER BY INDEX_NAME,SEQ_IN_INDEX"
            ),
        ),
    };
    let mut t = Table {
        transactional: o.kind == Kind::Table
            && (!e.mysql() || o.extra.eq_ignore_ascii_case("innodb")),
        ..Table::default()
    };
    let g = match db.one(&cols) {
        // Legacy MySQL catalogs may predate generated columns.
        Err(_) if e.mysql() => db.one(&cols.replace(",GENERATION_EXPRESSION FROM", " FROM"))?,
        result => result?,
    };
    if g.truncated {
        return Err(invalid());
    }
    if e.mysql() {
        t.transactional = o.kind == Kind::Table && g.val(0, 8).eq_ignore_ascii_case("InnoDB");
        if o.kind == Kind::Table {
            t.mysql_options = Some((g.val(0, 8).into(), g.val(0, 9).into()));
            if let Ok(stats) = db.one(&format!(
                "SELECT ROW_FORMAT,AUTO_INCREMENT,AVG_ROW_LENGTH,DATA_LENGTH,INDEX_LENGTH,CREATE_OPTIONS,TABLE_COMMENT FROM information_schema.TABLES WHERE TABLE_SCHEMA={schema} AND TABLE_NAME={name}"
            )) {
                for (i,key) in ["ROW_FORMAT","AUTO_INCREMENT","AVG_ROW_LENGTH","DATA_LENGTH","INDEX_LENGTH","CREATE_OPTIONS","COMMENT"].into_iter().enumerate() {
                    let value=stats.val(0,i);
                    if !value.is_empty(){t.storage.push((key.into(),value.into()));}
                }
            }
        }
    }
    for i in 0..g.rows.len() {
        let yes = |n| matches!(g.val(i, n), "t" | "1" | "true");
        t.columns.push(Column {
            name: g.val(i, 0).into(),
            ty: g.val(i, 1).into(),
            nullable: yes(2),
            default: g.rows[i].get(3).cloned().flatten(),
            key: yes(4),
            generated: yes(5),
            collation: g.val(i, 6).into(),
            auto: yes(7),
            charset: g.val(i, 10).into(),
            length: g.val(i, 11).into(),
            precision: g.val(i, 12).into(),
            scale: g.val(i, 13).into(),
            comment: g.val(i, 14).into(),
            extra: g.val(i, 15).into(),
            expression: g.val(i, 16).into(),
        });
    }
    if t.columns.is_empty() {
        return Err(tr!("No accessible columns", "Erişilebilir sütun yok").into());
    }
    if let Ok(links) = db.one(&fks) {
        for i in 0..links.rows.len() {
            let rule = |s: &str| {
                match s {
                    "a" => "NO ACTION",
                    "c" => "CASCADE",
                    "d" => "SET DEFAULT",
                    "n" => "SET NULL",
                    "r" => "RESTRICT",
                    _ => s,
                }
                .to_owned()
            };
            t.link_rules.push((
                links.val(i, 4).into(),
                rule(links.val(i, 5)),
                rule(links.val(i, 6)),
            ));
            t.links.push((
                links.val(i, 0).into(),
                links.val(i, 1).into(),
                links.val(i, 2).into(),
                links.val(i, 3).into(),
            ));
        }
    }
    if let Ok(indexes) = db.one(&idx) {
        for (i, row) in indexes.rows.iter().enumerate() {
            let label = indexes.val(i, 2);
            if !t.index_details.contains_key(label) {
                t.index_labels.push(label.into());
                if let Some(Some(name)) = row.get(1) {
                    t.index_names.push(name.clone());
                }
                t.indexes.push(indexes.val(i, 0).into());
            }
            let detail = t
                .index_details
                .entry(label.to_owned())
                .or_insert_with(|| IndexInfo {
                    unique: matches!(indexes.val(i, 4), "1" | "t" | "true"),
                    method: indexes.val(i, 5).to_ascii_uppercase(),
                    ..IndexInfo::default()
                });
            detail.keys.push((
                indexes.val(i, 6).into(),
                match indexes.val(i, 7) {
                    "A" => "ASC",
                    "D" => "DESC",
                    _ => "",
                }
                .into(),
            ));
            detail.columns.push(
                row.get(3)
                    .and_then(Option::as_deref)
                    .unwrap_or("…")
                    .to_owned(),
            );
        }
        if e.mysql() {
            for (i, label) in t.index_labels.iter().enumerate() {
                let details = &t.index_details[label];
                t.indexes[i] = format!(
                    "{}{} ({}) · {}",
                    if details.unique { "UNIQUE " } else { "" },
                    label,
                    details.columns.join(", "),
                    details.method
                );
            }
        }
    }
    let triggers = match e {
        Engine::SQLite => {
            format!(
                "SELECT name,'','',sql FROM sqlite_schema WHERE type='trigger' AND tbl_name={name} ORDER BY name"
            )
        }
        Engine::PostgreSQL => format!(
            "SELECT tgname,'','',pg_get_triggerdef(oid) FROM pg_trigger WHERE NOT tgisinternal AND tgrelid={reg}::regclass"
        ),
        _ => format!(
            "SELECT TRIGGER_NAME,ACTION_TIMING,EVENT_MANIPULATION,ACTION_STATEMENT FROM information_schema.TRIGGERS WHERE TRIGGER_SCHEMA={schema} AND EVENT_OBJECT_TABLE={name} ORDER BY TRIGGER_NAME"
        ),
    };
    let entries = |g: &Grid| {
        (0..g.rows.len())
            .map(|i| std::array::from_fn(|k| g.val(i, k).to_owned()))
            .collect::<Vec<[String; 4]>>()
    };
    if let Ok(g) = db.one(&triggers) {
        t.triggers = entries(&g);
    }
    if e != Engine::SQLite && o.kind == Kind::Table {
        let partitions = if e.mysql() {
            format!(
                "SELECT PARTITION_NAME,PARTITION_METHOD,TABLE_ROWS,CONCAT_WS(' · ',PARTITION_EXPRESSION,PARTITION_DESCRIPTION) FROM information_schema.PARTITIONS WHERE TABLE_SCHEMA={schema} AND TABLE_NAME={name} AND PARTITION_NAME IS NOT NULL ORDER BY PARTITION_ORDINAL_POSITION"
            )
        } else {
            format!(
                "SELECT inhrelid::regclass::text,'','',pg_get_expr(c.relpartbound,c.oid) FROM pg_inherits JOIN pg_class c ON c.oid=inhrelid WHERE inhparent={reg}::regclass"
            )
        };
        if let Ok(g) = db.one(&partitions) {
            t.partitions = entries(&g);
        }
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
        // SQLite stores the original, often single-line CREATE. Format only the
        // inspector copy, off the UI thread. Copy and script use the exact DDL.
        if e == Engine::SQLite && (80..16_384).contains(&t.ddl.len()) && !t.ddl.contains('\n') {
            t.ddl_preview = crate::code::beautify::database_sql(&t.ddl, false);
        }
    }
    Ok(t)
}
