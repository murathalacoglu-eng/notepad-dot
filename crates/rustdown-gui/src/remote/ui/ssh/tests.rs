use super::*;
use crate::terminal::{Request, Screen};
use std::sync::{Mutex, mpsc};

#[test]
fn ssh_folder_drag_search_and_collapse_leave_live_session_alone()
-> Result<(), Box<dyn std::error::Error>> {
    use crate::{
        explorer::SidebarPage,
        groups::Kind,
        test_harness::{Harness, find_text},
    };
    let mut app = RustdownApp::default();
    let mut h = Harness::with_sidebars();
    app.explorer.pinned = true;
    app.show_sidebar_page(SidebarPage::Ssh);
    app.remote.accounts = vec![Account {
        protocol: Protocol::Ssh,
        id: "account-1".into(),
        name: "SSH Fixture".into(),
        host: "host1.example.org".into(),
        user: "test".into(),
        ..Account::new()
    }];
    let (slot, _rx) = fake_slot(1);
    app.remote.ssh.tabs.push(slot);
    app.remote.work.book.ssh_groups = toml::from_str("folders = ['Ofis']")?;
    let frame = h.settle(&mut app);
    let origin = find_text(&frame, "SSH Fixture")
        .ok_or("missing profile")?
        .center();
    let folder = find_text(&frame, "Ofis").ok_or("missing folder")?.center();
    h.drag(&mut app, origin, folder - origin);
    let r = &mut app.remote;
    r.work.book.ssh_groups = r
        .ssh
        .groups
        .finish(&h.ctx, &r.work.book.ssh_groups, Kind::Ssh)
        .ok_or("drop")?;
    assert_eq!(r.work.book.ssh_groups.group("account-1"), "Ofis");
    let frame = h.settle(&mut app);
    h.click(
        &mut app,
        find_text(&frame, "Ofis").ok_or("moved folder")?.center(),
    );
    let r = &mut app.remote;
    r.work.book.ssh_groups = r
        .ssh
        .groups
        .finish(&h.ctx, &r.work.book.ssh_groups, Kind::Ssh)
        .ok_or("collapse")?;
    assert!(find_text(&h.settle(&mut app), "SSH Fixture").is_none());
    app.remote.ssh.search = "fixture".into();
    assert!(find_text(&h.settle(&mut app), "SSH Fixture").is_some());
    app.remote.ssh.search.clear();
    assert!(find_text(&h.settle(&mut app), "SSH Fixture").is_none());
    assert_eq!(app.remote.ssh.tabs[0].account, "account-1");
    Ok(())
}

fn fake_slot(id: u64) -> (Slot, mpsc::Receiver<Request>) {
    let (sender, rx) = mpsc::sync_channel(8);
    let screen = Screen {
        ready: true,
        ..Screen::default()
    };
    (
        Slot {
            id,
            account: format!("account-{id}"),
            title: format!("Session {id}"),
            address: format!("test@host{id}.example.org:22"),
            folder: None,
            stop: Arc::default(),
            console: Session {
                remote: true,
                selection: None,
                screen: Arc::new(Mutex::new(screen)),
                sender,
                size: portable_pty::PtySize::default(),
            },
        },
        rx,
    )
}

#[test]
fn ctrl_w_preserves_a_hidden_or_visible_shell() {
    let mut app = RustdownApp {
        close_window_with_last_tab: true,
        ..Default::default()
    };
    let (slot, _rx) = fake_slot(1);
    app.remote.ssh.tabs.push(slot);
    app.remote.ssh.activate(1);
    app.close_tab_shortcut();
    app.remote.ssh.hide();
    app.close_tab_shortcut();
    assert!(!app.window_close_pending);
    assert!(app.remote.ssh.prompt.is_none());
    assert_eq!(app.remote.ssh.tabs.len(), 1);
}

