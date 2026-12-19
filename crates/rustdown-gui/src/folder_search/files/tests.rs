use super::*;

#[test]
fn only_names_in_the_requested_subtree_match() -> std::io::Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    for sub in ["a", "b", "target", ".git"] {
        let folder = root.join(sub);
        std::fs::create_dir(&folder)?;
        std::fs::write(folder.join("İndex.PHP"), [0, 255])?;
    }
    std::fs::write(root.join("data.txt"), "index.php")?;
    std::fs::create_dir(root.join("index.php"))?;
    let run = |path: &Path| {
        scan(path, "index.php", &AtomicBool::new(false)).map_err(std::io::Error::other)
    };
    let results = run(root)?;
    assert_eq!(results.rows.len(), 3);
    assert_eq!(
        results
            .rows
            .iter()
            .filter(|r| matches!(r.kind, RowKind::Folder { .. }))
            .count(),
        1
    );
    let a = run(&root.join("a"))?;
    assert_eq!(a.rows.len(), 1);
    assert_eq!(a.rows[0].path, root.join("a/İndex.PHP"));
    Ok(())
}

#[test]
fn cancelled_search_never_opens_the_root() -> Result<(), String> {
    let report = scan(Path::new("missing-folder"), "test", &AtomicBool::new(true))?;
    assert!(report.rows.is_empty());
    Ok(())
}

#[test]
fn sidebar_search_clears_back_to_the_tree() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    std::fs::create_dir(dir.path().join("test"))?;
    std::fs::write(dir.path().join("test/app.js"), "ok")?;
    let mut app = crate::RustdownApp::default();
    let mut h = crate::test_harness::Harness::with_sidebars();
    app.explorer.pinned = true;
    app.open_folder(dir.path());
    app.begin_folder_search(&h.ctx, None);
    h.settle(&mut app);
    h.frame(&mut app, vec![egui::Event::Text("app.js".into())]);
    for _ in 0..100 {
        h.settle(&mut app);
        if app.explorer.search.result.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let search = &app.explorer.search;
    let hits = search
        .result
        .as_ref()
        .ok_or("no response")?
        .as_ref()
        .map_err(Clone::clone)?;
    assert_eq!(hits.rows.len(), 1);
    assert!(
        h.ctx
            .read_response(egui::Id::new(("explorer_row", true, &hits.rows[0].path)))
            .is_some()
    );
    h.frame(
        &mut app,
        vec![egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    assert!(!app.explorer.search.active());
    assert!(app.explorer.tree.is_some());
    h.frame(&mut app, vec![egui::Event::Text("test".into())]);
    for _ in 0..100 {
        h.settle(&mut app);
        if app.explorer.search.result.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let hit = &app
        .explorer
        .search
        .result
        .as_ref()
        .ok_or("no folder response")?
        .as_ref()
        .map_err(Clone::clone)?
        .rows
        .first()
        .ok_or("missing folder")?
        .path;
    let folder = hit.clone();
    let center = h
        .ctx
        .read_response(egui::Id::new(("explorer_row", true, &folder)))
        .ok_or("missing folder row")?
        .rect
        .center();
    h.click(&mut app, center);
    h.settle(&mut app);
    let tree = app.explorer.tree.as_ref().ok_or("no tree")?;
    assert!(!app.explorer.search.active());
    assert_eq!(tree.selected(), Some(folder.as_path()));
    assert!(tree.is_expanded(&folder));
    Ok(())
}
#[test]
fn fast_search_preserves_turkish_and_mixed_case_matches() {
    use crate::explorer_ui::{fold_name, name_matches};
    for name in [
        "INDEX.PHP",
        "İstanbul.txt",
        "test-Ğüş",
        ".env",
        "hello123",
        "aBcABC",
        "",
    ] {
        for query in ["", "İ", "ind", "pHp", "ğü", "ABC", ".en", "123", "xyz", "ı"] {
            let needle = fold_name(query);
            assert_eq!(
                name_matches(name, &needle),
                fold_name(name).contains(&needle)
            );
        }
    }
}
