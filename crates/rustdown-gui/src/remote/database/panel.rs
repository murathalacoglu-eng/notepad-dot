use super::*;
#[cfg(test)]
mod perf_tests;
#[derive(Default)]
pub struct Tree {
    cache: BTreeMap<String, Arc<Vec<Object>>>,
    // At most one filter per loaded folder. Store indices, never duplicate objects.
    filtered: BTreeMap<String, Filtered>,
    match_query: Option<(String, bool)>,
    expanded: BTreeSet<String>,
    loading: Option<(String, Worker)>,
    selected: Option<Object>,
    matches: Option<(String, Vec<Object>)>,
}
struct Filtered {
    term: String,
    language: u8,
    indices: Arc<Vec<usize>>,
}
impl Tree {
    fn has_name(&mut self, term: &str) -> bool {
        if let Some((last, found)) = &self.match_query
            && last == term
        {
            return *found;
        }
        let found = self
            .cache
            .values()
            .flat_map(|v| v.iter())
            .any(|o| folded(&o.name).contains(term));
        self.match_query = Some((term.to_owned(), found));
        found
    }
    fn matching(&mut self, key: &str, items: &[Object], term: &str) -> Option<Arc<Vec<usize>>> {
        if term.is_empty() {
            return None;
        }
        let language = crate::i18n::current();
        if let Some(last) = self.filtered.get(key)
            && last.term == term
            && last.language == language
        {
            return Some(last.indices.clone());
        }
        let indices = Arc::new(
            items
                .iter()
                .enumerate()
                .filter_map(|(i, o)| {
                    (o.kind.container()
                        || folded(&format!("{}/{} {}", o.schema, o.name, o.kind.label()))
                            .contains(term))
                    .then_some(i)
                })
                .collect::<Vec<_>>(),
        );
        self.filtered.insert(
            key.to_owned(),
            Filtered {
                term: term.to_owned(),
                language,
                indices: indices.clone(),
            },
        );
        Some(indices)
    }

