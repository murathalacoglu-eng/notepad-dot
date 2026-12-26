use super::*;
use crate::test_harness::{Harness, find_text};
use model::{Kind, ServiceState, State};
use std::error::Error;
use store::{commit, history, load, save_org};
type TestResult = std::result::Result<(), Box<dyn Error>>;

fn org(name: &str) -> Organization {
    Organization {
        name: name.into(),
        blocks: "192.168.1.0/24, 10.12.0.0/16".into(),
        ..Organization::default()
    }
}

fn memory() -> Result<rusqlite::Connection> {
    store::connect(std::path::Path::new(":memory:"))
}

fn preview(inv: &Inventory, rows: &str, stamp: &str) -> Result<report::Preview> {
    report::parse(rows.as_bytes(), inv, stamp, &AtomicBool::new(false))
}

const FIRST: &str = "ip,mac,name,kind,status,protocol,port,service,result
192.168.1.7,02-00-00-00-00-AA,İŞ BİRİMİ,desktop,online,TCP,443,HTTPS,açık
192.168.1.7,,,,,UDP,443,QUIC,yanıtsız
192.168.1.12,,Yazıcı,printer,online,,,,";

#[test]
fn persistence_and_tenant_boundaries() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("network.sqlite3");
    let mut db = store::connect(&path)?;
    let stop = AtomicBool::new(false);
    let a = save_org(&mut db, org("Şeker-İş"))?;
    let a = commit(
        &mut db,
        preview(&a, FIRST, "first")?.finish(false, false),
        &stop,
    )?;
    let b = save_org(&mut db, org("Otel"))?;
    assert!(b.devices.is_empty());
    assert!(load(&db, -1).is_err());
    let b = commit(
        &mut db,
        preview(&b, FIRST, "second")?.finish(false, false),
        &stop,
    )?;
    assert_ne!(a.devices[0].id, b.devices[0].id);
    assert!(history(&db, b.org.id, a.devices[0].id)?.is_empty());
    let mut wrong = preview(&b, FIRST, "third")?.finish(false, false);
    wrong.changes[0].device.id = a.devices[0].id;
    assert!(commit(&mut db, wrong, &stop).is_err());
    drop(db);
    let db = store::connect(&path)?;
    let latest = load(&db, 0)?;
    assert_eq!(latest.org.id, b.org.id);
    assert_eq!(latest.devices[0].first, "second");
    assert_eq!(load(&db, a.org.id)?.devices[0].first, "first");
    Ok(())
}

#[test]
fn mac_move_service_history_and_partial_reports() -> TestResult {
    let mut db = memory()?;
    let stop = AtomicBool::new(false);
    let inv = save_org(&mut db, org("Test"))?;
    let mut initial = preview(&inv, FIRST, "first")?.finish(false, false);
    let d = &mut initial.changes[0].device;
    d.notes = "not 🖥".into();
    d.tags = "Muhasebe".into();
    d.kind = Kind::Laptop;
    let inv = commit(&mut db, initial, &stop)?;
    let first = &inv.devices[0];
    assert_eq!(first.open, 1);
    assert_eq!(first.services[1].state, ServiceState::Unknown);
    let report = "ip,mac,kind,protocol,port,result,status\n10.12.0.9,0200000000AA,server,tcp,443,kapalı,çevrimiçi";
    let p = preview(&inv, report, "second")?;
    assert_eq!((p.added, p.moved, p.missing.len()), (0, 1, 1));
    let inv = commit(&mut db, p.finish(false, false), &stop)?;
    let d = &inv.devices[0];
    assert_eq!(first.id, d.id);
    assert_eq!(d.notes, "not 🖥");
    assert_eq!(d.tags, "Muhasebe");
    assert_eq!(d.kind, Kind::Laptop);
    assert_eq!(d.first, "first");
    assert_eq!(d.seen, "second");
    assert_eq!(d.open, 0);
    assert_eq!(d.services.len(), 2);
    assert_eq!(inv.devices[1].state, State::Online);
    let events = history(&db, inv.org.id, d.id)?;
    assert!(
        events
            .iter()
            .any(|(_, e)| e.contains("192.168.1.7 → 10.12.0.9"))
    );
    assert!(events.iter().any(|(_, e)| e.contains("Açık → Kapalı")));
    let full = preview(&inv, report, "third")?.finish(false, true);
    let inv = commit(&mut db, full, &stop)?;
    assert_eq!(inv.devices[1].state, State::Offline);
    assert_eq!(inv.devices[1].seen, "first");
    Ok(())
}

