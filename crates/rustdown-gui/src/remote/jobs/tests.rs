use super::{DateTime, Item, Plan, Result, day, err};
#[test]
fn retired_daily_lists_are_not_editable_or_scheduled() -> Result<()> {
    let mut plan = Plan::default();
    plan.first.enabled = true;
    plan.first.text = "GIT example/project main".into();
    plan.items.push(Item {
        enabled: true,
        ..Item::default()
    });
    let mut cmd = super::Sheet::console("Bakım".into());
    cmd.enabled = true;
    cmd.text = "echo ok".into();
    plan.extra.push(cmd);
    plan.extra.push(super::Sheet {
        name: "Günlük işlemler".into(),
        ..super::Sheet::default()
    });
    plan.retire_daily();
    let raw = serde_json::to_vec(&plan).map_err(err)?;
    let mut restored: Plan = serde_json::from_slice(&raw).map_err(err)?;
    restored.retire_daily();
    assert!(restored.first.cmd && restored.first.enabled && restored.first.name == "Bakım");
    assert!(restored.extra.is_empty() && restored.items.is_empty());
    assert_eq!(restored.retired_daily.len(), 1);
    assert!(!restored.retired_daily[0].0.enabled);
    assert_eq!(restored.retired_daily[0].1.len(), 1);
    assert_eq!(
        restored.scheduled(DateTime {
            year: 2026,
            month: 12,
            day: 25,
            hour: 12,
            minute: 0
        }),
        vec![0]
    );
    Ok(())
}
#[test]
fn once_at_noon_without_catchup() {
    let mut p = Plan::default();
    let mut t = DateTime {
        year: 2026,
        month: 12,
        day: 25,
        hour: 12,
        minute: 0,
    };
    p.items.push(Item {
        enabled: true,
        ..Item::default()
    });
    assert!(p.scheduled(t).is_empty());
    p.first.enabled = true;
    assert!(!p.scheduled(t).is_empty());
    p.first.last = day(t);
    assert!(p.scheduled(t).is_empty());
    t.day += 1;
    t.minute = 1;
    assert!(p.scheduled(t).is_empty());
    t.minute = 0;
    assert!(!p.scheduled(t).is_empty());
}
#[test]
fn single_tab_and_backup_screen() {
    let mut app = crate::RustdownApp::default();
    app.jobs.primary = true;
    let initial = app.tabs.len();
    app.open_jobs();
    app.open_jobs();
    assert_eq!(app.tabs.len(), initial + 1);
    assert!(!app.tab().text_editor());
    let h = crate::test_harness::Harness::new();
    for (page, label) in [
        (super::Page::Jobs, "Veritabanı yedekleri"),
        (super::Page::Backup, "Şifreli yedek oluştur"),
        (super::Page::Restore, "Yedek dosyasını seç"),
    ] {
        app.jobs.page = page;
        let render = |app: &mut crate::RustdownApp| {
            h.ctx.run(
                egui::RawInput {
                    screen_rect: Some(crate::test_harness::SCREEN),
                    ..Default::default()
                },
                |ctx| app.jobs_frame(ctx),
            )
        };
        let _ = render(&mut app);
        assert!(
            crate::test_harness::find_text(&render(&mut app), label).is_some(),
            "{label}"
        );
    }
}
#[test]
fn plan_is_user_protected_and_roundtrips() -> Result<()> {
    let dir = tempfile::tempdir().map_err(err)?;
    let path = dir.path().join("plan");
    let mut p = Plan::default();
    p.items.push(Item {
        name: "Görev deneme".into(),
        ..Item::default()
    });
    p.save(&path)?;
    assert_eq!(Plan::load(&path)?.items[0].name, "Görev deneme");
    assert!(!String::from_utf8_lossy(&std::fs::read(&path).map_err(err)?).contains("Görev deneme"));
    Ok(())
}

