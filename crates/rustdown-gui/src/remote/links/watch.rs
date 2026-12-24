//! A bounded stream of settled changes, never a startup scan.
use super::{Arc, AtomicBool, Link, Mode, Ordering, Path, PathBuf, egui, server};
use crate::remote::{Result, err};
use notify::{
    EventKind, RecursiveMode, Watcher as _,
    event::{ModifyKind, RemoveKind, RenameMode},
};
use std::{
    collections::BTreeMap,
    fs,
    sync::mpsc,
    time::{Duration, Instant},
};

const LIMIT: usize = 4096;
const QUIET: Duration = Duration::from_millis(900);
const DELETE_QUIET: Duration = Duration::from_secs(2);
pub(super) struct Change {
    path: PathBuf,
    removed: Option<Instant>,
}
type Changes = Result<Vec<Change>>;
#[derive(Default)]
struct Pending {
    touched: Option<Instant>,
    directory: bool,
    created: bool,
    removed: bool,
}

pub(super) struct Watch {
    stop: Arc<AtomicBool>,
    pub(super) rx: mpsc::Receiver<Changes>,
    pub(super) pending: BTreeMap<PathBuf, Mode>,
    delete_since: Option<Instant>,
}
impl Drop for Watch {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}
fn overflow() -> String {
    tr!(
        "Invalid path or full queue",
        "Geçersiz yol veya kuyruk dolu"
    )
    .into()
}
impl Watch {
    pub(super) fn start(l: &Link, ctx: &egui::Context) -> Self {
        let delete_since = l.mirror_deletes.then(Instant::now);
        let (tx, rx) = mpsc::sync_channel(32);
        let stop = Arc::new(AtomicBool::default());
        let flag = stop.clone();
        let repaint = ctx.clone();
        let link = l.clone();
        let notify = tx.clone();
        if let Err(e) = std::thread::Builder::new()
            .name("linked-folder".into())
            .spawn(move || {
                if let Err(e) = listen(&link, &flag, &notify, &repaint) {
                    let _ = notify.send(Err(e));
                    repaint.request_repaint();
                }
            })
        {
            let _ = tx.send(Err(err(e)));
            ctx.request_repaint();
        }
        Self {
            rx,
            stop,
            pending: BTreeMap::new(),
            delete_since,
        }
    }
    pub(super) fn mirror_deletes(&mut self, on: bool) {
        // Never replay a removal that happened before the latest opt-in.
        self.delete_since = on.then(Instant::now);
        self.pending.retain(|_, mode| *mode != Mode::Delete);
    }
    pub(super) fn take_batch(&mut self) -> (Mode, Vec<PathBuf>) {
        let mode = self
            .pending
            .values()
            .next()
            .copied()
            .unwrap_or(Mode::Upload);
        let paths: Vec<_> = self
            .pending
            .keys()
            .filter(|path| {
                self.pending[*path] == mode
                    && (mode == Mode::Delete
                        || !path
                            .ancestors()
                            .skip(1)
                            .any(|dir| self.pending.get(dir) == Some(&Mode::Upload)))
            })
            .cloned()
            .collect();
        self.pending.retain(|_, op| *op != mode);
        (mode, paths)
    }
    pub(super) fn poll(&mut self) -> Result<()> {
        for batch in self.rx.try_iter() {
            for change in batch? {
                if let Some(when) = change.removed {
                    self.pending.remove(&change.path);
                    if self.delete_since.is_some_and(|start| when >= start) {
                        self.pending.insert(change.path, Mode::Delete);
                    }
                } else {
                    self.pending.insert(change.path, Mode::Upload);
                }
            }
            if self.pending.len() > LIMIT {
                return Err(overflow());
            }
        }
        Ok(())
    }
}
fn listen(
    link: &Link,
    stop: &AtomicBool,
    out: &mpsc::SyncSender<Changes>,
    ctx: &egui::Context,
) -> Result<()> {
    let (tx, rx) = mpsc::sync_channel(LIMIT);
    let full = Arc::new(AtomicBool::default());
    let over = full.clone();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        if tx.try_send((event, Instant::now())).is_err() {
            over.store(true, Ordering::Release);
        }
    })
    .map_err(err)?;
    let meta = fs::symlink_metadata(&link.local).map_err(err)?;
    if !meta.is_dir() || server::batch::linked(&meta) {
        return Err(tr!("Link skipped", "Bağlantı atlandı").into());
    }
    watcher
        .watch(&link.local, RecursiveMode::Recursive)
        .map_err(err)?;
    #[cfg(test)]
    out.send(Ok(vec![])).map_err(err)?;
    let mut changed = BTreeMap::new();
    let mut last_check = Instant::now();
    let mut check_root = Instant::now();
    while !stop.load(Ordering::Acquire) {
        if full.load(Ordering::Acquire) || changed.len() > LIMIT {
            return Err(overflow());
        }
        if check_root.elapsed() >= Duration::from_secs(4) {
            let m = fs::symlink_metadata(&link.local).map_err(err)?;
            if !m.is_dir() || server::batch::linked(&m) {
                return Err(overflow());
            }
            check_root = Instant::now();
        }
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok((Ok(event), when)) => {
                if event.need_rescan() {
                    return Err(overflow());
                }
                let can_be_dir = matches!(
                    event.kind,
                    EventKind::Create(_) | EventKind::Modify(ModifyKind::Name(_))
                );
                if matches!(
                    event.kind,
                    EventKind::Access(_)
                        | EventKind::Remove(RemoveKind::Folder)
                        | EventKind::Modify(ModifyKind::Name(RenameMode::From))
                ) {
                    continue;
                }
                for p in event.paths {
                    if p != link.local && link.destination(&p).is_some() {
                        let v = changed.entry(p).or_insert_with(Pending::default);
                        v.touched = Some(when);
                        v.directory |= can_be_dir;
                        v.created |= matches!(event.kind, EventKind::Create(_));
                        v.removed = matches!(
                            event.kind,
                            EventKind::Remove(RemoveKind::File | RemoveKind::Any)
                        );
                    }
                }
            }
            Ok((Err(e), _)) => return Err(err(e)),
            Err(mpsc::RecvTimeoutError::Disconnected) => return Err(overflow()),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        if changed.is_empty() || last_check.elapsed() < Duration::from_millis(150) {
            continue;
        }
        last_check = Instant::now();
        let mut ready = Vec::new();
        changed.retain(|p, change| {
            let Some(when) = change.touched else {
                return false;
            };
            let delay = if change.removed { DELETE_QUIET } else { QUIET };
            if when.elapsed() < delay {
                return true;
            }
            match fs::symlink_metadata(p) {
                Ok(m)
                    if !server::batch::linked(&m)
                        && (m.is_file() || change.directory && m.is_dir()) =>
                {
                    ready.push(Change {
                        path: p.clone(),
                        removed: None,
                    });
                }
                // An explicit removal is required. Missing paths on startup, failed
                // reads, rename sources and short-lived scratch files never count.
                Err(e)
                    if change.removed
                        && !change.created
                        && e.kind() == std::io::ErrorKind::NotFound
                        && p.parent()
                            .is_some_and(|parent| validate(link, parent).is_ok()) =>
                {
                    ready.push(Change {
                        path: p.clone(),
                        removed: Some(when),
                    });
                }
                _ => {}
            }
            false
        });
        if !ready.is_empty() {
            out.send(Ok(ready)).map_err(err)?;
            ctx.request_repaint();
        }
    }
    Ok(())
}
pub(in crate::remote) fn validate(link: &Link, path: &Path) -> Result<()> {
    if link.destination(path).is_none() {
        return Err(overflow());
    }
    for component in path.ancestors() {
        if server::batch::linked(&fs::symlink_metadata(component).map_err(err)?) {
            return Err(format!(
                "{} · {}",
                component.display(),
                tr!("Link skipped", "Bağlantı atlandı")
            ));
        }
        if component == link.local {
            return Ok(());
        }
    }
    Err(overflow())
}
