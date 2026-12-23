//! Each transfer owns its decisions. Only workers wait, never the UI thread.
use super::{Progress, Result};
use std::sync::{
    Mutex,
    atomic::{AtomicUsize, Ordering},
    mpsc,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub(in crate::remote) enum Decision {
    Replace,
    Skip,
    Newer,
    Both,
    Backup,
    Different,
}

impl Decision {
    pub const OPTIONS: [Self; 6] = [
        Self::Replace,
        Self::Newer,
        Self::Skip,
        Self::Both,
        Self::Different,
        Self::Backup,
    ];
    pub fn label(self, bulk: bool) -> &'static str {
        match self {
            Self::Replace if bulk => tr!("Overwrite all", "Tümünün üzerine yaz"),
            Self::Skip if bulk => tr!("Skip all existing", "Mevcutların tümünü atla"),
            Self::Replace => tr!("Overwrite", "Üzerine yaz"),
            Self::Skip => tr!("Skip", "Atla"),
            Self::Newer => tr!("Only newer files", "Yalnızca daha yeniler"),
            Self::Both => tr!("Keep both", "İkisini de sakla"),
            Self::Backup => tr!(
                "Back up locally and overwrite",
                "Bilgisayara yedekle ve üzerine yaz"
            ),
            Self::Different => tr!(
                "Only different content (SHA-256)",
                "Sadece farklı içerikler (SHA-256)"
            ),
        }
    }
}
pub(in crate::remote) fn numbered(name: &str, n: usize) -> String {
    if let Some((stem, ext)) = name.rsplit_once('.')
        && !stem.is_empty()
    {
        format!("{stem} ({n}).{ext}")
    } else {
        format!("{name} ({n})")
    }
}
pub(in crate::remote) fn local_time(path: &std::path::Path) -> Option<u64> {
    std::fs::metadata(path)
        .ok()?
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|d| d.as_secs())
}
pub(in crate::remote) fn backup(
    mut reader: impl std::io::Read,
    name: &str,
    p: &Progress,
) -> Result<()> {
    use std::fs;
    let mut path = crate::app_identity::local_data_dir()
        .ok_or("AppData")?
        .join("TransferBackups")
        .join(p.conflicts.batch.get_or_init(crate::remote::vault::unique));
    for part in name.split(['/', '\\']).filter(|s| !s.is_empty()) {
        let part = part.replace(':', "_");
        if !super::windows_component(&part) {
            return Err(name.into());
        }
        path.push(part);
    }
    let parent = path.parent().ok_or("path")?;
    fs::create_dir_all(parent).map_err(super::err)?;
    let mut out = tempfile::NamedTempFile::new_in(parent).map_err(super::err)?;
    p.copy(&mut reader, &mut out)?;
    out.as_file().sync_all().map_err(super::err)?;
    out.persist_noclobber(&path).map_err(super::err)?;
    Ok(())
}

pub(in crate::remote) struct Prompt {
    pub source: String,
    pub target: String,
    pub advanced: bool,
    pub folder_setup: bool,
    pub times: (Option<u64>, Option<u64>),
    pub sizes: (Option<u64>, Option<u64>),
    pub reply: mpsc::Sender<(Decision, bool)>,
}

#[derive(Default)]
pub(in crate::remote) struct Conflicts {
    pub ui: Option<egui::Context>,
    pub pending: Mutex<Option<Prompt>>,
    // Serializes questions across parallel workers without holding the UI lock.
    pub policy: Mutex<Option<Decision>>,
    pub skipped: AtomicUsize,
    pub count: AtomicUsize,
    pub bulk: std::sync::atomic::AtomicBool,
    pub batch: std::sync::OnceLock<String>,
    pub renamed: std::sync::OnceLock<String>,
    pub local_copy: std::sync::OnceLock<std::path::PathBuf>,
}

