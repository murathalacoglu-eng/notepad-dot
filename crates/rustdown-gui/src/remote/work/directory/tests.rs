use super::super::Profile;
use super::*;
#[test]
fn migrate_move_and_promote_all_scopes() -> Result<()> {
    let mut b = Book::default();
    for kind in KINDS {
        let mut p = Profile::new(kind);
        p.group = "Site/Office".into();
        p.shared = kind == Kind::Browser;
        b.items.push(p);
    }
    let web = b.items[2].browser_key();
    b.api = serde_json::from_value(
        serde_json::json!({"entries":[{"name":"Demo","group":"Site/Office"}]}),
    )
    .map_err(|e| e.to_string())?;
    let mut db = crate::remote::database::Profile::default();
    db.group = "site/Office".into();
    b.databases.entries.push(db);
    b.ftp_groups.folders.insert("Site/Office".into());
    b.ftp_groups.folders.insert("Site/Office/Logs".into());
    b.ftp_groups.assign("one", "Site/Office");
    b.ssh_groups.folders.insert("Site/Logs".into());
    b.ssh_groups.assign("two", "Site/Logs");
    b.ftp_groups.closed.insert("Site/Office".into());
    b.sync_directory();
    let id = b.directory.nodes["Site/Office"].id.clone();
    assert_eq!(b.directory.nodes.len(), 4);
    assert_eq!(b.directory.links.len(), 7);
    let mut next = b.directory.clone();
    next.change("Site", Some("Company"))?;
    b.apply_directory(next);
    b.sync_directory();
    assert_eq!(b.directory.nodes["Company/Office"].id, id);
    assert!(b.ftp_groups.closed.contains("Company/Office"));
    assert!(b.ssh_groups.closed.is_empty());
    let mut next = b.directory.clone();
    next.change("Company/Office", None)?;
    b.apply_directory(next);
    b.sync_directory();
    assert_eq!(b.ftp_groups.group("one"), "Company");
    assert_eq!(b.ssh_groups.group("two"), "Company/Logs");
    assert!(b.ftp_groups.folders.contains("Company/Logs (2)"));
    assert_eq!(b.api.entries[0].group, "Company");
    assert_eq!(b.databases.entries[0].group, "Company");
    assert!(b.items.iter().all(|p| p.group == "Company"));
    assert_eq!(b.items[2].browser_key(), web);
    assert_eq!(b.databases.groups, b.ssh_groups.folders);
    Ok(())
}
#[test]
fn folder_identity_and_empty_folders_survive_import() -> Result<()> {
    let mut b = Book::default();
    b.sync_directory();
    let mut d = b.directory.clone();
    d.change("", Some("A"))?;
    d.change("", Some("A/B"))?;
    assert!(d.change("A", Some("A/B/C")).is_err());
    assert!(d.change("", Some("a")).is_err());
    assert!(d.change("", Some("..")).is_err());
    b.apply_directory(d);
    let mut copy = Book::default();
    copy.directory.merge(b.directory.portable())?;
    copy.sync_directory();
    assert!(copy.directory == b.directory);
    assert!(copy.ftp_groups.folders.contains("A/B"));
    Ok(())
}
#[test]
fn vault_migration_preserves_original_and_roundtrips() -> Result<()> {
    let temp = tempfile::tempdir().map_err(crate::remote::err)?;
    let p = temp.path().join("test.npvault");
    let backup = p.with_extension("pre-groups.npvault");
    let mut b = Book::default();
    b.ssh_groups.folders.insert("Türkiye/İzmir".into());
    vault::save_store(&p, &[], &b)?;
    let before = std::fs::read(&p).map_err(crate::remote::err)?;
    b.sync_directory();
    vault::save_store(&p, &[], &b)?;
    let mut restored = vault::load_store(&p)?.1;
    assert!(b.directory == restored.directory);
    restored.sync_directory();
    assert!(restored.databases.groups.contains("Türkiye/İzmir"));
    vault::save_store(&p, &[], &restored)?;
    assert_eq!(std::fs::read(backup).map_err(crate::remote::err)?, before);
    Ok(())
}
#[test]
fn every_connection_panel_renders_shared_folders_at_explorer_height() {
    use crate::{
        diagnostics::diagnostics_raw_input,
        explorer::{SidebarPage, SidebarTab},
        test_harness::{Harness, find_text},
    };
    use eframe::egui;
    let mut remote = Remote::default();
    remote
        .work
        .book
        .ftp_groups
        .folders
        .insert("Team/Site".into());
    remote.work.book.sync_directory();
    let ctx = Harness::new().ctx;
    for tab in [
        SidebarTab::Ftp,
        SidebarTab::Page(SidebarPage::Ssh),
        SidebarTab::Page(SidebarPage::Rdp),
        SidebarTab::Page(SidebarPage::Vnc),
        SidebarTab::Page(SidebarPage::Browser),
        SidebarTab::Page(SidebarPage::Database),
    ] {
        let output = ctx.run(diagnostics_raw_input(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.set_width(290.);
                assert!(!remote.directory_bar(ui, tab));
                let font = crate::explorer_ui::tree_font(ui);
                assert!(
                    (super::super::tree::height(ui) - crate::explorer_ui::row_height(&font)).abs()
                        < 0.01
                );
                match tab {
                    SidebarTab::Ftp => remote.panel(ui),
                    SidebarTab::Page(SidebarPage::Ssh) => remote.ssh_panel(ui),
                    SidebarTab::Page(SidebarPage::Database) => remote.database_panel(ui),
                    SidebarTab::Page(page) => remote.work.panel(ui, page),
                }
            });
        });
        assert!(
            find_text(&output, "Team").is_some(),
            "missing group in {tab:?}"
        );
        assert!(
            find_text(&output, "Site").is_some(),
            "missing subgroup in {tab:?}"
        );
    }
}
mod gestures {
    use super::*;
    use crate::{
        diagnostics::diagnostics_raw_input,
        explorer::{SidebarPage, SidebarTab},
        test_harness::{Harness, find_text},
    };
    use eframe::egui::{self, Event, FullOutput, PointerButton, Pos2};

