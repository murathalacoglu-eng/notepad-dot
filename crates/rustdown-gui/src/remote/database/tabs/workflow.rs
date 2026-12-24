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
    w.press(tr!("Review in SQL editor", "SQL editöründe incele"))?;
    w.press(tr!("▶ Run", "▶ Çalıştır"))?;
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
        let table = w.label(&name)?;
        w.click(table, 2);
        w.wait()?;
        let page = &w.app.remote.db.pages[&w.app.tab().id];
        assert!(
            page.browser.editable(),
            "{engine:?} {} {:?}",
            page.message,
            page.browser.data.names
        );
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
        for _ in 0..200 {
            self.frame(vec![]);
            if self.app.remote.db.busy_count() == 0 {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(4));
        }
        Err("timeout".into())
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
    w.press(&format!("1 · {}  Ctrl+S", tr!("Review", "İncele")))?;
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