#[test]
fn legacy_templates_become_commented_lines_without_activating() -> Result<()> {
    use super::Kind;
    let mut plan: Plan = serde_json::from_str(
        r#"{"enabled":true,"hour":13,"minute":15,"last":"2026-12-24","items":[],"history":[]}"#,
    )
    .map_err(err)?;
    for n in 0..25 {
        plan.items.push(Item {
            kind: if n < 14 { Kind::Database } else { Kind::Git },
            name: format!("Örnek {n}"),
            database: format!("örnek {n}"),
            repo: format!("owner/site{n}"),
            branch: "main".into(),
            path: r"D:\dosya yolu".into(),
            source_host: "server.test".into(),
            source_port: 3306,
            ..Default::default()
        });
    }
    let book = crate::remote::database::Book::default();
    plan.prepare(&book);
    assert!(plan.first.text.lines().all(|s| s.starts_with('#')));
    assert_eq!(plan.first.text.lines().count(), 27);
    let saved = plan.compile(&[plan.first.clone()], &book)?;
    assert_eq!(saved.items.len(), 25);
    assert!(saved.items.iter().all(|i| !i.enabled));
    assert_eq!(saved.items[13].source_host, "server.test");
    assert_eq!(saved.items[14].repo, "owner/site14");
    assert_eq!((saved.first.hour, saved.first.minute), (13, 15));
    assert_eq!(saved.first.last, "2026-12-24");
    Ok(())
}

#[test]
fn shortcuts_and_schedules_respect_sheet_and_line() -> Result<()> {
    use super::{Run, Sheet, Work::Item as Task};
    let now = DateTime {
        year: 2026,
        month: 12,
        day: 27,
        hour: 12,
        minute: 0,
    };
    let temp = tempfile::tempdir().map_err(err)?;
    let file = Sheet {
        enabled: true,
        text: format!(
            "# Başlık\nGIT org/site main \"{}\"\n# GIT org/skip main \"{}\"",
            temp.path().join("My Site").display(),
            temp.path().display()
        ),
        ..Sheet::default()
    };
    let mut plan = Plan::default().compile(
        &[file.clone(), file.clone(), Sheet { hour: 13, ..file }],
        &crate::remote::database::Book::default(),
    )?;
    assert_eq!(plan.select(Run::One(1), 1, now), vec![Task(2)]);
    assert!(plan.select(Run::One(2), 1, now).is_empty());
    assert_eq!(plan.clone().select(Run::All, 0, now), vec![Task(0)]);
    assert_eq!(plan.select(Run::Auto, 0, now), vec![Task(0), Task(2)]);
    assert!(plan.select(Run::Auto, 0, now).is_empty());
    assert_eq!(
        plan.select(Run::Auto, 0, DateTime { hour: 13, ..now }),
        vec![Task(4)]
    );
    Ok(())
}

#[test]
fn invalid_input_reports_line_without_changing_plan() {
    let mut p = Plan::default();
    p.first.text = "# not\n\nGIT hesap/site main \"D:\\test".into();
    assert!(
        matches!(p.compile(&[p.first.clone()],&crate::remote::database::Book::default()),Err(e) if e.contains("3. satır"))
    );
    assert!(p.items.is_empty());
}

#[test]
fn task_editor_handles_duplicate_and_unicode() {
    let mut app = crate::RustdownApp::default();
    app.jobs.primary = true;
    app.jobs.dashboard.console = true;
    app.jobs.plan.first.text = "# Çalışma\n# İkinci".into();
    app.open_jobs();
    let h = crate::test_harness::Harness::new();
    for press in [false, false, true] {
        let mut raw = egui::RawInput {
            screen_rect: Some(crate::test_harness::SCREEN),
            ..Default::default()
        };
        if press {
            raw.modifiers = egui::Modifiers::CTRL;
            raw.events.push(egui::Event::Key {
                key: egui::Key::D,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: raw.modifiers,
            });
        }
        let _ = h.ctx.run(raw, |ctx| app.jobs_frame(ctx));
    }
    assert!(app.jobs.editor.dirty);
    assert_eq!(
        app.jobs.editor.files[0].text,
        "# Çalışma\n# Çalışma\n# İkinci"
    );
    assert_eq!(app.jobs.editor.row, 1);
    assert!(app.jobs.worker.is_none());
}