impl Progress {
    #[cfg(test)]
    fn replace_existing(&self, source: &str, target: &str) -> Result<bool> {
        Ok(self.decide(source, target, (None, None), (None, None))? == Decision::Replace)
    }
    pub(in crate::remote) fn skip(&self) {
        self.conflicts.skipped.fetch_add(1, Ordering::Relaxed);
    }
    pub(super) fn ask(
        &self,
        source: &str,
        target: &str,
        times: (Option<u64>, Option<u64>),
        sizes: (Option<u64>, Option<u64>),
        folder_setup: bool,
    ) -> Result<(Decision, bool)> {
        let c = &self.conflicts;
        let Some(ctx) = &c.ui else {
            return Err(format!(
                "{} · {target}",
                tr!("File already exists", "Dosya zaten var")
            ));
        };
        let (reply, rx) = mpsc::channel();
        *c.pending
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(Prompt {
            source: source.into(),
            target: target.into(),
            advanced: false,
            folder_setup,
            times,
            sizes,
            reply,
        });
        ctx.request_repaint();
        loop {
            self.check()?;
            match rx.recv_timeout(std::time::Duration::from_millis(100)) {
                Ok(answer) => return Ok(answer),
                Err(mpsc::RecvTimeoutError::Timeout) => (),
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err(tr!("Cancelled", "İptal edildi").into());
                }
            }
        }
    }
    pub(in crate::remote) fn decide(
        &self,
        source: &str,
        target: &str,
        times: (Option<u64>, Option<u64>),
        sizes: (Option<u64>, Option<u64>),
    ) -> Result<Decision> {
        let c = &self.conflicts;
        let mut policy = c
            .policy
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        self.check()?;
        let decision = if let Some(choice) = *policy {
            choice
        } else {
            let (choice, all) = self.ask(source, target, times, sizes, false)?;
            if all {
                *policy = Some(choice);
            }
            choice
        };
        self.check()?;
        drop(policy);
        let decision = match (decision, times) {
            (Decision::Newer, (Some(a), Some(b))) if a > b => Decision::Replace,
            (Decision::Newer, _) => Decision::Skip,
            _ => decision,
        };
        if decision == Decision::Skip {
            self.skip();
        }
        Ok(decision)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn conflict_policy_is_per_transfer_and_cancel_releases_waiters() -> Result<()> {
        for choice in [Some(Decision::Skip), Some(Decision::Replace), None] {
            let mut progress = Progress::default();
            progress.conflicts.ui = Some(egui::Context::default());
            let progress = Arc::new(progress);
            let other = progress.clone();
            let worker =
                std::thread::spawn(move || other.replace_existing("file.gif", "/www/file.gif"));
            let mut prompt = None;
            for _ in 0..100 {
                prompt = progress
                    .conflicts
                    .pending
                    .lock()
                    .map_err(super::super::err)?
                    .take();
                if prompt.is_some() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            let question = prompt.ok_or("missing conflict")?;
            if let Some(answer) = choice {
                question
                    .reply
                    .send((answer, true))
                    .map_err(super::super::err)?;
                let replace = answer == Decision::Replace;
                assert_eq!(worker.join().map_err(|_| "worker")??, replace);
                assert_eq!(
                    progress.replace_existing("next.gif", "/www/next.gif")?,
                    replace
                );
            } else {
                assert!(progress.stop());
                assert!(worker.join().map_err(|_| "worker")?.is_err());
            }
        }
        Ok(())
    }
}
#[cfg(test)]
#[test]
fn bulk_button_releases_parallel_workers() -> Result<()> {
    use std::sync::Arc;
    let ctx = crate::test_harness::Harness::new().ctx;
    let mut p = Progress::default();
    p.total.store(8, Ordering::Relaxed);
    p.conflicts.ui = Some(ctx.clone());
    let p = Arc::new(p);
    let workers: Vec<_> = (0..8)
        .map(|n| {
            let shared = p.clone();
            std::thread::spawn(move || shared.replace_existing("source", &format!("/www/file{n}")))
        })
        .collect();
    for _ in 0..100 {
        if p.conflicts.pending.lock().map_err(super::err)?.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let frame = |events| {
        let mut input = crate::diagnostics::diagnostics_raw_input();
        input.events = events;
        ctx.run(input, |ctx| {
            crate::remote::ui::conflict_sheet(ctx, &p, None);
        })
    };
    for _ in 0..3 {
        let _ = frame(vec![]);
    }
    let output = frame(vec![]);
    let rect = crate::test_harness::find_text(&output, Decision::Replace.label(true))
        .ok_or("bulk action missing")?;
    let pos = rect.center();
    assert!(pos.is_finite());
    let _ = frame(vec![egui::Event::PointerMoved(pos)]);
    for pressed in [true, false] {
        let _ = frame(vec![egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }]);
    }
    for _ in 0..100 {
        if workers.iter().all(std::thread::JoinHandle::is_finished) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    p.stop();
    for worker in workers {
        assert!(worker.join().map_err(|_| "worker")??);
    }
    assert_eq!(
        p.conflicts.policy.lock().map_err(super::err)?.as_ref(),
        Some(&Decision::Replace)
    );
    Ok(())
}
