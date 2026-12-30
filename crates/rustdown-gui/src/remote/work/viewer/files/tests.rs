use super::{
    super::{Message, Profile, Viewer, egui},
    Done, Entry, Job, Link, Progress,
};
use std::{
    fs,
    io::{self, Read, Write},
    net::{TcpListener, TcpStream},
    time::Duration,
};
use vnc::PixelFormat;
type Test = Result<(), Box<dyn std::error::Error>>;
fn read<const N: usize>(s: &mut TcpStream) -> io::Result<[u8; N]> {
    let mut buf = [0; N];
    s.read_exact(&mut buf)?;
    Ok(buf)
}
fn path(s: &mut TcpStream) -> io::Result<String> {
    let n = u32::from_be_bytes(read(s)?) as usize;
    assert!((1..=32768).contains(&n));
    let mut buf = vec![0; n];
    s.read_exact(&mut buf)?;
    assert_eq!(buf.pop(), Some(0));
    String::from_utf8(buf).map_err(io::Error::other)
}
fn expect(s: &mut TcpStream, op: u8) -> io::Result<()> {
    loop {
        match read::<1>(s)?[0] {
            3 => {
                read::<9>(s)?;
            }
            252 => {
                assert_eq!(read::<3>(s)?, [0, 1, op]);
                return Ok(());
            }
            x => return Err(io::Error::other(format!("unexpected {x}"))),
        }
    }
}
fn block(s: &mut TcpStream, op: u8, bytes: &[u8]) -> io::Result<()> {
    s.write_all(&[252, 0, 1, op, 0])?;
    for _ in 0..2 {
        s.write_all(&(bytes.len() as u32).to_be_bytes())?;
    }
    s.write_all(bytes)
}
fn welcome(s: &mut TcpStream, auth: bool) -> io::Result<()> {
    s.set_read_timeout(Some(Duration::from_secs(6)))?;
    s.set_nodelay(true)?;
    s.write_all(b"RFB 003.008\n")?;
    assert_eq!(&read::<12>(s)?, b"RFB 003.008\n");
    s.write_all(&[2, if auth { 2 } else { 1 }, 16])?;
    assert_eq!(read::<1>(s)?, [16]);
    if auth {
        s.write_all(&[0; 4])?;
        s.write_all(&1u32.to_be_bytes())?;
        s.write_all(b"\0\0\0\x02STDVVNCAUTH_")?;
        assert_eq!(read::<4>(s)?, 2u32.to_be_bytes());
        s.write_all(&[0x17; 16])?;
        read::<16>(s)?;
        s.write_all(&[0; 4])?;
    } else {
        s.write_all(&[0; 12])?;
    }
    read::<1>(s)?;
    s.write_all(&[0, 32, 0, 32])?;
    s.write_all(&Vec::<u8>::from(PixelFormat::rgba()))?;
    s.write_all(b"\x00\x00\x00\x03Lab")?;
    s.write_all(&[0, 11, 0, 9, 0, 0, 0, 0])?;
    for (op, name) in [
        (3, "FTSFLRLY"),
        (7, "FTSFURLY"),
        (9, "FTSUDRLY"),
        (11, "FTSUERLY"),
        (13, "FTSFDRLY"),
        (15, "FTSDDRLY"),
        (16, "FTSDERLY"),
        (18, "FTSMDRLY"),
        (20, "FTSFTRLY"),
        (22, "FTSFMRLY"),
        (25, "FTLRFRLY"),
        (2, "FTCFLRST"),
        (6, "FTCFURST"),
        (8, "FTCUDRST"),
        (10, "FTCUERST"),
        (12, "FTCFDRST"),
        (14, "FTCDDRST"),
        (17, "FTCMDRST"),
        (19, "FTCFRRST"),
        (21, "FTCFMRST"),
    ] {
        s.write_all(&[252, 0, 1, op])?;
        s.write_all(b"TGHT")?;
        s.write_all(name.as_bytes())?;
    }
    let setup = read::<24>(s)?;
    s.read_exact(&mut vec![0; usize::from(setup[23]) * 4])?;
    Ok(())
}
fn dir(s: &mut TcpStream, target: &str, name: &str, is_dir: bool, size: u64) -> io::Result<()> {
    expect(s, 2)?;
    assert_eq!(read::<1>(s)?, [0]);
    assert_eq!(path(s)?, target);
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&u32::from(!name.is_empty()).to_be_bytes());
    if !name.is_empty() {
        bytes.extend_from_slice(&size.to_be_bytes());
        bytes.extend_from_slice(&[0; 8]);
        bytes.extend_from_slice(&[0, u8::from(is_dir)]);
        bytes.extend_from_slice(&(name.len() as u32 + 1).to_be_bytes());
        bytes.extend_from_slice(name.as_bytes());
        bytes.push(0);
    }
    block(s, 3, &bytes)
}
const FILE: &str = "/C:/Düğün/çığ.bin";
fn server(listener: &TcpListener, auth: bool) -> io::Result<()> {
    let (mut s, _) = listener.accept()?;
    welcome(&mut s, auth)?;
    dir(&mut s, "/", "C:", true, 0)?;
    dir(&mut s, "/C:", "", false, 0)?;
    expect(&mut s, 17)?;
    assert_eq!(path(&mut s)?, "/C:/Düğün");
    s.write_all(&[252, 0, 1, 18])?;
    expect(&mut s, 6)?;
    let temp = path(&mut s)?;
    assert!(
        temp.starts_with("/C:/Düğün/.np-")
            && std::path::Path::new(&temp)
                .extension()
                .is_some_and(|ext| ext == "part")
    );
    assert_eq!(read::<9>(&mut s)?, [1, 0, 0, 0, 0, 0, 0, 0, 0]);
    s.write_all(&[252, 0, 1, 7])?;
    let mut data = Vec::new();
    for _ in 0..2 {
        expect(&mut s, 8)?;
        assert_eq!(read::<1>(&mut s)?, [0]);
        let n = u32::from_be_bytes(read(&mut s)?);
        assert_eq!(n, u32::from_be_bytes(read(&mut s)?));
        assert!(n <= 131_072);
        let mut part = vec![0; n as usize];
        s.read_exact(&mut part)?;
        data.push(part);
        s.write_all(&[252, 0, 1, 9])?;
    }
    expect(&mut s, 10)?;
    read::<10>(&mut s)?;
    s.write_all(&[252, 0, 1, 11])?;
    expect(&mut s, 21)?;
    assert_eq!(path(&mut s)?, temp);
    assert_eq!(path(&mut s)?, FILE);
    s.write_all(&[252, 0, 1, 22])?;
    dir(&mut s, "/C:", "Düğün", true, 0)?;
    dir(&mut s, "/C:/Düğün", "çığ.bin", false, 131_089)?;
    expect(&mut s, 12)?;
    assert_eq!(path(&mut s)?, FILE);
    assert_eq!(read::<8>(&mut s)?, [0; 8]);
    s.write_all(&[252, 0, 1, 13])?;
    for part in data {
        expect(&mut s, 14)?;
        assert_eq!(read::<5>(&mut s)?, [0, 0, 2, 0, 0]);
        block(&mut s, 15, &part)?;
    }
    expect(&mut s, 14)?;
    read::<5>(&mut s)?;
    s.write_all(&[252, 0, 1, 16])?;
    s.write_all(&[0; 9])?;
    dir(&mut s, "/C:", "Düğün", true, 0)?;
    Ok(())
}
#[test]
fn tight_folder_binary_roundtrip_and_collision() -> Test {
    roundtrip(false)?;
    roundtrip(true)
}
fn roundtrip(auth: bool) -> Test {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let mut p = Profile::quick(
        crate::remote::work::Kind::Vnc,
        &listener.local_addr()?.to_string(),
    )?;
    if auth {
        p.password = "fixture".into();
    }
    let thread = std::thread::spawn(move || server(&listener, auth));
    let viewer = Viewer::start(&p, &egui::Context::default())?;
    let rx = loop {
        match viewer.rx.recv_timeout(Duration::from_secs(6))? {
            Message::Ready(rx) => break rx,
            Message::Failure(e) => return Err(e.into()),
            _ => {}
        }
    };
    let mut link = Link {
        tx: viewer.tx,
        rx,
        failed: false,
    };
    let local = tempfile::tempdir()?;
    let folder = local.path().join("Düğün");
    fs::create_dir(&folder)?;
    let original: Vec<_> = (0..131_089).map(|n| (n % 251) as u8).collect();
    fs::write(folder.join("çığ.bin"), &original)?;
    let progress = Progress::new(None);
    let Done::List(drives) = link.run("/", &Job::List, &progress)? else {
        return Err("drives".into());
    };
    assert!(drives[0].dir && drives[0].name == "C:");
    let upload = Job::Upload(vec![folder]);
    link.run("/C:", &upload, &progress)?;
    let Done::List(items) = link.run("/C:", &Job::List, &progress)? else {
        return Err("folder".into());
    };
    let Done::Copy(_temp, paths, seq) = link.run("/C:", &Job::Copy(items, 42), &progress)? else {
        return Err("clipboard".into());
    };
    assert_eq!(seq, 42);
    assert_eq!(fs::read(paths[0].join("çığ.bin"))?, original);
    assert!(link.run("/C:", &upload, &progress).is_err());
    assert!(!link.failed);
    thread.join().map_err(|_| "test server")??;
    Ok(())
}
#[test]
fn cancelled_upload_finalizes_and_removes_only_staging_file() -> Test {
    let folder = tempfile::tempdir()?;
    let file = folder.path().join("cancel.bin");
    fs::write(&file, vec![42u8; 140_000])?;
    let p = std::sync::Arc::new(Progress::new(None));
    let cancel = p.clone();
    let (tx, mut events) = tokio::sync::mpsc::channel(4);
    let (reply, rx) = std::sync::mpsc::channel();
    let mut link = Link {
        tx,
        rx,
        failed: false,
    };
    let worker = std::thread::spawn(move || link.run("/C:", &Job::Upload(vec![file]), &p).is_err());
    let mut staging = Vec::new();
    for op in [2, 6, 8, 10, 19] {
        let Some(vnc::X11Event::FileTransfer(data)) = events.blocking_recv() else {
            return Err("missing request".into());
        };
        assert_eq!(data[3], op);
        match op {
            6 => staging.extend_from_slice(&data[4..data.len() - 9]),
            8 => cancel.cancel.store(true, super::Relaxed),
            19 => assert_eq!(staging, &data[4..]),
            _ => {}
        }
        reply.send((op + 1, if op == 2 { vec![0; 4] } else { vec![] }))?;
    }
    assert!(worker.join().map_err(|_| "cancel worker")?);
    assert_eq!(cancel.bytes.load(super::Relaxed), 131_072);
    Ok(())
}
#[test]
fn file_grid_click_then_copy_starts_exact_download() -> Test {
    let ctx = crate::test_harness::Harness::new().ctx;
    let (mut viewer, mut events) = super::super::fixture(&ctx);
    let (_reply, rx) = std::sync::mpsc::channel();
    viewer.files.enable(viewer.tx.clone(), rx);
    viewer.files.dir = "/D:/Test".into();
    viewer.files.browser.local.enter("C:\\Temp");
    viewer.files.browser.remote.enter("/D:/Test");
    viewer.files.browser.remote.replace(vec![Entry {
        name: "test-ş.txt".into(),
        size: 4,
        dir: false,
        modified: 0,
        hidden: false,
    }]);
    viewer.files.visible = true;
    let mut render = |events| {
        let mut input = crate::diagnostics::diagnostics_raw_input();
        input.focused = true;
        input.events = events;
        ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| viewer.show(ui));
        })
    };
    let output = render(vec![]);
    let pos = crate::test_harness::find_text(&output, "test-ş.txt")
        .ok_or("missing row")?
        .center();
    for pressed in [true, false] {
        render(vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            },
        ]);
    }
    render(vec![egui::Event::Copy]);
    assert!(viewer.files.busy());
    for _ in 0..100 {
        if let Ok(vnc::X11Event::FileTransfer(msg)) = events.try_recv() {
            assert_eq!(msg[3], 12);
            assert!(String::from_utf8_lossy(&msg[8..]).starts_with("/D:/Test/test-ş.txt"));
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    Err("missing transfer".into())
}
#[test]
fn file_panel_is_local_and_requires_explicit_send() {
    let ctx = crate::test_harness::Harness::new().ctx;
    let (mut viewer, mut events) = super::super::fixture(&ctx);
    let paths = vec![std::path::PathBuf::from("demo.txt")];
    viewer.offer_files(paths.clone());
    assert!(!viewer.files.visible && viewer.files.pending.is_empty());
    let (_reply, rx) = std::sync::mpsc::channel();
    viewer.files.enable(viewer.tx.clone(), rx);
    viewer.files.dir = "/C:/Demo".into();
    viewer.files.browser.remote.enter("/C:/Demo");
    viewer.files.browser.local.enter(r"C:\Demo");
    viewer.offer_files(paths.clone());
    let output = ctx.run(crate::diagnostics::diagnostics_raw_input(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| viewer.show(ui));
    });
    assert!(crate::test_harness::find_text(&output, "Demo").is_some());
    assert_eq!(
        super::navigation::display(&viewer.files.browser.remote.path),
        r"C:\Demo"
    );
    assert_eq!(viewer.files.pending, paths);
    assert!(events.try_recv().is_err());
    viewer.set_clipboard(false);
    viewer.offer_files(paths);
    assert!(!viewer.files.visible && viewer.files.pending.is_empty());
}
#[test]
fn temporary_remote_lock_retries_only_the_open() -> Test {
    let local = tempfile::tempdir()?;
    let (tx, mut events) = tokio::sync::mpsc::channel(8);
    let (reply, rx) = std::sync::mpsc::channel();
    let mut link = Link {
        tx,
        rx,
        failed: false,
    };
    let name = "Yılında Sipariş.xls";
    let job = Job::Download(vec![item(name)], local.path().into());
    reply.send((25, b"Error code 32 ".to_vec()))?;
    reply.send((13, vec![]))?;
    reply.send((15, vec![42; 55]))?;
    reply.send((16, vec![]))?;
    let progress = Progress::new(None);
    link.run("/C:/Sipariş Listeleri", &job, &progress)?;
    assert_eq!(fs::read(local.path().join(name))?, vec![42; 55]);
    assert!(!progress.waiting_for_file.load(super::Relaxed));
    assert!(!link.failed);
    for code in [12, 12, 14, 14] {
        let vnc::X11Event::FileTransfer(msg) = events.try_recv()? else {
            return Err("wrong event".into());
        };
        assert_eq!(msg[3], code);
    }
    assert!(events.try_recv().is_err());
    Ok(())
}

