use super::*;

fn fixture(dir: &Path) -> Result<Profile> {
    let mut p = Profile {
        engine: Engine::SQLite,
        database: dir.join("öğrenci.db").display().to_string(),
        ..Profile::default()
    };
    p.normalize()?;
    forms::create_file(&p)?;
    assert!(forms::create_file(&p).is_err());
    Ok(p)
}
fn verify(p: &Profile) -> Result<()> {
    let stop = Arc::new(Stop::default());
    let mut db = Db::connect(p, None, &stop)?;
    let Reply::Test(version) = db.run(p, Job::Test, &stop)? else {
        return Err(invalid());
    };
    println!("{:?} {version}", p.engine);
    let demo = format!("draft_{}", std::process::id());
    db.one(&designer::test_table(p, &demo)?)?;
    db.one(&format!(
        "INSERT INTO {demo}(title) VALUES ('İzmir'), ('Ankara')"
    ))?;
    assert_eq!(
        db.one(&format!("SELECT id FROM {demo} WHERE title='Ankara'"))?
            .val(0, 0),
        "2"
    );
    assert!(
        db.one(&format!("INSERT INTO {demo}(title) VALUES ('İzmir')"))
            .is_err()
    );
    db.one(&format!("DROP TABLE {demo}"))?;
    let root = catalog::list(&mut db, None)?;
    let parent = if p.engine == Engine::SQLite {
        None
    } else {
        let obj = root
            .into_iter()
            .find(|o| o.db == p.database)
            .ok_or("database")?;
        if p.engine == Engine::PostgreSQL {
            Some(
                catalog::list(&mut db, Some(&obj))?
                    .into_iter()
                    .find(|o| o.schema == "public")
                    .ok_or("schema")?,
            )
        } else {
            Some(obj)
        }
    };
    let suffix = if p.engine.mysql() {
        " ENGINE=InnoDB DEFAULT CHARSET=utf8mb4"
    } else {
        ""
    };
    let name = format!("np_{}", std::process::id());
    db.one(&format!("CREATE TABLE {name} (id BIGINT NOT NULL, part INT NOT NULL, title VARCHAR(255), note TEXT, PRIMARY KEY(id,part)){suffix}"))?;
    db.one(&format!("INSERT INTO {name} (id,part,title,note) VALUES (9007199254740993,1,'I İ ı i Ş Ğ Ü Ç Ö 😃 日本語',NULL),(9007199254740993,2,'two','')"))?;
    let o = catalog::list(&mut db, parent.as_ref())?
        .into_iter()
        .find(|o| o.name == name)
        .ok_or("table")?;
    assert!(catalog::search(&mut db, "title")?.contains(&o));
    let t = catalog::describe(&mut db, &o)?;
    assert!(t.editable(), "{t:?}");
    assert_eq!(t.columns.iter().filter(|c| c.key).count(), 2);
    assert!(!t.ddl.is_empty());
    let mut b = Browser::default();
    b.init(t, None);
    b.data = Arc::new(db.one(&b.select(p.engine, &o, false))?);
    assert_eq!(b.data.val(0, 0), "9007199254740993");
    assert_eq!(b.data.val(0, 2), "I İ ı i Ş Ğ Ü Ç Ö 😃 日本語");
    assert!(b.data.rows[0][3].is_none());
    assert_eq!(b.data.rows[1][3].as_deref(), Some(""));
    b.set(0, 2, Some("ö'ç\\b 😀".into()));
    db.apply(&b.plan(p.engine, &o)?, &stop)?;
    b.clear();
    b.data = Arc::new(db.one(&b.select(p.engine, &o, false))?);
    assert_eq!(b.data.val(0, 2), "ö'ç\\b 😀");
    b.set(0, 2, Some("rollback".into()));
    b.set(1, 2, Some("conflict".into()));
    let mut second = Db::connect(p, None, &Arc::new(Stop::default()))?;
    second.one(&format!("UPDATE {name} SET title='outside' WHERE part=2"))?;
    assert!(db.apply(&b.plan(p.engine, &o)?, &stop).is_err());
    let after = db.one(&b.select(p.engine, &o, false))?;
    assert_eq!(after.val(0, 2), "ö'ç\\b 😀");
    assert_eq!(after.val(1, 2), "outside");
    let copy = format!("copy_{name}");
    let script = transfer::insert_script(p.engine, &copy, &after, true)?;
    for stmt in sql::split(p.engine, &script, None)? {
        db.one(&stmt)?;
    }
    assert_eq!(
        db.one(&format!("SELECT title FROM {copy} WHERE part='1'"))?
            .val(0, 0),
        "ö'ç\\b 😀"
    );
    let temp = catalog::list(&mut db, parent.as_ref())?
        .into_iter()
        .find(|o| o.name == copy)
        .ok_or_else(invalid)?;
    assert!(!catalog::describe(&mut db, &temp)?.editable());
    db.one(&format!("DROP TABLE {copy}"))?;
    db.one(&format!("CREATE VIEW v_{name} AS SELECT title FROM {name}"))?;
    let view = catalog::list(&mut db, parent.as_ref())?
        .into_iter()
        .find(|o| o.name == format!("v_{name}"))
        .ok_or_else(invalid)?;
    assert_eq!(view.kind, Kind::View);
    assert!(!catalog::describe(&mut db, &view)?.editable());
    db.one(&format!("DROP VIEW v_{name}"))?;
    db.one(&format!("DROP TABLE {name}"))?;
    Ok(())
}
#[test]
fn sqlite_grid_detects_parallel_writes() -> Result<()> {
    let dir = tempfile::tempdir().map_err(err)?;
    let p = fixture(dir.path())?;
    verify(&p)
}
#[test]
fn large_sqlite_page_cancel_backup_export() -> Result<()> {
    let dir = tempfile::tempdir().map_err(err)?;
    let p = fixture(dir.path())?;
    let stop = Arc::new(Stop::default());
    let mut db = Db::connect(&p, None, &stop)?;
    db.one("CREATE TABLE big(id INTEGER PRIMARY KEY, label TEXT)")?;
    db.one("WITH RECURSIVE n(x) AS (VALUES(1) UNION ALL SELECT x+1 FROM n WHERE x<1000000) INSERT INTO big SELECT x, 'öğrenci ' || x FROM n")?;
    let o = catalog::list(&mut db, None)?.pop().ok_or_else(invalid)?;
    let mut b = Browser::default();
    b.init(catalog::describe(&mut db, &o)?, None);
    let now = Instant::now();
    b.data = Arc::new(db.query(&b.select(p.engine, &o, false), 200)?.remove(0));
    println!("1M · first 200 {:?}", now.elapsed());
    assert_eq!(b.data.rows.len(), 200);
    assert!(b.data.truncated);
    b.page(true);
    assert_eq!(db.one(&b.select(p.engine, &o, false))?.val(0, 0), "201");
    b.navigate(("id".into(), "999999".into()));
    assert_eq!(
        db.one(&b.select(p.engine, &o, false))?.val(0, 1),
        "öğrenci 999999"
    );
    let path = dir.path().join("backup.db");
    db.run(&p, Job::Backup(path.clone()), &stop)?;
    let copy = rusqlite::Connection::open(&path).map_err(err)?;
    assert_eq!(
        copy.query_row("SELECT COUNT(*) FROM big", [], |r| r.get::<_, i64>(0))
            .map_err(err)?,
        1_000_000
    );
    for ext in ["csv", "tsv", "json", "xlsx"] {
        let file = dir.path().join(format!("result.{ext}"));
        db.run(
            &p,
            Job::Export(b.export_cursor(), o.clone(), file.clone()),
            &stop,
        )?;
        let g = transfer::read(&file)?;
        assert_eq!(g.rows.len(), 1);
        assert_eq!(g.val(0, 0), "999999");
    }
    let tx = dir.path().join("million.csv");
    let start = Instant::now();
    let mut all = Browser::default();
    all.init(b.table.clone(), None);
    db.run(&p, Job::Export(all.export_cursor(), o, tx.clone()), &stop)?;
    println!("1M · export {:?}", start.elapsed());
    assert!(std::fs::metadata(tx).map_err(err)?.len() > 16_000_000);
    let mut worker = Worker::new(p, None, &Context::default());
    worker.submit(Job::Run(
        vec!["SELECT sum(a.id*b.id) FROM big a CROSS JOIN big b".into()],
        1,
    ))?;
    thread::sleep(Duration::from_millis(80));
    let start = Instant::now();
    worker.cancel();
    loop {
        if let Some(result) = worker.poll() {
            assert!(result.is_err());
            println!("interrupt {:?}", start.elapsed());
            break;
        }
        if start.elapsed() > Duration::from_secs(4) {
            return Err("timeout".into());
        }
        thread::sleep(Duration::from_millis(2));
    }
    Ok(())
}
#[test]
fn locked_missing_paths_and_masked_import() -> Result<()> {
    let dir = tempfile::tempdir().map_err(err)?;
    let mut p = fixture(dir.path())?;
    p.readonly = true;
    let mut db = Db::connect(&p, None, &Arc::new(Stop::default()))?;
    assert!(db.one("CREATE TABLE forbidden(id int)").is_err());
    p.database += ".missing";
    assert!(Db::connect(&p, None, &Arc::new(Stop::default())).is_err());
    assert!(!Path::new(&p.database).exists());
    let mut book = Book::default();
    let p = Profile {
        group: "A/B".into(),
        host: "localhost".into(),
        user: "demo".into(),
        password: "example!secret".into(),
        ..Profile::default()
    };
    book.put(p.clone());
    let masked = book.stored(false);
    assert!(
        !toml::to_string(&masked)
            .map_err(err)?
            .contains("example!secret")
    );
    book.merge(masked, &mut vec![])?;
    assert_eq!(book.entries[0].password, p.password);
    let mut changed = book.stored(false);
    changed.entries[0].host = "different".into();
    book.merge(changed, &mut vec![])?;
    assert!(book.entries[0].password.is_empty());
    Ok(())
}
#[test]
#[ignore = "requires temporary loopback database fixtures"]
fn isolated_servers() -> Result<()> {
    let password = std::env::var("NP_TEST_PASS").map_err(err)?;
    let mut errors = vec![];
    for (engine, port) in [
        (Engine::MySQL, 49372),
        (Engine::MariaDB, 49373),
        (Engine::PostgreSQL, 49374),
    ] {
        let pg = engine == Engine::PostgreSQL;
        let mut p = Profile {
            engine,
            host: "127.0.0.1".into(),
            user: "np_test".into(),
            port,
            password: password.clone(),
            tls: false,
            database: if pg { "postgres" } else { "np_qa" }.into(),
            ..Profile::default()
        };
        p.normalize()?;
        if let Err(e) = verify(&p) {
            errors.push(format!("{engine:?}: {}", e.replace(&password, "***")));
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("\n"))
    }
}
