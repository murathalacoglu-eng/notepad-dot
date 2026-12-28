use super::*;
pub(super) mod security;
mod studio;
use egui::{Key, Modifiers as M};
#[derive(Clone, Copy)]
pub enum Launch {
    View(usize),
    Edit(usize, designer::Task, &'static str),
    Backup,
    Restore,
    Import,
    Export,
}
pub enum Open {
    Draft(Box<Design>),
    Security(Profile, Option<Object>),
    Launch(Profile, Option<Object>, Launch),
    Sql(Profile, String),
    Review(Profile, String),
    Table(Profile, Object, Option<(String, String)>),
}

#[cfg(test)]
mod workflow;
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn result_filter_invalidates_when_the_query_result_changes() {
        let make = |s: &str| {
            let mut g = Grid::default();
            g.rows = vec![vec![None], vec![Some(s.to_owned())]];
            Arc::new(g)
        };
        let mut cache = GridFilter::default();
        let first = make("İstanbul");
        assert_eq!(cache.rows(&first, "istanbul"), Some([1].as_slice()));
        assert_eq!(cache.rows(&first, "istanbul"), Some([1].as_slice()));
        let second = make("Ankara");
        assert_eq!(cache.rows(&second, "istanbul"), Some([].as_slice()));
        assert_eq!(cache.rows(&second, "ank"), Some([1].as_slice()));
        assert_eq!(cache.rows(&second, ""), None);
        assert_eq!(Arc::strong_count(&second), 1);
    }
    fn frame(app: &mut RustdownApp, ctx: &Context, events: Vec<egui::Event>) {
        let mut raw = crate::diagnostics::diagnostics_raw_input();
        raw.events = events;
        let _ = ctx.run(raw, |ctx| {
            app.database_keys(ctx);
            app.database_frame(ctx);
            app.database_finish(ctx);
        });
    }
    #[test]
    fn workspace_table_console_and_live_guard() -> Result<()> {
        let dir = tempfile::tempdir().map_err(driver::err)?;
        let mut p = Profile {
            engine: Engine::SQLite,
            database: dir.path().join("workspace.db").display().to_string(),
            ..Profile::default()
        };
        p.normalize()?;
        forms::create_file(&p)?;
        let con = rusqlite::Connection::open(&p.database).map_err(driver::err)?;
        con.execute_batch("CREATE TABLE people (id INTEGER PRIMARY KEY, name TEXT);INSERT INTO people VALUES(1,'İpek');").map_err(driver::err)?;
        let ctx = crate::test_harness::Harness::new().ctx;
        let mut app = RustdownApp::default();
        app.remote.work.book.databases.put(p.clone());
        let obj = Object {
            db: String::new(),
            schema: "main".into(),
            name: "people".into(),
            kind: Kind::Table,
            extra: String::new(),
            info: catalog::Info::default(),
        };
        let open = || Some(Open::Table(p.clone(), obj.clone(), None));
        app.remote.db.open = open();
        frame(&mut app, &ctx, vec![]);
        let id = app.tab().id;
        app.remote.db.open = open();
        for _ in 0..100 {
            frame(&mut app, &ctx, vec![]);
            if app.remote.db.busy_count() == 0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(id, app.tab().id);
        assert_eq!(app.remote.db.pages.len(), 1);
        let page = app.remote.db.pages.get_mut(&id).ok_or_else(invalid)?;
        assert_eq!(page.browser.data.val(0, 1), "İpek", "{}", page.message);
        page.browser.set(0, 1, Some("Can".into()));
        page.command(Command::Save);
        assert!(page.browser.review);
        frame(&mut app, &ctx, vec![]);
        assert!(!app.remote.db.confirm(Some(id)));
        app.remote.db.close = None;
        assert_eq!(
            con.query_row("SELECT name FROM people", [], |r| r.get::<_, String>(0))
                .map_err(driver::err)?,
            "İpek"
        );
        let mut live = p.clone();
        live.environment = Environment::Live;
        app.remote.db.open = Some(Open::Sql(live, "DELETE FROM people;".into()));
        frame(&mut app, &ctx, vec![]);
        let sql = app.tab().id;
        let console = app.remote.db.pages.get_mut(&sql).ok_or_else(invalid)?;
        console.command(Command::All);
        assert!(
            console.worker.started.is_none()
                && console.prompt.is_none()
                && !console.message.is_empty()
        );
        console.console.text = "SELECT 'İstanbul'; SELECT 2".into();
        console.command(Command::All);
        for _ in 0..100 {
            frame(&mut app, &ctx, vec![]);
            if app.remote.db.busy_count() == 0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(app.remote.db.pages[&sql].console.results.len(), 2);
        app.remote.db.edit(&p);
        frame(&mut app, &ctx, vec![]);
        app.remote.db.dialog = None;
        app.remote.db.dialog = Some(Dialog::Design(Box::new(Design::new(p, Some(obj)))));
        frame(&mut app, &ctx, vec![]);
        Ok(())
    }
}
enum Prompt {
    Sql(Vec<String>),
    Unlock,
    Restore(PathBuf),
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Command {
    Run,
    All,
    Format,
    Save,
    Refresh,
}
/// A query result is immutable. Keep only row indices and a weak identity
/// so filtering cannot keep a previous result set alive.
#[derive(Default)]
struct GridFilter {
    grid: std::sync::Weak<Grid>,
    term: String,
    indices: Vec<usize>,
}
impl GridFilter {
    fn rows(&mut self, grid: &Arc<Grid>, term: &str) -> Option<&[usize]> {
        if term.is_empty() {
            self.term.clear();
            self.indices.clear();
            return None;
        }
        if self.term != term || !self.grid.ptr_eq(&Arc::downgrade(grid)) {
            self.grid = Arc::downgrade(grid);
            term.clone_into(&mut self.term);
            self.indices.clear();
            self.indices
                .extend(grid.rows.iter().enumerate().filter_map(|(i, row)| {
                    row.iter()
                        .flatten()
                        .any(|s| folded(s).contains(term))
                        .then_some(i)
                }));
        }
        Some(&self.indices)
    }
}
#[derive(Default)]
struct Console {
    result_filter: GridFilter,
    pinned_filter: GridFilter,
    favorite_name: String,
    import_name: String,
    text: String,
    range: std::ops::Range<usize>,
    path: Option<PathBuf>,
    dirty: bool,
    results: Vec<Arc<Grid>>,
    which: usize,
    pinned: Option<Arc<Grid>>,
    filter: String,
    history: Vec<String>,
    suggest: bool,
    focus: bool,
    transaction: bool,
}
impl Console {
    fn statements(&self, e: Engine, all: bool) -> Result<Vec<String>> {
        if all {
            return sql::split(e, &self.text, None);
        }
        if let Some(selection) = self.text.get(self.range.clone())
            && !selection.trim().is_empty()
        {
            return sql::split(e, selection, None);
        }
        sql::split(e, &self.text, Some(self.range.start))
    }
    fn save(&mut self) -> Result<()> {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("SQL", &["sql"])
            .set_file_name(
                self.path
                    .as_ref()
                    .and_then(|p| p.file_name())
                    .unwrap_or_default()
                    .to_string_lossy(),
            )
            .save_file()
        else {
            return Ok(());
        };
        let mut tmp = tempfile::NamedTempFile::new_in(path.parent().ok_or_else(invalid)?)
            .map_err(driver::err)?;
        std::io::Write::write_all(&mut tmp, self.text.as_bytes()).map_err(driver::err)?;
        tmp.persist(&path).map_err(driver::err)?;
        self.path = Some(path);
        self.dirty = false;
        Ok(())
    }
    fn insert(&mut self, text: &str) {
        if self.text.get(self.range.clone()).is_some() {
            self.text.replace_range(self.range.clone(), text);
            self.range.start += text.len();
            self.range.end = self.range.start;
            self.dirty = true;
            self.focus = true;
        }
    }
    fn editor(&mut self, ui: &mut Ui, id: u64, p: &Profile, tree: Option<&panel::Tree>) {
        let mut layouter = |ui: &Ui, text: &dyn egui::TextBuffer, width: f32| {
            let font = egui::FontId::monospace(14.);
            let ink = ui.visuals().text_color();
            let mut job = if text.as_str().len() < 512 * 1024 {
                crate::md::highlight::highlighted(ui.ctx(), text.as_str(), "sql", 14., ink)
            } else {
                None
            }
            .unwrap_or_else(|| {
                egui::text::LayoutJob::simple(text.as_str().into(), font, ink, width)
            });
            job.wrap.max_width = width;
            ui.fonts_mut(|f| f.layout_job(job))
        };
        let state = TextEdit::multiline(&mut self.text)
            .code_editor()
            .id_salt(("db_editor", id))
            .layouter(&mut layouter)
            .desired_width(f32::INFINITY)
            .desired_rows(7)
            .hint_text("SELECT …     Ctrl+Enter   ·   Ctrl+Shift+Space")
            .show(ui);
        crate::ui_style::paste::literal(&state.response);
        crate::app_scroll::scroll_selection(ui, &state.response);
        if state.response.changed() {
            self.dirty = true;
        }
        if std::mem::take(&mut self.focus) {
            state.response.request_focus();
            let mut edit = state.state;
            let index = self
                .text
                .get(..self.range.end)
                .unwrap_or_default()
                .chars()
                .count();
            edit.cursor
                .set_char_range(Some(egui::text::CCursorRange::one(
                    egui::text::CCursor::new(index),
                )));
            edit.store(ui.ctx(), state.response.id);
        } else if let Some(r) = state.cursor_range {
            let r = r.as_sorted_char_range();
            let byte = |i| {
                self.text
                    .char_indices()
                    .nth(i)
                    .map_or(self.text.len(), |p| p.0)
            };
            self.range = byte(r.start)..byte(r.end);
        }
        if let Some(payload) = state.response.dnd_release_payload::<panel::TableDrag>()
            && p.id == payload.0
        {
            self.insert(&payload.1);
        }
        if self.suggest {
            let start = self
                .text
                .get(..self.range.start)
                .unwrap_or_default()
                .rfind(|c: char| !c.is_alphanumeric() && c != '_')
                .map_or(0, |i| {
                    i + self.text[i..].chars().next().map_or(0, char::len_utf8)
                });
            let term = folded(self.text.get(start..self.range.start).unwrap_or_default());
            let options = tree
                .into_iter()
                .flat_map(|t| t.names(p))
                .chain(
                    self.results
                        .iter()
                        .flat_map(|g| g.names.iter().map(|s| p.engine.ident(s))),
                )
                .chain(
                    [
                        "SELECT ",
                        "FROM ",
                        "WHERE ",
                        "ORDER BY ",
                        "GROUP BY ",
                        "JOIN ",
                        "COUNT(*)",
                        "COALESCE()",
                        "SUM()",
                        "LIMIT 200",
                    ]
                    .into_iter()
                    .map(str::to_owned),
                )
                .filter(|s| folded(s).contains(&term))
                .take(12)
                .collect::<Vec<_>>();
            ui.horizontal_wrapped(|ui| {
                if ui.small_button("×").clicked() {
                    self.suggest = false;
                }
                for s in options {
                    if ui.small_button(&s).clicked() {
                        self.range.start = start;
                        self.insert(&s);
                        self.suggest = false;
                    }
                }
            });
        }
    }
    fn output(&mut self, ui: &mut Ui) -> Option<Job> {
        let mut job = None;
        ui.horizontal_wrapped(|ui| {
            for (i, g) in self.results.iter().enumerate() {
                ui.selectable_value(
                    &mut self.which,
                    i,
                    format!(
                        "#{}  ·  {}{}  /  {}",
                        i + 1,
                        g.rows.len(),
                        if g.truncated { "+" } else { "" },
                        g.affected
                    ),
                )
                .on_hover_text(tr!(
                    "Rows shown / affected",
                    "Gösterilen / etkilenen satırlar"
                ));
            }
            if let Some(g) = self.results.get(self.which) {
                if ui.small_button(tr!("Pin", "Sabitle")).clicked() {
                    self.pinned = Some(g.clone());
                }
                ui.add(
                    TextEdit::singleline(&mut self.filter)
                        .hint_text(tr!("Filter results", "Sonuçta ara"))
                        .desired_width(114.),
                );
                if ui
                    .button(tr!("Export shown page", "Gelen sayfayı aktar"))
                    .clicked()
                    && let Some(path) = transfer::picker()
                {
                    job = Some(Job::Write(g.clone(), path));
                }
            }
        });
        let filter = folded(&self.filter);
        if let Some(g) = self.results.get(self.which) {
            let rows = self.result_filter.rows(g, &filter);
            if let Some(other) = &self.pinned {
                let other_rows = self.pinned_filter.rows(other, &filter);
                let mut unpin = false;
                ui.columns(2, |cols| {
                    unpin = cols[0]
                        .small_button(tr!("Unpin", "Sabitlemeyi kaldır"))
                        .clicked();
                    result_grid(&mut cols[0], other, other_rows);
                    result_grid(&mut cols[1], g, rows);
                });
                if unpin {
                    self.pinned = None;
                }
            } else {
                result_grid(ui, g, rows);
            }
        }
        job
    }
}
fn result_grid(ui: &mut Ui, g: &Grid, indices: Option<&[usize]>) {
    if g.names.is_empty() {
        ui.label(format!(
            "✓  {}  {}",
            g.affected,
            tr!("affected", "etkilendi")
        ));
        return;
    }
    let count = indices.map_or(g.rows.len(), <[usize]>::len);
    let row = |i: usize| &g.rows[indices.map_or(i, |v| v[i])];
    egui::ScrollArea::both()
        .auto_shrink([false, false])
        .show_rows(ui, 22., count + 1, |ui, range| {
            for i in range {
                ui.horizontal(|ui| {
                    for (col, name) in g.names.iter().enumerate() {
                        let v = if i == 0 {
                            name
                        } else {
                            row(i - 1)[col].as_deref().unwrap_or("NULL")
                        };
                        let label = RichText::new(
                            v.chars()
                                .take(145)
                                .collect::<String>()
                                .replace(['\n', '\r'], " "),
                        );
                        let b = ui.add_sized(
                            [157., 22.],
                            egui::Button::new(if i == 0 { label.strong() } else { label })
                                .frame(i == 0)
                                .truncate(),
                        );
                        if b.double_clicked() {
                            ui.ctx().copy_text(v.into());
                        }
                        crate::menu::context_menu(&b, |ui| {
                            if ui.button(tr!("Copy", "Kopyala")).clicked() {
                                ui.ctx().copy_text(v.into());
                                ui.close();
                            }
                            if i != 0 && ui.button(tr!("Copy row", "Satırı kopyala")).clicked() {
                                ui.ctx().copy_text(
                                    row(i - 1)
                                        .iter()
                                        .map(|v| v.as_deref().unwrap_or("NULL"))
                                        .collect::<Vec<_>>()
                                        .join("\t"),
                                );
                                ui.close();
                            }
                            ui.add(
                                egui::Label::new(v.chars().take(2000).collect::<String>())
                                    .wrap()
                                    .selectable(true),
                            );
                        });
                    }
                });
            }
        });
}
pub struct Page {
    pub p: Profile,
    object: Option<Object>,
    filter: Option<(String, String)>,
    worker: Worker,
    console: Console,
    browser: Browser,
    locked: bool,
    prompt: Option<Prompt>,
    check: String,
    cmd: Option<Command>,
    message: String,
    applying: bool,
    comparing: bool,
    refresh_requested: bool,
    last: Vec<String>,
    stop_requested: bool,
    catalog_change: Option<Kind>,
    launch: Option<Launch>,
    studio: studio::Studio,
    security: Option<Box<security::Security>>,
}
impl Page {
    fn new(
        mut p: Profile,
        object: Option<Object>,
        filter: Option<(String, String)>,
        text: String,
        accounts: &[Account],
        ctx: &Context,
    ) -> Self {
        let locked = p.locked();
        let readonly = p.readonly;
        p.readonly = locked;
        let worker = Worker::new(p.clone(), ssh(accounts, &p), ctx);
        p.readonly = readonly;
        let mut page = Self {
            p,
            object,
            filter,
            worker,
            console: Console {
                text,
                focus: true,
                ..Console::default()
            },
            browser: Browser::default(),
            locked,
            prompt: None,
            check: String::new(),
            cmd: None,
            message: String::new(),
            applying: false,
            comparing: false,
            refresh_requested: false,
            last: vec![],
            stop_requested: false,
            catalog_change: None,
            launch: None,
            studio: studio::Studio::default(),
            security: None,
        };
        if let Some(o) = &page.object {
            page.send(Job::Describe(o.clone()));
        }
        page
    }
    pub fn pending(&self) -> bool {
        self.console.dirty
            || self.studio.draft.is_some()
            || self.security.as_ref().is_some_and(|s| s.pending())
            || self.console.transaction
            || self.browser.pending()
            || self.worker.started.is_some()
    }
    fn send(&mut self, job: Job) {
        self.stop_requested = false;
        match self.worker.submit(job) {
            Ok(()) => self.message.clear(),
            Err(e) => self.message = e,
        }
    }
    fn flush_cell(&mut self) {
        if self.worker.started.is_none()
            && !self.locked
            && self.prompt.is_none()
            && self.cmd.is_none()
            && let Some(o) = &self.object
            && let Some(q) = self.browser.next_cell(self.p.engine, o)
            && let Err(msg) = self
                .worker
                .submit(self.browser.save_job(q, self.p.engine, o))
        {
            self.browser.saved_cell(Err(msg));
        }
    }
    pub(super) fn refresh_matching(&mut self, profile: &Profile, selected: &Object) {
        if self.p.id == profile.id
            && self.p.port == profile.port
            && self.p.same_host(profile)
            && self.p.database == selected.target(profile).database
            && self
                .object
                .as_ref()
                .is_some_and(|o| o.same_object(selected))
        {
            self.refresh_requested = true;
        }
    }

    // One path for the tree, sheet, designer and F5. Never replay console SQL
    // or throw away a draft. Coalesce requests made during a cell save.
    fn refresh_if_ready(&mut self) {
        if !self.refresh_requested || self.worker.started.is_some() {
            return;
        }
        self.refresh_requested = false;
        if self.studio.draft.is_some()
            || self.browser.pending()
            || self.browser.review
            || self.prompt.is_some()
            || self.security.as_ref().is_some_and(|s| s.pending())
        {
            self.message = tr!(
                "Save or cancel pending changes before refreshing.",
                "Yenilemek için bekleyen değişiklikleri kaydedin veya iptal edin."
            )
            .into();
            return;
        }
        if let Some(o) = &self.object {
            self.browser.finish();
            self.send(Job::Describe(o.clone()));
        } else if self.security.is_some() {
            self.send(Job::Run(security::queries(self.p.engine), 50000));
        }
    }
    fn reload(&mut self) {
        if let Some(o) = &self.object
            && !self.browser.pending()
        {
            if self.browser.limit == 0 {
                self.send(Job::Describe(o.clone()));
            } else {
                self.send(Job::Run(
                    vec![self.browser.select(self.p.engine, o, false)],
                    self.browser.limit,
                ));
            }
        }
    }
    fn poll(&mut self) {
        let Some(reply) = self.worker.poll() else {
            return;
        };
        if self.browser.saving.is_some() {
            let result = match reply {
                Ok(Reply::Rows(data)) => {
                    self.browser.reconcile_cell(&data);
                    return;
                }
                Ok(Reply::Done(_)) => Ok(()),
                Err(msg) => Err(msg),
                _ => Err(invalid()),
            };
            self.browser.saved_cell(result);
            return;
        }
        let apply = std::mem::take(&mut self.applying);
        let design = std::mem::take(&mut self.studio.executing);
        let comparing = std::mem::take(&mut self.comparing);
        match reply {
            Err(e) => {
                if apply {
                    self.browser.review = true;
                }
                if self
                    .last
                    .iter()
                    .any(|s| matches!(sql::first(s).as_str(), "BEGIN" | "START"))
                {
                    self.console.transaction = true;
                }
                self.message = if self.last.iter().any(|s| sql::sensitive(s)) {
                    tr!(
                        "Check credentials or permissions. Sensitive details hidden.",
                        "Kimlik bilgilerini ve yetkileri kontrol edin. Hassas ayrıntılar gizlendi."
                    )
                    .into()
                } else {
                    e
                };
                if apply || self.last.iter().any(|s| !sql::safe_read(s)) {
                    self.message += tr!(
                        " · Check the server before retrying. Earlier steps may have completed.",
                        " · Tekrarlamadan önce sunucuyu kontrol edin. Önceki adımlar tamamlanmış olabilir."
                    );
                }
            }
            Ok(Reply::Describe(t)) => {
                if let Some(o) = self.object.as_mut()
                    && let Some((storage, collation)) = &t.mysql_options
                {
                    o.extra.clone_from(storage);
                    o.info.collation.clone_from(collation);
                    collation
                        .split('_')
                        .next()
                        .unwrap_or_default()
                        .clone_into(&mut o.info.charset);
                }
                self.browser.init(*t, self.filter.take());
                self.studio.needs_data = self.browser.view != 0;
                if !self.studio.needs_data {
                    self.reload();
                }
            }
            Ok(Reply::Rows(_)) if design => self.designed(),
            Ok(Reply::Rows(mut frames)) => {
                if let Some(manager) = &mut self.security {
                    if self.last.is_empty() {
                        manager.accept(frames, self.p.engine);
                    } else {
                        self.send(Job::Run(security::queries(self.p.engine), 50000));
                    }
                } else if self.object.is_some() {
                    let g = Arc::new(frames.remove(0));
                    if comparing {
                        self.browser.comparison = Some(g);
                    } else {
                        self.browser.loaded(g);
                    }
                } else {
                    for stmt in &self.last {
                        let keyword = sql::first(stmt);
                        if matches!(keyword.as_str(), "CREATE" | "DROP" | "ALTER" | "RENAME") {
                            self.catalog_change = Some(
                                match stmt
                                    .split_whitespace()
                                    .nth(1)
                                    .unwrap_or_default()
                                    .to_ascii_uppercase()
                                    .as_str()
                                {
                                    "DATABASE" => Kind::Database,
                                    "SCHEMA" if self.p.engine.mysql() => Kind::Database,
                                    "SCHEMA" => Kind::Schema,
                                    _ => Kind::Table,
                                },
                            );
                        }
                        if self.p.engine.mysql()
                            && matches!(
                                keyword.as_str(),
                                "ALTER"
                                    | "DROP"
                                    | "RENAME"
                                    | "CREATE"
                                    | "TRUNCATE"
                                    | "GRANT"
                                    | "REVOKE"
                            )
                        {
                            self.console.transaction = false;
                        }
                        if matches!(keyword.as_str(), "BEGIN" | "START" | "SAVEPOINT") {
                            self.console.transaction = true;
                        }
                        if matches!(keyword.as_str(), "COMMIT" | "END")
                            || keyword == "ROLLBACK" && !stmt.to_uppercase().contains(" TO ")
                        {
                            self.console.transaction = false;
                        }
                        if !sql::sensitive(stmt)
                            && stmt.len() <= 8192
                            && !stmt.contains(['\'', '"', '$'])
                        {
                            self.console.history.insert(0, stmt.clone());
                            self.console.history.truncate(40);
                        }
                    }
                    self.console.results = frames.into_iter().map(Arc::new).collect();
                    self.console.which = 0;
                }
            }
            Ok(Reply::Input(grid)) => self.browser.input = Some(grid),
            Ok(Reply::Done(msg)) => {
                if apply {
                    self.browser.clear();
                    self.reload();
                }
                self.message = msg;
            }
            _ => {}
        }
        self.last.clear();
    }
    fn run(&mut self, statements: Vec<String>) {
        if statements.is_empty() {
            return;
        }
        let write = statements.iter().any(|s| {
            !sql::safe_read(s)
                && !matches!(
                    sql::first(s).as_str(),
                    "BEGIN" | "COMMIT" | "ROLLBACK" | "END"
                )
        });
        if self.p.engine.mysql()
            && (self.console.transaction
                || statements
                    .iter()
                    .any(|s| matches!(sql::first(s).as_str(), "BEGIN" | "START")))
            && statements.iter().any(|s| {
                matches!(
                    sql::first(s).as_str(),
                    "ALTER" | "DROP" | "RENAME" | "CREATE" | "TRUNCATE" | "GRANT" | "REVOKE"
                )
            })
        {
            self.message = tr!(
                "DDL may commit other changes. Finish the transaction first.",
                "DDL diğer değişiklikleri kalıcı yapabilir. Önce açık işlemi tamamlayın."
            )
            .into();
            return;
        }
        if self.locked && write {
            self.message = tr!(
                "Read only · unlock this session first",
                "Salt okunur · önce oturum yazma iznini açın"
            )
            .into();
            return;
        }
        if statements.iter().any(|s| s.contains("<password>")) {
            self.message = tr!(
                "Replace the password placeholder",
                "Parola yer tutucusunu değiştirin"
            )
            .into();
            return;
        }
        if write {
            self.check.clear();
            self.prompt = Some(Prompt::Sql(statements));
        } else {
            self.execute(statements);
        }
    }
    fn execute(&mut self, statements: Vec<String>) {
        self.last.clone_from(&statements);
        self.send(Job::Run(statements, 1000));
    }
    fn actions(&mut self, ui: &mut Ui, accounts: &[Account]) {
        let Some(prompt) = &self.prompt else { return };
        let mut ok = false;
        let mut cancel = false;
        dialog::card(ui, |ui| {
            ui.strong(format!(
                "{}   ·   {}   ·   {}",
                self.p.environment.title(),
                self.p.name,
                self.p.endpoint()
            ));
            let mut critical = true;
            match prompt {
                Prompt::Unlock => {
                    ui.label(tr!(
                        "Enable writes for this tab only. A fresh session will be used.",
                        "Yalnız bu sekme için yazmayı aç. Yeni oturum kullanılacak."
                    ));
                }
                Prompt::Restore(path) => {
                    ui.label(format!("{} → {}", path.display(), self.p.database));
                    ui.colored_label(
                        ui.visuals().error_fg_color,
                        tr!(
                            "Restore trusted backups into an empty database only.",
                            "Yalnızca güvenilir yedekleri boş veritabanına geri yükleyin."
                        ),
                    );
                }
                Prompt::Sql(sqls) => {
                    critical = sqls.iter().any(|s| sql::critical(s));
                    ui.label(format!(
                        "{} SQL · {}",
                        sqls.len(),
                        tr!(
                            "Review changes. DDL can implicitly commit.",
                            "Değişiklikleri inceleyin. DDL örtük commit yapabilir."
                        )
                    ));
                    egui::ScrollArea::vertical()
                        .max_height(126.)
                        .show(ui, |ui| {
                            for q in sqls {
                                if sql::sensitive(q) {
                                    ui.monospace("••••••••");
                                } else {
                                    ui.monospace(q);
                                }
                            }
                        });
                }
            }
            let verify = critical && self.p.environment == Environment::Live
                || matches!(prompt, Prompt::Restore(_));
            if verify {
                ui.label(format!(
                    "{}   {}",
                    tr!("Type the connection name", "Bağlantı adını yazın"),
                    self.p.name
                ));
                ui.text_edit_singleline(&mut self.check);
            }
            ui.horizontal(|ui| {
                cancel = ui.button(tr!("Cancel", "İptal")).clicked();
                ok = strong(
                    ui,
                    tr!("Confirm and run", "Onayla ve çalıştır"),
                    !verify || self.check == self.p.name,
                );
            });
        });
        if ok {
            match self.prompt.take() {
                Some(Prompt::Sql(q)) => {
                    self.studio.executing = self.studio.draft.is_some();
                    self.execute(q);
                }
                Some(Prompt::Restore(path)) => self.send(Job::Dump(path, true)),
                Some(Prompt::Unlock) => {
                    self.locked = false;
                    self.worker = Worker::new(self.p.clone(), ssh(accounts, &self.p), ui.ctx());
                    self.reload();
                }
                None => {}
            }
        } else if cancel {
            self.prompt = None;
        }
    }
    fn import_file(&mut self, path: PathBuf) {
        if self.worker.started.is_some()
            || self.browser.pending()
            || self.object.is_some() && (self.locked || !self.browser.editable())
        {
            self.message = tr!(
                "Finish pending changes and select a writable table or SQL tab.",
                "Bekleyen değişiklikleri tamamlayıp yazılabilir bir tablo veya SQL sekmesi seçin."
            )
            .into();
            return;
        }
        self.console.import_name = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        self.browser.view = 0;
        self.send(Job::Import(path));
    }
    fn launch(&mut self, mode: Launch) {
        if let Launch::View(i) = mode {
            self.browser.finish();
            self.browser.view = i;
            return;
        }
        if self.browser.pending() || self.console.transaction || self.prompt.is_some() {
            self.message = tr!(
                "Finish pending changes first",
                "Önce bekleyen değişiklikleri tamamlayın"
            )
            .into();
            return;
        }
        let lite = self.p.engine == Engine::SQLite;
        match mode {
            Launch::Edit(view, task, op) => {
                if self.object.is_some() && !self.p.readonly && self.browser.limit > 0 {
                    self.browser.view = view;
                    self.start_design(task, op, None);
                }
            }
            Launch::Backup => {
                if let Some(path) = rfd::FileDialog::new()
                    .set_file_name(if lite {
                        "backup.db"
                    } else if self.p.engine.mysql() {
                        "backup.sql"
                    } else {
                        "backup.dump"
                    })
                    .save_file()
                {
                    self.send(if lite {
                        Job::Backup(path)
                    } else {
                        Job::Dump(path, false)
                    });
                }
            }
            Launch::Restore if !lite && !self.locked => {
                if let Some(path) = rfd::FileDialog::new().pick_file() {
                    self.check.clear();
                    self.prompt = Some(Prompt::Restore(path));
                }
            }
            Launch::Export => {
                if let Some(obj) = self.object.as_ref().filter(|_| self.browser.limit > 0)
                    && let Some(path) = transfer::picker()
                {
                    self.send(Job::Export(self.browser.export_cursor(), obj.clone(), path));
                }
            }
            Launch::Import if !self.locked => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("Data", &["csv", "tsv", "json", "xls", "xlsx"])
                    .pick_file()
                {
                    self.import_file(path);
                }
            }
            _ => {
                self.message =
                    tr!("Unlock this session first", "Önce oturum yazma iznini açın").into();
            }
        }
    }
    fn menu(&mut self, ui: &mut Ui) {
        let lite = self.p.engine == Engine::SQLite;
        if !self.console.transaction && !self.browser.pending() {
            if ui
                .button(tr!("Backup to a new file", "Yeni dosyaya yedekle"))
                .clicked()
            {
                self.launch(Launch::Backup);
                ui.close();
            }
            if !lite
                && !self.locked
                && ui
                    .button(tr!("Restore database…", "Veritabanını geri yükle…"))
                    .clicked()
            {
                self.launch(Launch::Restore);
                ui.close();
            }
        }
        ui.separator();
        if let Some(o) = &self.object {
            if !self.studio.needs_data && ui.button("INSERT · SQL").clicked() {
                match transfer::insert_script(
                    self.p.engine,
                    &o.path(self.p.engine),
                    &self.browser.data,
                    false,
                ) {
                    Ok(text) => self.browser.template = Some(text),
                    Err(msg) => self.message = msg,
                }
                ui.close();
                return;
            }
            if !self.studio.needs_data
                && ui
                    .button(tr!("Export current page", "Geçerli sayfayı aktar"))
                    .clicked()
            {
                if let Some(path) = transfer::picker() {
                    self.send(Job::Write(self.browser.data.clone(), path));
                }
                ui.close();
                return;
            }
            if self.browser.limit > 0
                && ui
                    .button(tr!(
                        "Export all filtered rows",
                        "Filtrelenen tüm satırları aktar"
                    ))
                    .clicked()
            {
                if let Some(path) = transfer::picker() {
                    self.send(Job::Export(self.browser.export_cursor(), o.clone(), path));
                }
                ui.close();
                return;
            }
            if !self.locked
                && self.browser.editable()
                && !self.browser.table.myisam()
                && !self.browser.pending()
                && ui
                    .button(tr!(
                        "Append CSV / TSV / Excel / JSON",
                        "CSV / TSV / Excel / JSON ekle"
                    ))
                    .clicked()
            {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("Data", &["csv", "tsv", "xlsx", "xls", "json"])
                    .pick_file()
                {
                    self.browser.view = 0;
                    self.send(Job::Import(path));
                }
                ui.close();
            }
        } else {
            if ui
                .button(tr!(
                    "Create table from CSV / Excel / JSON",
                    "CSV / Excel / JSON ile tablo oluştur"
                ))
                .clicked()
            {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("Data", &["csv", "tsv", "json", "xls", "xlsx"])
                    .pick_file()
                {
                    self.import_file(path);
                }
                ui.close();
            }
            if ui
                .button(tr!(
                    "Open SQL file in new tab",
                    "SQL dosyasını yeni sekmede aç"
                ))
                .clicked()
            {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("SQL", &["sql"])
                    .pick_file()
                {
                    match std::fs::metadata(&path).and_then(|m| {
                        if m.len() <= 4 * 1024 * 1024 {
                            std::fs::read_to_string(path)
                        } else {
                            Err(std::io::Error::other("4 MiB"))
                        }
                    }) {
                        Ok(s) => self.browser.template = Some(s),
                        Err(e) => self.message = e.to_string(),
                    }
                }
                ui.close();
            }
            if ui
                .button(tr!("Save SQL   Ctrl+S", "SQL kaydet   Ctrl+S"))
                .clicked()
            {
                self.cmd = Some(Command::Save);
                ui.close();
            }
            if ui
                .button(tr!("Format   Alt+F6", "Biçimlendir   Alt+F6"))
                .clicked()
            {
                self.cmd = Some(Command::Format);
                ui.close();
            }
            if ui.button("EXPLAIN").clicked() {
                if let Ok(q) = self.console.statements(self.p.engine, false)
                    && let Some(s) = q.first()
                    && sql::safe_read(s)
                {
                    self.browser.template = Some(format!("EXPLAIN {s}"));
                }
                ui.close();
            }
        }
    }
    fn show(
        &mut self,
        ui: &mut Ui,
        id: u64,
        db: &mut Workspace,
        accounts: &[Account],
        book: &mut Book,
    ) {
        if self.worker.started.is_none()
            && let Some(mode) = self.launch.take()
        {
            self.launch(mode);
        }
        let busy = self.worker.started.is_some();
        ui.spacing_mut().item_spacing = egui::vec2(6., 4.);
        ui.spacing_mut().interact_size.y = 24.;
        ui.spacing_mut().button_padding = egui::vec2(6., 3.);
        if self.object.is_some() {
            ui.spacing_mut().item_spacing.y = 2.;
        }
        let cell_review =
            self.prompt.is_some() && self.studio.draft.as_ref().is_some_and(|d| d.cell.is_some());
        if self.object.is_some() && (self.prompt.is_none() || cell_review) {
            ui.add_enabled_ui(!self.browser.review, |ui| self.section_tabs(ui));
        }
        let sheet = self.object.is_some()
            && self.browser.view == 0
            && self.studio.draft.is_none()
            && self.prompt.is_none();
        if !sheet
            && (self.security.is_none()
                || self.prompt.is_some()
                || busy
                || self.locked
                || !self.message.is_empty())
        {
            ui.horizontal_wrapped(|ui| {
                let space = ui.available_width();
                if let Some(obj) = self
                    .object
                    .as_ref()
                    .filter(|o| {
                        o.kind == Kind::Table
                            && (space >= 800.
                                || self
                                    .studio
                                    .draft
                                    .as_ref()
                                    .is_some_and(|d| d.cell == Some(designer::Cell::Comment)))
                    })
                    .cloned()
                {
                    let reserved = if self.locked { 455. } else { 330. };
                    ui.allocate_ui(egui::vec2(space - reserved, 24.), |ui| {
                        self.object_heading(ui, &obj);
                    });
                } else {
                    let w = (space - 420.).clamp(142., 480.);
                    ui.allocate_ui(egui::vec2(w, 24.), |ui| {
                        target_bar(ui, &self.p, self.object.as_ref());
                    });
                }

                if self.locked {
                    if self.p.readonly {
                        ui.weak(tr!("Read only", "Salt okunur"));
                    } else if ui
                        .add_enabled(
                            !busy && !self.console.transaction,
                            egui::Button::new(tr!(
                                "Read only · enable writes",
                                "Salt okunur · yazmayı aç"
                            )),
                        )
                        .clicked()
                    {
                        self.check.clear();
                        self.prompt = Some(Prompt::Unlock);
                    }
                } else {
                    let (dot, _) =
                        ui.allocate_exact_size(egui::vec2(10., 18.), egui::Sense::hover());
                    ui.painter()
                        .circle_filled(dot.center(), 3.5, Color32::from_rgb(27, 151, 109));
                    ui.small(tr!("Writable", "Yazılabilir"));
                }
                if ui.button("＋ SQL").clicked() {
                    db.open = Some(Open::Sql(self.p.clone(), String::new()));
                }
                if self.object.is_none()
                    && self.studio.draft.is_none()
                    && self.security.is_none()
                    && ui.button(tr!("Design", "Tasarla")).clicked()
                {
                    db.dialog = Some(Dialog::Design(Box::new(Design::new(
                        self.p.clone(),
                        self.object.clone(),
                    ))));
                }
                if self.security.is_none()
                    && self.p.engine != Engine::SQLite
                    && ui.button(tr!("Accounts", "Yetkiler")).clicked()
                {
                    db.open = Some(Open::Security(self.p.clone(), self.object.clone()));
                }
                if self.security.is_none() {
                    ui.add_enabled_ui(!busy && self.studio.draft.is_none(), |ui| {
                        ui.menu_button("•••", |ui| self.menu(ui));
                    });
                }
                if let Some(start) = self.worker.started {
                    ui.spinner();
                    ui.label(format!("{:.1} s", start.elapsed().as_secs_f32()));
                    if ui.button(tr!("Stop", "Durdur")).clicked() {
                        self.worker.cancel();
                        self.stop_requested = true;
                    }
                    if self.stop_requested {
                        ui.weak(tr!("Cancellation requested", "İptal istendi"));
                    }
                } else {
                    ui.small(format!("{} ms", self.worker.elapsed.as_millis()));
                }
            });
            ui.separator();
            if !self.message.is_empty() && self.object.is_none() {
                ui.horizontal_wrapped(|ui| {
                    if ui.small_button("×").clicked() {
                        self.message.clear();
                    }
                    ui.label(&self.message);
                });
            }
        }
        if self.prompt.is_some() && !cell_review {
            self.actions(ui, accounts);
            return;
        }
        if let Some(manager) = &mut self.security {
            if let Some(job) = ui
                .add_enabled_ui(!busy, |ui| manager.show(ui, &self.p, db, !self.locked))
                .inner
            {
                self.send(job);
            } else if let Some(script) = manager.review.take() {
                match sql::split(self.p.engine, &script, None) {
                    Ok(stmts) => self.run(stmts),
                    Err(msg) => self.message = msg,
                }
            }
            return;
        }
        if self.object.is_none() && self.studio.draft.is_some() {
            self.studio_body(ui, id, accounts, db);
            return;
        }
        if self.object.is_none()
            && let Some(input) = &self.browser.input
        {
            let mut done = false;
            ui.horizontal_wrapped(|ui| {
                ui.label(format!(
                    "{} × {}  ·  TEXT",
                    input.rows.len(),
                    input.names.len()
                ));
                ui.text_edit_singleline(&mut self.console.import_name);
                if ui
                    .button(tr!("Create SQL preview", "SQL önizlemesi oluştur"))
                    .clicked()
                {
                    let e = self.p.engine;
                    let path = e.table(
                        if e.mysql() {
                            &self.p.database
                        } else {
                            &self.p.schema
                        },
                        &self.console.import_name,
                    );
                    match transfer::insert_script(e, &path, input, true) {
                        Ok(text) => {
                            db.open = Some(Open::Sql(self.p.clone(), text));
                            done = true;
                        }
                        Err(e) => self.message = e,
                    }
                }
                done |= ui.button(tr!("Cancel", "İptal")).clicked();
            });
            result_grid(ui, input, None);
            if done {
                self.browser.input = None;
            }
            return;
        }
        let idle = self.worker.started.is_none();
        if let Some(o) = self.object.clone() {
            if self.studio.needs_data && self.browser.view == 0 && idle {
                self.studio.needs_data = false;
                self.reload();
            }
            let idle = self.worker.started.is_none();
            if self.browser.view == 0 && self.studio.draft.is_none() {
                self.sheet_toolbar(ui, id, db, &o);
            }
            if self.browser.limit > 0 {
                if self.browser.view != 3
                    && (self.browser.view != 0
                        || self.studio.draft.is_some()
                        || self.browser.show_ddl)
                {
                    self.studio_body(ui, id, accounts, db);
                    if cell_review {
                        crate::dialog::movable(ui.ctx(), egui::Id::new(("schema_review", id)))
                            .show(ui.ctx(), |ui| {
                                ui.set_width(
                                    (ui.ctx().content_rect().width() - 90.).clamp(260., 590.),
                                );
                                self.actions(ui, accounts);
                            });
                    }
                    if self.studio.draft.is_some() {
                        return;
                    }
                }
                ui.add_enabled_ui(
                    (idle || self.browser.saving.is_some())
                        && !self.browser.review
                        && !self.studio.needs_data,
                    |ui| {
                        if self.browser.view == 0 {
                            self.browser.show(ui, !self.locked);
                        }
                    },
                );
                if self.browser.review {
                    self.sheet_preview(ui, id, &o);
                } else {
                    self.flush_cell();
                }
            }
            if let Some((s, t, k, v)) = self.browser.related.take() {
                let obj = Object {
                    db: if self.p.engine.mysql() {
                        s.clone()
                    } else {
                        o.db
                    },
                    schema: s,
                    name: t,
                    kind: Kind::Table,
                    extra: String::new(),
                    info: catalog::Info::default(),
                };
                db.open = Some(Open::Table(obj.target(&self.p), obj, Some((k, v))));
            }
            if std::mem::take(&mut self.browser.refresh) {
                self.refresh_requested = true;
                self.refresh_if_ready();
            } else if std::mem::take(&mut self.browser.reload) {
                self.reload();
            }
        } else {
            ui.horizontal_wrapped(|ui| {
                if strong(ui, tr!("▶ Run", "▶ Çalıştır"), idle) {
                    self.cmd = Some(Command::Run);
                }
                if ui
                    .add_enabled(idle, egui::Button::new(tr!("Run all", "Tümünü çalıştır")))
                    .clicked()
                {
                    self.cmd = Some(Command::All);
                }
                ui.separator();
                if self.console.transaction {
                    ui.colored_label(
                        ui.visuals().warn_fg_color,
                        tr!("Open transaction", "Açık işlem"),
                    );
                    for (cmd, caption) in [
                        ("COMMIT", tr!("Commit", "Kalıcı yap")),
                        ("ROLLBACK", tr!("Roll back", "Geri al")),
                    ] {
                        if ui
                            .add_enabled(idle, egui::Button::new(caption))
                            .on_hover_text(cmd)
                            .clicked()
                        {
                            self.run(vec![cmd.into()]);
                        }
                    }
                } else {
                    ui.menu_button(tr!("Auto-commit  ▾", "Otomatik kayıt  ▾"), |ui| {
                        ui.set_max_width(260.);
                        ui.weak(tr!(
                            "Start a transaction to review changes before committing.",
                            "Değişiklikleri birlikte kaydetmek veya geri almak için işlem başlatın."
                        ));
                        if ui
                            .add_enabled(
                                idle,
                                egui::Button::new(tr!("Begin transaction", "İşlem başlat")),
                            )
                            .on_hover_text("BEGIN")
                            .clicked()
                        {
                            self.run(vec!["BEGIN".into()]);
                            ui.close();
                        }
                    });
                }
                ui.menu_button("★ SQL", |ui| {
                    ui.label(tr!("Saved queries", "Kayıtlı sorgular"));
                    ui.add(
                        TextEdit::singleline(&mut self.console.favorite_name)
                            .hint_text(tr!("Name", "Ad")),
                    );
                    let key = self.console.favorite_name.trim();
                    let ok = !key.is_empty()
                        && !self.console.text.trim().is_empty()
                        && self.console.text.len() <= 65536
                        && !sql::sensitive(&self.console.text)
                        && book.get(&self.p.id).is_some_and(|p| p.same_host(&self.p))
                        && !book
                            .favorites
                            .get(&self.p.id)
                            .is_some_and(|m| m.contains_key(key));
                    if ui
                        .add_enabled(ok, egui::Button::new(tr!("Save in vault", "Kasaya kaydet")))
                        .clicked()
                    {
                        book.favorites
                            .entry(self.p.id.clone())
                            .or_default()
                            .insert(key.to_owned(), self.console.text.clone());
                        self.console.favorite_name.clear();
                        db.dirty = true;
                        ui.close();
                    }
                    if let Some(items) = book.favorites.get_mut(&self.p.id) {
                        ui.separator();
                        items.retain(|name, text| {
                            let mut remove = false;
                            ui.horizontal(|ui| {
                                if ui.button(name.as_str()).clicked() {
                                    self.browser.template = Some(text.clone());
                                    ui.close();
                                }
                                remove = ui
                                    .small_button("×")
                                    .on_hover_text(tr!("Remove", "Kaldır"))
                                    .clicked();
                            });
                            db.dirty |= remove;
                            !remove
                        });
                    }
                });
                ui.menu_button(tr!("History", "Geçmiş"), |ui| {
                    if ui.button(tr!("Clear", "Temizle")).clicked() {
                        self.console.history.clear();
                    }
                    for item in &self.console.history {
                        if ui.button(item).clicked() {
                            self.browser.template = Some(item.clone());
                            ui.close();
                        }
                    }
                });
                if self.console.dirty {
                    ui.weak("●");
                }
            });
            let split = crate::split::remember(ui.ctx(), egui::Id::new(("sql_result", id)));
            egui::TopBottomPanel::bottom(split.id)
                .resizable(true)
                .default_height(ui.available_height() * 0.44)
                .min_height(70.)
                .show_inside(ui, |ui| {
                    if let Some(job) = self.console.output(ui)
                        && idle
                    {
                        self.send(job);
                    }
                });
            egui::ScrollArea::vertical()
                .id_salt(("sql_edit", id))
                .animated(ui.ctx().dragged_id().is_none())
                .show(ui, |ui| {
                    self.console
                        .editor(ui, id, &self.p, db.trees.get(&self.p.id));
                });
        }
        if let Some(text) = self.browser.template.take() {
            db.open = Some(Open::Sql(self.p.clone(), text));
        }
        if let Some(cmd) = self.cmd.take()
            && self.worker.started.is_none()
        {
            self.command(cmd);
        }
    }
    fn command(&mut self, cmd: Command) {
        if self.object.is_some() {
            match cmd {
                Command::Save => {
                    self.browser.finish();
                    self.browser.review = self.browser.pending() && self.browser.input.is_none();
                }
                Command::Refresh => {
                    self.refresh_requested = true;
                    self.refresh_if_ready();
                }
                _ => {}
            }
            return;
        }
        match cmd {
            Command::Save => {
                if let Err(e) = self.console.save() {
                    self.message = e;
                }
            }
            Command::Format => {
                if let Some(text) = crate::code::beautify::database_sql(
                    &self.console.text,
                    self.p.engine == Engine::PostgreSQL,
                ) {
                    self.console.text = text;
                    self.console.dirty = true;
                    self.console.range = 0..0;
                } else {
                    self.message = tr!(
                        "No safe format available",
                        "Güvenli biçimlendirme bulunamadı"
                    )
                    .into();
                }
            }
            Command::Run | Command::All => {
                match self.console.statements(self.p.engine, cmd == Command::All) {
                    Ok(q) => self.run(q),
                    Err(e) => self.message = e,
                }
            }
            Command::Refresh => {}
        }
    }
}
fn pressed(ctx: &Context, key: Key, mods: M) -> bool {
    ctx.input_mut(|i| i.consume_key(mods, key))
}
impl RustdownApp {
    pub(crate) fn database_glyph(&self, id: u64) -> Option<glyph::Glyph> {
        use glyph::Glyph;
        let page = self.remote.db.pages.get(&id)?;
        Some(if page.security.is_some() {
            Glyph::Users
        } else if page.object.is_some() {
            Glyph::Data
        } else if page.studio.draft.is_some() {
            Glyph::Columns
        } else {
            Glyph::Sql
        })
    }
    pub(crate) fn database_prompt_open(&self) -> bool {
        self.remote
            .db
            .pages
            .get(&self.tab().id)
            .is_some_and(|p| p.prompt.is_some() || p.browser.review || p.browser.memo_open())
    }

    pub(crate) fn database_keys(&mut self, ctx: &Context) -> bool {
        if self.remote.db.modal() {
            return true;
        }
        let id = self.tab().id;
        let db = &mut self.remote.db;
        if !std::mem::take(&mut db.tree_visible) || ctx.input(|i| i.pointer.any_pressed()) {
            db.tree_focus = false;
        }
        if db.tree_focus && !db.selected.is_empty() && pressed(ctx, Key::F5, M::NONE) {
            self.remote.db.refresh = true;
            return true;
        }
        if self.remote.db.pages.contains_key(&id) && pressed(ctx, Key::F1, M::NONE) {
            self.shortcuts.open = true;
            return true;
        }
        let Some(p) = self.remote.db.pages.get_mut(&id) else {
            return false;
        };
        if self.shortcuts.open {
            self.shortcuts.capture(ctx);
            return true;
        }
        if self.remote.manager || self.remote.text_edit.is_some() {
            return true;
        }
        if p.prompt.is_none() && !p.browser.review && pressed(ctx, Key::F5, M::NONE) {
            if p.object.is_some() || p.security.is_some() || p.studio.draft.is_some() {
                p.refresh_requested = true;
            } else {
                // A SQL document may contain writes. Refresh its catalog only.
                self.remote.db.selected.clone_from(&p.p.id);
                self.remote.db.refresh = true;
            }
            return true;
        }
        if p.browser.memo_open() && pressed(ctx, Key::Enter, M::CTRL) {
            p.browser.finish();
            return true;
        }
        if p.security.is_some() && p.prompt.is_none() {
            if pressed(ctx, Key::W, M::CTRL) {
                self.close_tab_shortcut();
            }
            return true;
        }
        if p.studio.draft.is_none() && ctx.input(|i| !i.raw.dropped_files.is_empty()) {
            let file = ctx.input(|i| {
                (i.raw.dropped_files.len() == 1)
                    .then(|| i.raw.dropped_files[0].path.clone())
                    .flatten()
            });
            if let Some(file) = file
                && transfer::data_file(&file)
            {
                p.import_file(file);
                return true;
            }
            return false;
        }
        if pressed(ctx, Key::W, M::CTRL) {
            self.close_tab_shortcut();
            return true;
        }
        if p.browser.review {
            return true;
        }
        if p.prompt.is_some() {
            if pressed(ctx, Key::Escape, M::NONE) {
                p.prompt = None;
            }
            return true;
        }
        if p.object.is_some() && p.studio.draft.is_none() && p.worker.started.is_none() {
            p.browser.keep_tab_focus(ctx);
        }
        for (key, mods, cmd) in [
            (Key::Enter, M::CTRL | M::SHIFT, Command::All),
            (Key::Enter, M::CTRL, Command::Run),
            (Key::S, M::CTRL, Command::Save),
            (Key::F6, M::ALT, Command::Format),
        ] {
            if pressed(ctx, key, mods) {
                p.cmd = Some(cmd);
                return true;
            }
        }
        if pressed(ctx, Key::Space, M::CTRL | M::SHIFT) {
            p.console.suggest = !p.console.suggest;
        }
        if p.studio.draft.is_none()
            && p.object.is_some()
            && !ctx.wants_keyboard_input()
            && p.worker.started.is_none()
        {
            if pressed(ctx, Key::Z, M::CTRL) {
                p.browser.undo(false);
            }
            if pressed(ctx, Key::Y, M::CTRL) {
                p.browser.undo(true);
            }
        }
        true
    }
    pub(crate) fn database_frame(&mut self, ctx: &Context) {
        self.remote
            .db
            .pages
            .retain(|id, _| self.tabs.iter().any(|t| t.id == *id));
        self.remote
            .db
            .poll_trees(ctx, &self.remote.work.book.databases);

        let active = self.tab().id;
        let remote = &mut self.remote;
        let mut changes = Vec::new();
        for (id, page) in &mut remote.db.pages {
            page.poll();
            page.refresh_if_ready();
            if *id != active && !page.browser.review {
                page.browser.finish();
                page.flush_cell();
            }
            if let Some(title) = page.studio.rename.take()
                && let Some(tab) = self.tabs.iter_mut().find(|t| t.id == *id)
            {
                tab.connection = Some(title);
            }
            if let Some(title) = self
                .tabs
                .iter_mut()
                .find(|t| t.id == *id)
                .and_then(|t| t.connection.as_mut())
            {
                let dirty = page.studio.has_changes()
                    || page.browser.save_failed
                    || page.security.as_ref().is_some_and(|s| s.pending());
                if dirty && !page.studio.marked {
                    title.insert_str(0, "* ");
                }
                if !dirty && page.studio.marked && title.starts_with("* ") {
                    title.drain(..2);
                }
                page.studio.marked = dirty;
            }
            if !page.console.transaction
                && page.catalog_change.is_some()
                && !remote
                    .db
                    .trees
                    .get(&page.p.id)
                    .is_some_and(panel::Tree::busy)
                && let Some(kind) = page.catalog_change.take()
            {
                changes.push((page.p.clone(), kind));
            }
        }
        for (p, kind) in changes {
            let book = &mut remote.work.book.databases;
            if let Some(saved) = book.get(&p.id).cloned()
                && saved.same_host(&p)
                && saved.port == p.port
                && (p.engine != Engine::SQLite || saved.database == p.database)
                && let Some(tree) = remote.db.trees.get(&p.id)
                && !tree.busy()
                && tree.connected()
            {
                let parent = tree.container(&p, kind);
                remote
                    .db
                    .expand(ctx, book, &remote.accounts, &saved, parent, true);
            }
        }
        if let Some(open) = self.remote.db.open.take() {
            self.remote.db.tree_focus = false;
            let security = matches!(open, Open::Security(..));
            let mut privilege_target = None;
            let review = matches!(open, Open::Review(..));
            let launch = if let Open::Launch(_, _, mode) = &open {
                Some(*mode)
            } else {
                None
            };
            let mut draft = None;
            let (p, object, filter, text) = match open {
                Open::Draft(d) => {
                    let p = d.p.clone();
                    draft = Some(d);
                    (p, None, None, String::new())
                }
                Open::Security(p, selected) => {
                    privilege_target = selected;
                    (p, None, None, String::new())
                }
                Open::Launch(p, obj, _) => (p, obj, None, String::new()),
                Open::Table(p, o, f) => (p, Some(o), f, String::new()),
                Open::Sql(p, text) | Open::Review(p, text) => (p, None, None, text),
            };
            let existing = if security {
                self.remote.db.pages.iter().find_map(|(id, page)| {
                    (page.security.is_some()
                        && page.p.id == p.id
                        && (p.engine.mysql() || page.p.database == p.database)
                        && page.p.same_host(&p)
                        && page.p.port == p.port)
                        .then_some(*id)
                })
            } else {
                object.as_ref().and_then(|o| {
                    self.remote.db.pages.iter().find_map(|(id, page)| {
                        (page.p.id == p.id
                            && page.p.database == p.database
                            && page.p.same_host(&p)
                            && page.p.port == p.port
                            && page.object.as_ref().is_some_and(|obj| {
                                obj.name == o.name && obj.schema == o.schema && obj.kind == o.kind
                            }))
                        .then_some(*id)
                    })
                })
            };
            if let Some(id) = existing {
                self.remote.db.focus = Some(id);
                if let Some(o) = privilege_target
                    && let Some(manager) = self
                        .remote
                        .db
                        .pages
                        .get_mut(&id)
                        .and_then(|page| page.security.as_mut())
                {
                    manager.focus(o);
                }
                if let Some(mode) = launch
                    && let Some(page) = self.remote.db.pages.get_mut(&id)
                {
                    if page.studio.draft.is_none() {
                        page.launch = Some(mode);
                    } else {
                        page.message = tr!(
                            "Finish the current design first",
                            "Önce açık tasarımı tamamlayın"
                        )
                        .into();
                    }
                }
                if let Some(filter) = filter
                    && let Some(page) = self.remote.db.pages.get_mut(&id)
                    && !page.browser.pending()
                    && page.studio.draft.is_none()
                    && page.worker.started.is_none()
                {
                    page.studio.needs_data = false;
                    page.browser.navigate(filter);
                    page.reload();
                }
            } else if self
                .remote
                .db
                .pages
                .values()
                .filter(|tab| tab.p.id == p.id)
                .count()
                >= 16
            {
                self.notify(
                    ctx,
                    tr!(
                        "Close an unused database tab first (16 sessions per connection).",
                        "Bu bağlantıda 16 sekme açık. Önce kullanmadığınız birini kapatın."
                    ),
                );
            } else {
                let name = if let Some(d) = &draft {
                    d.caption()
                } else if security {
                    tr!("Security", "Yetkiler")
                } else {
                    object.as_ref().map_or("SQL", |o| o.name.as_str())
                };
                let tab = Tab {
                    connection: Some(format!("{name}  ·  {}", p.name)),
                    ..Tab::default()
                };
                let mut page = Page::new(p, object, filter, text, &self.remote.accounts, ctx);
                page.studio.draft = draft;
                if let Some(Launch::View(i)) = launch {
                    page.browser.view = i;
                } else {
                    if let Some(Launch::Edit(view, _, _)) = launch {
                        page.browser.view = view;
                    }
                    page.launch = launch;
                }
                if security {
                    let mut manager = Box::<security::Security>::default();
                    if let Some(o) = privilege_target {
                        manager.focus(o);
                    }
                    page.security = Some(manager);
                    page.send(Job::Run(security::queries(page.p.engine), 50000));
                }
                if review {
                    match sql::split(page.p.engine, &page.console.text, None) {
                        Ok(statements) => page.run(statements),
                        Err(e) => page.message = e,
                    }
                }
                self.remote.db.pages.insert(tab.id, page);
                self.add_tab(tab);
            }
            ctx.request_repaint();
        }
        if let Some(i) = self
            .remote
            .db
            .focus
            .take()
            .and_then(|id| self.tab_index(id))
        {
            self.activate_tab(i);
        }
        let id = self.tab().id;
        let db = &mut self.remote.db;
        if db.busy_count() > 0 {
            ctx.request_repaint_after(Duration::from_millis(120));
        }
        if let Some(mut page) = db.pages.remove(&id) {
            let style = ctx.style();
            let surface = egui::Frame::central_panel(&style)
                .fill(style.visuals.extreme_bg_color)
                .inner_margin(egui::Margin::symmetric(5, 4));
            egui::CentralPanel::default()
                .frame(surface)
                .show(ctx, |ui| {
                    ui.push_id(("db", id), |ui| {
                        page.show(
                            ui,
                            id,
                            db,
                            &self.remote.accounts,
                            &mut self.remote.work.book.databases,
                        );
                    })
                });
            db.pages.insert(id, page);
            if db.open.is_some() {
                ctx.request_repaint();
            }
        }
    }
}
impl Workspace {
    pub(crate) fn busy_count(&self) -> usize {
        self.pages
            .values()
            .filter(|p| p.worker.started.is_some())
            .count()
            + self.trees.values().filter(|t| t.busy()).count()
            + usize::from(self.testing.is_some())
    }
}
