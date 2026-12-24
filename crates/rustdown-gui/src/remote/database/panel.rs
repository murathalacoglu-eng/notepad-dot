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
    Refresh,
    Search,
    Expand(Option<Object>, bool),
    Open(Object),
    New(Option<Object>),
    Design(Option<Object>),
    Quick(Option<Object>, designer::Task),
    SelectObject(Object),
    Edit,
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
                    Open::Table(entry, o, None)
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
            Action::Quick(o, task) => {
                let draft = Design::new(self.credentials(&target(o.as_ref())), o).task(task);
                self.dialog = Some(Dialog::Design(Box::new(draft)));
            }
            Action::Edit => self.edit(&p),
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
fn context(ui: &mut Ui, p: &Profile, o: Option<&Object>, action: &mut Option<Action>) {
    use designer::Task;
    let mut item = |ui: &mut Ui, name: &str, a: Action| {
        if ui.button(name).clicked() {
            *action = Some(a);
            ui.close();
        }
    };
    item(
        ui,
        tr!("＋ New SQL", "＋ Yeni SQL"),
        Action::New(o.cloned()),
    );
    item(
        ui,
        tr!("▦ Design & manage", "▦ Tasarım ve yönetim"),
        Action::Design(o.cloned()),
    );
    if let Some(obj) = o
        && !obj.kind.container()
    {
        item(
            ui,
            if obj.kind.readable() {
                tr!("Open data", "Veriyi aç")
            } else {
                tr!("Definition query", "Tanım sorgusu")
            },
            Action::Open(obj.clone()),
        );
    } else {
        item(
            ui,
            tr!("↻ Refresh   F5", "↻ Yenile   F5"),
            Action::Expand(o.cloned(), true),
        );
    }
    if !p.readonly {
        ui.separator();
        if o.is_none() && p.engine != Engine::SQLite {
            item(
                ui,
                tr!("＋ New database", "＋ Yeni veritabanı"),
                Action::Quick(None, Task::Database),
            );
        }
        if o.is_some_and(|o| o.kind == Kind::Table) {
            item(
                ui,
                tr!("＋ Add column", "＋ Sütun ekle"),
                Action::Quick(o.cloned(), Task::Column),
            );
            item(
                ui,
                tr!("＋ Add index", "＋ İndeks ekle"),
                Action::Quick(o.cloned(), Task::Index),
            );
        } else if o.is_none_or(|o| o.kind.container())
            && (o.is_some() || !p.engine.mysql() || !p.database.is_empty())
        {
            item(
                ui,
                tr!("＋ New table", "＋ Yeni tablo"),
                Action::Quick(o.cloned(), Task::Table),
            );
            item(
                ui,
                tr!("＋ New view", "＋ Yeni görünüm"),
                Action::Quick(o.cloned(), Task::View),
            );
        }
    }
    if let Some(obj) = o
        && ui.button(tr!("Copy name", "Adı kopyala")).clicked()
    {
        ui.ctx().copy_text(obj.name.clone());
        ui.close();
    }
    if o.is_none() {
        ui.separator();
        item(ui, tr!("✎ Edit", "✎ Düzenle"), Action::Edit);
        item(ui, tr!("★ Favorite", "★ Favori"), Action::Favorite);
        item(ui, tr!("Duplicate", "Çoğalt"), Action::Copy);
        ui.separator();
        item(
            ui,
            tr!("Close tree connection", "Ağaç bağlantısını kapat"),
            Action::Close,
        );
        item(
            ui,
            tr!("Remove from list", "Listeden kaldır"),
            Action::Remove,
        );
    }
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
                *action = Some(Action::Design(None));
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
            if row(ui, Node::Folder(closed), depth, kind.label(), false).clicked() {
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
            let selected = tree.selected.as_ref() == Some(obj);
            let b = row(
                ui,
                node,
                depth + usize::from(!container),
                &obj.name,
                selected,
            )
            .on_hover_ui(|ui| {
                ui.label(format!(
                    "{} · {} · {}",
                    obj.kind.sql(),
                    obj.path(p.engine),
                    obj.extra
                ));
            });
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
            b.context_menu(|ui| context(ui, p, Some(obj), action));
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
                            ui.strong(&p.name);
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
        db.tree_hover = ui.rect_contains_pointer(ui.max_rect());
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
        // Selecting a row must not move it between the first and second
        // clicks of a double-click. Keep both toolbar rows stable.
        if !book.entries.is_empty() {
            ui.scope(|ui| {
                ui.set_min_height(26.);
                if let Some(p) = &chosen {
                    let o = db.trees.get(&p.id).and_then(|tree| tree.selected.as_ref());
                    let target = o.map(|obj| obj.target(p));
                    target_bar(ui, target.as_ref().unwrap_or(p), o);
                } else {
                    ui.add(
                        egui::Label::new(
                            RichText::new(tr!(
                                "Double-click to connect",
                                "Bağlanmak için çift tıklayın"
                            ))
                            .weak(),
                        )
                        .truncate(),
                    );
                }
            });
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            if !book.entries.is_empty() {
                let sql = strong(ui, "＋ SQL", chosen.is_some());
                let manage = ui
                    .add_enabled(chosen.is_some(), egui::Button::new(tr!("Manage", "Yönet")))
                    .clicked();
                let refresh = ui
                    .add_enabled(chosen.is_some(), egui::Button::new("↻"))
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
            if ui.button(tr!("＋ Group", "＋ Grup")).clicked() {
                db.dialog = Some(Dialog::Group(String::new(), String::new()));
            }
            if !book.recent.is_empty() {
                ui.menu_button("◷", |ui| {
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
        egui::ScrollArea::vertical()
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
                        b.context_menu(|ui| {
                            if ui
                                .button(tr!("＋ New connection", "＋ Yeni bağlantı"))
                                .clicked()
                            {
                                db.group.clone_from(&group);
                                db.add_menu();
                                ui.close();
                            }
                            if ui.button(tr!("＋ Subgroup", "＋ Alt grup")).clicked() {
                                db.dialog = Some(Dialog::Group(String::new(), format!("{group}/")));
                                ui.close();
                            }
                            if ui.button(tr!("Edit group", "Grubu düzenle")).clicked() {
                                db.dialog = Some(Dialog::Group(group.clone(), group.clone()));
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
                            db.selected == p.id,
                        )
                        .on_hover_text(format!(
                            "{} / {}\n{}\n{}",
                            p.group,
                            p.name,
                            p.endpoint(),
                            p.notes
                        ));
                        let mut a = if b.double_clicked() {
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
                        b.context_menu(|ui| context(ui, p, None, &mut a));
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
            db.act(ui.ctx(), book, &self.accounts, p, a);
        }
    }
}
