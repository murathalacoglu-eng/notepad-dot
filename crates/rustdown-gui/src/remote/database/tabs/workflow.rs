use super::*;
use crate::test_harness::{Harness, find_text};
use egui::{Event, FullOutput, PointerButton, Pos2};

struct Window {
    ctx: Context,
    app: RustdownApp,
    time: f64,
    size: egui::Vec2,
}

#[test]
fn create_sqlite_persist_reopen_and_protect_existing_file() -> Result<()> {
    let dir = tempfile::tempdir().map_err(driver::err)?;
    let path = dir.path().join("çalışma.db");
    let vault_path = dir.path().join("test.npvault");
    let mut w = Window::new();
    let draft = || {
        Dialog::Edit(
            Box::new(Profile {
                engine: Engine::SQLite,
                database: path.display().to_string(),
                group: "Birim/Arşiv".into(),
                charset: "UTF16le".into(),
                ..Profile::default()
            }),
            true,
        )
    };
    w.app.remote.db.dialog = Some(draft());
    w.press(tr!("Save & connect", "Kaydet ve bağlan"))?;
    w.wait()?;
    assert_eq!(w.app.remote.work.book.databases.entries.len(), 1);
    let conn = rusqlite::Connection::open(&path).map_err(driver::err)?;
    let encoding: String = conn
        .query_row("PRAGMA encoding", [], |r| r.get(0))
        .map_err(driver::err)?;
    assert_eq!(encoding, "UTF-16le");
    drop(conn);
    w.press(tr!("＋ New table", "＋ Yeni tablo"))?;
    let x = w.label("main")?.x;
    let y = w.label(tr!("Name", "Ad"))?.y;
    w.click(egui::pos2(x, y), 1);
    w.frame(vec![Event::Text("deneme".into())]);
    w.press(tr!("＋ Email", "＋ E-posta"))?;
    w.press(tr!("＋ Date", "＋ Tarih"))?;
    w.press(tr!("Apply changes", "Değişiklikleri uygula"))?;
    w.press(tr!("Confirm and run", "Onayla ve çalıştır"))?;
    w.wait()?;
    let page = &w.app.remote.db.pages[&w.app.tab().id];
    assert!(
        page.message.is_empty(),
        "{} {}",
        page.message,
        page.console.text
    );
    w.label("deneme")
        .map_err(|e| format!("After CREATE: {e}"))?;
    let db = rusqlite::Connection::open(&path).map_err(driver::err)?;
    db.execute(
        "INSERT INTO deneme(email) VALUES ('example@test.invalid')",
        [],
    )
    .map_err(driver::err)?;
    let stamp: String = db
        .query_row("SELECT created_at FROM deneme", [], |row| row.get(0))
        .map_err(driver::err)?;
    assert!(!stamp.is_empty());
    drop(db);
    w.app.remote.db.dialog = Some(draft());
    w.press(tr!("Save", "Kaydet"))?;
    assert_eq!(w.app.remote.work.book.databases.entries.len(), 1);
    assert!(!w.app.remote.db.notice.is_empty());
    vault::save_store(&vault_path, &[], &w.app.remote.work.book)?;
    let mut reopened = Window::new();
    reopened.app.remote.work.book = vault::load_store(&vault_path)?.1;
    let p = &reopened.app.remote.work.book.databases.entries[0];
    assert_eq!(p.group, "Birim/Arşiv");
    let title = format!("{}  ·  SQLite  {}", p.name, p.environment.title());
    let pos = reopened.label(&title)?;
    reopened.click(pos, 1);
    let after = reopened.label(&title)?;
    assert!(
        (pos.y - after.y).abs() < 1.0,
        "Selection moved the connection: {pos:?} to {after:?}"
    );
    reopened.click(pos, 2);
    reopened.wait()?;
    reopened.label("deneme")?;
    Ok(())
}
#[test]
#[ignore = "requires temporary loopback database fixtures"]
fn isolated_servers_add_and_connect() -> Result<()> {
    for (engine, port, db) in [
        (Engine::MySQL, 49372, "np_qa"),
        (Engine::MariaDB, 49373, "np_qa"),
        (Engine::PostgreSQL, 49374, "postgres"),
    ] {
        let mut w = Window::new();
        w.app.remote.db.add_menu();
        w.press(tr!("＋ New connection", "＋ Yeni bağlantı"))?;
        w.press(&format!("{engine:?}"))?;
        let Some(Dialog::Edit(profile, false)) = &mut w.app.remote.db.dialog else {
            return Err(invalid());
        };
        assert_eq!(profile.engine, engine);
        profile.host = "127.0.0.1".into();
        profile.name = format!("{engine:?}");
        profile.port = port;
        profile.user = "np_test".into();
        profile.remember = false;
        profile.password = std::env::var("NP_TEST_PASS").map_err(driver::err)?;
        let tls = std::env::var("NP_QA_TLS").ok();
        profile.tls = tls.is_some();
        w.press(tr!("Test", "Test et"))?;
        w.wait()?;
        if let Some(fingerprint) = tls {
            assert!(
                w.app.remote.db.trust.is_some(),
                "{engine:?} {}",
                w.app.remote.db.notice
            );
            w.label(&format!("SHA-256  {fingerprint}"))?;
            w.press(tr!("Trust for this connection", "Bu bağlantı için güven"))?;
            w.wait()?;
        }
        assert!(
            w.app.remote.db.notice.starts_with('✓'),
            "{engine:?} {}",
            w.app.remote.db.notice
        );
        w.press(tr!("Save & connect", "Kaydet ve bağlan"))?;
        w.wait()?;
        let book = &w.app.remote.work.book.databases;
        assert_eq!(
            book.entries.len(),
            1,
            "{engine:?} {}",
            w.app.remote.db.notice
        );
        assert!(book.entries[0].password.is_empty());
        w.press(db)?;
        w.wait()?;
        if engine == Engine::PostgreSQL {
            w.press("public")?;
            w.wait()?;
        }
        assert!(
            w.app.remote.db.notice.is_empty(),
            "{engine:?} {}",
            w.app.remote.db.notice
        );
        w.press("＋ SQL")?;
        w.settle();
        let sql = if engine.mysql() {
            "SELECT DATABASE()"
        } else {
            "SELECT current_database()"
        };
        w.frame(vec![Event::Text(sql.into())]);
        w.press(tr!("▶ Run", "▶ Çalıştır"))?;
        w.wait()?;
        let page = &w.app.remote.db.pages[&w.app.tab().id];
        assert_eq!(
            page.console
                .results
                .first()
                .ok_or_else(|| format!("{engine:?}: {} {}", page.message, page.console.text))?
                .val(0, 0),
            db
        );
        let name = format!("ui_{}", std::process::id());
        w.press("＋ SQL")?;
        w.settle();
        w.frame(vec![Event::Text(format!(
            "CREATE TABLE {name} (id INTEGER PRIMARY KEY, label TEXT)"
        ))]);
        w.press(tr!("▶ Run", "▶ Çalıştır"))?;
        w.press(tr!("Confirm and run", "Onayla ve çalıştır"))?;
        w.wait()?;
        w.size = egui::vec2(1540., 900.);
        let table = w.label(&name)?;
        w.right_click(table);
        w.label(tr!("Table design", "Tablo tasarımı"))?;
        w.label(tr!("Properties", "Özellikler"))?;
        w.press(tr!("Retrieve data", "Verileri getir"))?;
        w.wait()?;
        let page = &w.app.remote.db.pages[&w.app.tab().id];
        assert!(
            page.browser.editable(),
            "{engine:?} {} {:?}",
            page.message,
            page.browser.data.names
        );
        w.size = egui::vec2(1540., 900.);
        for (view, tab) in [
            (1, tr!("Columns", "Sütunlar")),
            (2, tr!("Constraints", "Kısıtlar")),
            (4, tr!("Indexes", "İndeksler")),
            (5, tr!("Options", "Seçenekler")),
            (6, tr!("Triggers", "Tetikleyiciler")),
            (7, tr!("Partitions", "Bölümler")),
            (0, tr!("Data", "Veri")),
        ] {
            w.press(tab)?;
            w.settle();
            assert_eq!(w.app.remote.db.pages[&w.app.tab().id].browser.view, view);
        }
        w.press("DDL")?;
        w.label(tr!("▾ SQL definition", "▾ SQL tanımı"))?;
        w.press(tr!("▾ SQL definition", "▾ SQL tanımı"))?;
        w.press(tr!("▸ SQL definition", "▸ SQL tanımı"))?;
        w.label(tr!("Copy", "Kopyala"))?;
        w.press("•••")?;
        w.press(tr!("Accounts", "Yetkiler"))?;
        w.wait()?;
        w.press("np_test")?;
        w.press(tr!("Object privileges", "Nesne yetkileri"))?;
        w.label(tr!("Objects", "Nesneler"))?;
        w.label(tr!("Granted privileges", "Verilmiş yetkiler"))?;
    }
    Ok(())
}
impl Window {
    fn new() -> Self {
        Self {
            ctx: Harness::new().ctx,
            app: RustdownApp::default(),
            time: 0.,
            size: egui::vec2(990., 650.),
        }
    }
    fn frame(&mut self, events: Vec<Event>) -> FullOutput {
        self.time += 0.04;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, self.size)),
            events,
            time: Some(self.time),
            ..Default::default()
        };
        self.ctx.run(input, |ctx| {
            self.app.database_keys(ctx);
            egui::SidePanel::right("database")
                .exact_width(295.)
                .show(ctx, |ui| self.app.remote.database_panel(ui));
            self.app.database_frame(ctx);
            self.app.database_finish(ctx);
        })
    }
    fn settle(&mut self) -> FullOutput {
        for _ in 0..6 {
            self.frame(vec![]);
        }
        self.frame(vec![])
    }
    fn wait(&mut self) -> Result<()> {
        // Background SQLite workers may be descheduled on a busy CI runner.
        // Wait for completion against a wall-clock deadline, not a frame count.
        let start = std::time::Instant::now();
        loop {
            self.frame(vec![]);
            let busy = self.app.remote.db.busy_count();
            if busy == 0 {
                return Ok(());
            }
            if start.elapsed() >= Duration::from_secs(10) {
                return Err(format!(
                    "Database test timed out after 10s with {busy} operations pending"
                ));
            }
            std::thread::sleep(Duration::from_millis(4));
        }
    }
    fn label(&mut self, label: &str) -> Result<Pos2> {
        let output = self.settle();
        let rect = find_text(&output, label)
            .ok_or_else(|| format!("Missing {label:?}: {}", self.app.remote.db.notice))?;
        assert!(
            self.ctx.content_rect().contains_rect(rect),
            "{label} {rect:?}"
        );
        Ok(rect.center())
    }
    fn right_click(&mut self, pos: Pos2) {
        self.time += 0.6;
        self.frame(vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            self.frame(vec![Event::PointerButton {
                pos,
                button: PointerButton::Secondary,
                pressed,
                modifiers: M::NONE,
            }]);
        }
    }
    fn click(&mut self, pos: Pos2, clicks: usize) {
        self.time += 0.6;
        self.frame(vec![Event::PointerMoved(pos)]);
        for _ in 0..clicks {
            for pressed in [true, false] {
                self.frame(vec![Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: M::NONE,
                }]);
            }
        }
    }
    fn press(&mut self, label: &str) -> Result<()> {
        let pos = self.label(label)?;
        self.click(pos, 1);
        Ok(())
    }
    fn sqlite(&mut self, path: &Path) -> Result<()> {
        self.app.remote.db.add_menu();
        self.press(tr!("＋ New connection", "＋ Yeni bağlantı"))?;
        self.press("SQLite")?;
        let Some(Dialog::Edit(profile, false)) = &mut self.app.remote.db.dialog else {
            return Err("dialog".into());
        };
        assert_eq!(profile.engine, Engine::SQLite);
        profile.database = path.display().to_string();
        profile.group = "Türkiye / İzmir".into();
        Ok(())
    }
}
#[test]
fn invalid_file_never_becomes_a_connection() -> Result<()> {
    let dir = tempfile::tempdir().map_err(driver::err)?;
    let path = dir.path().join("invalid.db");
    let mut w = Window::new();
    w.sqlite(&path)?;
    w.press(tr!("Save & connect", "Kaydet ve bağlan"))?;
    w.wait()?;
    assert!(w.app.remote.work.book.databases.entries.is_empty());
    assert!(!path.exists());
    std::fs::write(&path, b"not a database file, just plain text").map_err(driver::err)?;
    w.press(tr!("Test", "Test et"))?;
    w.wait()?;
    assert!(!w.app.remote.db.notice.starts_with('✓'));
    w.press(tr!("Save", "Kaydet"))?;
    w.wait()?;
    assert!(w.app.remote.work.book.databases.entries.is_empty());
    assert!(w.app.remote.db.dialog.is_some());
    Ok(())
}
#[test]
fn add_test_connect_edit_commit_and_query() -> Result<()> {
    let dir = tempfile::tempdir().map_err(driver::err)?;
    let path = dir.path().join("Müşteriler.sqlite");
    let conn = rusqlite::Connection::open(&path).map_err(driver::err)?;
    conn.execute_batch("CREATE TABLE people(id INTEGER PRIMARY KEY, name TEXT, note TEXT); INSERT INTO people(name) VALUES('Işık');").map_err(driver::err)?;
    let mut w = Window::new();
    w.sqlite(&path)?;
    w.press(tr!("Test", "Test et"))?;
    w.wait()?;
    assert!(
        w.app.remote.db.notice.starts_with('✓'),
        "{}",
        w.app.remote.db.notice
    );
    w.press(tr!("Save & connect", "Kaydet ve bağlan"))?;
    w.wait()?;
    let book = &w.app.remote.work.book.databases;
    assert_eq!(book.entries.len(), 1);
    assert_eq!(book.entries[0].group, "Türkiye/İzmir");
    assert_eq!(book.entries[0].name, "Müşteriler.sqlite");
    let table = w.label("people")?;
    w.click(table, 2);
    w.wait()?;
    let tab_id = w.app.tab().id;
    let page = &w.app.remote.db.pages[&tab_id];
    assert_eq!(page.browser.view, 0);
    assert_eq!(page.browser.data.val(0, 1), "Işık");
    w.press(tr!("Columns", "Sütunlar"))?;
    let heading = w.label(tr!("Data type", "Veri tipi"))?;
    let sql_def = w.label(tr!("▾ SQL definition", "▾ SQL tanımı"))?;
    let footer = w.label(tr!("Apply changes", "Değişiklikleri uygula"))?;
    assert!(heading.y < sql_def.y && sql_def.y < footer.y);
    w.press(tr!("Indexes", "İndeksler"))?;
    w.press(tr!("＋ Unique index", "＋ Benzersiz indeks"))?;
    w.settle();
    w.press("name")?;
    w.press(tr!("Apply changes", "Değişiklikleri uygula"))?;
    w.press(tr!("Confirm and run", "Onayla ve çalıştır"))?;
    w.wait()?;
    assert_eq!(tab_id, w.app.tab().id);
    let after = &w.app.remote.db.pages[&tab_id];
    assert!(
        after
            .browser
            .table
            .index_names
            .iter()
            .any(|n| n == "idx_people_name"),
        "{} {:?}",
        after.message,
        after.browser.table.index_names
    );
    assert_eq!(after.browser.table.index_labels, ["idx_people_name"]);
    w.press(tr!("Data", "Veri"))?;
    w.wait()?;
    let null = w.label("NULL")?;
    w.click(null, 2);
    w.settle();
    let name = w.label("Işık")?;
    w.click(name, 1);
    w.settle();
    let id = w.app.tab().id;
    assert!(
        !w.app.remote.db.pages[&id].browser.pending(),
        "unchanged NULL was edited"
    );
    w.frame(vec![Event::Paste("Yağmur".into())]);
    w.press("✓")?;
    w.press(tr!("Apply & commit", "Uygula ve kaydet"))?;
    w.wait()?;
    let count: i64 = conn
        .query_row(
            "SELECT count(*) FROM people WHERE name='Yağmur' AND note IS NULL",
            [],
            |row| row.get(0),
        )
        .map_err(driver::err)?;
    assert_eq!(count, 1);
    w.press("＋ SQL")?;
    w.settle();
    w.frame(vec![Event::Text("SELECT name FROM people".into())]);
    w.press(tr!("▶ Run", "▶ Çalıştır"))?;
    w.wait()?;
    let sql = &w.app.remote.db.pages[&w.app.tab().id];
    assert_eq!(
        sql.console
            .results
            .first()
            .ok_or_else(|| format!("{} {}", sql.message, sql.console.text))?
            .val(0, 0),
        "Yağmur"
    );
    Ok(())
}

