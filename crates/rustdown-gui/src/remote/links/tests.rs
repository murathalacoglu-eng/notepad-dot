use super::*;
use crate::remote::{Result, desktop::Places, err};
use std::{fs, time::Duration};

fn account() -> Account {
    Account {
        name: "Demo".into(),
        host: "demo.invalid".into(),
        user: "test-user".into(),
        secret: "test-secret".into(),
        protocol: Protocol::Ftp,
        ..Account::new()
    }
}
fn app_link(local: &Path) -> (RustdownApp, Link) {
    let mut app = RustdownApp::default();
    let a = account();
    let l = Offer::new(local, &a, "/www/demo").link;
    app.remote.accounts.push(a);
    app.remote.desktop.places.links.push(l.clone());
    (app, l)
}
#[test]
fn only_successful_opt_in_persists_and_endpoints_cannot_drift() -> Result<()> {
    let folder = tempfile::tempdir().map_err(err)?;
    let (mut app, l) = app_link(folder.path());
    let remote = &mut app.remote;
    let a = remote.accounts[0].clone();
    remote.desktop.places.links.clear();
    let mut p = Progress::default();
    p.offer = Some(Offer::new(folder.path(), &a, &l.target));
    let job = Job {
        account: a.id.clone(),
        path: l.target.clone(),
        action: Action::Upload(l.local.clone()),
    };
    let offer = p.offer.as_ref().ok_or("offer")?;
    offer.folder.store(true, Ordering::Release);
    remote.link_result(&job, &p, &Ok(Outcome::Done));
    assert!(remote.desktop.places.links.is_empty());
    offer.enabled.store(true, Ordering::Release);
    remote.link_result(&job, &p, &Err("cancel".into()));
    assert!(remote.desktop.places.links.is_empty());
    remote.link_result(&job, &p, &Ok(Outcome::Done));
    assert_eq!(remote.desktop.places.links.len(), 1);
    let config = toml::to_string(&remote.locations()).map_err(err)?;
    assert!(!config.contains("test-secret") && !config.contains("test-user"));
    let restored: Places = toml::from_str(&config).map_err(err)?;
    assert_eq!(restored.links, remote.desktop.places.links);
    assert!(!remote.can_pair(&l.local.join("css"), &a, "/other"));
    assert!(!remote.can_pair(&l.local.with_file_name("other"), &a, "/www/demo/child"));
    assert!(l.allowed(&a));
    let mut edited = a;
    edited.port = 8080;
    assert!(!l.allowed(&edited));
    assert_eq!(
        l.destination(&l.local.join("css/şekil.css")).as_deref(),
        Some("/www/demo/css/şekil.css")
    );
    for bad in [
        "../bad",
        "a/.env.local",
        ".git/config",
        "id_rsa",
        "x.pem",
        "a.tmp",
        "node_modules/example",
        "cache.npvault",
    ] {
        assert!(l.destination(&l.local.join(bad)).is_none(), "{bad}");
    }
    Ok(())
}
#[test]
fn click_navigates_and_unlink_cancels_only_its_own_uploads() -> Result<()> {
    let dir = tempfile::tempdir().map_err(err)?;
    let (mut app, l) = app_link(dir.path());
    let child = l.local.join("css");
    app.link_command(Command::Follow(l.local.clone()));
    assert_eq!(app.remote.queue.front().ok_or("root")?.path, l.target);
    app.link_command(Command::Follow(child.clone()));
    app.link_command(Command::Follow(child.clone()));
    assert_eq!(app.remote.active.as_ref(), Some(&l.account));
    assert_eq!(app.remote.queue.len(), 1);
    let browse = app.remote.queue.front().ok_or("browse")?;
    assert_eq!(browse.path, "/www/demo/css");
    assert!(matches!(browse.action, Action::List));
    app.link_command(Command::Send(l.id.clone(), child.join("index.css")));
    let job = app.remote.queue.back().ok_or("send")?.clone();
    assert_eq!(app.remote.endpoints(&job).1, "/www/demo/css/index.css");
    assert!(app.remote.allow_linked_job(&job));
    app.remote.send_linked(&l, vec![child], true);
    app.link_command(Command::Pause(l.id.clone(), true));
    assert_eq!(app.remote.queue.len(), 2);
    app.link_command(Command::Pause(l.id.clone(), false));
    app.link_command(Command::Remove(l.id.clone()));
    assert!(app.remote.desktop.places.links.is_empty());
    assert_eq!(app.remote.queue.len(), 1);
    assert!(!app.remote.allow_linked_job(&job));
    assert!(dir.path().exists());
    Ok(())
}
#[test]
fn real_watcher_coalesces_saves_and_ignores_secrets_and_deletes() -> Result<()> {
    let dir = tempfile::tempdir().map_err(err)?;
    let (mut app, l) = app_link(dir.path());
    let css = l.local.join("css");
    fs::create_dir(&css).map_err(err)?;
    let file = css.join("renk.css");
    let removed = css.join("gone");
    fs::write(&removed, b"old").map_err(err)?;
    let ctx = egui::Context::default();
    app.process_links(&ctx);
    let watcher = app.remote.links.watchers.get(&l.id).ok_or("watcher")?;
    assert!(
        watcher
            .rx
            .recv_timeout(Duration::from_secs(6))
            .map_err(err)??
            .is_empty()
    );
    fs::remove_file(removed).map_err(err)?;
    fs::write(css.join(".env"), b"excluded").map_err(err)?;
    let tmp = css.join("edit.tmp");
    fs::write(&tmp, b"body{}").map_err(err)?;
    fs::rename(&tmp, &file).map_err(err)?;
    for n in 0..6 {
        fs::write(&file, n.to_string()).map_err(err)?;
    }
    for _ in 0..100 {
        std::thread::sleep(Duration::from_millis(60));
        app.process_links(&ctx);
        if !app.remote.queue.is_empty() {
            break;
        }
    }
    let j = app.remote.queue.front().ok_or("no automatic upload")?;
    let Action::Linked(b) = &j.action else {
        return Err("wrong action".into());
    };
    assert!(b.automatic);
    assert_eq!(b.paths, [file]);
    assert_eq!(b.endpoints().1, "/www/demo/css/renk.css");
    app.remote.disconnect(&l.account);
    assert!(app.remote.queue.is_empty() && app.remote.links.watchers.is_empty());
    Ok(())
}

