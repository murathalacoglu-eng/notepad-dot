use super::*;

#[test]
fn standalone_folder_and_content_search() {
    let root = std::env::temp_dir().join(format!("np-search-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let file = root.join("örnek IŞIK deneme.txt");
    std::fs::write(&file, "a unique needle for the editor").unwrap();
    let start = Instant::now();
    crate::local::refresh(vec![root.clone()]);
    let q = content::parse("text:unique needle *.txt").unwrap();
    let paths = loop {
        let paths = crate::local::content_candidates(&q);
        if !paths.is_empty() {
            break paths;
        }
        assert!(start.elapsed().as_secs() < 5);
        std::thread::sleep(std::time::Duration::from_millis(5));
    };
    let timer = Instant::now();
    assert!(crate::local::query("ışık deneme").contains(&file.display().to_string()));
    eprintln!("folder query took {:?}", timer.elapsed());
    let mut query = q;
    query.folder = Some(root.display().to_string());
    let found = content::search_with_local(&query, &paths, &[], || true, |_| {}).unwrap();
    assert_eq!(found, [file.display().to_string()]);
    crate::local::refresh(Vec::new());
    std::fs::remove_file(file).unwrap();
    std::fs::remove_dir(root).unwrap();
}

fn entry(path: &str, name: &str, count: u32, last: u64) -> Entry {
    Entry {
        path: path.into(),
        name: name.into(),
        group: "İŞ".into(),
        count,
        last,
    }
}
#[test]
fn aliases_groups_and_recent_priority() {
    let mut c = Catalog::new(Options {
        entries: vec![
            entry(r"C:\Tasks\a.lnk", "Işık", 1, 8),
            entry(r"C:\Tasks\b.lnk", "Işık paneli", 10, 1),
            entry("c:/tasks/A.lnk", "Other", 50, 1),
        ],
        excluded: "node_modules".into(),
        ..Default::default()
    });
    assert_eq!(c.matches("")[0], r"C:\Tasks\b.lnk");
    assert_eq!(c.matches("ışık")[0], r"C:\Tasks\a.lnk");
    assert_eq!(c.matches("iş A.LNK"), [r"C:\Tasks\a.lnk"]);
    assert_eq!(c.label("c:/tasks/A.lnk").unwrap().0, "Işık");
    assert_eq!(
        c.merge(
            "IŞIK",
            vec![
                "c:/tasks/A.lnk".into(),
                r"C:\node_modules\foo.txt".into(),
                "other".into()
            ]
        ),
        [r"C:\Tasks\a.lnk", r"C:\Tasks\b.lnk", "other"]
    );
    c.opts.recent_first = true;
    c.opts.only_favorites = true;
    assert_eq!(
        c.merge("", vec!["other".into()]),
        [r"C:\Tasks\a.lnk", r"C:\Tasks\b.lnk"]
    );
}

#[test]
#[ignore = "Requires a Windows desktop and creates a temporary native search window"]
fn native_popup() {
    use std::time::Duration;
    fn wait(test: impl Fn() -> bool) {
        let start = Instant::now();
        while !test() {
            assert!(start.elapsed() < Duration::from_secs(4), "popup timed out");
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    configure(Options {
        key: Key::Off,
        only_favorites: true,
        no_history: true,
        entries: vec![entry(
            &std::env::current_exe().unwrap().display().to_string(),
            "Quick sample",
            1,
            1,
        )],
        ..Default::default()
    });
    wait(|| WINDOW.lock().unwrap().hwnd != 0);
    assert!(shortcut().is_none());
    let h = WINDOW.lock().unwrap().hwnd as HWND;
    for _ in 0..2 {
        let start = Instant::now();
        assert!(toggle(false));
        wait(|| unsafe { IsWindowVisible(h) != 0 });
        let mut rc = unsafe { zeroed() };
        assert_ne!(unsafe { GetWindowRect(h, &mut rc) }, 0);
        assert!(rc.right - rc.left > 200 && rc.bottom - rc.top > 70);
        eprintln!("window visible after {:?}", start.elapsed());
        unsafe {
            PostMessageW(h, WM_CHAR, 'q' as usize, 0);
        }
        std::thread::sleep(Duration::from_millis(240));
        assert_ne!(unsafe { IsWindowVisible(h) }, 0);
        unsafe {
            PostMessageW(h, WM_KEYDOWN, VK_ESCAPE as usize, 0);
        }
        wait(|| unsafe { IsWindowVisible(h) == 0 });
    }
}