#[test]
fn compact_dark_start_and_designer() -> Result<()> {
    let mut w = Window::new();
    w.size = egui::vec2(700., 520.);
    w.ctx.set_visuals(egui::Visuals::dark());
    w.label(tr!("Open SQLite file", "SQLite dosyası aç"))?;
    w.label(tr!("Create SQLite", "Yeni SQLite oluştur"))?;
    w.press(tr!("Connect to a server", "Sunucuya bağlan"))?;
    w.label(tr!("Save & connect", "Kaydet ve bağlan"))?;
    let p = Profile {
        engine: Engine::SQLite,
        schema: "main".into(),
        name: "Local".into(),
        ..Profile::default()
    };
    w.app.remote.db.dialog = Some(Dialog::Design(Box::new(Design::new(p, None))));
    let x = w.label("main")?.x;
    let y = w.label(tr!("Name", "Ad"))?.y;
    w.click(egui::pos2(x, y), 1);
    w.frame(vec![Event::Text("visits".into())]);
    w.press(tr!("＋ Active", "＋ Aktif"))?;
    w.press(tr!("Review in SQL editor", "SQL editöründe incele"))?;
    w.settle();
    let page = w
        .app
        .remote
        .db
        .pages
        .get(&w.app.tab().id)
        .ok_or_else(invalid)?;
    assert!(page.console.text.contains("visits") && page.console.text.contains("active"));
    assert!(page.worker.started.is_none());
    Ok(())
}