    pub(super) fn loaded(items: Vec<Object>) -> Self {
        let mut tree = Self::default();
        tree.expanded.insert(String::new());
        tree.cache.insert(String::new(), Arc::new(items));
        tree
    }
    pub(super) fn container(&self, p: &Profile, changed: Kind) -> Option<Object> {
        let kind = match (p.engine, changed) {
            (Engine::SQLite, _) | (_, Kind::Database) => return None,
            (Engine::PostgreSQL, k) if k != Kind::Schema => Kind::Schema,
            _ => Kind::Database,
        };
        self.cache
            .values()
            .flat_map(|items| items.iter())
            .find(|o| {
                o.kind == kind
                    && o.db == p.database
                    && (kind == Kind::Database
                        || o.schema
                            == if p.schema.is_empty() {
                                "public"
                            } else {
                                &p.schema
                            })
            })
            .cloned()
    }
    pub(super) fn connected(&self) -> bool {
        self.expanded.contains("") && self.cache.contains_key("")
    }
    pub const fn busy(&self) -> bool {
        self.loading.is_some()
    }
    fn poll(&mut self) -> Option<Result<()>> {
        let (key, task) = self.loading.as_mut()?;
        let result = task.poll()?;
        let key = key.clone();
        self.loading = None;
        Some(match result {
            Ok(Reply::List(items)) => {
                if let Some(term) = key.strip_prefix("search:") {
                    self.matches = Some((term.to_owned(), items));
                } else {
                    self.filtered.remove(&key);
                    self.match_query = None;
                    if let Some(old) = self.selected.as_ref()
                        && self.cache.get(&key).is_some_and(|prev| prev.contains(old))
                    {
                        self.selected = items.iter().find(|o| o.same_object(old)).cloned();
                    }
                    self.cache.insert(key, Arc::new(items));
                }
                Ok(())
            }
            Err(e) => {
                if !self.cache.contains_key(&key) {
                    self.expanded.remove(&key);
                }
                Err(e)
            }
            _ => Err(invalid()),
        })
    }
    pub(super) fn siblings(&self, current: &Object) -> Vec<&Object> {
        self.cache
            .values()
            .flat_map(|v| v.iter())
            .filter(|o| o.kind.readable() && o.db == current.db && o.schema == current.schema)
            .collect()
    }
    pub fn names(&self, p: &Profile) -> impl Iterator<Item = String> + '_ {
        let db = p.database.clone();
        let e = p.engine;
        self.cache
            .values()
            .flat_map(|v| v.iter())
            .filter(move |o| o.db == db || e == Engine::SQLite)
            .map(move |o| o.path(e))
    }
}
impl Book {
    pub(super) fn touch(&mut self, id: &str) {
        self.recent.retain(|s| s != id);
        self.recent.insert(0, id.into());
        self.recent.truncate(12);
    }
    pub fn paths(&self) -> BTreeSet<String> {
        let mut groups = BTreeSet::new();
        for mut g in self
            .groups
            .iter()
            .map(String::as_str)
            .chain(self.entries.iter().map(|p| p.group.as_str()))
        {
            while !g.is_empty() && groups.insert(g.to_string()) {
                g = parent(g);
            }
        }
        groups
    }
}
#[derive(Clone)]
struct Drag(String);
#[derive(Clone)]
pub struct TableDrag(pub String, pub String);
enum Action {
    Select,
    Security(Option<Object>),
    Refresh,
    Search,
    Expand(Option<Object>, bool),
    Open(Object),
    New(Option<Object>),
    Design(Option<Object>),
    Quick(Option<Object>, designer::Task, &'static str),
    Add,
    Find,
    Check(Object),
    Script(Object, &'static str),
    Details(Option<Object>),
    Properties(Option<Object>),
    Reload(Option<Object>),
    Launch(Option<Object>, tabs::Launch),
    SelectObject(Object),
    Edit,
    Rename,
    Remove,
    Copy,
    Favorite,
    Close,
}
impl Workspace {
    pub(super) fn expand(
        &mut self,
        ctx: &Context,
        book: &mut Book,
        accounts: &[Account],
        p: &Profile,
        obj: Option<Object>,
        refresh: bool,
    ) {
        let key = obj.as_ref().map(Object::key).unwrap_or_default();
        let mut entry = self.credentials(p);
        entry.readonly = entry.locked();
        if let Some(o) = &obj {
            entry = o.target(&entry);
        }
        let tree = self.trees.entry(p.id.clone()).or_default();
        if !refresh && tree.expanded.remove(&key) {
            return;
        }
        if !refresh && tree.cache.contains_key(&key) {
            tree.expanded.insert(key);
            return;
        }
        if let Some((loading, _)) = &tree.loading {
            if *loading == key {
                tree.expanded.insert(key);
            } else {
                self.notice = tr!("Loading…", "Yükleniyor…").into();
            }
            return;
        }
        let mut worker = Worker::new(entry, ssh(accounts, p), ctx);
        if let Err(e) = worker.submit(Job::List(obj)) {
            self.notice = e;
            return;
        }
        tree.expanded.insert(key.clone());
        tree.loading = Some((key, worker));
        self.notice.clear();
        book.touch(&p.id);
        self.dirty = true;
    }
    pub(super) fn poll_trees(&mut self, ctx: &Context, book: &Book) {
        let mut review = None;
        for (id, tree) in &mut self.trees {
            if let Some(r) = tree.poll() {
                if let Err(msg) = r {
                    if self.dialog.is_none() && certificate::issuer_error(&msg) {
                        review = book.get(id).filter(|p| p.tls);
                    }
                    self.notice = msg;
                } else if self.notice == tr!("Loading…", "Yükleniyor…") {
                    self.notice.clear();
                }
            }
        }
        if let Some(p) = review {
            self.review_server(ctx, p);
        }
    }
    fn act(&mut self, ctx: &Context, book: &mut Book, accounts: &[Account], p: Profile, a: Action) {
        self.selected.clone_from(&p.id);
        self.group.clone_from(&p.group);
        let target = |o: Option<&Object>| o.map_or_else(|| p.clone(), |o| o.target(&p));
        match a {
            Action::Search => {
                let mut entry = self.credentials(&p);
                entry.readonly = entry.locked();
                let tree = self.trees.entry(p.id.clone()).or_default();
                let term = folded(self.search.trim());
                let mut w = Worker::new(entry, ssh(accounts, &p), ctx);
                if let Err(e) = w.submit(Job::Search(term.clone())) {
                    self.notice = e;
                } else {
                    tree.loading = Some((format!("search:{term}"), w));
                    self.notice.clear();
                }
            }
            Action::Refresh => {
                if let Some(selected) = self.trees.get(&p.id).and_then(|t| t.selected.as_ref())
                    && selected.kind.readable()
                {
                    for page in self.pages.values_mut() {
                        page.refresh_matching(&p, selected);
                    }
                }
                let obj = self.trees.get(&p.id).and_then(|t| {
                    let o = t.selected.as_ref()?;
                    if o.kind.container() {
                        Some(o.clone())
                    } else {
                        t.container(&o.target(&p), o.kind)
                    }
                });
                self.expand(ctx, book, accounts, &p, obj, true);
            }
            Action::Select => {
                if let Some(t) = self.trees.get_mut(&p.id) {
                    t.selected = None;
                }
            }
            Action::Expand(obj, refresh) => {
                self.trees
                    .entry(p.id.clone())
                    .or_default()
                    .selected
                    .clone_from(&obj);
                self.expand(ctx, book, accounts, &p, obj, refresh);
            }
            Action::SelectObject(o) => self.trees.entry(p.id).or_default().selected = Some(o),
            Action::New(o) => {
                self.open = Some(Open::Sql(
                    self.credentials(&target(o.as_ref())),
                    String::new(),
                ));
            }
            Action::Open(o) => {
                self.trees.entry(p.id.clone()).or_default().selected = Some(o.clone());
                let entry = self.credentials(&o.target(&p));
                self.open = Some(if o.kind.readable() {
                    Open::Launch(entry, Some(o), tabs::Launch::View(0))
                } else {
                    Open::Sql(entry, catalog::definition(p.engine, &o))
                });
            }
            Action::Design(o) => {
                self.dialog = Some(Dialog::Design(Box::new(Design::new(
                    self.credentials(&target(o.as_ref())),
                    o,
                ))));
            }
            Action::Security(obj) => {
                self.open = Some(Open::Security(self.credentials(&target(obj.as_ref())), obj));
            }
            Action::Add => self.add_menu(),
            Action::Find => self.find_object = true,
            Action::Properties(obj) => {
                self.trees.entry(p.id).or_default().selected = obj;
                self.hide_props = false;
            }
            Action::Reload(obj) => {
                self.trees.entry(p.id.clone()).or_default().selected = obj;
                self.act(ctx, book, accounts, p, Action::Refresh);
            }
            Action::Details(obj) => {
                let entry = self.credentials(&target(obj.as_ref()));
                let q=match obj.as_ref(){
 Some(o) if o.kind.readable()=>{self.open=Some(Open::Launch(entry,Some(o.clone()),tabs::Launch::View(5)));return;}
 Some(o) if o.kind.container()&&p.engine.mysql()=>format!("SELECT TABLE_NAME,ENGINE,TABLE_ROWS,DATA_LENGTH,INDEX_LENGTH,TABLE_COLLATION,TABLE_COMMENT FROM information_schema.TABLES WHERE TABLE_SCHEMA={} ORDER BY TABLE_NAME",sql::literal(p.engine,&o.name)),
 Some(o) if !o.kind.container()=>catalog::definition(p.engine,o),
 _ if p.engine.mysql()=>"SELECT VERSION(),CURRENT_USER(),DATABASE(),@@character_set_connection,@@collation_connection".into(),
 _ if p.engine==Engine::SQLite=>"SELECT sqlite_version(); PRAGMA encoding; PRAGMA database_list;".into(),
 _=>"SELECT version(),current_user,current_database(),current_schema()".into(),
 };
                self.open = Some(Open::Review(entry, q));
            }
            Action::Script(obj, kind) => {
                let path = obj.path(p.engine);
                let q = match kind {
                    "FLUSH" => format!("FLUSH TABLES {path};"),
                    "SELECT" => format!("SELECT * FROM {path} LIMIT 200;"),
                    "COUNT" => format!("SELECT COUNT(*) FROM {path};"),
                    "ANALYZE" if p.engine.mysql() => format!("ANALYZE TABLE {path};"),
                    "ANALYZE" => format!("ANALYZE {path};"),
                    "CHECK DATABASE" => format!(
                        "SELECT CONCAT('CHECK TABLE ', CHAR(96), REPLACE(TABLE_SCHEMA, CHAR(96), REPEAT(CHAR(96),2)),CHAR(96),'.',CHAR(96), REPLACE(TABLE_NAME,CHAR(96),REPEAT(CHAR(96),2)),CHAR(96),';') AS maintenance_sql FROM information_schema.TABLES WHERE TABLE_TYPE='BASE TABLE' AND TABLE_SCHEMA={}",
                        sql::literal(p.engine, &obj.name)
                    ),
                    _ if obj.kind == Kind::Database && p.engine.mysql() => {
                        format!("SHOW CREATE DATABASE {};", p.engine.ident(&obj.name))
                    }
                    _ => catalog::definition(p.engine, &obj),
                };
                let dest = self.credentials(&obj.target(&p));
                self.open = Some(
                    if matches!(
                        kind,
                        "FLUSH" | "ANALYZE" | "COUNT" | "CHECK DATABASE" | "DDL"
                    ) {
                        Open::Review(dest, q)
                    } else {
                        Open::Sql(dest, q)
                    },
                );
            }
            Action::Check(obj) => {
                let path = obj.path(p.engine);
                let q = match p.engine {
                    Engine::SQLite => {
                        format!("PRAGMA integrity_check({});", p.engine.ident(&obj.name))
                    }
                    Engine::PostgreSQL => format!(
                        "SELECT pg_size_pretty(pg_total_relation_size({}::regclass));",
                        sql::literal(p.engine, &path)
                    ),
                    _ => format!("CHECK TABLE {path};"),
                };
                self.open = Some(Open::Review(self.credentials(&obj.target(&p)), q));
            }
            Action::Launch(obj, mode) => {
                self.trees
                    .entry(p.id.clone())
                    .or_default()
                    .selected
                    .clone_from(&obj);
                self.open = Some(Open::Launch(
                    self.credentials(&target(obj.as_ref())),
                    obj.filter(|o| o.kind.readable()),
                    mode,
                ));
            }
            Action::Quick(o, task, op) => {
                use designer::Task as T;
                if let Some(table) = o.as_ref().filter(|obj| obj.kind == Kind::Table) {
                    let view = match task {
                        T::Column => Some(1),
                        T::Index => Some(4),
                        T::Key if p.engine != Engine::SQLite => Some(2),
                        T::Convert if op != "CHECK" => Some(5),
                        _ => None,
                    };
                    if let Some(view) = view {
                        self.open = Some(Open::Launch(
                            self.credentials(&table.target(&p)),
                            o,
                            tabs::Launch::Edit(view, task, op),
                        ));
                        return;
                    }
                }
                let draft =
                    Design::new(self.credentials(&target(o.as_ref())), o).operation(task, op);
                if task == designer::Task::Table || task == designer::Task::Database && op != "DROP"
                {
                    self.open = Some(Open::Draft(Box::new(draft)));
                } else {
                    self.dialog = Some(Dialog::Design(Box::new(draft)));
                }
            }
            Action::Edit => self.edit(&p),
            Action::Rename => {
                self.rename = Some(crate::remote::rename::Prompt::new(&p.id, &p.name));
            }
            Action::Copy => {
                let mut item = p;
                item.id = vault::unique();
                item.name += " (2)";
                item.password.zeroize();
                self.edit(&item);
            }
            Action::Remove => self.dialog = Some(Dialog::Remove(p.id)),
            Action::Favorite => {
                let mut item = p;
                item.favorite = !item.favorite;
                book.put(item);
                self.dirty = true;
            }
            Action::Close => {
                self.trees.remove(&p.id);
            }
        }
    }
}
impl Profile {
    fn copy_fields(&self) -> crate::remote::credentials::Fields<'_> {
        use crate::remote::credentials::Fields;
        if self.engine == Engine::SQLite {
            Fields::file(&self.id, &self.database)
        } else {
            Fields::server(&self.id, &self.host, self.port, &self.user, &self.password)
        }
    }
}

fn context(ui: &mut Ui, p: &Profile, o: Option<&Object>, action: &mut Option<Action>) {
    use crate::menu::{self, Symbol as S};
    use designer::Task as T;
    use tabs::Launch as L;
    menu::popup_style(ui.style_mut());
    ui.set_min_width(222.);
    let mut item = |ui: &mut Ui, icon: S, name: &str, a: Action| {
        if icon.row(ui, name) {
            *action = Some(a);
            ui.close();
        }
    };
    let quick = |task, op| Action::Quick(o.cloned(), task, op);
    let launch = |mode| Action::Launch(o.cloned(), mode);
    let writable = !p.readonly;
    let db = o.is_some_and(|obj| obj.kind == Kind::Database);
    let table = o.is_some_and(|obj| obj.kind == Kind::Table);
    let can_create = writable && (o.is_some() || !p.engine.mysql() || !p.database.is_empty());
    if o.is_none() {
        item(
            ui,
            S::Add,
            tr!("New connection", "Yeni bağlantı"),
            Action::Add,
        );
        item(
            ui,
            S::Edit,
            tr!("Edit connection", "Bağlantıyı düzenle"),
            Action::Edit,
        );
        item(
            ui,
            S::Rename,
            tr!("Rename", "Yeniden adlandır"),
            Action::Rename,
        );
        item(
            ui,
            S::Disconnect,
            tr!("Close tree connection", "Ağaç bağlantısını kapat"),
            Action::Close,
        );
        item(
            ui,
            S::Duplicate,
            tr!("Create similar connection", "Benzer bağlantı oluştur"),
            Action::Copy,
        );
        item(ui, S::Favorite, tr!("Favorite", "Favori"), Action::Favorite);
        p.copy_fields().menu(ui);
        ui.separator();
    }
    if let Some(obj) = o.filter(|v| !v.kind.container()) {
        if table && writable {
            item(
                ui,
                S::Add,
                tr!("New table", "Yeni tablo"),
                quick(T::Table, ""),
            );
        }
        if obj.kind.readable() {
            item(
                ui,
                S::Edit,
                tr!("Edit table", "Tabloyu düzenle"),
                launch(L::View(1)),
            );
            item(
                ui,
                S::Open,
                tr!("Retrieve data", "Verileri getir"),
                launch(L::View(0)),
            );
            item(
                ui,
                S::Terminal,
                tr!("Show definition", "SQL tanımını göster"),
                launch(L::View(3)),
            );
        } else {
            item(
                ui,
                S::Terminal,
                tr!("Definition query", "Tanım sorgusu"),
                Action::Open(obj.clone()),
            );
        }
        if table && writable {
            menu::submenu(ui, tr!("Table design", "Tablo tasarımı"), |ui| {
                for (label, t, op) in [
                    (tr!("Add column", "Sütun ekle"), T::Column, "ADD"),
                    (
                        tr!("Rename column", "Sütunu yeniden adlandır"),
                        T::Column,
                        "RENAME",
                    ),
                    (tr!("Add index", "İndeks ekle"), T::Index, "INDEX"),
                    (tr!("Unique index", "Benzersiz indeks"), T::Index, "UNIQUE"),
                    (tr!("Remove index", "İndeks kaldır"), T::Index, "DROP"),
                    (
                        tr!("Keys and constraints", "Anahtar ve kısıtlar"),
                        T::Key,
                        "PRIMARY KEY",
                    ),
                    (tr!("Conversion", "Dönüşüm"), T::Convert, "CHECK"),
                ] {
                    item(ui, S::Edit, label, quick(t, op));
                }
                if p.engine.mysql() {
                    item(
                        ui,
                        S::Edit,
                        tr!("Change engine", "Motoru değiştir"),
                        quick(T::Convert, "ENGINE"),
                    );
                    item(
                        ui,
                        S::Edit,
                        tr!(
                            "Character set and collation",
                            "Karakter kümesi ve karşılaştırma"
                        ),
                        quick(T::Convert, "DEFAULT"),
                    );
                }
            });
        }
        if obj.kind.readable() {
            ui.separator();
            item(
                ui,
                S::Download,
                tr!("Export data…", "Verileri dışa aktar…"),
                launch(L::Export),
            );
            if table && writable {
                item(
                    ui,
                    S::Upload,
                    tr!("Import data…", "Verileri içe aktar…"),
                    launch(L::Import),
                );
            }
        }
        if obj.kind.readable() {
            menu::submenu(ui, tr!("Send to", "Gönder"), |ui| {
                item(
                    ui,
                    S::Terminal,
                    tr!("SQL editor · SELECT", "SQL editörü · SELECT"),
                    Action::Script(obj.clone(), "SELECT"),
                );
                item(
                    ui,
                    S::Info,
                    tr!("Count rows", "Kayıt sayısı"),
                    Action::Script(obj.clone(), "COUNT"),
                );
                item(ui, S::Download, tr!("File…", "Dosya…"), launch(L::Export));
            });
        }
        if table {
            menu::submenu(ui, tr!("Maintenance", "Bakım"), |ui| {
                if writable {
                    item(
                        ui,
                        S::Refresh,
                        tr!("Analyze…", "Analiz et…"),
                        Action::Script(obj.clone(), "ANALYZE"),
                    );
                    if p.engine.mysql() {
                        item(
                            ui,
                            S::Refresh,
                            "Flush…",
                            Action::Script(obj.clone(), "FLUSH"),
                        );
                    }
                }
                item(
                    ui,
                    S::Info,
                    tr!("Table maintenance", "Tablo bakımı"),
                    Action::Check(obj.clone()),
                );
            });
            if writable {
                item(
                    ui,
                    S::Duplicate,
                    tr!("Duplicate table…", "Tabloyu çoğalt…"),
                    quick(T::Manage, "COPY"),
                );
                item(
                    ui,
                    S::Rename,
                    tr!("Rename table…", "Tabloyu yeniden adlandır…"),
                    quick(T::Manage, "RENAME"),
                );
            }
        }
    } else {
        if o.is_some() {
            item(
                ui,
                S::Terminal,
                tr!("New SQL", "Yeni SQL"),
                Action::New(o.cloned()),
            );
        }
        if can_create {
            menu::submenu(ui, tr!("New object", "Yeni nesne"), |ui| {
                item(
                    ui,
                    S::Add,
                    tr!("New table", "Yeni tablo"),
                    quick(T::Table, ""),
                );
                item(
                    ui,
                    S::Add,
                    tr!("New view", "Yeni görünüm"),
                    quick(T::View, "CREATE"),
                );
                item(
                    ui,
                    S::Add,
                    tr!("Trigger", "Tetikleyici"),
                    quick(T::Code, "TRIGGER"),
                );
                if p.engine != Engine::SQLite {
                    item(
                        ui,
                        S::Add,
                        tr!("Function", "Fonksiyon"),
                        quick(T::Code, "FUNCTION"),
                    );
                    item(
                        ui,
                        S::Add,
                        tr!("Procedure", "Prosedür"),
                        quick(T::Code, "PROCEDURE"),
                    );
                }
                if p.engine == Engine::PostgreSQL {
                    item(
                        ui,
                        S::Add,
                        tr!("Schema", "Şema"),
                        quick(T::Schema, "CREATE"),
                    );
                }
            });
        }
        if writable && p.engine != Engine::SQLite {
            item(
                ui,
                S::Add,
                tr!("New database", "Yeni veritabanı"),
                quick(T::Database, "CREATE"),
            );
            if db {
                item(
                    ui,
                    S::Edit,
                    tr!("Edit database", "Veritabanını düzenle"),
                    quick(
                        T::Database,
                        if p.engine.mysql() { "ALTER" } else { "OWNER" },
                    ),
                );
            }
        }
        if o.is_none() {
            item(
                ui,
                S::Terminal,
                tr!("New SQL", "Yeni SQL"),
                Action::New(None),
            );
        }
        ui.separator();
        if p.engine == Engine::SQLite {
            item(
                ui,
                S::Info,
                tr!("Check integrity", "Bütünlük denetimi"),
                quick(T::Check, ""),
            );
        } else {
            item(
                ui,
                S::Info,
                tr!("Server tools", "Sunucu araçları"),
                quick(T::Monitor, ""),
            );
        }
        if !p.database.is_empty() || db {
            menu::submenu(
                ui,
                tr!("Backup and restore", "Yedekle ve geri yükle"),
                |ui| {
                    item(
                        ui,
                        S::Download,
                        tr!("Backup…", "Yedekle…"),
                        launch(L::Backup),
                    );
                    if writable && p.engine != Engine::SQLite {
                        item(
                            ui,
                            S::Upload,
                            tr!("Restore…", "Geri yükle…"),
                            launch(L::Restore),
                        );
                    }
                },
            );
        }
        if let Some(obj) = o.filter(|v| v.kind == Kind::Database && p.engine.mysql()) {
            item(
                ui,
                S::Terminal,
                tr!("Create script", "Oluşturma betiği"),
                Action::Script(obj.clone(), "DDL"),
            );
            item(
                ui,
                S::Info,
                tr!("Table maintenance scripts", "Tablo bakım betikleri"),
                Action::Script(obj.clone(), "CHECK DATABASE"),
            );
        }
        item(ui, S::Search, tr!("Find object", "Nesne bul"), Action::Find);
    }
    ui.separator();
    if o.is_some_and(|obj| !obj.kind.container()) {
        item(
            ui,
            S::Terminal,
            tr!("New SQL", "Yeni SQL"),
            Action::New(o.cloned()),
        );
    }
    item(
        ui,
        S::Edit,
        tr!("Design and scripts", "Tasarım ve SQL betikleri"),
        Action::Design(o.cloned()),
    );
    if p.engine != Engine::SQLite {
        item(
            ui,
            S::Connect,
            tr!("Accounts and privileges", "Hesap ve yetkiler"),
            Action::Security(o.cloned()),
        );
    }
    item(
        ui,
        S::Info,
        tr!("Show details", "Ayrıntıları göster"),
        Action::Details(o.cloned()),
    );
    if let Some(obj) = o
        && S::Copy.row(ui, tr!("Copy name", "Adı kopyala"))
    {
        ui.ctx().copy_text(obj.name.clone());
        ui.close();
    }
    ui.separator();
    if writable && table {
        item(
            ui,
            S::Delete,
            tr!("Empty table…", "Tabloyu boşalt…"),
            quick(
                T::Manage,
                if p.engine == Engine::SQLite {
                    "DELETE"
                } else {
                    "TRUNCATE"
                },
            ),
        );
    }
    if writable && (table || db) {
        item(
            ui,
            S::Delete,
            if db {
                tr!("Drop database…", "Veritabanını sil…")
            } else {
                tr!("Drop table…", "Tabloyu sil…")
            },
            quick(T::Manage, "DROP"),
        );
    }
    if o.is_none() {
        item(
            ui,
            S::Delete,
            tr!("Remove profile…", "Profili kaldır…"),
            Action::Remove,
        );
    }
    item(
        ui,
        S::Info,
        tr!("Properties", "Özellikler"),
        Action::Properties(o.cloned()),
    );
    if S::Refresh.key(ui, tr!("Refresh", "Yenile"), "F5", true) {
        *action = Some(Action::Reload(o.cloned()));
        ui.close();
    }
}
fn size(bytes: u64) -> String {
    let mut n = bytes as f64;
    for unit in ["B", "KB", "MB", "GB"] {
        if n < 1024. {
            return format!("{n:.1} {unit}");
        }
        n /= 1024.;
    }
    format!("{n:.1} TB")
}
fn properties(ui: &mut Ui, p: &Profile, tree: Option<&Tree>) {
    let obj = tree.and_then(|t| t.selected.as_ref());
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.;
        let mut prop = |key: &str, v: &str| {
            if !v.is_empty() {
                super::grid::schema::pair(ui, key, v);
            }
        };
        prop(
            tr!("Object name", "Nesne adı"),
            obj.map_or(&p.name, |o| &o.name),
        );
        if let Some(o) = obj {
            prop(tr!("Type", "Tür"), o.kind.sql());
            if !o.kind.container() {
                prop("DB", &o.db);
            }
            if o.kind == Kind::Table && p.engine.mysql() {
                prop("Engine", &o.extra);
            }
            prop("Charset", &o.info.charset);
            prop("Collation", &o.info.collation);
            if let Some(bytes) = o.info.bytes {
                prop(tr!("Size ≈", "Boyut ≈"), &size(bytes));
            }
        } else {
            prop("DB", &p.database);
            prop(tr!("Environment", "Ortam"), p.environment.title());
        }
    });
}
// Rows outside the scroll window still reserve space and widget IDs so
// changing the scroll offset doesn't move selection or drag targets.
fn skip_rows(ui: &mut Ui, n: usize, pitch: f32) {
    if n > 0 {
        ui.add_space(n as f32 * pitch);
        ui.skip_ahead_auto_ids(n);
    }
}
fn objects(
    ui: &mut Ui,
    p: &Profile,
    tree: &mut Tree,
    key: &str,
    depth: usize,
    search: &str,
    action: &mut Option<Action>,
) {
    let Some(children) = tree.cache.get(key).cloned() else {
        return;
    };

    if children.is_empty() && search.is_empty() {
        ui.horizontal(|ui| {
            ui.add_space(10. * depth.min(12) as f32);
            ui.weak(tr!("No objects yet", "Henüz nesne yok"));
            if p.engine == Engine::SQLite
                && !p.locked()
                && ui
                    .small_button(tr!("＋ New table", "＋ Yeni tablo"))
                    .clicked()
            {
                *action = Some(Action::Quick(None, designer::Task::Table, ""));
            }
        });
    }
    let indices = tree.matching(key, &children, search);
    let total = indices.as_ref().map_or(children.len(), |v| v.len());
    let object = |i: usize| &children[indices.as_ref().map_or(i, |v| v[i])];
    let mut cursor = 0;
    while cursor < total {
        let first = cursor;
        let kind = object(first).kind;
        let container = kind.container();
        cursor += 1;
        while cursor < total && object(cursor).kind == kind {
            cursor += 1;
        }
        let mut lo = first;
        let mut hi = cursor;
        let pitch = super::super::work::tree::ROW_HEIGHT + ui.spacing().item_spacing.y;
        if !container {
            let group = format!("{key}/{}", kind.sql());
            let closed = tree.expanded.contains(&group);
            if row(
                ui,
                Node::Folder(closed),
                depth,
                &format!("{} ({})", kind.label(), cursor - first),
                false,
            )
            .clicked()
            {
                if closed {
                    tree.expanded.remove(&group);
                } else {
                    tree.expanded.insert(group);
                }
            }
            if closed && search.is_empty() {
                continue;
            }
            let top = ui.next_widget_position().y;
            let clip = ui.clip_rect();
            let above = (((clip.top() - top) / pitch).floor() as usize).saturating_sub(1);
            let shown = (((clip.bottom() - top) / pitch).ceil() as usize).saturating_add(1);
            lo = first + above.min(cursor - first);
            hi = first + shown.min(cursor - first).max(lo - first);
            skip_rows(ui, lo - first, pitch);
        }
        for i in lo..hi {
            let obj = object(i);
            let open = container && tree.expanded.contains(&obj.key());
            let node = match obj.kind {
                Kind::Database => Node::Database(!open, false),
                Kind::Schema => Node::Schema(!open),
                Kind::Table => Node::Table,
                _ => Node::Root,
            };
            let selected = tree.selected.as_ref().is_some_and(|o| o.same_object(obj));
            let detail = obj
                .info
                .bytes
                .filter(|_| ui.available_width() > 200.)
                .map(size);
            let b = super::super::work::tree::row_detail(
                ui,
                node,
                depth + usize::from(!container),
                &obj.name,
                selected,
                detail.as_deref(),
            )
            .on_hover_ui(|ui| {
                ui.label(format!(
                    "{} · {} · {}",
                    obj.kind.sql(),
                    obj.path(p.engine),
                    obj.extra
                ));
            });
            if b.secondary_clicked() {
                *action = Some(Action::SelectObject(obj.clone()));
            }
            if b.clicked() {
                *action = Some(if container {
                    Action::Expand(Some(obj.clone()), false)
                } else {
                    Action::SelectObject(obj.clone())
                });
            }
            if !container {
                if b.drag_started() {
                    b.dnd_set_drag_payload(TableDrag(p.id.clone(), obj.path(p.engine)));
                }
                if b.double_clicked() {
                    *action = Some(Action::Open(obj.clone()));
                }
            }
            if obj.kind == Kind::Table && !p.readonly && crate::remote::rename::key(&b) {
                *action = Some(Action::Quick(
                    Some(obj.clone()),
                    designer::Task::Manage,
                    "RENAME",
                ));
            }
            crate::menu::context_menu(&b, |ui| context(ui, p, Some(obj), action));
            if open || container && !search.is_empty() {
                objects(
                    ui,
                    p,
                    tree,
                    &obj.key(),
                    depth + 1,
                    if search.is_empty() || folded(&obj.name).contains(search) {
                        ""
                    } else {
                        search
                    },
                    action,
                );
            }
        }
        skip_rows(ui, cursor - hi, pitch);
    }
}
impl Remote {
    pub(in crate::remote) fn database_accounts(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            if strong(ui, tr!("New connection", "Yeni bağlantı"), true) {
                self.manager = false;
                self.db.add_menu();
            }
            if ui
                .button(tr!("Edit as text", "Metin olarak düzenle"))
                .clicked()
            {
                self.open_text_scope(self.manager_scope);
            }
        });
        ui.add(TextEdit::singleline(&mut self.filter).hint_text(tr!("Search", "Ara")));
        let search = folded(&self.filter);
        egui::ScrollArea::vertical()
            .max_height(385.)
            .show(ui, |ui| {
                for p in &self.work.book.databases.entries {
                    if !search.is_empty()
                        && !folded(&format!("{} {} {}", p.group, p.name, p.endpoint()))
                            .contains(&search)
                    {
                        continue;
                    }
                    dialog::card(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            if crate::remote::rename::account_label(
                                ui,
                                &p.name,
                                egui::RichText::new(&p.name).strong(),
                            ) {
                                self.manager = false;
                                self.db.rename =
                                    Some(crate::remote::rename::Prompt::new(&p.id, &p.name));
                            }
                            ui.weak(format!("{:?} · {}", p.engine, p.environment.title()));
                            if ui.button(tr!("Edit", "Düzenle")).clicked() {
                                self.manager = false;
                                self.db.edit(p);
                            }
                            if ui.button(tr!("Remove", "Kaldır")).clicked() {
                                self.manager = false;
                                self.db.dialog = Some(Dialog::Remove(p.id.clone()));
                            }
                        });
                        ui.small(format!("{}  ·  {}", p.group, p.endpoint()));
                    });
                }
            });
    }
    pub(crate) fn database_panel(&mut self, ui: &mut Ui) {
        let book = &mut self.work.book.databases;
        let db = &mut self.db;
        db.tree_visible = true;
        if ui.rect_contains_pointer(ui.max_rect()) && ui.input(|i| i.pointer.any_pressed()) {
            db.tree_focus = true;
        }
        let mut intent = None;
        if !book.entries.is_empty() {
            ui.horizontal(|ui| {
                let width =
                    (ui.available_width() - if db.search.is_empty() { 0. } else { 32. }).max(48.);
                let search = ui.add(
                    TextEdit::singleline(&mut db.search)
                        .hint_text(tr!(
                            "Search connections and objects",
                            "Bağlantı veya nesne ara"
                        ))
                        .desired_width(width),
                );
                if std::mem::take(&mut db.find_object) {
                    search.request_focus();
                }
                let escape = search.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape));
                if !db.search.is_empty()
                    && (escape
                        || ui
                            .button("×")
                            .on_hover_text(tr!("Clear search", "Aramayı temizle"))
                            .clicked())
                {
                    db.search.clear();
                    search.request_focus();
                }
            });
        }
        let search = folded(db.search.trim());
        let chosen = book.get(&db.selected).cloned();
        if let Some(p) = &chosen {
            p.copy_fields().footer(ui, &p.name, None);
        }
        // One fixed-height row even when selecting another connection.
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.;
            ui.spacing_mut().interact_size.y = 23.;
            ui.spacing_mut().button_padding = egui::vec2(5., 2.);
            if !book.entries.is_empty() {
                let accent = ui.visuals().hyperlink_color;
                let sql = ui
                    .add_enabled(
                        chosen.is_some(),
                        egui::Button::new(RichText::new("＋ SQL").size(12.).strong().color(accent))
                            .corner_radius(4.)
                            .fill(accent.gamma_multiply(0.09))
                            .stroke(egui::Stroke::NONE)
                            .min_size(egui::vec2(50., 23.)),
                    )
                    .on_hover_text(tr!("New SQL query", "Yeni SQL sorgusu"))
                    .clicked();
                let manage = ui
                    .add_enabled(
                        chosen.is_some(),
                        egui::Button::new(RichText::new(tr!("Manage", "Yönet")).size(12.))
                            .corner_radius(4.)
                            .min_size(egui::vec2(45., 23.)),
                    )
                    .on_hover_text(tr!("Manage selected object", "Seçili nesneyi yönet"))
                    .clicked();
                let refresh = ui
                    .add_enabled(
                        chosen.is_some(),
                        egui::Button::new("↻")
                            .frame(false)
                            .min_size(egui::Vec2::splat(23.)),
                    )
                    .on_hover_text(tr!("Refresh  F5", "Yenile  F5"))
                    .clicked()
                    | std::mem::take(&mut db.refresh);
                if let Some(p) = &chosen {
                    let o = db.trees.get(&p.id).and_then(|tree| tree.selected.clone());
                    if sql {
                        intent = Some((p.clone(), Action::New(o)));
                    } else if manage {
                        intent = Some((p.clone(), Action::Design(o)));
                    } else if refresh {
                        intent = Some((p.clone(), Action::Refresh));
                    }
                }
            }
            if book.recent.is_empty()
                && ui
                    .button(RichText::new(tr!("＋ Group", "＋ Grup")).size(12.))
                    .clicked()
            {
                db.dialog = Some(Dialog::Group(String::new(), String::new(), false));
            }
            if !book.recent.is_empty() {
                egui::containers::menu::MenuButton::from_button(
                    egui::Button::new("◷")
                        .frame(false)
                        .min_size(egui::Vec2::splat(23.)),
                )
                .ui(ui, |ui| {
                    ui.strong(tr!("Recent connections", "Son bağlantılar"));
                    ui.separator();
                    for id in &book.recent {
                        if let Some(p) = book.get(id)
                            && ui.button(&p.name).clicked()
                        {
                            intent = Some((p.clone(), Action::Expand(None, true)));
                            ui.close();
                        }
                    }
                })
                .0
                .on_hover_text(tr!("Recent connections", "Son bağlantılar"));
            }
            if let Some(p) = &chosen {
                let live = p.environment == Environment::Live;
                let color = if live {
                    ui.visuals().error_fg_color
                } else {
                    ui.visuals().hyperlink_color
                };
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let label = if ui.available_width() > 55. {
                        p.environment.title()
                    } else {
                        "●"
                    };
                    let area = ui.add(
                        egui::Label::new(RichText::new(label).size(11.5).strong().color(color))
                            .truncate(),
                    );
                    area.on_hover_text(format!(
                        "{} · {}\n{:?} · {}",
                        p.environment.title(),
                        p.name,
                        p.engine,
                        p.endpoint()
                    ));
                });
            }
        });
        if !search.is_empty() {
            let ready = chosen
                .as_ref()
                .and_then(|p| db.trees.get(&p.id))
                .is_some_and(|t| !t.busy() && t.cache.contains_key(""));
            if ui
                .add_enabled(
                    ready,
                    egui::Button::new(tr!("Search columns", "Sütunlarda ara")),
                )
                .clicked()
                && let Some(p) = chosen
            {
                intent = Some((p, Action::Search));
            }
        }
        if !db.notice.is_empty() {
            ui.horizontal_wrapped(|ui| {
                if ui.small_button("×").clicked() {
                    db.notice.clear();
                }
                ui.label(&db.notice);
            });
        }
        ui.separator();
        if book.entries.is_empty() {
            dialog::card(ui, |ui| {
                ui.strong(tr!("Get started", "Başlarken"));
                if let Some(dlg) = db.choose(ui, true) {
                    db.notice.clear();
                    db.dialog = Some(dlg);
                }
            });
        }
        if let Some(p) = book.get(&db.selected)
            && !search.is_empty()
            && let Some((term, hits)) = db.trees.get(&p.id).and_then(|t| t.matches.as_ref())
            && term == &search
        {
            ui.label(format!("{} · {}", p.name, hits.len()));
            egui::ScrollArea::vertical()
                .max_height(174.)
                .id_salt("db_hits")
                .show_rows(ui, 20., hits.len(), |ui, r| {
                    for o in &hits[r] {
                        let b = row(ui, Node::Root, 0, &o.path(p.engine), false);
                        if b.double_clicked() {
                            intent = Some((p.clone(), Action::Open(o.clone())));
                        }
                    }
                });
            ui.separator();
        }
        let mut paths = vec![String::new()];
        paths.extend(book.paths());
        let mut moved = None;
        let mut found = false;
        let reserve = if db.selected.is_empty() {
            0.
        } else if db.hide_props {
            32.
        } else {
            (ui.available_height() * 0.34).min(278.)
        };
        egui::ScrollArea::vertical()
            .max_height((ui.available_height() - reserve).max(75.))
            .auto_shrink([false, false])
            .id_salt(("database_tree", !search.is_empty()))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 1.;
                for group in paths {
                    let level = if group.is_empty() {
                        0
                    } else {
                        group.matches('/').count() + 1
                    };
                    if level > 0 {
                        if search.is_empty()
                            && book.collapsed.iter().any(|g| under(parent(&group), g))
                        {
                            continue;
                        }
                        let closed = book.collapsed.contains(&group);
                        let b = row(
                            ui,
                            Node::Folder(closed),
                            level - 1,
                            group.rsplit('/').next().unwrap_or(""),
                            db.group == group && db.selected.is_empty(),
                        );
                        if b.clicked() {
                            db.group.clone_from(&group);
                            db.selected.clear();
                            if closed {
                                book.collapsed.remove(&group);
                            } else {
                                book.collapsed.insert(group.clone());
                            }
                            db.dirty = true;
                        }
                        if let Some(a) = b.dnd_release_payload::<Drag>() {
                            moved = Some((a.0.clone(), group.clone()));
                        }
                        if crate::remote::rename::key(&b) {
                            db.dialog = Some(Dialog::Group(group.clone(), group.clone(), true));
                        }
                        crate::menu::context_menu(&b, |ui| {
                            if ui
                                .button(tr!("＋ New connection", "＋ Yeni bağlantı"))
                                .clicked()
                            {
                                db.group.clone_from(&group);
                                db.add_menu();
                                ui.close();
                            }
                            if ui.button(tr!("＋ Subgroup", "＋ Alt grup")).clicked() {
                                db.dialog =
                                    Some(Dialog::Group(String::new(), format!("{group}/"), false));
                                ui.close();
                            }
                            if ui.button(tr!("Edit group", "Grubu düzenle")).clicked() {
                                db.dialog = Some(Dialog::Group(group.clone(), group.clone(), true));
                                ui.close();
                            }
                        });
                        if closed && search.is_empty() {
                            continue;
                        }
                    }
                    let mut items = book
                        .entries
                        .iter()
                        .filter(|p| p.group == group)
                        .collect::<Vec<_>>();
                    items.sort_by_cached_key(|p| (!p.favorite, folded(&p.name)));
                    for p in items {
                        let tree = db.trees.entry(p.id.clone()).or_default();
                        let matches = search.is_empty()
                            || folded(&format!(
                                "{} {} {} {:?}",
                                p.group,
                                p.name,
                                p.endpoint(),
                                p.engine
                            ))
                            .contains(&search);
                        if !matches && !tree.has_name(&search) {
                            continue;
                        }
                        found = true;
                        let open = tree.expanded.contains("");
                        let title = format!(
                            "{}{}  ·  {:?}  {}",
                            if p.favorite { "★ " } else { "" },
                            p.name,
                            p.engine,
                            p.environment.title()
                        );
                        let b = row(
                            ui,
                            if p.engine == Engine::SQLite {
                                Node::Database(!open, tree.cache.contains_key(""))
                            } else {
                                Node::Server(!open, tree.cache.contains_key(""))
                            },
                            level,
                            &title,
                            db.selected == p.id && (!open || tree.selected.is_none()),
                        )
                        .on_hover_text(format!(
                            "{} / {}\n{}\n{}",
                            p.group,
                            p.name,
                            p.endpoint(),
                            p.notes
                        ));
                        let mut a = if crate::remote::rename::key(&b) {
                            Some(Action::Rename)
                        } else if b.double_clicked() {
                            Some(Action::Expand(None, true))
                        } else if b.clicked() {
                            let arrow = b.interact_pointer_pos().is_some_and(|pt| {
                                pt.x - b.rect.left() < (level as f32).mul_add(10., 20.)
                            });
                            Some(if arrow {
                                Action::Expand(None, false)
                            } else {
                                Action::Select
                            })
                        } else {
                            None
                        };

                        if b.drag_started() {
                            b.dnd_set_drag_payload(Drag(p.id.clone()));
                        }
                        crate::menu::context_menu(&b, |ui| context(ui, p, None, &mut a));
                        if let Some((_, w)) = &tree.loading {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                if ui.small_button(tr!("Stop", "Durdur")).clicked() {
                                    w.cancel();
                                }
                            });
                        }
                        if open || !matches {
                            objects(
                                ui,
                                p,
                                tree,
                                "",
                                level + 1,
                                if matches { "" } else { &search },
                                &mut a,
                            );
                        }
                        if let Some(action) = a {
                            intent = Some((p.clone(), action));
                        }
                    }
                }
            });
        if let Some(p) = book.get(&db.selected) {
            ui.separator();
            if ui
                .add_sized(
                    [ui.available_width(), 23.],
                    egui::Button::new(
                        RichText::new(format!(
                            "{} {}    ·    {}",
                            if db.hide_props { "▸" } else { "▾" },
                            tr!("Properties", "Özellikler"),
                            db.trees
                                .get(&p.id)
                                .and_then(|t| t.selected.as_ref())
                                .map_or(&p.name, |o| &o.name)
                        ))
                        .size(13.)
                        .strong(),
                    )
                    .truncate()
                    .frame(false)
                    .corner_radius(4.),
                )
                .clicked()
            {
                db.hide_props = !db.hide_props;
            }
            if !db.hide_props {
                egui::ScrollArea::vertical()
                    .id_salt("db_props_scroll")
                    .show(ui, |ui| properties(ui, p, db.trees.get(&p.id)));
            }
        }
        if !found && !search.is_empty() {
            ui.weak(tr!(
                "No matches in loaded items",
                "Yüklenen öğelerde eşleşme yok"
            ));
            if ui.button(tr!("Clear search", "Aramayı temizle")).clicked() {
                db.search.clear();
            }
        }
        if let Some((id, g)) = moved
            && let Some(p) = book.entries.iter_mut().find(|p| p.id == id)
        {
            p.group = g;
            db.dirty = true;
        }
        if let Some((p, a)) = intent {
            db.tree_focus = true;
            db.act(ui.ctx(), book, &self.accounts, p, a);
        }
    }
}