pub(in crate::remote) fn exercise(
    client: &mut server::Server,
    a: &Account,
    root: &str,
    p: &Progress,
) -> Result<()> {
    let dir = tempfile::tempdir().map_err(err)?;
    let dest = join(root, "sync");
    let link = Offer::new(dir.path(), a, &dest).link;
    let css = dir.path().join("css");
    fs::create_dir(&css).map_err(err)?;
    let file = css.join("renk.css");
    fs::write(&file, b"one").map_err(err)?;
    fs::write(dir.path().join(".env"), b"private").map_err(err)?;
    client.mkdir(&dest)?;
    *p.conflicts.policy.lock().map_err(err)? = Some(server::Decision::Different);
    let send = |client: &mut server::Server, automatic: bool| {
        client.upload_linked(
            a,
            &Delivery {
                link: link.clone(),
                paths: vec![if automatic {
                    file.clone()
                } else {
                    dir.path().to_path_buf()
                }],
                automatic,
            },
            p,
        )
    };
    send(client, true)?;
    let remote = join(&dest, "css/renk.css");
    fs::write(&file, b"two").map_err(err)?;
    send(client, true)?;
    let mut bytes = vec![];
    client.download(&remote, &mut bytes, p)?;
    assert_eq!(bytes, b"two");
    fs::write(&file, b"three").map_err(err)?;
    send(client, false)?;
    assert_eq!(client.list(&dest)?.len(), 1);
    fs::remove_file(&file).map_err(err)?;
    send(client, true)?;
    bytes.clear();
    client.download(&remote, &mut bytes, p)?;
    assert_eq!(bytes, b"three");
    client.remove(&remote, false)?;
    client.remove(&join(&dest, "css"), true)?;
    *p.conflicts.policy.lock().map_err(err)? = None;
    client.remove(&dest, true)
}

#[test]
fn choose_upload_mode_for_new_folders_and_overwrites() -> Result<()> {
    let folder = tempfile::tempdir().map_err(err)?;
    let account = account();
    for (folder_setup, width) in [(true, 960.), (false, 960.), (true, 454.), (false, 454.)] {
        let ctx = crate::test_harness::Harness::new().ctx;
        let mut progress = Progress::default();
        progress.offer = Some(Offer::new(folder.path(), &account, "/www/demo"));
        let offer = progress.offer.as_ref().ok_or("offer")?;
        offer.folder.store(true, Ordering::Release);
        progress.conflicts.bulk.store(true, Ordering::Release);
        let (reply, answer) = std::sync::mpsc::channel();
        *progress.conflicts.pending.lock().map_err(err)? = Some(server::conflict::Prompt {
            source: "style.css".into(),
            target: "/www/demo/style.css".into(),
            advanced: false,
            folder_setup,
            times: (None, None),
            sizes: (None, None),
            reply,
        });
        let frame = |events| {
            let mut input = crate::diagnostics::diagnostics_raw_input();
            input.screen_rect = Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(width, 720.),
            ));
            input.events = events;
            ctx.run(input, |ctx| {
                crate::remote::ui::conflict_sheet(ctx, &progress, Some(&account));
            })
        };
        for _ in 0..3 {
            let _ = frame(vec![]);
        }
        let output = frame(vec![]);
        let find = |text| crate::test_harness::find_text(&output, text).ok_or("choice missing");
        let link = find(tr!("Link local folder", "Yerel klasörle eşleştir"))?;
        let once = find(tr!("Upload once", "Bir kez yükle"))?;
        assert!(!link.intersects(once) && link.max.x < width);
        if width > 600. {
            assert!((link.top() - once.top()).abs() < 3.);
        } else {
            assert!(link.top() > once.bottom());
        }
        let click = |pos| {
            let _ = frame(vec![egui::Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                let _ = frame(vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                }]);
            }
            frame(vec![])
        };
        assert!(!offer.enabled());
        let selected = click(link.center());
        assert!(offer.enabled());
        if folder_setup {
            assert!(
                crate::test_harness::find_text(
                    &selected,
                    tr!("Upload and link", "Yükle ve eşleştir")
                )
                .is_some()
            );
        }
        let _ = click(once.center());
        assert!(!offer.enabled());
        let _ = click(
            find(tr!(
                "Upload automatically on save",
                "Her kayıtta otomatik yükle"
            ))?
            .center(),
        );
        assert!(offer.enabled());
        assert!(answer.try_recv().is_err());
        if width > 600. && !folder_setup {
            let replace = find(server::Decision::Replace.label(true))?;
            assert!(replace.bottom() < 720.);
            let _ = click(replace.center());
            assert_eq!(
                answer.try_recv().map_err(err)?,
                (server::Decision::Replace, true)
            );
            assert!(offer.enabled());
        }
    }
    Ok(())
}