#[test]
fn spreadsheet_focus_and_stable_geometry() -> Result<()> {
    let dir = tempfile::tempdir().map_err(driver::err)?;
    let path = dir.path().join("sheet.sqlite");
    let conn = rusqlite::Connection::open(&path).map_err(driver::err)?;
    conn.execute_batch("CREATE TABLE districts(id VARCHAR(5), district TEXT, price TEXT, shipping INTEGER); INSERT INTO districts VALUES('6','Aydıncık','0',2),('6','Bala','0',1);").map_err(driver::err)?;
    let mut w = Window::new();
    w.sqlite(&path)?;
    w.press(tr!("Save & connect", "Kaydet ve bağlan"))?;
    w.wait()?;
    let pt = w.label("districts")?;
    w.click(pt, 2);
    w.wait()?;
    let cell = w.label("Aydıncık")?;
    let anchor = w.label("Bala")?;
    let key = |key| Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: M::NONE,
    };
    w.click(cell, 1);
    assert_eq!(w.label("Bala")?, anchor);
    w.frame(vec![key(Key::Tab)]);
    w.frame(vec![key(Key::ArrowLeft)]);
    w.frame(vec![Event::Text("Ç".into())]);
    w.frame(vec![Event::Text("ankaya".into())]);
    assert_eq!(w.label("Bala")?, anchor);
    w.frame(vec![key(Key::Tab)]);
    w.label("Çankaya")?;
    w.frame(vec![Event::Text("18".into())]);
    w.frame(vec![key(Key::Enter)]);
    w.label("18")?;
    assert_eq!(w.label("Bala")?, anchor);
    w.frame(vec![key(Key::ArrowLeft)]);
    w.frame(vec![key(Key::F2)]);
    w.settle();
    w.frame(vec![Event::Text("abc".into())]);
    w.frame(vec![key(Key::Escape)]);
    assert_eq!(w.label("Bala")?, anchor);
    w.frame(vec![Event::Paste("İzmir".into())]);
    w.label("İzmir")?;
    w.click(cell, 1);
    w.wait()?;
    w.frame(vec![Event::Paste("Çankaya\t22\nŞişli\t34".into())]);
    w.label("Şişli")?;
    w.label("22")?;
    w.label("34")?;
    w.press("✓")?;
    w.press(tr!("Apply & commit", "Uygula ve kaydet"))?;
    w.wait()?;
    let count:i64=conn.query_row("SELECT COUNT(*) FROM districts WHERE (district='Çankaya' AND price='22') OR (district='Şişli' AND price='34')",[],|r|r.get(0)).map_err(driver::err)?;
    assert_eq!(count, 2);
    Ok(())
}