#[test]
fn paste_is_confirmed_for_one_session_only() -> crate::remote::Result<()> {
    let (one, rx1) = fake_slot(1);
    let (two, rx2) = fake_slot(2);
    let mut r = Remote::default();
    r.ssh.tabs = vec![one, two];
    r.ssh.activate(1);
    let ctx = egui::Context::default();
    let input = egui::RawInput {
        events: vec![egui::Event::Paste("first\nsecond\n".into())],
        ..Default::default()
    };
    let _ = ctx.run(input, |ctx| r.ssh.keys(ctx));
    assert!(rx1.try_recv().is_err() && rx2.try_recv().is_err());
    let Some(prompt @ Prompt::Paste(1, _)) = r.ssh.prompt.take() else {
        return Err("paste prompt missing".into());
    };
    r.ssh.activate(2);
    r.ssh_confirm(prompt);
    assert!(rx1.try_recv().is_err() && rx2.try_recv().is_err());
    r.ssh.prompt = None;
    r.ssh_confirm(Prompt::Paste(2, zeroize::Zeroizing::new("a\r\nb\n".into())));
    assert!(matches!(rx2.try_recv(),Ok(Request::Input(s)) if s==b"a\rb\r"));
    assert!(rx1.try_recv().is_err());
    r.ssh.hide();
    assert_eq!(r.ssh.tabs.len(), 2);
    assert!(!r.ssh.confirm_exit());
    assert!(matches!(r.ssh.prompt, Some(Prompt::Exit)));
    r.ssh.close(1);
    assert!(matches!(r.ssh.prompt, Some(Prompt::Close(1))));
    r.ssh_confirm(Prompt::Close(1));
    assert_eq!(r.ssh.tabs.len(), 1);
    Ok(())
}

#[test]
fn network_ssh_prefills_only_the_device_and_organization() -> crate::remote::Result<()> {
    let mut remote = Remote::default();
    assert!(remote.new_network_ssh("user@example.test", "").is_err());
    assert!(remote.new_network_ssh("server:0", "").is_err());
    remote.new_network_ssh("192.168.1.10", "Ofis")?;
    let draft = remote.draft.as_ref().ok_or("missing draft")?;
    assert!(remote.manager && draft.protocol == Protocol::Ssh);
    assert_eq!(draft.name, "Ofis · 192.168.1.10");
    assert_eq!(draft.host, "192.168.1.10");
    assert_eq!(draft.port, 22);
    assert!(draft.user.is_empty() && draft.secret.is_empty() && !draft.remember);
    assert!(remote.accounts.is_empty() && remote.ssh.tabs.is_empty());
    remote.new_network_ssh("host.example:2222", "")?;
    let draft = remote.draft.as_ref().ok_or("missing draft")?;
    assert_eq!(draft.host, "host.example");
    assert_eq!(draft.port, 2222);
    Ok(())
}

#[test]
fn ssh_profiles_share_sftp_identity_without_auto_connect() -> crate::remote::Result<()> {
    let mut r = Remote::default();
    let mut list=r.text_changes("[[accounts]]\nname='Demo'\nprotocol='SSH'\nhost='host.example.org'\nuser='demo'\nenvironment='Test'\n")?;
    let a = &mut list[0];
    assert_eq!(a.port, 22);
    assert!(a.shell_enabled());
    a.startup = true;
    a.secret = "example-only".into();
    r.accounts = list;
    r.connect_startup();
    assert!(r.queue.is_empty() && r.ssh.tabs.is_empty());
    assert!(r.labels().is_empty());
    let a = &mut r.accounts[0];
    a.protocol = Protocol::Sftp;
    assert!(a.shell_enabled());
    a.readonly = true;
    assert!(!a.shell_enabled());
    a.readonly = false;
    for p in [Protocol::Ftp, Protocol::Ftps] {
        a.protocol = p;
        assert!(!a.shell_enabled());
    }
    Ok(())
}