#[test]
fn transactional_conflicts_cancellation_and_only_new() -> TestResult {
    let mut db = memory()?;
    let stop = AtomicBool::new(false);
    let inv = save_org(&mut db, org("Test"))?;
    let inv = commit(
        &mut db,
        preview(&inv, FIRST, "first")?.finish(false, false),
        &stop,
    )?;
    let csv = "ip,name\n192.168.1.7,Changed\n192.168.1.20,New";
    let mut duplicate = preview(&inv, csv, "second")?.finish(false, false);
    duplicate.changes[1].device.ip = "192.168.1.12".into();
    assert!(commit(&mut db, duplicate, &stop).is_err());
    let cancel = preview(&inv, csv, "second")?.finish(false, false);
    assert!(commit(&mut db, cancel, &AtomicBool::new(true)).is_err());
    assert_eq!(load(&db, 0)?.devices[0].name, "İŞ BİRİMİ");
    let stale = preview(&inv, csv, "second")?.finish(false, false);
    let inv = commit(
        &mut db,
        preview(&inv, csv, "second")?.finish(true, true),
        &stop,
    )?;
    assert!(commit(&mut db, stale, &stop).is_err());
    assert_eq!(inv.devices.len(), 3);
    assert_eq!(inv.devices[0].name, "İŞ BİRİMİ");
    assert_eq!(inv.devices[1].state, State::Online);
    let mut edit = inv.org;
    edit.blocks = "10.0.0.0/8".into();
    assert!(save_org(&mut db, edit).is_err());
    Ok(())
}

#[test]
fn private_scope_and_invalid_input() -> TestResult {
    let mut db = memory()?;
    let inv = save_org(&mut db, org("İş"))?;
    assert!(save_org(&mut db, org("iş")).is_err());
    for text in [
        "10.1.1.0/8",
        "0.0.0.0/0",
        "192.168.0.0/15",
        "172.16.0.0/11",
        "10.1.0.0/33",
    ] {
        let mut o = org("Invalid");
        o.blocks = text.into();
        assert!(o.validate().is_err());
    }
    for text in [
        "ip\n192.168.1.0",
        "ip\n192.168.1.255",
        "ip\n1.2.3.4",
        "ip\n10.12.0.4 & test",
        "ip,mac\n10.12.0.1,FF:FF:FF:FF:FF:FF",
        "ip,protocol,port\n10.12.0.1,tcp,65536",
        "ip\n10.12.0.1\n10.12.0.1",
    ] {
        assert!(preview(&inv, text, "now").is_err(), "{text}");
    }
    let inv = commit(
        &mut db,
        preview(&inv, FIRST, "first")?.finish(false, false),
        &AtomicBool::new(false),
    )?;
    assert!(preview(&inv, "ip,mac\n192.168.1.7,0200000000FF", "second").is_err());
    Ok(())
}