#[test]
fn cmd_executes_as_one_batch_or_one_line() -> Result<()> {
    use super::{Event, Run, Sheet, cmd};
    let tmp = tempfile::tempdir().map_err(err)?;
    let mut sheet = Sheet::console("Deneme".into());
    sheet.folder = tmp.path().display().to_string();
    sheet.text="set \"NP_TEST=hello\"\necho %NP_TEST%\n# echo skipped\necho ok>\"file name.txt\"\necho Çalışma".into();
    let output = std::cell::RefCell::new(String::new());
    let capture = |event| {
        if let Event::Output(line) = event {
            output.borrow_mut().push_str(&line);
        }
    };
    let stop = std::sync::atomic::AtomicBool::new(false);
    cmd::execute(&sheet, Run::One(4), &stop, &capture)?;
    assert!(!tmp.path().join("file name.txt").exists());
    assert_eq!(output.take().trim(), "Çalışma");
    assert!(cmd::execute(&sheet, Run::One(2), &stop, &capture).is_err());
    cmd::execute(&sheet, Run::All, &stop, &capture)?;
    assert!(tmp.path().join("file name.txt").is_file());
    assert_eq!(output.take().trim(), "hello\nÇalışma");
    sheet.text = "echo problem 1>&2\nexit /b 7".into();
    assert!(cmd::execute(&sheet, Run::All, &stop, &capture).is_err());
    assert!(output.take().contains("problem"));
    Ok(())
}

#[test]
fn remove_list_reindexes_jobs_and_keeps_other_drafts() -> Result<()> {
    use super::{Run, Sheet, Work};
    let first = Sheet {
        enabled: true,
        text: "echo hello".into(),
        ..Sheet::console("CMD".into())
    };
    let second = Sheet {
        text: "# GIT team/site main D:\\site".into(),
        ..Sheet::default()
    };
    let third = Sheet {
        enabled: true,
        text: "echo end".into(),
        ..Sheet::console("Son".into())
    };
    let mut editor = super::overview::Editor::default();
    editor.files = vec![first, second, third];
    let mut plan =
        Plan::default().compile(&editor.files, &crate::remote::database::Book::default())?;
    let time = DateTime {
        year: 2026,
        month: 12,
        day: 27,
        hour: 12,
        minute: 0,
    };
    assert_eq!(
        plan.clone().select(Run::Auto, 0, time),
        vec![Work::Cmd(0), Work::Cmd(2)]
    );
    editor.files[2].text.push_str("\necho draft");
    for idx in [0, 1, 0] {
        plan.remove_sheet(idx);
        editor.remove(idx, &plan);
        if plan.first.name == "Günlük işler" {
            assert_eq!(plan.items[0].sheet, 0);
            if !plan.extra.is_empty() {
                assert!(editor.dirty && editor.files[1].text.contains("draft"));
            }
        }
    }
    assert!(plan.items.is_empty() && plan.extra.is_empty() && !plan.first.enabled);
    assert!(editor.files.len() == 1 && editor.files[0].text.is_empty() && !editor.dirty);
    Ok(())
}