#[test]
fn ssh_drag_height_survives_minimize_small_window_and_maximize() {
    use egui::{Event, PointerButton, pos2, vec2};
    let ctx = crate::test_harness::Harness::new().ctx;
    let mut app = RustdownApp::default();
    let (slot, _rx) = fake_slot(1);
    app.remote.ssh.tabs.push(slot);
    app.remote.ssh.activate(1);
    let frame = |app: &mut RustdownApp, height: f32, minimized: bool, events| {
        let mut raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                vec2(980., height),
            )),
            events,
            ..Default::default()
        };
        raw.viewports.entry(raw.viewport_id).or_default().minimized = Some(minimized);
        let mut used = 0.;
        let _ = ctx.run(raw, |ctx| {
            app.show_ssh(ctx);
            used = height - ctx.available_rect().height();
        });
        used
    };
    let initial = frame(&mut app, 800., false, vec![]);
    let start = pos2(440., 800. - initial);
    let enlarged = start - vec2(0., 165.);
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    frame(
        &mut app,
        800.,
        false,
        vec![Event::PointerMoved(start), button(start, true)],
    );
    frame(&mut app, 800., false, vec![Event::PointerMoved(enlarged)]);
    frame(&mut app, 800., false, vec![button(enlarged, false)]);
    let preferred = frame(&mut app, 800., false, vec![]);
    assert!(preferred > initial + 150., "{initial} to {preferred}");
    assert!(frame(&mut app, 120., true, vec![]).abs() < f32::EPSILON);
    assert!(frame(&mut app, 235., false, vec![]) <= 236.);
    assert!((frame(&mut app, 800., false, vec![]) - preferred).abs() < 1.);
    app.remote.ssh.large = true;
    assert!(frame(&mut app, 800., false, vec![]) > 790.);
    app.remote.ssh.large = false;
    assert!((frame(&mut app, 800., false, vec![]) - preferred).abs() < 1.);
}

#[test]
fn shell_ui_hides_password_and_supports_both_themes() {
    use crate::test_harness::{Harness, SCREEN, find_text};
    let harness = Harness::new();
    let ctx = &harness.ctx;
    for theme in [egui::Theme::Light, egui::Theme::Dark] {
        ctx.set_theme(theme);
        let mut app = RustdownApp::default();
        let (shell, _rx) = fake_slot(1);
        app.remote.ssh.tabs.push(shell);
        app.remote.ssh.activate(1);
        let mut paint = || {
            ctx.run(
                egui::RawInput {
                    screen_rect: Some(SCREEN),
                    ..Default::default()
                },
                |ctx| app.show_ssh(ctx),
            )
        };
        let _ = paint();
        let out = paint();
        assert!(find_text(&out, "test@host1.example.org:22").is_some());
        app.remote.new_ssh();
        if let Some(a) = &mut app.remote.draft {
            a.secret = "do-not-paint".into();
        }
        let mut dialog = || {
            ctx.run(
                egui::RawInput {
                    screen_rect: Some(SCREEN),
                    ..Default::default()
                },
                |ctx| app.remote_dialogs(ctx),
            )
        };
        let _ = dialog();
        let out = dialog();
        assert!(find_text(&out, "SSH").is_some());
        assert!(find_text(&out, "do-not-paint").is_none());
    }
}

#[test]
fn keyboard_and_shortcuts_apply_only_to_the_focused_shell() {
    use egui::{Event, Key, Modifiers};
    let ctx = egui::Context::default();
    let mut app = RustdownApp::default();
    let (first, rx1) = fake_slot(1);
    let (second, rx2) = fake_slot(2);
    app.remote.ssh.tabs = vec![first, second];
    app.remote.ssh.activate(2);
    let key = |key, modifiers| Event::Key {
        key,
        modifiers,
        physical_key: None,
        pressed: true,
        repeat: false,
    };
    let mut send = |events| {
        let _ = ctx.run(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ctx| {
                ctx.memory_mut(|m| m.request_focus(crate::terminal::terminal_id()));
                assert!(app.terminal_keys(ctx));
            },
        );
    };
    send(vec![
        Event::Text("ş".into()),
        key(Key::Tab, Modifiers::NONE),
        key(Key::ArrowUp, Modifiers::NONE),
        Event::Copy,
    ]);
    assert!(matches!(rx2.try_recv(), Ok(Request::Input(data)) if data=="ş\t\x1b[A\x03".as_bytes()));
    send(vec![key(Key::J, Modifiers::COMMAND.plus(Modifiers::SHIFT))]);
    assert!(!app.remote.ssh.visible());
    assert!(rx2.try_recv().is_err() && rx1.try_recv().is_err());
}