#[test]
fn persistent_remote_lock_then_retry_after_save() -> Test {
    let local = tempfile::tempdir()?;
    let (tx, _events) = tokio::sync::mpsc::channel(16);
    let (reply, rx) = std::sync::mpsc::channel();
    let mut link = Link {
        tx,
        rx,
        failed: false,
    };
    let name = "Sipariş.xls";
    let job = Job::Download(vec![item(name)], local.path().into());
    for _ in 0..4 {
        reply.send((25, b"Error code 32".to_vec()))?;
    }
    let error = link
        .run("/C:", &job, &Progress::new(None))
        .err()
        .ok_or("missing failure")?;
    assert!(error.contains(name) && error.contains("32"));
    assert!(!link.failed);
    assert!(local.path().read_dir()?.next().is_none());
    // Excel saved a new, shorter file under the same name.
    let mut listing = 1u32.to_be_bytes().to_vec();
    listing.extend(3u64.to_be_bytes());
    listing.extend(0u64.to_be_bytes());
    listing.extend([0, 0]);
    listing.extend((name.len() as u32).to_be_bytes());
    listing.extend(name.as_bytes());
    reply.send((3, listing))?;
    reply.send((13, vec![]))?;
    reply.send((15, vec![1, 2, 3]))?;
    reply.send((16, vec![]))?;
    let progress = Progress::new(Some(55));
    link.retry("/C:", &job, &progress)?;
    assert_eq!(progress.total.load(super::Relaxed), 3);
    assert_eq!(fs::read(local.path().join(name))?, [1, 2, 3]);
    Ok(())
}

