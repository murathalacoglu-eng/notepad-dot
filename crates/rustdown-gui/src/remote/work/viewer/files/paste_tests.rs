use super::{
    Done, Entry, Job, Link, Progress,
    home::Home,
    paste::{Paste, Source},
};
use std::{fs, sync::mpsc};
use vnc::X11Event;
type Test = Result<(), Box<dyn std::error::Error>>;
fn item(name: &str, dir: bool) -> Entry {
    Entry {
        name: name.into(),
        dir,
        size: 3,
        modified: 0,
        hidden: false,
    }
}
fn listing(rows: &[Entry]) -> Vec<u8> {
    let mut b = (rows.len() as u32).to_be_bytes().to_vec();
    for e in rows {
        b.extend(e.size.to_be_bytes());
        b.extend(e.modified.to_be_bytes());
        b.extend([0, u8::from(e.dir)]);
        b.extend((e.name.len() as u32 + 1).to_be_bytes());
        b.extend(e.name.as_bytes());
        b.push(0);
    }
    b
}
fn mock(replies: Vec<(u8, Vec<u8>)>) -> (Link, tokio::sync::mpsc::Receiver<X11Event>) {
    let (tx, events) = tokio::sync::mpsc::channel(64);
    let (sender, rx) = mpsc::channel();
    for reply in replies {
        assert!(sender.send(reply).is_ok());
    }
    (
        Link {
            tx,
            rx,
            failed: false,
        },
        events,
    )
}
fn codes(mut events: tokio::sync::mpsc::Receiver<X11Event>) -> Vec<u8> {
    let mut ops = Vec::new();
    while let Ok(X11Event::FileTransfer(msg)) = events.try_recv() {
        ops.push(msg[3]);
    }
    ops
}
fn job(source: Source, target: &str, right: bool) -> Job {
    Job::Paste(Paste {
        source,
        right,
        target: target.into(),
        cut: true,
        sequence: None,
    })
}
#[test]
fn desktop_or_users_on_first_open() -> Test {
    let users = listing(&[item("Şule", true), item("guest", true)]);
    for (user, expected) in [("", "/C:/Users"), (r"LAB\Şule", "/C:/Users/Şule/Desktop")] {
        let (mut link, _events) = mock(vec![(3, users.clone()), (3, listing(&[]))]);
        let Done::Home(actual, _) = link.run(
            "",
            &Job::Home(Home {
                user: user.into(),
                ..Home::default()
            }),
            &Progress::new(None),
        )?
        else {
            return Err("home".into());
        };
        assert_eq!(actual, expected);
    }
    let (mut link, events) = mock(vec![(3, listing(&[]))]);
    let (path, _) = link.home(&Home {
        pinned: "/D:/Docs".into(),
        ..Home::default()
    })?;
    assert_eq!(path, "/D:/Docs");
    assert_eq!(codes(events), [2]);
    Ok(())
}
#[test]
fn remote_move_is_rename_and_rejects_descendants() {
    let (mut link, events) = mock(vec![(3, listing(&[])), (22, vec![])]);
    for (path, ok) in [("/C:/Data/sub", false), ("/C:/Archive", true)] {
        let source = Source::Remote("/C:".into(), vec![item("data", true)]);
        assert_eq!(
            link.run("", &job(source, path, true), &Progress::new(None))
                .is_ok(),
            ok
        );
    }
    assert_eq!(codes(events), [2, 21]);
}
#[test]
fn move_to_local_only_deletes_verified_remote_file() -> Test {
    for bytes in [b"abc", b"xyz", b"---"] {
        let dir = tempfile::tempdir()?;
        let file = item("çığ.txt", false);
        let mut replies = vec![(13, vec![]), (15, b"abc".to_vec()), (16, vec![])];
        if bytes != b"---" {
            replies.extend([
                (13, vec![]),
                (15, bytes.to_vec()),
                (16, vec![]),
                (3, listing(std::slice::from_ref(&file))),
                (20, vec![]),
            ]);
        }
        let (mut link, events) = mock(replies);
        let source = Source::Remote("/C:/Docs".into(), vec![file]);
        let done = link.run(
            "",
            &job(source, &dir.path().display().to_string(), false),
            &Progress::new(None),
        );
        assert_eq!(done.is_ok(), bytes == b"abc");
        assert_eq!(codes(events).contains(&19), bytes == b"abc");
        assert_eq!(fs::read(dir.path().join("çığ.txt"))?, b"abc");
    }
    Ok(())
}
#[test]
fn move_to_remote_retains_source_on_mismatch() -> Test {
    for bytes in [b"abc", b"xyz"] {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("çığ.txt");
        fs::write(&path, b"abc")?;
        let (mut link, _events) = mock(vec![
            (3, listing(&[])),
            (7, vec![]),
            (9, vec![]),
            (11, vec![]),
            (22, vec![]),
            (13, vec![]),
            (15, bytes.to_vec()),
            (16, vec![]),
        ]);
        let source = Source::Local(vec![path.clone()]);
        assert_eq!(
            link.run("", &job(source, "/C:/Docs", true), &Progress::new(None))
                .is_ok(),
            bytes == b"abc"
        );
        assert_eq!(path.exists(), bytes != b"abc");
    }
    Ok(())
}
#[test]
fn native_local_copy_and_cut() -> Test {
    let root = tempfile::tempdir()?;
    let source = root.path().join("kış.txt");
    fs::write(&source, b"abc")?;
    for cut in [false, true] {
        let dir = tempfile::tempdir_in(root.path())?;
        crate::win_ffi::shell_paste(std::slice::from_ref(&source), dir.path(), cut)?;
        assert_eq!(fs::read(dir.path().join("kış.txt"))?, b"abc");
        assert_eq!(source.exists(), !cut);
    }
    Ok(())
}