#[test]
fn searches_turkish_and_compact_mac_without_hidden_selection() -> TestResult {
    let mut db = memory()?;
    let inv = save_org(&mut db, org("Test"))?;
    let observed = store::now(&db)?;
    let mut center = Center {
        inventory: commit(
            &mut db,
            preview(&inv, FIRST, &observed)?.finish(false, false),
            &AtomicBool::new(false),
        )?,
        ..Center::default()
    };
    center.recount();
    assert_eq!(&center.counts[..6], &[2, 2, 0, 0, 2, 1]);
    center.selected.insert(center.inventory.devices[1].id);
    for text in [
        "iş birimi",
        "02-00-00-00-00-aa",
        "0200000000aa",
        "192.168.1.7",
    ] {
        center.query = text.into();
        center.refresh();
        assert_eq!(center.visible, vec![0]);
        assert!(center.selected.is_empty());
    }
    Ok(())
}

#[test]
fn singleton_tab_and_virtualized_large_table() -> TestResult {
    let mut app = RustdownApp::default();
    let initial = app.tabs.len();
    app.open_network();
    app.open_network();
    assert_eq!(app.tabs.len(), initial + 1);
    assert!(!app.tab().text_editor());
    app.network.ready = true;
    let mut o = org("Test Org");
    o.id = 1;
    app.network.inventory.org = o;
    for i in 0..10_000 {
        let mut device = Device {
            id: i + 1,
            ip: format!("10.12.{}.{}", i / 250, i % 250 + 1),
            name: format!("Device-{i}"),
            ..Device::default()
        };
        device.index();
        app.network.inventory.devices.push(device);
    }
    app.network.refresh();
    app.network.recount();
    let h = Harness::new();
    let mut frame = || {
        h.ctx.run(
            egui::RawInput {
                screen_rect: Some(crate::test_harness::SCREEN),
                ..Default::default()
            },
            |ctx| {
                app.show_status_bar(ctx);
                app.network_frame(ctx);
            },
        )
    };
    let _ = frame();
    let output = frame();
    let first = find_text(&output, "Device-0").ok_or("missing first row")?;
    let second = find_text(&output, "Device-1").ok_or("missing second row")?;
    let ip = find_text(&output, "10.12.0.1").ok_or("missing device address")?;
    let heading = find_text(&output, "IP").ok_or("missing IP heading")?;
    assert!(find_text(&output, "Hostname ↑").is_some());
    for hidden in ["Durum", "Üretici", "İşletim sistemi", "Tür"] {
        assert!(find_text(&output, hidden).is_none(), "{hidden}");
    }
    assert!(find_text(&output, "Bağlantı testi").is_some());
    assert!(find_text(&output, "Uyandır").is_none());
    assert!(find_text(&output, "Ping").is_some());
    assert!(find_text(&output, "•••").is_some());
    assert!((ip.left() - heading.left()).abs() < 3.);
    assert!(ip.left() - first.left() > 140.);
    assert!(second.top() > first.bottom());
    assert!(find_text(&output, "Device-9999").is_none());
    assert!(find_text(&output, "AĞ").is_some());
    assert!(app.network.task.is_none());
    Ok(())
}

#[test]
fn device_save_fits_above_the_status_bar() -> TestResult {
    let mut app = RustdownApp::default();
    app.open_network();
    app.network.ready = true;
    app.network.inventory.org = org("Test");
    app.network.inventory.org.id = 1;
    app.network.page = Page::Edit(Box::default());
    let h = Harness::new();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(960., 660.));
    for _ in 0..2 {
        let out = h.ctx.run(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ctx| {
                app.show_title_bar(ctx);
                app.show_menu_bar(ctx);
                app.show_status_bar(ctx);
                app.show_explorer_panel(ctx);
                app.network_frame(ctx);
            },
        );
        let save = find_text(&out, "Cihazı kaydet").ok_or("missing save action")?;
        assert!(save.bottom() + 44. < screen.bottom(), "{save:?}");
    }
    Ok(())
}

