//! Per-session file browser. One worker at a time owns the request/reply stream.
mod bridge;
mod browser;
mod conflict;
mod grid;
mod home;
mod navigation;
mod panel;
mod panes;
mod paste;
mod queue;
mod settings;
pub(in crate::remote::work) use settings::FileView;
#[cfg(test)]
mod paste_tests;
#[cfg(test)]
mod stress;
#[cfg(test)]
mod tests;
mod transfer;
use super::{Result, egui, err};
use crate::remote::{TransferLog, activity};
use std::{
    collections::BTreeSet,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed},
        mpsc,
    },
    time::{Duration, Instant},
};
use transfer::{Done, Link, Reply};

#[derive(Clone, Debug)]
struct Entry {
    name: String,
    dir: bool,
    size: u64,
    modified: u64,
    hidden: bool,
}
#[derive(Clone)]
enum Job {
    Home(home::Home),
    Paste(paste::Paste),
    Receive(Vec<String>, u32),
    Edit(browser::Edit),
    List,
    Upload(Vec<PathBuf>),
    Download(Vec<Entry>, PathBuf),
    Copy(Vec<Entry>, u32),
}
struct Progress {
    sample: std::sync::Mutex<(Instant, u64, f64)>,
    cancel: AtomicBool,
    waiting_for_file: AtomicBool,
    count: AtomicUsize,
    bytes: AtomicU64,
    total: AtomicU64,
    conflicts: conflict::Conflicts,
}
impl Progress {
    fn new(total: Option<u64>) -> Self {
        Self {
            sample: std::sync::Mutex::new((Instant::now(), 0, 0.0)),
            cancel: false.into(),
            waiting_for_file: false.into(),
            count: 0.into(),
            bytes: 0.into(),
            total: total.unwrap_or(0).into(),
            conflicts: conflict::Conflicts::default(),
        }
    }
    fn check(&self, depth: usize) -> Result<()> {
        if depth > 64 || self.count.fetch_add(1, Relaxed) >= 50_000 {
            return Err(tr!("Too many nested items", "Çok fazla iç içe öğe").into());
        }
        self.check_cancel()
    }
    fn check_cancel(&self) -> Result<()> {
        if self.cancel.load(Relaxed) {
            return Err(tr!("Cancelled", "İptal edildi").into());
        }
        Ok(())
    }
    fn speed(&self) -> f64 {
        let Ok(mut sample) = self.sample.lock() else {
            return 0.;
        };
        let seconds = sample.0.elapsed().as_secs_f64();
        if seconds >= 0.55 {
            let n = self.bytes.load(Relaxed);
            *sample = (
                Instant::now(),
                n,
                n.saturating_sub(sample.1) as f64 / seconds,
            );
        }
        sample.2
    }
    fn advance(&self, n: usize) {
        self.bytes.fetch_add(n as u64, Relaxed);
    }
}
struct Running {
    paste_when_ready: Option<(bool, String)>,
    progress: Arc<Progress>,
    rx: mpsc::Receiver<(Link, Result<Done>)>,
    dir: String,
    log: Option<TransferLog>,
    upload: bool,
    job: Job,
}
impl Drop for Running {
    fn drop(&mut self) {
        self.progress.cancel.store(true, Relaxed);
    }
}
#[derive(Default)]
pub(in crate::remote::work) struct Files {
    pub(in crate::remote::work) supported: bool,
    pub(in crate::remote::work) visible: bool,
    link: Option<Link>,
    bridge: bridge::Bridge,
    browser: browser::Browser,
    pub(in crate::remote::work) changed: Option<FileView>,
    keys: Vec<(String, u8)>,
    capture: Option<usize>,
    saved: Option<FileView>,
    host: String,
    user: String,
    queue: queue::Queue,
    retry: Option<(String, Job)>,
    notified: Option<Instant>,
    active: Option<Running>,
    dir: String,