#[test]
fn new_cmd_list_can_be_deleted_or_kept() {
    let mut app = crate::RustdownApp::default();
    app.jobs.primary = true;
    app.open_jobs();
    let h = crate::test_harness::Harness::new();
    let frame = |app: &mut crate::RustdownApp, events| {
        h.ctx.run(
            egui::RawInput {
                screen_rect: Some(crate::test_harness::SCREEN),
                events,
                ..Default::default()
            },
            |ctx| app.jobs_frame(ctx),
        )
    };
    let press = |app: &mut crate::RustdownApp, label: &str, button| {
        let _ = frame(app, vec![]);
        let output = frame(app, vec![]);
        let rect = crate::test_harness::find_text(&output, label);
        assert!(rect.is_some(), "Missing {label}");
        let pos = rect.map_or(egui::Pos2::ZERO, |r| r.center());
        for pressed in [true, false] {
            let _ = frame(
                app,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
        }
    };
    let click =
        |app: &mut crate::RustdownApp, label: &str| press(app, label, egui::PointerButton::Primary);
    click(&mut app, "＋");
    click(&mut app, "Yeni CMD");
    assert_eq!(app.jobs.editor.active, 1);
    assert!(app.jobs.editor.files[1].cmd);
    let console = frame(&mut app, vec![]);
    assert!(crate::test_harness::find_text(&console, "CMD çıktısı").is_some());
    for hidden in [
        "Nasıl kullanılır?",
        "How to use Tasks",
        "Komutlar",
        "Komutları yönet",
        "Çoğalt",
        "Komutları doğrudan yazın. F5 listeyi, F9 tek satırı çalıştırır.",
    ] {
        assert!(
            crate::test_harness::find_text(&console, hidden).is_none(),
            "{hidden}"
        );
    }
    press(&mut app, "CMD", egui::PointerButton::Secondary);
    click(&mut app, "Listeyi sil");
    click(&mut app, "Vazgeç");
    assert_eq!(app.jobs.editor.files.len(), 2);
    press(&mut app, "CMD", egui::PointerButton::Secondary);
    click(&mut app, "Listeyi sil");
    assert_eq!(app.jobs.editor.active, 1);
    assert!(app.jobs.plan.extra.is_empty());
    click(&mut app, "Evet, listeyi sil");
    assert_eq!(app.jobs.editor.active, 0);
    assert_eq!(app.jobs.editor.files.len(), 1);
    assert!(!app.jobs.editor.dirty);
}

#[test]
fn unregistered_ip_line_is_saved_then_bound_without_running() -> Result<()> {
    use crate::remote::database::Book;
    let tmp = tempfile::tempdir().map_err(err)?;
    let path = tmp.path().join("tasks.bin");
    let file = super::Sheet {
        text: "# SQL\nYEDEKLE  192.0.2.10:3306  demo  D:\\Backup\\SQL".into(),
        ..super::Sheet::default()
    };
    let book = Book::default();
    let saved = Plan::default().compile(std::slice::from_ref(&file), &book)?;
    saved.save(&path)?;
    let restored = Plan::load(&path)?;
    assert_eq!(restored.first.text, file.text);
    let pending = &restored.items[0];
    assert_eq!(pending.source_port, 3306);
    assert!(pending.source.is_empty());
    let configured:Book=serde_json::from_str(r#"{"entries":[{"id":"db","name":"Merkez","host":"192.0.2.10","port":3306,"database":"demo"}]}"#).map_err(err)?;
    let bound = restored.compile(&[file], &configured)?;
    assert_eq!(bound.items[0].source, "db");
    Ok(())
}

#[test]
fn task_pages_hide_the_retired_guide_and_preserve_cmd_drafts() {
    let mut app = crate::RustdownApp::default();
    app.jobs.primary = true;
    app.open_jobs();
    let h = crate::test_harness::Harness::new();
    let render = |app: &mut crate::RustdownApp| {
        h.ctx.run(
            egui::RawInput {
                screen_rect: Some(crate::test_harness::SCREEN),
                ..Default::default()
            },
            |ctx| app.jobs_frame(ctx),
        )
    };
    let _ = render(&mut app);
    app.jobs.editor.files[0] = super::Sheet::console("Komutlar".into());
    app.jobs.editor.files[0].text = "echo test".into();
    app.jobs.editor.dirty = true;
    let count = app.tabs.len();
    for (git, cmd) in [(false, false), (true, false), (false, true)] {
        app.jobs.git.shown = git;
        app.jobs.dashboard.console = cmd;
        let _ = render(&mut app);
        let output = render(&mut app);
        for retired in ["Nasıl kullanılır?", "How to use Tasks", "Komutlar"] {
            assert!(crate::test_harness::find_text(&output, retired).is_none());
        }
    }
    assert_eq!(count, app.tabs.len());
    assert_eq!(app.jobs.editor.files[0].text, "echo test");
    assert!(app.jobs.editor.dirty);
}