#[test]
fn supplied_example_and_all_detail_views() -> TestResult {
    let mut db = memory()?;
    let inv = save_org(&mut db, org("Örnek"))?;
    let csv = include_str!("../../../../docs/ag-envanter-ornegi.csv");
    let p = preview(&inv, csv, "now")?;
    assert_eq!((p.added, p.services), (3, 2));
    let inv = commit(&mut db, p.finish(false, false), &AtomicBool::new(false))?;
    let h = Harness::new();
    let mut panel = Center {
        ready: true,
        inventory: inv,
        ..Center::default()
    };
    for (tab, label) in [
        "İlk kayıt",
        "IP geçmişi",
        "İçe aktarılan sonuçlar · aktarım zamanı",
        "now  ·  Örnek olay",
        "Etiketler",
    ]
    .iter()
    .enumerate()
    {
        panel.page = Page::Details(2, vec![("now".into(), "Örnek olay".into())], tab);
        let output = h.ctx.run(
            egui::RawInput {
                screen_rect: Some(crate::test_harness::SCREEN),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| panel.draw(ui));
            },
        );
        assert!(find_text(&output, label).is_some(), "{label}");
    }
    Ok(())
}
#[test]
fn row_menu_keeps_wake_visible_without_bulk_opt_in() -> TestResult {
    let mut center = Center {
        ready: true,
        ..Default::default()
    };
    center.inventory.org = org("BT");
    center.inventory.org.id = 1;
    center.inventory.devices.push(Device {
        id: 1,
        name: "Ofis".into(),
        ip: "192.168.1.5".into(),
        mac: "02:00:00:00:00:01".into(),
        ..Default::default()
    });
    center.refresh();
    center.recount();
    let h = Harness::new();
    let mut render = |events| {
        h.ctx.run(
            egui::RawInput {
                events,
                screen_rect: Some(crate::test_harness::SCREEN),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| center.draw(ui));
            },
        )
    };
    let _ = render(Vec::new());
    let pos = find_text(&render(Vec::new()), "•••")
        .ok_or("no menu")?
        .center();
    for pressed in [true, false] {
        let _ = render(vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            },
        ]);
    }
    let out = render(Vec::new());
    for action in [
        "Düzenle",
        "Sürekli ping",
        "Uyandır",
        "Ağ klasörü",
        "Uzak masaüstü",
        "VNC",
        "SSH",
        "Bağlantı testi",
    ] {
        assert!(find_text(&out, action).is_some(), "{action}");
    }
    let pos = find_text(&out, "VNC").ok_or("VNC action")?.center();
    for pressed in [true, false] {
        let _ = render(vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            },
        ]);
    }
    assert_eq!(
        center.connections.pop_front(),
        Some((
            Connection::Desktop(crate::remote::work::Kind::Vnc),
            "192.168.1.5".into()
        ))
    );
    assert!(center.task.is_none());
    Ok(())
}

#[test]
fn desktop_actions_use_the_internal_sign_in_before_connecting() {
    use crate::remote::work::Kind as Desktop;
    for kind in [
        Connection::Desktop(Desktop::Rdp),
        Connection::Desktop(Desktop::Vnc),
        Connection::Ssh,
    ] {
        let mut app = RustdownApp::default();
        app.open_network();
        app.network.ready = true;
        let h = Harness::new();
        app.network
            .connections
            .push_back((kind, "192.0.2.5".into()));
        let _ = h
            .ctx
            .run(egui::RawInput::default(), |ctx| app.network_frame(ctx));
        if kind == Connection::Ssh {
            assert!(app.remote.dialog_open(), "{}", app.network.notice);
        } else {
            assert!(app.remote.work.modal(), "{}", app.network.notice);
        }
        assert!(app.network.connections.is_empty());
        assert!(app.network.task.is_none());
    }
}

