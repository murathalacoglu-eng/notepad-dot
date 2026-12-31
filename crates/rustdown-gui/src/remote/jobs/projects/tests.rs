use super::*;

#[test]
fn manual_projects_stay_out_of_bulk_and_timer_after_reload() -> Result<()> {
    let now = now_local();
    let list = Collection {
        projects: vec![
            Project::blank(),
            Project {
                paused: true,
                ..Project::blank()
            },
        ],
        enabled: true,
        hour: now.hour,
        minute: now.minute,
        ..Default::default()
    };
    let json = serde_json::to_vec(&list).map_err(crate::remote::err)?;
    let mut saved: Collection = serde_json::from_slice(&json).map_err(crate::remote::err)?;
    assert!(saved.due(now));
    assert_eq!(saved.targets(None), [0]);
    assert_eq!(saved.targets(Some(1)), [1]);
    assert_eq!(
        saved
            .projects
            .iter()
            .enumerate()
            .filter(|(_, p)| ProjectFilter::default().includes(p))
            .map(|(i, _)| i)
            .collect::<Vec<_>>(),
        saved.targets(None)
    );
    saved.projects[0].paused = true;
    assert!(!saved.due(now));
    assert!(saved.targets(None).is_empty());
    assert_eq!(saved.targets(Some(0)), [0]);
    Ok(())
}

#[test]
fn manual_sidebar_and_task_view_do_not_show_the_bulk_time() {
    use crate::test_harness::{Harness, SCREEN, find_text};
    let mut app = crate::RustdownApp::default();
    app.jobs.primary = true;
    app.jobs.plan.git = Collection {
        projects: ["Scheduled", "Maille"]
            .map(|name| Project {
                label: name.into(),
                repo: format!("example/{name}"),
                paused: name == "Maille",
                ..Project::blank()
            })
            .to_vec(),
        enabled: true,
        hour: 12,
        ..Default::default()
    };
    let time = app
        .jobs
        .plan
        .git
        .timers(&app.jobs.plan.git.projects[0])
        .download
        .label("↓ İndir");
    let h = Harness::new();
    let render = |app: &mut crate::RustdownApp, sidebar: bool| {
        h.ctx.run(
            egui::RawInput {
                screen_rect: Some(SCREEN),
                ..Default::default()
            },
            |ctx| {
                if sidebar {
                    egui::SidePanel::right("git_manual_test")
                        .exact_width(300.)
                        .show(ctx, |ui| app.git_sidebar(ui));
                } else {
                    egui::CentralPanel::default().show(ctx, |ui| app.jobs.git_tasks(ui));
                }
            },
        )
    };
    app.jobs.git.selected = 1;
    let sidebar = render(&mut app, true);
    assert!(find_text(&sidebar, "Yalnızca elle").is_some());
    assert!(find_text(&sidebar, &time).is_none());
    app.jobs.git.selected = 0;
    assert!(find_text(&render(&mut app, true), &time).is_some());
    let batch = render(&mut app, false);
    assert!(find_text(&batch, "Scheduled").is_some());
    assert!(find_text(&batch, "Maille").is_none());
    app.jobs.git.scope = ProjectFilter::Manual;
    let manual = render(&mut app, false);
    assert!(find_text(&manual, "Maille").is_some());
    assert!(find_text(&manual, "Scheduled").is_none());
    assert!(find_text(&manual, &format!("Toplu indirme · {time}")).is_none());
    app.jobs.git.scope = ProjectFilter::All;
    let all = render(&mut app, false);
    assert!(find_text(&all, "Maille").is_some() && find_text(&all, "Scheduled").is_some());
}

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
        group_ids: Vec::new(),
        tasks: None,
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

#[test]
fn independent_tasks_preserve_legacy_manual_and_direction_on_reload() -> Result<()> {
    let now = now_local();
    let clock = Clock {
        enabled: true,
        hour: now.hour,
        minute: now.minute,
        ..Default::default()
    };
    let mut later = clock.clone();
    later.hour = (later.hour + 1) % 24;
    let mut list = Collection {
        enabled: true,
        hour: now.hour,
        minute: now.minute,
        projects: vec![Project::blank(); 4],
        ..Default::default()
    };
    list.projects[1].paused = true;
    list.projects[2].set_tasks(Tasks {
        upload: clock.clone(),
        ..Default::default()
    });
    list.projects[3].set_tasks(Tasks {
        upload: later,
        download: clock.clone(),
    });
    assert_eq!(list.targets(None), [0, 3]);
    assert_eq!(list.take_due(now), [(0, false), (2, true), (3, false)]);
    let json = serde_json::to_vec(&list).map_err(crate::remote::err)?;
    let mut saved: Collection = serde_json::from_slice(&json).map_err(crate::remote::err)?;
    assert!(saved.take_due(now).is_empty());
    assert!(saved.duplicate(2).manual());
    assert!(
        Tasks {
            download: clock.clone(),
            upload: clock
        }
        .validate()
        .is_err()
    );
    let mut next = now;
    next.hour = (next.hour + 1) % 24;
    assert_eq!(saved.take_due(next), [(3, true)]);
    saved.stop_timers();
    assert!(!saved.active());
    Ok(())
}