    pending: Vec<PathBuf>,
    pub(super) notice: String,
    paste_down: bool,
    pub(in crate::remote::work) logs: Vec<TransferLog>,
    pub(in crate::remote::work) keep: Vec<tempfile::TempDir>,
}
fn summary(first: String, len: usize) -> String {
    if len > 1 {
        format!("{first} (+{})", len - 1)
    } else {
        first
    }
}
impl Files {
    pub(super) fn image_file(&mut self, source: crate::win_ffi::ClipboardImage) -> Result<()> {
        use crate::win_ffi::ClipboardImage;
        let bytes = match source {
            ClipboardImage::Png(bytes) => bytes,
            ClipboardImage::Dib(dib) => crate::clipboard::dib_to_rgba(&dib)
                .and_then(|(w, h, pixels)| crate::clipboard::encode_png(w, h, &pixels))
                .ok_or_else(|| tr!("Invalid image", "Geçersiz resim").to_owned())?,
        };
        let folder = tempfile::tempdir().map_err(err)?;
        let path = folder.path().join(format!(
            "Clipboard-{}.png",
            &crate::remote::vault::unique()[..8]
        ));
        std::fs::write(&path, bytes).map_err(err)?;
        self.keep.push(folder);
        self.open(vec![path]);
        Ok(())
    }
    pub(super) fn enable(
        &mut self,
        tx: tokio::sync::mpsc::Sender<vnc::X11Event>,
        rx: mpsc::Receiver<Reply>,
    ) {
        self.link = Some(Link {
            tx,
            rx,
            failed: false,
        });
        self.supported = true;
    }
    pub(super) fn disable(&mut self) {
        self.visible = false;
        self.bridge = bridge::Bridge::default();
        self.queue.waiting.clear();
        self.browser.cut = None;
        self.browser.dialog = None;
        self.pending.clear();
        if let Some(run) = &self.active {
            run.progress.cancel.store(true, Relaxed);
        }
    }
    pub(super) fn open(&mut self, paths: Vec<PathBuf>) {
        self.bridge.cancel_request();
        self.visible = true;
        self.browser.ensure();
        if !paths.is_empty() {
            self.pending = paths;
            self.notice.clear();
        }
        if self.dir.is_empty() && self.active.is_none() {
            let last = self.browser.remote.initial.take();
            self.start(
                String::new(),
                Job::Home(home::Home {
                    user: self.user.clone(),
                    pinned: self.browser.remote.view.startup.clone(),
                    last,
                }),
            );
        }
    }
    fn list(&mut self, dir: String) {
        self.start(dir, Job::List);
    }
    fn start(&mut self, dir: String, job: Job) {
        self.dispatch(dir, job, false);
    }
    fn dispatch(&mut self, dir: String, job: Job, retry: bool) {
        if self.active.is_some() {
            if matches!(
                job,
                Job::Paste(_) | Job::Upload(_) | Job::Download(..) | Job::Copy(..) | Job::List
            ) {
                self.queue.push(dir, job);
            }
            return;
        }
        let Some(mut link) = self.link.take() else {
            self.notice = tr!(
                "Reconnect to transfer files",
                "Dosya aktarımı için yeniden bağlanın"
            )
            .into();
            return;
        };
        self.retry = None;
        let mut total = None;
        if matches!(&job, Job::Copy(items,_)|Job::Download(items,_) if items.is_empty())
            || matches!(&job,Job::Receive(paths,_) if paths.is_empty())
            || matches!(&job,Job::Upload(paths) if paths.is_empty())
        {
            self.link = Some(link);
            return;
        }
        let log = match &job {
            Job::Paste(p) => Some(p.route()),
            Job::Home(_) | Job::List | Job::Edit(_) => None,
            Job::Receive(items, _) => Some((
                tr!("Download", "İndir"),
                summary(items[0].clone(), items.len()),
                tr!("Clipboard", "Pano").into(),
            )),
            Job::Upload(paths) => Some((
                tr!("Upload", "Gönder"),
                summary(paths[0].display().to_string(), paths.len()),
                dir.clone(),
            )),
            Job::Copy(items, _) | Job::Download(items, _) => {
                total = items.iter().try_fold(0u64, |n, item| {
                    if item.dir {
                        None
                    } else {
                        n.checked_add(item.size)
                    }
                });
                let target = if let Job::Download(_, path) = &job {
                    path.display().to_string()
                } else {
                    tr!("Clipboard", "Pano").into()
                };
                Some((
                    tr!("Download", "İndir"),
                    summary(transfer::child(&dir, &items[0].name), items.len()),
                    target,
                ))
            }
        }
        .map(|(operation, source, target)| TransferLog {
            operation,
            source,
            target,
            time: activity::clock(),
            skipped: false,
            error: None,
            account: String::new(),
        });
        let progress = Arc::new(Progress::new(total));
        let (tx, rx) = mpsc::channel();
        progress.conflicts.interactive();
        let p = progress.clone();
        let retry_job = job.clone();
        let upload = matches!(job, Job::Upload(_));
        let path = dir.clone();
        if let Err(e) = std::thread::Builder::new()
            .name("vnc-files".into())
            .spawn(move || {
                let result = if retry {
                    link.retry(&path, &job, &p)
                } else {
                    link.run(&path, &job, &p)
                };
                let _ = tx.send((link, result));
            })
        {
            self.notice = err(e);
            return;
        }
        if log.is_some() {
            self.notice.clear();
        }
        self.active = Some(Running {
            paste_when_ready: None,
            progress,
            rx,
            dir,
            log,
            upload,
            job: retry_job,
        });
    }
    pub(in crate::remote::work) fn busy(&self) -> bool {
        self.active.as_ref().is_some_and(|a| a.log.is_some())
    }
    pub(super) fn poll(&mut self, ctx: &egui::Context, enabled: bool) {
        self.check_bridge(ctx);
        if enabled
            && self.active.is_none()
            && self.link.is_some()
            && let Some((dir, job)) = self.queue.waiting.pop_front()
        {
            self.start(dir, job);
        }
        let Some(mut running) = self.active.take() else {
            return;
        };
        let (link, result) = match running.rx.try_recv() {
            Ok(pair) => pair,
            Err(mpsc::TryRecvError::Empty) => {
                self.active = Some(running);
                ctx.request_repaint_after(Duration::from_millis(80));
                return;
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.notice = tr!(
                    "Reconnect to transfer files",
                    "Dosya aktarımı için yeniden bağlanın"
                )
                .into();
                return;
            }
        };
        if !link.failed {
            self.link = Some(link);
        }
        let result = result.and_then(|done| {
            match done {
                Done::Home(dir, entries) => {
                    self.browser.remote.enter(&dir);
                    self.dir = dir;
                    self.browser.remote.replace(entries);
                }
                Done::List(entries) => {
                    self.browser.remote.enter(&running.dir);
                    self.dir.clone_from(&running.dir);
                    self.browser.remote.replace(entries);
                }
                Done::Copy(temp, paths, seq) => {
                    running.progress.check_cancel()?;
                    if !enabled || crate::win_ffi::clipboard_sequence() != seq {
                        return Err(tr!(
                            "Clipboard changed. Copy again.",
                            "Pano değişti. Tekrar kopyalayın."
                        )
                        .into());
                    }
                    crate::win_ffi::publish_paths(&paths, false, Some(seq)).map_err(err)?;
                    self.browser.copied.clear();
                    if let Job::Copy(items, _) = &running.job {
                        self.browser.copied.clone_from(items);
                        self.browser.copied_from.clone_from(&running.dir);
                        self.browser.sequence = crate::win_ffi::clipboard_sequence();
                    }
                    if let Some((right, target)) = running.paste_when_ready.take() {
                        let job = if right {
                            Job::Upload(paths)
                        } else {
                            Job::Paste(paste::Paste {
                                source: paste::Source::Local(paths),
                                right,
                                target: target.clone(),
                                cut: false,
                                sequence: None,
                            })
                        };
                        self.queue.waiting.push_back((target, job));
                    }
                    self.keep.push(temp);
                    self.notice = tr!(
                        "Ready · Paste in Explorer with Ctrl+V",
                        "Hazır · Windows klasörüne Ctrl+V ile yapıştırın"
                    )
                    .into();
                }
                Done::Transfer => {
                    let skipped = running.progress.conflicts.skipped();
                    self.notice = if skipped == 0 {
                        tr!("Transfer complete", "Aktarım tamamlandı").into()
                    } else {
                        format!("{} · {skipped}", tr!("Skipped", "Atlandı"))
                    };
                    if running.upload {
                        self.browser.remote.view.target.clone_from(&running.dir);
                        if self.dir == running.dir && self.dir.len() > 1 {
                            self.queue.refresh = true;
                        }
                    } else if let Job::Download(_, path) = &running.job {
                        self.browser.local.view.target = path.display().to_string();
                        self.browser.refresh();
                    }
                }
            }
            Ok(())
        });
        if let Job::Paste(p) = &running.job {
            if p.right || matches!(p.source, paste::Source::Remote(..)) {
                self.queue.refresh = self.dir.len() > 1;
            }
            self.browser.refresh();
            if let Some(seq) = p.sequence {
                if result.is_ok() && running.progress.conflicts.skipped() == 0 {
                    crate::win_ffi::finish_file_cut(seq);
                }
                self.browser.cut.take_if(|c| c.sequence == seq);
            }
        }
        if running.log.is_some() || result.is_err() {
            self.notified = Some(Instant::now());
        }
        if let Err(e) = &result {
            if self.link.is_some() && matches!(running.job, Job::Upload(_) | Job::Download(..)) {
                self.retry = Some((running.dir.clone(), running.job.clone()));
            }
            self.notice.clone_from(e);
            if matches!(running.job, Job::List)
                && self.dir.is_empty()
                && running.dir != "/"
                && self.link.is_some()
            {
                self.list("/".into());
            }
            if self.link.is_none() {
                self.queue.waiting.clear();
                self.notice
                    .push_str(tr!(" · Reconnect", " · Yeniden bağlanın"));
            }
        }
        if let Some(mut log) = running.log.take() {
            log.skipped = running.progress.conflicts.skipped() > 0;
            log.error = result.err();
            self.queue.record(&log, &running);
            self.logs.push(log);
        }
        if self.queue.waiting.is_empty()
            && self.active.is_none()
            && self.link.is_some()
            && std::mem::take(&mut self.queue.refresh)
            && !self.dir.is_empty()
        {
            self.list(self.dir.clone());
        }
        ctx.request_repaint_of(egui::ViewportId::ROOT);
    }
}
