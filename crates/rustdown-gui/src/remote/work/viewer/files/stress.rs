use super::{Entry, Job, Link, Progress, Relaxed};
use sha2::{Digest as _, Sha256};
use std::{fs, io::Read, sync::mpsc};
type Test = Result<(), Box<dyn std::error::Error>>;
#[test]
#[ignore = "writes and reads a disposable 1 GiB file"]
fn gigabyte_stream_and_sha256() -> Test {
    let tmp = tempfile::tempdir()?;
    let (tx, mut events) = tokio::sync::mpsc::channel(2);
    let (reply, rx) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        let mut h = Sha256::new();
        let mut n = 0u32;
        while let Some(vnc::X11Event::FileTransfer(data)) = events.blocking_recv() {
            let msg = match data[3] {
                12 => (13, vec![]),
                14 if n < 8192 => {
                    let mut chunk = vec![(n % 239) as u8; 131_072];
                    chunk[..4].copy_from_slice(&n.to_le_bytes());
                    h.update(&chunk);
                    n += 1;
                    (15, chunk)
                }
                14 => (16, vec![0; 9]),
                _ => break,
            };
            if reply.send(msg).is_err() {
                break;
            }
        }
        h.finalize()
    });
    let mut link = Link {
        tx,
        rx,
        failed: false,
    };
    let p = Progress::new(None);
    let items = vec![Entry {
        name: "büyük.bin".into(),
        size: 1 << 30,
        dir: false,
        modified: 0,
        hidden: false,
    }];
    link.run("/D:", &Job::Download(items, tmp.path().into()), &p)?;
    drop(link);
    let expected = worker.join().map_err(|_| "producer")?;
    let mut file = fs::File::open(tmp.path().join("büyük.bin"))?;
    let mut h = Sha256::new();
    let mut buf = vec![0; 131_072];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    assert_eq!(p.bytes.load(Relaxed), 1 << 30);
    assert_eq!(expected, h.finalize());
    Ok(())
}
#[test]
#[ignore = "creates 2000 disposable local files"]
fn two_thousand_files_merge_preserves_neighbors() -> Test {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path().join("Örnek");
    fs::create_dir(&dir)?;
    fs::write(dir.join("keep"), "original")?;
    let (tx, mut events) = tokio::sync::mpsc::channel(2);
    let (reply, rx) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        let mut count = 0;
        while let Some(vnc::X11Event::FileTransfer(data)) = events.blocking_recv() {
            let msg = match data[3] {
                2 => {
                    let mut listing = 2000u32.to_be_bytes().to_vec();
                    for n in 0..2000 {
                        let name = format!("örnek{n}.txt\0");
                        listing.extend_from_slice(&[0; 18]);
                        listing.extend_from_slice(&(name.len() as u32).to_be_bytes());
                        listing.extend_from_slice(name.as_bytes());
                    }
                    (3, listing)
                }
                12 => (13, vec![]),
                14 => {
                    count += 1;
                    (16, vec![0; 9])
                }
                _ => break,
            };
            if reply.send(msg).is_err() {
                break;
            }
        }
        count
    });
    let mut link = Link {
        tx,
        rx,
        failed: false,
    };
    let items = vec![Entry {
        name: "Örnek".into(),
        size: 0,
        dir: true,
        modified: 0,
        hidden: false,
    }];
    link.run(
        "/C:",
        &Job::Download(items, tmp.path().into()),
        &Progress::new(None),
    )?;
    drop(link);
    assert_eq!(worker.join().map_err(|_| "producer")?, 2000);
    assert_eq!(fs::read_dir(&dir)?.count(), 2001);
    assert_eq!(fs::read_to_string(dir.join("keep"))?, "original");
    Ok(())
}