    struct Tree {
        ctx: egui::Context,
        remote: Remote,
        time: f64,
    }
    impl Tree {
        fn new() -> Self {
            let mut remote = Remote::default();
            let mut saved = Profile::new(Kind::Rdp);
            saved.host = "saved.test".into();
            saved.name = saved.host.clone();
            remote.work.book.items.push(saved);
            let mut recent = Profile::new(Kind::Rdp);
            recent.host = "recent.test".into();
            recent.name = recent.host.clone();
            remote.work.book.recent.push(recent);
            remote
                .work
                .book
                .ftp_groups
                .folders
                .insert("Team/Site".into());
            remote.work.book.sync_directory();
            remote
                .work
                .book
                .collapsed
                .insert((Kind::Rdp, "Team".into()));
            Self {
                ctx: Harness::new().ctx,
                remote,
                time: 0.,
            }
        }
        fn frame(&mut self, events: Vec<Event>) -> FullOutput {
            self.time += 0.05;
            let mut raw = diagnostics_raw_input();
            raw.time = Some(self.time);
            raw.events = events;
            self.ctx.run(raw, |ctx| {
                crate::remote::drag::begin(ctx, 500);
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.set_width(315.);
                    self.remote
                        .directory_bar(ui, SidebarTab::Page(SidebarPage::Rdp));
                    self.remote.work.panel(ui, SidebarPage::Rdp);
                });
                self.remote.directory_actions(ctx);
            })
        }
        fn point(&mut self, label: &str) -> Result<Pos2> {
            let out = self.frame(vec![]);
            find_text(&out, label)
                .map(|r| r.center())
                .ok_or_else(|| format!("Missing {label}"))
        }
        fn button(&mut self, pos: Pos2, pressed: bool) {
            self.frame(vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    pressed,
                    button: PointerButton::Primary,
                    modifiers: egui::Modifiers::NONE,
                },
            ]);
        }
        fn start(&mut self) -> Result<Pos2> {
            let from = self.point("saved.test")?;
            let to = self.point("Team")?;
            self.button(from, true);
            self.frame(vec![Event::PointerMoved(from + egui::vec2(16., 0.))]);
            self.frame(vec![Event::PointerMoved(to)]);
            Ok(to)
        }
    }

    #[test]
    fn connection_drag_opens_folder_and_returns_to_root() -> Result<()> {
        let mut tree = Tree::new();
        let target = tree.start()?;
        assert!(egui::DragAndDrop::has_any_payload(&tree.ctx));
        assert!(find_text(&tree.frame(vec![]), "→ Team").is_some());
        tree.time += 1.;
        tree.frame(vec![]);
        let nested = tree.point("Site")?;
        assert!(nested.y > target.y);
        tree.frame(vec![Event::PointerMoved(nested)]);
        tree.button(nested, false);
        assert_eq!(tree.remote.work.book.items[0].group, "Team/Site");
        tree.start()?;
        let root = tree.point(tr!("↑  Drop at root", "↑  Ana listeye bırak"))?;
        tree.frame(vec![Event::PointerMoved(root)]);
        tree.button(root, false);
        assert!(tree.remote.work.book.items[0].group.is_empty());
        Ok(())
    }
    #[test]
    fn connection_drag_escape_cancel() -> Result<()> {
        let mut tree = Tree::new();
        let target = tree.start()?;
        tree.frame(vec![Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }]);
        tree.button(target, false);
        assert!(tree.remote.work.book.items[0].group.is_empty());
        Ok(())
    }
    #[test]
    fn connection_history_collapsed_each_time_panel_opens() -> Result<()> {
        let mut tree = Tree::new();
        let header = tree.point(&format!("{}  ·  1", tr!("History", "Geçmiş")))?;
        assert!(find_text(&tree.frame(vec![]), "recent.test").is_none());
        tree.button(header, true);
        tree.button(header, false);
        tree.point("recent.test")?;
        let _ = tree.ctx.run(diagnostics_raw_input(), |_| {});
        assert!(find_text(&tree.frame(vec![]), "recent.test").is_none());
        Ok(())
    }
}
#[test]
fn all_connections_multiselect_drag_preserves_protocols() -> Result<()> {
    use crate::{
        RustdownApp,
        explorer::SidebarPage,
        test_harness::{Harness, find_text},
    };
    use eframe::egui::{Event, Key, Modifiers};
    let mut app = RustdownApp::default();
    let mut h = Harness::with_sidebars();
    app.explorer.pinned = true;
    app.show_sidebar_page(SidebarPage::Rdp);
    for (kind, name) in [
        (Kind::Rdp, "One"),
        (Kind::Vnc, "Two"),
        (Kind::Browser, "Three"),
    ] {
        let mut profile = Profile::new(kind);
        profile.name = name.into();
        profile.host = "server.test".into();
        app.remote.work.book.items.push(profile);
    }
    app.remote
        .work
        .book
        .ftp_groups
        .folders
        .insert("Team".into());
    app.remote.work.book.sync_directory();
    let all = find_text(&h.settle(&mut app), tr!("All", "Tümü"))
        .ok_or("all button")?
        .center();
    h.click(&mut app, all);
    let out = h.settle(&mut app);
    let from = find_text(&out, "Two").ok_or("VNC")?.center();
    let to = find_text(&out, "Team").ok_or("team")?.center();
    h.click(&mut app, from);
    h.frame_modified(
        &mut app,
        vec![Event::Key {
            key: Key::A,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::CTRL,
        }],
        Modifiers::CTRL,
    );
    h.drag(&mut app, from, to - from);
    app.remote.directory_actions(&h.ctx);
    assert_eq!(
        app.remote
            .work
            .book
            .items
            .iter()
            .filter(|p| p.group == "Team")
            .count(),
        3
    );
    assert!(app.remote.queue.is_empty() && app.remote.work.sessions.is_empty());
    Ok(())
}
#[test]
fn all_connections_drag_one_from_ftp_and_vnc() -> Result<()> {
    use crate::{
        RustdownApp,
        explorer::SidebarPage,
        remote::Account,
        test_harness::{Harness, find_text},
    };
    for via_ftp in [true, false] {
        let mut app = RustdownApp::default();
        let mut h = Harness::with_sidebars();
        app.explorer.pinned = true;
        let mut a = Account::new();
        a.name = "FTP Fixture".into();
        a.host = "ftp.example.test".into();
        let id = a.id.clone();
        app.remote.accounts.push(a);
        let mut vnc = Profile::new(Kind::Vnc);
        vnc.name = "VNC Fixture".into();
        vnc.host = "vnc.example.test".into();
        app.remote.work.book.items.push(vnc);
        app.remote
            .work
            .book
            .ftp_groups
            .folders
            .insert("Company".into());
        app.remote.work.book.sync_directory();
        if via_ftp {
            app.show_remote_sidebar();
        } else {
            app.show_sidebar_page(SidebarPage::Vnc);
        }
        let all = find_text(&h.settle(&mut app), tr!("All", "Tümü"))
            .ok_or("all switch")?
            .center();
        h.click(&mut app, all);
        let out = h.settle(&mut app);
        let from = find_text(
            &out,
            if via_ftp {
                "FTP Fixture"
            } else {
                "VNC Fixture"
            },
        )
        .ok_or("connection")?
        .center();
        let to = find_text(&out, "Company").ok_or("target folder")?.center();
        h.drag(&mut app, from, to - from);
        app.remote.directory_actions(&h.ctx);
        assert_eq!(
            app.remote.work.book.ftp_groups.group(&id),
            if via_ftp { "Company" } else { "" }
        );
        assert_eq!(
            app.remote.work.book.items[0].group,
            if via_ftp { "" } else { "Company" }
        );
        assert!(app.remote.queue.is_empty() && app.remote.work.sessions.is_empty());
    }
    Ok(())
}

#[test]
fn old_scope_flags_keep_all_at_six() -> Result<()> {
    let d:Directory=serde_json::from_str(r#"{"hide_empty":[true,false,false,false,false,false,true],"hide_counts":[false,false,false,false,false,true,false]}"#).map_err(|e|e.to_string())?;
    assert!(d.hide_empty[ALL] && d.hide_counts[DB] && !d.hide_empty[API] && !d.hide_counts[API]);
    Ok(())
}
