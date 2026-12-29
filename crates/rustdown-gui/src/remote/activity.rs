//! Session-only transfer history. Never store credentials, buffers or staging paths.
use super::{Action, Job, Progress, Remote, Tab, TransferLog, join};
use std::{path::Path, sync::atomic::Ordering::Relaxed};

#[derive(Default)]
pub(super) struct Files(std::sync::Mutex<Vec<File>>);
struct File {
    source: String,
    target: String,
    skipped: bool,
}
impl Progress {
    pub(in crate::remote) fn transferred(&self, source: &str, target: &str, skipped: bool) {
        if self.source.is_none() {
            self.files
                .0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(File {
                    source: source.into(),
                    target: target.into(),
                    skipped,
                });
        }
    }
}
pub(super) fn document(tab: &Tab) -> String {
    if let Some(origin) = &tab.remote {
        return format!("{} · {}", origin.label, origin.path);
    }
    tab.doc
        .path
        .as_deref()
        .map_or_else(|| tab.title().into_owned(), display)
}
fn display(path: &Path) -> String {
    path.display().to_string()
}
pub(super) fn clock() -> String {
    let time = crate::edit_ops::now_local();
    format!("{:02}:{:02}", time.hour, time.minute)
}
impl Remote {
    pub(super) fn history_row(&self, index: usize) -> Option<&TransferLog> {
        if !self.problems_only {
            return self.history.get(index);
        }
        let offset = self.problems.iter().rev().nth(index)?;
        self.history.iter().rev().nth(*offset)
    }

    pub(super) fn clear_history(&mut self) {
        self.history.clear();
        self.problems.clear();
        self.problems_only = false;
    }

    pub(super) fn endpoints(&self, j: &Job) -> (String, String) {
        let path = &j.path;
        let editor = || tr!("Editor", "Editör").to_owned();
        match &j.action {
            Action::Linked(batch) => batch.endpoints(),
            Action::Upload(src) | Action::SendMove(src) => (display(src), path.clone()),
            Action::UploadMany(files) => {
                let source = files
                    .first()
                    .and_then(|p| p.parent())
                    .filter(|first| files.iter().all(|p| p.parent() == Some(*first)))
                    .map_or_else(
                        || tr!("Multiple folders", "Birden fazla klasör").into(),
                        display,
                    );
                (format!("{source} ({})", files.len()), path.clone())
            }
            Action::Take(dest) | Action::Download(dest) => (path.clone(), display(dest)),
            Action::DownloadTree(dir) => (
                path.clone(),
                display(&super::server::batch::folder_target(dir, path)),
            ),
            Action::DownloadMany(dir, names) => (format!("{path} ({})", names.len()), display(dir)),
            Action::Bridge(item) => {
                let name = self
                    .get(&item.account)
                    .map_or_else(|| tr!("Server", "Sunucu"), |a| a.name.as_str());
                (format!("{name} · {}", item.path), path.clone())
            }
            Action::Rename(to) | Action::Move(to) | Action::Copy(to) => (path.clone(), to.clone()),
            Action::SaveAs(_, _, _, source) => (source.clone(), path.clone()),
            Action::Save(..) | Action::Large(..) => (
                format!(
                    "{} · {}",
                    editor(),
                    path.rsplit('/').next().unwrap_or_default()
                ),
                path.clone(),
            ),
            Action::New | Action::Mkdir => ("—".into(), path.clone()),
            Action::Delete(_)
            | Action::List
            | Action::Expand
            | Action::Peek
            | Action::Reveal(_) => (path.clone(), "—".into()),
            Action::Open => (path.clone(), editor()),
            Action::Compare(local, _) => (display(local), path.clone()),
        }
    }
    pub(super) fn log_transfer(
        &mut self,
        job: &Job,
        progress: Option<&Progress>,
        error: Option<String>,
    ) {
        if matches!(
            job.action,
            Action::List | Action::Expand | Action::Peek | Action::Reveal(_)
        ) && error.is_none()
        {
            return;
        }
        let account = self
            .get(&job.account)
            .map_or_else(|| job.account.clone(), |a| a.name.clone());
        let time = clock();
        let operation = job.action.label();
        let mut handled = false;
        let (mut source, mut target) = self.endpoints(job);
        let mut skipped = false;
        if let Some(p) = progress {
            let items = std::mem::take(
                &mut *p
                    .files
                    .0
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner),
            );
            if matches!(
                job.action,
                Action::Upload(_)
                    | Action::Linked(_)
                    | Action::UploadMany(_)
                    | Action::Download(_)
                    | Action::DownloadTree(_)
                    | Action::DownloadMany(..)
            ) {
                for item in items {
                    self.history.push_front(TransferLog {
                        time: time.clone(),
                        account: account.clone(),
                        operation,
                        source: item.source,
                        target: item.target,
                        skipped: item.skipped,
                        error: None,
                    });
                    handled = true;
                }
            }
            skipped = p.conflicts.skipped.load(Relaxed) > 0
                && p.conflicts.skipped.load(Relaxed) >= p.total.load(Relaxed).max(1);
            if matches!(job.action, Action::Take(_))
                && let Some(to) = p.conflicts.local_copy.get()
            {
                target = display(to);
            }
            if matches!(
                job.action,
                Action::SendMove(_) | Action::SaveAs(..) | Action::Bridge(_)
            ) && let Some(to) = p.conflicts.renamed.get()
            {
                target.clone_from(to);
            }
        }
        if handled && error.is_none() {
            return;
        }
        if let Action::UploadMany(paths) = &job.action
            && paths.len() == 1
            && let Some(p) = paths.first()
        {
            source = display(p);
            if let Some(name) = p.file_name() {
                target = join(&job.path, &name.to_string_lossy());
            }
        }
        if error.is_some() {
            self.problems.push(self.history.len());
        }
        self.history.push_front(TransferLog {
            time,
            account,
            operation,
            source,
            target,
            skipped,
            error,
        });
    }
    pub(super) fn log_cancelled(&mut self, job: &Job) {
        if !matches!(
            job.action,
            Action::List | Action::Reveal(_) | Action::Expand | Action::Peek
        ) {
            self.log_transfer(job, None, Some(tr!("Cancelled", "İptal edildi").to_owned()));
        }
    }
    pub(super) fn cancel_queue(&mut self, account: Option<&str>) {
        let mut keep = std::collections::VecDeque::new();
        for job in std::mem::take(&mut self.queue) {
            if account.is_none_or(|id| id == job.account) {
                self.log_cancelled(&job);
            } else {
                keep.push_back(job);
            }
        }
        self.queue = keep;
    }
}