#[test]
fn device_ports_view_and_ssh_shortcut_use_the_selected_host() -> TestResult {
    let mut panel = Center {
        ready: true,
        ..Center::default()
    };
    panel.inventory.org = org("Ofis");
    let ip = "192.168.1.44";
    panel.inventory.devices.push(Device {
        id: 1,
        ip: ip.into(),
        listeners: Some(model::Listeners {
            stamp: "2026-12-25 10:30".into(),
            ip: ip.into(),
            host: "desk.example".into(),
            tcp: vec![22, 443],
            udp: vec![53],
        }),
        ..Device::default()
    });
    panel.page = Page::Details(0, vec![], 2);
    let h = Harness::new();
    let mut render = |events| {
        h.ctx.run(
            egui::RawInput {
                events,
                screen_rect: Some(crate::test_harness::SCREEN),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| panel.draw(ui));
            },
        )
    };
    let _ = render(Vec::new());
    let out = render(Vec::new());
    for label in [
        "TCP bağlantı testi",
        "SSH  ·  22",
        "22/TCP",
        "443/TCP",
        "53/UDP",
    ] {
        assert!(find_text(&out, label).is_some(), "{label}");
    }
    assert!(find_text(&out, "CSV raporu al").is_none());
    let pos = find_text(&out, "SSH")
        .ok_or("missing SSH shortcut")?
        .center();
    for pressed in [true, false] {
        let _ = render(vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            },
        ]);
    }
    assert_eq!(
        panel.connections.pop_front(),
        Some((Connection::Ssh, ip.into()))
    );
    Ok(())
}

#[test]
fn range_recall_deduplicates_and_respects_organization() -> TestResult {
    let mut db = memory()?;
    let mut a = org("A");
    for i in 1..=10 {
        a.remember(&format!("10.12.{i}.0/24"))?;
    }
    a.remember("10.12.9.0-10.12.9.255")?;
    assert_eq!(a.recent_ranges.len(), 8);
    assert_eq!(a.recent_ranges[0], "10.12.9.0-10.12.9.255");
    assert_eq!(a.recent_ranges[1], "10.12.10.0/24");
    assert!(a.remember("10.42.0.0/24").is_err());
    let a = save_org(&mut db, a)?;
    let b = save_org(&mut db, org("B"))?;
    let mut center = Center::default();
    center.loaded(load(&db, a.org.id)?, String::new());
    assert_eq!(center.interval_text, a.org.recent_ranges[0]);
    assert!(center.interval.is_none());
    center.loaded(b, String::new());
    assert!(center.interval_text.is_empty());
    let mut edited = a.org;
    edited.blocks = "192.168.1.0/24".into();
    edited.idle_minutes = 15;
    edited.profile = "old".into();
    let edited = save_org(&mut db, edited)?.org;
    assert!(edited.last_range.is_empty() && edited.recent_ranges.is_empty());
    assert_eq!(edited.idle_minutes, 0);
    Ok(())
}

#[test]
fn suggestions_never_override_manual_or_contradictory_evidence() {
    let mut d = Device {
        hostname: "KAMERA-07".into(),
        ..Device::default()
    };
    d.index();
    assert_eq!(d.category(), Kind::Camera);
    assert_eq!(d.kind, Kind::Other);
    d.printer = "Printer".into();
    d.index();
    assert_eq!(d.category(), Kind::Other);
    d.kind = Kind::Server;
    d.index();
    assert_eq!(d.category(), Kind::Server);
    let service = |port| model::Service {
        port,
        state: ServiceState::Open,
        ..Default::default()
    };
    let mut d = Device {
        services: vec![service(554), service(443)],
        ..Device::default()
    };
    d.index();
    assert_eq!(d.category(), Kind::Other);
    d.services.push(service(37777));
    d.index();
    assert_eq!(d.category(), Kind::Camera);
    d.services = vec![service(9100)];
    d.index();
    assert_eq!(d.category(), Kind::Printer);
    assert!(d.search.contains("yazici"));
    d.mac_review = "02:00:00:00:00:01".into();
    d.index();
    assert_eq!(d.category(), Kind::Other);
}