#[test]
fn column_cells_keep_position_and_apply_only_after_review() -> Result<()> {
    let dir = tempfile::tempdir().map_err(driver::err)?;
    let path = dir.path().join("columns.sqlite");
    let conn = rusqlite::Connection::open(&path).map_err(driver::err)?;
    conn.execute_batch("CREATE TABLE accounts(admin_id INTEGER PRIMARY KEY, durum TEXT, aciklama TEXT); INSERT INTO accounts VALUES(6,'İzmir','A');").map_err(driver::err)?;
    let mut w = Window::new();
    w.sqlite(&path)?;
    w.press(tr!("Save & connect", "Kaydet ve bağlan"))?;
    w.wait()?;
    let pt = w.label("accounts")?;
    w.click(pt, 2);
    w.wait()?;
    w.press(tr!("Columns", "Sütunlar"))?;
    let original = w.label("admin_id")?;
    let anchor = w.label("aciklama")?;
    let id = w.app.tab().id;
    w.click(original, 2);
    assert_eq!(w.label("aciklama")?, anchor);
    w.frame(vec![Event::Text("yenisi".into())]);
    assert_eq!(w.label("aciklama")?, anchor);
    let page = &w.app.remote.db.pages[&id];
    assert!(
        page.studio
            .draft
            .as_ref()
            .and_then(|d| d.cell_sql(&page.browser.table))
            .is_some_and(|s| s.contains("\"yenisi\""))
    );
    w.frame(vec![Event::Key {
        key: Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: M::NONE,
    }]);
    assert_eq!(w.label("admin_id")?, original);
    w.click(original, 1);
    w.frame(vec![Event::Key {
        key: Key::F2,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: M::NONE,
    }]);
    w.settle();
    w.frame(vec![Event::Text("kayıt_no".into())]);
    w.settle();
    let page = &w.app.remote.db.pages[&id];
    let planned = page
        .studio
        .draft
        .as_ref()
        .and_then(|d| d.cell_sql(&page.browser.table));
    assert!(
        planned.as_ref().is_some_and(|s| s.contains("kayıt_no")),
        "rename draft {planned:?}, focus={:?}, selected={:?}",
        w.ctx.memory(egui::Memory::focused),
        page.browser.column
    );
    w.press(tr!("Apply changes", "Değişiklikleri uygula"))?;
    w.settle();
    assert!(
        w.app.remote.db.pages[&id].prompt.is_some(),
        "rename confirmation {}",
        w.app.remote.db.pages[&id].message
    );
    assert!(w.app.tab().title().starts_with("* "));
    assert!(conn.prepare("SELECT admin_id FROM accounts").is_ok());
    w.press(tr!("Confirm and run", "Onayla ve çalıştır"))?;
    w.wait()?;
    assert_eq!(w.label("aciklama")?, anchor);
    let value: i64 = conn
        .query_row("SELECT kayıt_no FROM accounts", [], |r| r.get(0))
        .map_err(driver::err)?;
    assert_eq!(value, 6);
    assert!(!w.app.tab().title().starts_with("* "));
    w.press(tr!("＋ Column", "＋ Sütun"))?;
    assert_eq!(w.label("aciklama")?, anchor);
    w.frame(vec![Event::Text("sayi".into())]);
    w.settle();
    let page = &w.app.remote.db.pages[&id];
    let planned = page
        .studio
        .draft
        .as_ref()
        .and_then(|d| d.cell_sql(&page.browser.table));
    assert!(
        planned.as_ref().is_some_and(|s| s.contains("sayi")),
        "add draft {planned:?}, focus={:?}, selected={:?}",
        w.ctx.memory(egui::Memory::focused),
        page.browser.column
    );
    w.press(tr!("Apply changes", "Değişiklikleri uygula"))?;
    w.settle();
    assert!(
        w.app.remote.db.pages[&id].prompt.is_some(),
        "add confirmation {}",
        w.app.remote.db.pages[&id].message
    );
    w.press(tr!("Confirm and run", "Onayla ve çalıştır"))?;
    w.wait()?;
    w.label("sayi")?;
    assert!(conn.prepare("SELECT sayi FROM accounts").is_ok());
    Ok(())
}

