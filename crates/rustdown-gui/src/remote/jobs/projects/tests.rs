use super::*;

#[test]
fn project_names_share_left_edge() {
    let mut app = crate::RustdownApp::default();
    app.jobs.primary = true;
    let names = ["Site", "Yönetim paneli"];
    for name in names {
        app.jobs.plan.git.projects.push(Project {
            label: name.into(),
            repo: "example/repository".into(),
            ..Project::blank()
        });
    }
    let h = crate::test_harness::Harness::new();
    for _ in 0..2 {
        let output = h.ctx.run(
            egui::RawInput {
                screen_rect: Some(crate::test_harness::SCREEN),
                ..Default::default()
            },
            |ctx| {
                egui::SidePanel::left("test_git")
                    .exact_width(310.)
                    .show(ctx, |ui| app.git_sidebar(ui));
            },
        );
        let [Some(short), Some(long)] =
            names.map(|name| crate::test_harness::find_text(&output, name))
        else {
            unreachable!("both project rows should be visible");
        };
        assert!(
            (short.left() - long.left()).abs() < 1. && short.left() < 70.,
            "{short:?} {long:?}"
        );
    }
}

#[test]
fn duplicate_has_distinct_destination_and_no_execution_history() -> Result<()> {
    let mut list = Collection::default();
    let mut source = Project {
        group: "Web".into(),
        label: "Örnek".into(),
        branch: "release".into(),
        repo: "example/demo".into(),
        folder: r"D:\siteler\demo".into(),
        paused: true,
        last: Some(Log {
            name: "demo".into(),
            stamp: String::new(),
            success: true,
            detail: String::new(),
        }),
    };
    list.projects.push(source.clone());
    for _ in 0..2 {
        let copy = list.duplicate(0);
        assert!(copy.last.is_none());
        assert_ne!(copy.folder, source.folder);
        assert_eq!(
            (&copy.repo, &copy.group, &copy.branch, copy.paused),
            (&source.repo, &source.group, &source.branch, source.paused)
        );
        source.folder.clone_from(&copy.folder);
        list.projects.push(copy);
    }
    list.validate()
}

#[test]
fn import_literal_projects_and_preserve_schedule() -> Result<()> {
    let batch = r#"@echo off
call :GitIndir "D:\siteler\ilk proje" "site" "main"
CALL :gitindir   "D:\siteler\ikinci" "ikinci.git" "master"
:GitIndir
git checkout -B "%BRANCH%" FETCH_HEAD
git reset --hard FETCH_HEAD
git clean -fd"#;
    assert!(parse(batch, "", "").is_err());
    let projects = parse(batch, "example", "Siteler")?;
    assert_eq!(projects.len(), 2);
    assert_eq!(projects[0].folder, r"D:\siteler\ilk proje");
    assert_eq!(projects[1].repo, "example/ikinci");
    assert_eq!(projects[1].branch, "master");
    let now = now_local();
    let mut plan = Collection {
        projects,
        enabled: true,
        hour: now.hour,
        minute: now.minute,
        ..Default::default()
    };
    assert!(plan.due(now));
    plan.last = plan.repeat.slot(now);
    assert!(!plan.due(now));
    let json = serde_json::to_string(&plan).map_err(crate::remote::err)?;
    let saved: Collection = serde_json::from_str(&json).map_err(crate::remote::err)?;
    assert_eq!(saved.projects[0].group, "Siteler");
    assert!(!saved.due(now));
    plan.projects[1].folder = "D:/SITELER/ilk proje".into();
    assert!(plan.validate().is_err());
    assert!(parse(r#"GIT example/test main "C:\test""#, "", "").is_ok());
    assert!(parse(r#"call :GitIndir "C:\test" "foo" "--bad""#, "example", "").is_err());
    Ok(())
}

#[test]
fn git_view_has_no_legacy_header() {
    let mut app = crate::RustdownApp::default();
    app.jobs.primary = true;
    app.open_jobs();
    app.jobs.git.shown = true;
    let h = crate::test_harness::Harness::new();
    for _ in 0..2 {
        let output = h.ctx.run(
            egui::RawInput {
                screen_rect: Some(crate::test_harness::SCREEN),
                ..Default::default()
            },
            |ctx| app.jobs_frame(ctx),
        );
        assert!(crate::test_harness::find_text(&output, "Önceki listeler").is_none());
        assert!(crate::test_harness::find_text(&output, "Git projeleri").is_some());
    }
}