#[test]
fn org_events_are_scoped_and_keep_device_links() -> TestResult {
    let mut db = memory()?;
    let inv = save_org(&mut db, org("Ofis"))?;
    let inv = commit(
        &mut db,
        preview(&inv, FIRST, "2026-01-01 00:00:00")?.finish(false, false),
        &AtomicBool::new(false),
    )?;
    let ids = inv
        .devices
        .iter()
        .enumerate()
        .map(|(i, d)| (d.id, i))
        .collect();
    let b = save_org(&mut db, org("Misafir"))?;
    assert!(insight::activity(&db, b.org.id, &ids)?.is_empty());
    assert!(!insight::activity(&db, inv.org.id, &ids)?.is_empty());
    assert!(inv.devices[0].stale);
    Ok(())
}

#[test]
fn expired_observations_update_filters_and_selection_without_reload() -> TestResult {
    let mut db = memory()?;
    let inv = save_org(&mut db, org("Test"))?;
    let stamp = store::now(&db)?;
    let inv = commit(
        &mut db,
        preview(&inv, FIRST, &stamp)?.finish(false, false),
        &AtomicBool::new(false),
    )?;
    let mut center = Center::default();
    center.loaded(inv, String::new());
    let expires = center.next_expiry.ok_or("missing expiry")?;
    center.filter = 1;
    center.refresh();
    center.selected.insert(center.inventory.devices[0].id);
    let ctx = egui::Context::default();
    center.expire_observations(&ctx, expires - 1);
    assert_eq!(center.visible.len(), 2);
    center.expire_observations(&ctx, expires);
    assert!(center.next_expiry.is_none());
    assert!(center.visible.is_empty() && center.selected.is_empty());
    assert_eq!(center.counts[1], 0);
    assert_eq!(center.counts[3], 2);
    assert_eq!(center.counts[14], 2);
    assert_eq!(center.inventory.devices[0].state, State::Online);
    assert_eq!(center.inventory.devices[0].status(), State::Review);
    Ok(())
}

#[test]
fn collapsed_row_matches_group_status_and_keeps_other_addresses() {
    let mut center = Center::default();
    let mac = "02:00:00:00:00:44";
    for (id, hostname, state) in [(1, "AAA", State::Offline), (2, "BBB", State::Online)] {
        center.inventory.devices.push(Device {
            id,
            hostname: hostname.into(),
            state,
            mac: mac.into(),
            ..Default::default()
        });
    }
    center.recount();
    center.refresh();
    assert_eq!(center.counts[0..4], [1, 1, 0, 0]);
    assert_eq!(center.visible, vec![1]);
    center.expanded.insert(mac.into());
    center.refresh();
    assert_eq!(center.visible, vec![1, 0]);
}

#[test]
fn port_counts_merge_protocols_and_use_the_latest_observation_per_endpoint() {
    let row = |port, udp, state, date: &str| model::Service {
        port,
        udp,
        state,
        date: date.into(),
        ..Default::default()
    };
    let mut d = Device {
        services: vec![
            row(53, true, ServiceState::Open, "2026-01-01"),
            row(53, false, ServiceState::Open, "2026-01-01"),
            row(443, false, ServiceState::Open, "2026-01-03"),
            row(22, false, ServiceState::Open, "2026-01-02"),
        ],
        checks: vec![
            row(53, false, ServiceState::Closed, "2026-01-02"),
            row(443, false, ServiceState::Closed, "2026-01-01"),
            row(22, false, ServiceState::Unknown, "2026-01-02"),
        ],
        ..Default::default()
    };
    d.index();
    assert_eq!(d.active_ports, vec![(53, true), (443, false)]);
    assert_eq!(d.port_count(), 2);
    let matched = ports::saved_matches(&d);
    assert_eq!(matched[&(22, false)].state, ServiceState::Unknown);
    assert_eq!(matched[&(53, false)].state, ServiceState::Closed);
    assert_eq!(matched[&(53, true)].state, ServiceState::Open);
    assert_eq!(matched[&(443, false)].state, ServiceState::Open);
}