#[test]
fn cell_exit_saves_one_value_and_keeps_the_grid() -> Result<()> {
    let dir = tempfile::tempdir().map_err(driver::err)?;
    let path = dir.path().join("cells.sqlite");
    let conn = rusqlite::Connection::open(&path).map_err(driver::err)?;
    conn.execute_batch("CREATE TABLE people(id INTEGER PRIMARY KEY, city VARCHAR(40) UNIQUE, note MEDIUMTEXT);
        INSERT INTO people VALUES(1,'Erzurum','Kısa'),(2,'Ankara','Diğer');
        CREATE TABLE changes(field TEXT);
        CREATE TRIGGER city_changed AFTER UPDATE OF city ON people BEGIN INSERT INTO changes VALUES ('city'); END;
        CREATE TRIGGER note_changed AFTER UPDATE OF note ON people BEGIN INSERT INTO changes VALUES ('note'); END;").map_err(driver::err)?;
    let mut w = Window::new();
    w.sqlite(&path)?;
    w.press(tr!("Save & connect", "Kaydet ve bağlan"))?;
    w.wait()?;
    let pt = w.label("people")?;
    w.click(pt, 2);
    w.wait()?;
    let tab = w.app.tab().id;
    let key = |key| Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: M::NONE,
    };
    let cell = w.label("Erzurum")?;
    let anchor = w.label("Ankara")?;
    w.click(cell, 1);
    w.frame(vec![Event::Text("Bolu".into())]);
    w.frame(vec![key(Key::Tab)]);
    w.wait()?;
    assert_eq!(w.label("Ankara")?, anchor);
    let page = &w.app.remote.db.pages[&tab];
    assert!(!page.browser.pending(), "{}", page.browser.error);
    assert_eq!(page.browser.data.val(0, 1), "Bolu");
    let fields = || {
        conn.query_row("SELECT group_concat(field) FROM changes", [], |row| {
            row.get::<_, String>(0)
        })
        .map_err(driver::err)
    };
    assert_eq!(fields()?, "city");
    let memo = w.label("Kısa")?;
    w.click(memo, 2);
    w.settle();
    assert!(w.app.remote.db.pages[&tab].browser.memo_open());
    w.frame(vec![Event::Text(" ek".into())]);
    w.frame(vec![key(Key::Escape)]);
    w.wait()?;
    assert_eq!(fields()?, "city");
    w.click(memo, 2);
    w.settle();
    w.frame(vec![Event::Paste(" satır\nikinci satır".into())]);
    let mut accept = key(Key::Enter);
    if let Event::Key { modifiers, .. } = &mut accept {
        *modifiers = M::CTRL;
    }
    w.frame(vec![accept]);
    w.wait()?;
    assert_eq!(fields()?, "city,note");
    let note: String = conn
        .query_row("SELECT note FROM people WHERE id=1", [], |row| row.get(0))
        .map_err(driver::err)?;
    assert!(note.contains("satır\nikinci satır"), "{note}");
    let pt = w.label("Bolu")?;
    w.click(pt, 1);
    w.frame(vec![Event::Text("Ankara".into())]);
    w.frame(vec![key(Key::Enter)]);
    w.wait()?;
    let b = &w.app.remote.db.pages[&tab].browser;
    assert!(b.save_failed && b.pending() && !b.error.is_empty());
    assert_eq!(fields()?, "city,note");
    Ok(())
}