#[test]
fn mid_transfer_lock_never_appends_a_second_stream() -> Test {
    let local = tempfile::tempdir()?;
    let (tx, mut events) = tokio::sync::mpsc::channel(8);
    let (reply, rx) = std::sync::mpsc::channel();
    let mut link = Link {
        tx,
        rx,
        failed: false,
    };
    let name = "test.xls";
    let job = Job::Download(vec![item(name)], local.path().into());
    reply.send((13, vec![]))?;
    reply.send((15, vec![1, 2, 3]))?;
    reply.send((25, b"Error code 33".to_vec()))?;
    let error = link
        .run("/C:", &job, &Progress::new(None))
        .err()
        .ok_or("missing failure")?;
    assert!(error.contains(name) && error.contains("33"));
    assert!(local.path().read_dir()?.next().is_none());
    assert_eq!(std::iter::from_fn(|| events.try_recv().ok()).count(), 3);
    Ok(())
}

#[test]
fn disconnected_download_discards_partial_file() -> Test {
    let local = tempfile::tempdir()?;
    let (tx, _events) = tokio::sync::mpsc::channel(8);
    let (reply, rx) = std::sync::mpsc::channel();
    let mut link = Link {
        tx,
        rx,
        failed: false,
    };
    reply.send((13, vec![]))?;
    reply.send((15, vec![1, 2, 3]))?;
    drop(reply);
    let job = Job::Download(
        vec![Entry {
            name: "a.txt".into(),
            dir: false,
            size: 100,
            modified: 0,
            hidden: false,
        }],
        local.path().into(),
    );
    assert!(link.run("/C:", &job, &Progress::new(None)).is_err());
    assert!(link.failed);
    assert!(local.path().read_dir()?.next().is_none());
    Ok(())
}
#[test]
fn invalid_remote_paths_cancellation_and_existing_local_file() -> Test {
    let local = tempfile::tempdir()?;
    fs::write(local.path().join("a"), "keep")?;
    let (tx, mut events) = tokio::sync::mpsc::channel(4);
    let (_reply, rx) = std::sync::mpsc::channel();
    let mut link = Link {
        tx,
        rx,
        failed: false,
    };
    for name in [
        "a", "..", "../f", "\\share", "C:", "nul.txt", "f:stream", "COM1", "bad.", "valid",
    ] {
        let p = Progress::new(None);
        if name == "valid" {
            p.cancel.store(true, super::Relaxed);
        }
        let job = Job::Download(
            vec![Entry {
                name: name.into(),
                dir: false,
                size: 0,
                modified: 0,
                hidden: false,
            }],
            local.path().into(),
        );
        assert!(link.run("/C:", &job, &p).is_err());
    }
    assert!(events.try_recv().is_err());
    assert_eq!(fs::read_to_string(local.path().join("a"))?, "keep");
    Ok(())
}
fn item(name: &str) -> Entry {
    Entry {
        name: name.into(),
        dir: false,
        hidden: false,
        size: 55,
        modified: 1_000_000,
    }
}
#[test]
fn filtered_lists_keep_names_across_refresh_and_compare_without_network() {
    let mut b = super::browser::Browser::default();
    b.local.enter(r"C:\Example");
    b.local
        .replace(vec![item("İzmir.PDF"), item("İzmir.txt"), item("r.txt")]);
    b.local.filter = "iz*.p?f".into();
    b.local.order();
    assert_eq!(b.local.rows, [0]);
    b.local.select(0, egui::Modifiers::NONE);
    b.local
        .replace(vec![item("r.txt"), item("İzmir.PDF"), item("İzmir.txt")]);
    assert!(b.local.selected.contains(&1));
    b.remote.replace(vec![item("İzmir.PDF"), item("r.txt")]);
    b.compare = true;
    b.only = true;
    b.reconcile();
    assert!(b.local.rows.is_empty());
    b.local.filter.clear();
    b.local.order();
    assert_eq!(b.local.rows, [2]);
    assert!(b.remote.rows.is_empty());
    b.local.enter(r"C:\Example\Sub");
    assert!(b.local.selected.is_empty());
    assert_eq!(b.local.parent(false).as_deref(), Some(r"C:\Example"));
    assert_eq!(super::navigation::display("/D:"), r"D:\");
}
#[test]
fn file_layout_persists_per_profile_without_session_permissions() -> Test {
    let mut profile = Profile::quick(super::super::super::Kind::Vnc, "local.invalid")?;
    let ctx = crate::test_harness::Harness::new().ctx;
    let mut files = super::Files::for_profile(&profile);
    files.browser.local.enter(r"C:\Work");
    files.browser.remote.enter("/D:/Assets");
    files.browser.remote.star("/D:/Favorite".into());
    files.browser.remote.view.startup = "/D:/Home".into();
    files.browser.remote.view.widths = [88, 100, 152];
    files.browser.local.desc = true;
    files.browser.fraction = 0.37;
    files.queue.expanded = true;
    let _ = ctx.run(crate::diagnostics::diagnostics_raw_input(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| files.remember(ui));
    });
    profile.file_view = files.changed;
    let save = serde_json::to_string(&profile)?;
    assert!(!save.contains("bridge"));
    let again = super::Files::for_profile(&serde_json::from_str(&save)?);
    assert!(again.queue.expanded && again.browser.local.desc);
    assert_eq!(again.browser.remote.initial.as_deref(), Some("/D:/Assets"));
    assert_eq!(again.browser.remote.view.startup, "/D:/Home");
    assert_eq!(again.browser.remote.view.widths, [88, 100, 152]);
    assert_eq!(again.browser.remote.view.favorites, ["/D:/Favorite"]);
    assert_eq!(again.browser.local.initial.as_deref(), Some(r"C:\Work"));
    Ok(())
}
#[test]
fn grid_ten_thousand_rows_scales_and_keys() -> Test {
    use super::panes::Cmd;
    use crate::test_harness::find_text;
    let ctx = crate::test_harness::Harness::new().ctx;
    let (mut v, _) = super::super::fixture(&ctx);
    let (_reply, rx) = std::sync::mpsc::channel();
    v.files.enable(v.tx.clone(), rx);
    v.files.dir = "/D:/Files".into();
    v.files.browser.local.enter(r"C:\Users");
    v.files.browser.remote.enter("/D:/Files");
    v.files.browser.remote.replace(
        (0..10000)
            .map(|i| item(&format!("report-{i:05}.zip")))
            .collect(),
    );
    v.files.visible = true;
    for (width, height, dark, scale) in [
        (420., 470., false, 1.),
        (980., 650., true, 1.25),
        (1280., 800., false, 1.5),
    ] {
        ctx.set_visuals(if dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        });
        let mut input = crate::diagnostics::diagnostics_raw_input();
        input.screen_rect = Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(width, height),
        ));
        if let Some(view) = input.viewports.get_mut(&egui::ViewportId::ROOT) {
            view.native_pixels_per_point = Some(scale);
        }
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| v.show(ui));
        });
        let row = find_text(&out, "report-00000.zip").ok_or("first row missing")?;
        assert!(row.top() < 160. && row.right() < width, "{row:?}");
        assert!(find_text(&out, "report-09999.zip").is_none());
        assert!(out.shapes.len() < 2600);
    }
    let mut p = super::browser::Pane::default();
    for (key, mods, cmd) in [
        (egui::Key::X, egui::Modifiers::CTRL, Cmd::Cut),
        (egui::Key::C, egui::Modifiers::CTRL, Cmd::Copy),
        (egui::Key::V, egui::Modifiers::CTRL, Cmd::Paste),
        (egui::Key::F5, egui::Modifiers::NONE, Cmd::Transfer),
        (egui::Key::R, egui::Modifiers::CTRL, Cmd::Refresh),
        (egui::Key::F2, egui::Modifiers::NONE, Cmd::Rename),
    ] {
        let mut input = crate::diagnostics::diagnostics_raw_input();
        input.focused = true;
        input.modifiers = mods;
        input.events = vec![egui::Event::Key {
            key,
            modifiers: mods,
            repeat: false,
            pressed: true,
            physical_key: None,
        }];
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                assert!(p.hotkey(ui, &mut false, &[]) == Some(cmd));
            });
        });
    }
    Ok(())
}