#[test]
fn nested_project_follows_folder_identity_when_moved_renamed_and_deleted() {
    let mut state = State::default();
    state.folders.insert("Ofis".into(), "1".into());
    state.folders.insert("Ofis/Web".into(), "2".into());
    let mut p = Project {
        group: "Ofis/Web".into(),
        ..Project::blank()
    };
    assert!(state.reconcile(&mut p));
    assert_eq!(p.group_ids, ["2", "1"]);
    state.folders.insert("Siteler".into(), "3".into());
    state.folders.insert("Siteler/Yeni".into(), "2".into());
    state.folders.remove("Ofis/Web");
    assert!(state.reconcile(&mut p));
    assert_eq!(p.group, "Siteler/Yeni");
    assert_eq!(p.group_ids, ["2", "3"]);
    state.folders.remove("Siteler/Yeni");
    assert!(state.reconcile(&mut p));
    assert_eq!(p.group, "Siteler");
    state.folders.clear();
    assert!(state.reconcile(&mut p));
    assert!(p.group.is_empty() && p.group_ids.is_empty());
    assert!(!state.reconcile(&mut p));
}

#[test]
fn git_sidebar_groups_nested_projects_and_reveals_collapsed_search_results() {
    use crate::test_harness::{Harness, SCREEN, find_text};
    let h = Harness::new();
    let mut app = crate::RustdownApp::default();
    app.jobs.primary = true;
    app.jobs.plan.git.projects.push(Project {
        label: "Portal".into(),
        repo: "team/web".into(),
        group: "Ofis/Siteler".into(),
        ..Project::blank()
    });
    let render = |app: &mut crate::RustdownApp| {
        h.ctx.run(
            egui::RawInput {
                screen_rect: Some(SCREEN),
                ..Default::default()
            },
            |ctx| {
                egui::SidePanel::left("git_groups_test")
                    .exact_width(320.)
                    .show(ctx, |ui| app.git_sidebar(ui));
            },
        )
    };
    app.jobs.plan.git.projects.push(Project {
        label: "Bağımsız".into(),
        repo: "team/other".into(),
        ..Project::blank()
    });
    let out = render(&mut app);
    assert!(find_text(&out, "Projeler").is_none());
    assert!(find_text(&out, "↑ Ana listeye taşı").is_none());
    assert!(
        find_text(&out, "Bağımsız")
            .zip(find_text(&out, "Portal"))
            .is_some_and(|(root, nested)| root.left() < nested.left())
    );
    for name in ["Ofis", "Siteler", "Portal"] {
        assert!(find_text(&out, name).is_some(), "{name}");
    }
    app.jobs.git.collapsed.insert("Ofis".into());
    let closed = render(&mut app);
    assert!(find_text(&closed, "Bağımsız").is_some());
    let tasks = h.ctx.run(
        egui::RawInput {
            screen_rect: Some(SCREEN),
            ..Default::default()
        },
        |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.jobs.git_tasks(ui));
        },
    );
    assert!(find_text(&tasks, "Projeler").is_none());
    assert!(find_text(&tasks, "Bağımsız").is_some());
    assert!(find_text(&tasks, "Ofis  ›  Siteler").is_some());
    assert!(find_text(&closed, "Portal").is_none() && find_text(&closed, "Siteler").is_none());
    app.jobs.git.search = "portal".into();
    assert!(find_text(&render(&mut app), "Portal").is_some());
}

#[test]
fn task_dialog_starts_with_download_and_leaves_the_project_untouched() {
    let h = crate::test_harness::Harness::new();
    let mut center = crate::RustdownApp::default().jobs;
    center
        .plan
        .git
        .projects
        .push(ProjectSource::New.initial(&center.plan.git));
    let _ = h.ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            center.new_git_task(ui);
            center.git_tasks(ui);
        });
    });
    assert!(
        matches!(&center.git.form, Some(Form::Schedule(0,t)) if t.download.enabled && !t.upload.enabled)
    );
    assert!(center.plan.git.projects[0].manual());
}