fn shortcut(key: Key, modifiers: M) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

#[test]
fn f5_targets_last_clicked_pane_and_preserves_schema_drafts() -> Result<()> {
    let dir = tempfile::tempdir().map_err(driver::err)?;
    let path = dir.path().join("studio.sqlite");
    let db = rusqlite::Connection::open(&path).map_err(driver::err)?;
    db.execute_batch("CREATE TABLE cities(id INTEGER PRIMARY KEY, city TEXT, code INT);
        INSERT INTO cities VALUES(2,'İzmir',35),(5,'Bolu',14);
        CREATE TABLE addresses(id INTEGER PRIMARY KEY, city_id INTEGER REFERENCES cities(id) ON DELETE CASCADE);").map_err(driver::err)?;
    let mut w = Window::new();
    w.sqlite(&path)?;
    w.press(tr!("Save & connect", "Kaydet ve bağlan"))?;
    w.wait()?;
    let tree = w.label("cities")?;
    w.click(tree, 2);
    w.wait()?;
    let id = w.app.tab().id;
    let pt = w.label("Bolu")?;
    w.click(pt, 1);
    db.execute_batch(
        "INSERT INTO cities VALUES(1,'Ankara',6); UPDATE cities SET city='Bursa' WHERE id=5;
        ALTER TABLE cities ADD COLUMN note TEXT; CREATE TABLE extra_table(id INTEGER);",
    )
    .map_err(driver::err)?;
    w.frame(vec![Event::PointerMoved(tree)]);
    w.frame(vec![shortcut(Key::F5, M::NONE)]);
    w.wait()?;
    w.label("Bursa")?;
    let page = &w.app.remote.db.pages[&id];
    assert_eq!(page.browser.table.columns.len(), 4);
    assert_eq!(page.browser.selection(), Some((2, 1)));
    w.frame(vec![shortcut(Key::Q, M::CTRL)]);
    w.wait()?;
    let page = &w.app.remote.db.pages[&id];
    assert_eq!(page.browser.data.rows.len(), 1);
    assert_eq!(page.browser.data.val(0, 1), "Bursa");
    w.click(tree, 1);
    w.frame(vec![Event::PointerMoved(pt)]);
    w.frame(vec![shortcut(Key::F5, M::NONE)]);
    w.wait()?;
    w.label("extra_table")?;
    assert_eq!(w.app.remote.db.pages[&id].browser.data.rows.len(), 1);
    w.press(tr!("Indexes", "İndeksler"))?;
    db.execute_batch("CREATE UNIQUE INDEX city_pair ON cities(code,city);")
        .map_err(driver::err)?;
    w.frame(vec![shortcut(Key::F5, M::NONE)]);
    w.wait()?;
    w.label("city_pair")?;
    let info = &w.app.remote.db.pages[&id].browser.table.index_details["city_pair"];
    assert!(info.unique);
    assert_eq!(info.columns, ["code", "city"]);
    assert_eq!(info.keys[0].1, "ASC");
    db.execute_batch("CREATE TRIGGER city_log AFTER UPDATE ON cities BEGIN SELECT 1; END;")
        .map_err(driver::err)?;
    w.press(tr!("Triggers", "Tetikleyiciler"))?;
    w.frame(vec![shortcut(Key::F5, M::NONE)]);
    w.wait()?;
    w.label("city_log")?;
    assert!(w.app.remote.db.pages[&id].browser.table.triggers[0][3].contains("AFTER UPDATE"));
    w.press(tr!("Columns", "Sütunlar"))?;
    db.execute_batch("ALTER TABLE cities ADD COLUMN region TEXT;")
        .map_err(driver::err)?;
    w.press(tr!("↻ Refresh object", "↻ Nesneyi yenile"))?;
    w.wait()?;
    w.label("region")?;
    w.frame(vec![shortcut(Key::Insert, M::NONE)]);
    w.settle();
    w.frame(vec![shortcut(Key::F5, M::NONE)]);
    w.wait()?;
    assert!(w.app.remote.db.pages[&id].studio.draft.is_some());
    assert!(!w.app.remote.db.pages[&id].message.is_empty());
    w.frame(vec![shortcut(Key::Escape, M::NONE)]);
    w.settle();
    let table = w.label("addresses")?;
    w.click(table, 2);
    w.wait()?;
    w.press(tr!("Constraints", "Kısıtlar"))?;
    w.label("CASCADE")?;
    Ok(())
}

#[test]
fn data_toolbar_and_draft_protection() -> Result<()> {
    let dir = tempfile::tempdir().map_err(driver::err)?;
    let path = dir.path().join("refresh.sqlite");
    let db = rusqlite::Connection::open(&path).map_err(driver::err)?;
    db.execute_batch("CREATE TABLE cities(id INTEGER PRIMARY KEY, city VARCHAR(50));INSERT INTO cities VALUES(1,'Aydın');").map_err(driver::err)?;
    let mut w = Window::new();
    w.sqlite(&path)?;
    w.press(tr!("Save & connect", "Kaydet ve bağlan"))?;
    w.wait()?;
    let tree = w.label("cities")?;
    w.click(tree, 2);
    w.wait()?;
    let id = w.app.tab().id;
    db.execute_batch("UPDATE cities SET city='Çeşme';")
        .map_err(driver::err)?;
    let mut out = w.settle();
    out.shapes.reverse();
    let button = find_text(&out, "↻").ok_or("no refresh button")?;
    assert!(button.center().x < w.size.x - 300.);
    w.click(button.center(), 1);
    w.wait()?;
    w.press("Çeşme")?;
    w.frame(vec![Event::Text("Bergama".into())]);
    w.frame(vec![shortcut(Key::F5, M::NONE)]);
    w.settle();
    assert!(w.app.remote.db.pages[&id].browser.pending());
    let actual: String = db
        .query_row("SELECT city FROM cities", [], |r| r.get(0))
        .map_err(driver::err)?;
    assert_eq!(actual, "Çeşme");
    Ok(())
}

#[test]
fn context_menus_follow_selection_and_section_tabs_stay_in_place() -> Result<()> {
    let dir = tempfile::tempdir().map_err(driver::err)?;
    let path = dir.path().join("menus.sqlite");
    let db = rusqlite::Connection::open(&path).map_err(driver::err)?;
    db.execute_batch("CREATE TABLE cities(id INTEGER PRIMARY KEY, city VARCHAR(50)); INSERT INTO cities VALUES(1,'Aydın'); CREATE INDEX idx_city ON cities(city); CREATE TABLE districts(id INTEGER);").map_err(driver::err)?;
    let mut w = Window::new();
    w.sqlite(&path)?;
    w.press(tr!("Save & connect", "Kaydet ve bağlan"))?;
    w.wait()?;
    let tree = w.label("cities")?;
    w.click(tree, 2);
    w.wait()?;
    let data = tr!("Data", "Veri");
    let pos = w.label(data)?;
    for (section, target, action) in [
        (data, "Aydın", tr!("Quick filter", "Hızlı filtre")),
        (data, "city", tr!("Ascending", "Artan sırala")),
        (
            tr!("Columns", "Sütunlar"),
            "city",
            tr!("Copy column name", "Sütun adını kopyala"),
        ),
        (
            tr!("Indexes", "İndeksler"),
            "idx_city",
            tr!("Copy index name", "İndeks adını kopyala"),
        ),
    ] {
        w.press(section)?;
        let pt = w.label(target)?;
        assert!((w.label(data)?.y - pos.y).abs() <= 1.);
        w.right_click(pt);
        w.label(action)?;
        w.frame(vec![shortcut(Key::Escape, M::NONE)]);
        w.settle();
    }
    w.press(data)?;
    w.wait()?;
    w.press("\"main\".\"cities\"  ▾")?;
    let mut output = w.settle();
    output.shapes.reverse();
    let item = find_text(&output, "districts")
        .ok_or("table picker")?
        .center();
    assert!(item.x < w.size.x - 295.);
    w.click(item, 1);
    w.wait()?;
    assert_eq!(w.app.remote.db.pages.len(), 2);
    Ok(())
}

fn privilege_window() -> Window {
    let mut w = Window::new();
    let p = Profile {
        engine: Engine::MySQL,
        name: "Yerel MySQL".into(),
        readonly: false,
        ..Profile::default()
    };
    let mut page = Page::new(p, None, None, String::new(), &[], &w.ctx);
    page.locked = false;
    let mut s = Box::<security::Security>::default();
    let mut users = Grid::default();
    let mut targets = Grid::default();
    let mut grants = Grid::default();
    let record = |fields: &[&str]| {
        fields
            .iter()
            .map(|x| Some((*x).to_string()))
            .collect::<Vec<_>>()
    };
    for name in ["editor", "rapor", "destek", "stok", "web"] {
        users
            .rows
            .push(record(&[name, "%", "ANY", "plugin", "0", "0", "0", "5"]));
    }
    users.rows.push(record(&[
        "admin",
        "localhost",
        "",
        "plugin",
        "0",
        "0",
        "0",
        "5",
    ]));
    for db in [
        "arsiv", "demo", "magaza", "muhasebe", "personel", "satis", "test", "web",
    ] {
        targets.rows.push(record(&[db, "", ""]));
        for name in ["customers", "orders", "products"] {
            targets.rows.push(record(&[db, name, "BASE TABLE"]));
        }
    }
    for (db, table, key) in [
        ("demo", "customers", "SELECT"),
        ("demo", "customers", "UPDATE"),
        ("demo", "orders", "SELECT"),
        ("magaza", "", "SELECT"),
        ("magaza", "", "INSERT"),
        ("satis", "", "UPDATE"),
    ] {
        grants
            .rows
            .push(record(&["'editor'@'%'", db, table, key, "NO"]));
    }
    s.accept(vec![users, targets, grants], Engine::MySQL);
    page.security = Some(s);
    let id = w.app.tab().id;
    w.app.tabs[0].connection = Some("Yetkiler  ·  Yerel MySQL".into());
    w.app.remote.db.pages.insert(id, page);
    w
}
#[test]
fn security_switch_objects_review_and_undo() -> Result<()> {
    let mut w = privilege_window();
    w.size = egui::vec2(1490., 864.);
    let id = w.app.tab().id;
    w.label(tr!("Object privileges", "Nesne yetkileri"))?;
    w.press("DELETE")?;
    w.press("products")?;
    w.press("TRIGGER")?;
    let page = &w.app.remote.db.pages[&id];
    assert!(page.pending());
    w.press(tr!("Save…", "Kaydet…"))?;
    let Some(Prompt::Sql(sql)) = &w.app.remote.db.pages[&id].prompt else {
        return Err(invalid());
    };
    assert_eq!(sql.len(), 2);
    assert!(sql[0].contains("GRANT DELETE ON `demo`.`customers`"));
    assert!(sql[1].contains("GRANT TRIGGER ON `demo`.`products`"));
    w.frame(vec![shortcut(Key::Escape, M::NONE)]);
    w.press(tr!("Undo", "Geri al"))?;
    w.settle();
    assert!(!w.app.remote.db.pages[&id].pending());
    w.press("rapor")?;
    w.press(tr!("Global privileges", "Global yetkiler"))?;
    w.press("CREATE USER")?;
    w.frame(vec![shortcut(Key::S, M::CTRL)]);
    let Some(Prompt::Sql(sql)) = &w.app.remote.db.pages[&id].prompt else {
        return Err(invalid());
    };
    assert_eq!(sql.len(), 1);
    assert!(sql[0].contains("GRANT CREATE USER ON *.* TO `rapor`@`%`"));
    Ok(())
}

#[test]
fn choice_editor_commits_single_and_multiple_values_on_exit() -> Result<()> {
    let dir = tempfile::tempdir().map_err(driver::err)?;
    let path = dir.path().join("choices.sqlite");
    let conn = rusqlite::Connection::open(&path).map_err(driver::err)?;
    // Quoted declarations let SQLite expose the same type strings as the MySQL catalog.
    conn.execute_batch(r#"CREATE TABLE colors(id INTEGER PRIMARY KEY, shade "enum('Kırmızı','Yeşil')", tags "set('Beyaz','Sarı')", description VARCHAR(250));
        INSERT INTO colors VALUES(1,'Kırmızı','Beyaz','Notlar');"#).map_err(driver::err)?;
    let mut w = Window::new();
    w.sqlite(&path)?;
    w.press(tr!("Save & connect", "Kaydet ve bağlan"))?;
    w.wait()?;
    let pt = w.label("colors")?;
    w.click(pt, 2);
    w.wait()?;
    let tab = w.app.tab().id;
    for (before, after, multi) in [("Kırmızı", "Yeşil", false), ("Beyaz", "Sarı", true)] {
        let pt = w.label(before)?;
        w.click(pt, 2);
        w.press(after)?;
        if multi {
            w.press(tr!("Apply", "Uygula"))?;
        }
        w.press("Notlar")?;
        w.wait()?;
    }
    let page = &w.app.remote.db.pages[&tab];
    assert_eq!(page.browser.data.val(0, 1), "Yeşil");
    assert_eq!(page.browser.data.val(0, 2), "Beyaz,Sarı");
    let pt = w.label("Notlar")?;
    w.click(pt, 2);
    w.settle();
    assert!(w.app.remote.db.pages[&tab].browser.memo_open());
    Ok(())
}

#[test]
fn record_cards_share_cell_edit_and_selection_with_grid() -> Result<()> {
    let dir = tempfile::tempdir().map_err(driver::err)?;
    let path = dir.path().join("records.sqlite");
    let conn = rusqlite::Connection::open(&path).map_err(driver::err)?;
    conn.execute_batch("CREATE TABLE products(id INTEGER PRIMARY KEY, title TEXT, price INT, total INT GENERATED ALWAYS AS (price*2) STORED); INSERT INTO products(id,title,price) VALUES(1,'İğne',15),(2,'İplik',22);").map_err(driver::err)?;
    let mut w = Window::new();
    w.sqlite(&path)?;
    w.press(tr!("Save & connect", "Kaydet ve bağlan"))?;
    w.wait()?;
    let pos = w.label("products")?;
    w.click(pos, 2);
    w.wait()?;
    let tab = w.app.tab().id;
    w.press("İğne")?;
    let cell = w.label("15")?;
    w.right_click(cell);
    w.press(tr!("Data layout", "Veri yerleşimi"))?;
    w.press(tr!("Card view", "Kart görünümü"))?;
    w.settle();
    w.label(&format!("{}  1", tr!("Record", "Kayıt")))?;
    w.press("15")?;
    w.frame(vec![Event::Text("19".into())]);
    w.frame(vec![shortcut(Key::Tab, M::NONE)]);
    w.wait()?;
    w.label("38")?;
    let page = &w.app.remote.db.pages[&tab];
    assert_eq!(page.browser.selection(), Some((0, 3)));
    assert_eq!(page.browser.data.val(1, 2), "22");
    let pt = w.label("İplik")?;
    w.right_click(pt);
    w.press(tr!("Data layout", "Veri yerleşimi"))?;
    w.press(tr!("Grid view", "Izgara görünümü"))?;
    w.wait()?;
    assert_eq!(
        w.app.remote.db.pages[&tab].browser.selection(),
        Some((1, 1))
    );
    let pt = w.label("İplik")?;
    w.right_click(pt);
    w.press(tr!("Paste as new records", "Yeni kayıt olarak yapıştır"))?;
    w.frame(vec![Event::Paste(
        "title\tprice\r\n\"Kırmızı\tİplik\"\t45\r\nYeşil\t22".to_owned(),
    )]);
    w.settle();
    let page = &w.app.remote.db.pages[&tab];
    let staged = page.browser.input.as_ref().ok_or("missing mapped rows")?;
    assert_eq!(staged.val(0, 0), "Kırmızı\tİplik");
    assert_eq!(staged.rows.len(), 2);
    let n: i64 = conn
        .query_row("SELECT count(*) FROM products", [], |r| r.get(0))
        .map_err(driver::err)?;
    assert_eq!(n, 2);
    Ok(())
}
