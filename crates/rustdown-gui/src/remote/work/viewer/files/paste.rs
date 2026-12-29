//! Snapshot selections before navigation. A remote cut belongs to this session only.
use super::{Entry, Files, Job, PathBuf, browser::Pane, summary, transfer::child};
use crate::win_ffi;
use std::collections::HashSet;

pub(super) struct Cut {
    pub sequence: u32,
    pub right: bool,
    pub dir: String,
    pub names: HashSet<String>,
    items: Vec<Entry>,
}
#[derive(Clone)]
pub(super) enum Source {
    Remote(String, Vec<Entry>),
    Local(Vec<PathBuf>),
}
impl Source {
    pub fn selection(p: &Pane, right: bool) -> Self {
        if right {
            Self::Remote(p.path.clone(), p.chosen())
        } else {
            Self::Local(p.local_paths())
        }
    }
}
#[derive(Clone)]
pub(super) struct Paste {
    pub source: Source,
    pub right: bool,
    pub target: String,
    pub cut: bool,
    pub sequence: Option<u32>,
}
impl Paste {
    pub fn route(&self) -> (&'static str, String, String) {
        let op = if self.cut {
            tr!("Move", "Taşı")
        } else {
            tr!("Copy", "Kopyala")
        };
        let src = match &self.source {
            Source::Local(paths) => summary(
                paths
                    .first()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default(),
                paths.len(),
            ),
            Source::Remote(dir, items) => summary(
                items
                    .first()
                    .map(|e| child(dir, &e.name))
                    .unwrap_or_default(),
                items.len(),
            ),
        };
        (op, src, self.target.clone())
    }
}
impl Files {
    pub(super) fn cut_selection(&mut self, right: bool) {
        let p = if right {
            &self.browser.remote
        } else {
            &self.browser.local
        };
        let result = if right {
            win_ffi::mark_remote_cut()
        } else {
            win_ffi::set_clipboard_paths(&p.local_paths(), true)
        };
        if let Err(e) = result {
            self.notice = e.to_string();
            return;
        }
        let items = p.chosen();
        self.notice = format!(
            "{} · {}",
            items.len(),
            tr!(
                "Cut · Paste with Ctrl+V in a pane · Esc to cancel",
                "Kesildi · Panelde Ctrl+V ile taşı · Esc ile vazgeç"
            )
        );
        self.browser.cut = Some(Cut {
            sequence: win_ffi::clipboard_sequence(),
            right,
            dir: p.path.clone(),
            names: items.iter().map(|e| e.name.clone()).collect(),
            items,
        });
    }
    pub(super) fn paste_selection(&mut self, right: bool, target: String) {
        let seq = win_ffi::clipboard_sequence();
        if let Some(r) = &mut self.active
            && matches!(r.job,Job::Copy(_,n) if n==seq)
        {
            r.paste_when_ready = Some((right, target));
            return;
        }
        let busy = |j: &Job| {
            matches!(j, Job::Copy(..) | Job::Receive(..))
                || matches!(j,Job::Paste(p) if p.sequence==Some(seq))
        };
        if self.active.as_ref().is_some_and(|r| busy(&r.job))
            || self.queue.waiting.iter().any(|(_, j)| busy(j))
        {
            self.notice = tr!(
                "Clipboard busy · Wait for the transfer",
                "Pano meşgul · Aktarımın bitmesini bekleyin"
            )
            .into();
            return;
        }
        let (source, cut) = if let Some(c) = self
            .browser
            .cut
            .as_ref()
            .filter(|c| c.right && c.sequence == seq)
        {
            (Source::Remote(c.dir.clone(), c.items.clone()), true)
        } else if let Some((paths, cut)) = win_ffi::clipboard_paths()
            .filter(|(v, _)| !v.is_empty() && win_ffi::clipboard_sequence() == seq)
        {
            if right && !cut {
                self.start(target, Job::Upload(paths));
                return;
            }
            (Source::Local(paths), cut)
        } else {
            self.notice = tr!(
                "Copy or cut files first",
                "Önce dosyaları kopyalayın veya kesin"
            )
            .into();
            return;
        };
        self.start(
            self.dir.clone(),
            Job::Paste(Paste {
                source,
                right,
                target,
                cut,
                sequence: cut.then_some(seq),
            }),
        );
    }
}
