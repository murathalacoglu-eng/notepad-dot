//! Explicit, one-way folder links. Credentials stay in the existing account vault.
pub(crate) mod menu;
pub(super) mod watch;

use super::{
    Account, Action, Arc, HashMap, Job, Ordering, Outcome, Path, PathBuf, Progress, Protocol,
    Remote, RustdownApp, egui, join, local_name, sensitive, server, valid_path, vault,
};
use serde::{Deserialize, Serialize};
use std::sync::atomic::AtomicBool;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Link {
    id: String,
    pub(super) account: String,
    pub(super) name: String,
    endpoint: String,
    pub(super) local: PathBuf,
    pub(super) target: String,
    pub(super) paused: bool,
    #[serde(default)]
    pub(super) mirror_deletes: bool,
}
fn endpoint(a: &Account) -> String {
    use sha2::{Digest as _, Sha256};
    let mut hash = Sha256::new();
    for field in [
        a.protocol.label(),
        &a.host,
        &a.port.to_string(),
        &a.user,
        &a.root,
        &a.pinned,
        &a.filename_codec,
    ] {
        hash.update(field.as_bytes());
        hash.update([0]);
    }
    format!("{:x}", hash.finalize())
}
pub(super) fn valid_target(p: &str) -> bool {
    valid_path(p) && !p.ends_with('/') && !p.contains("//") && !p.contains(['*', '?', '[', ']'])
}
pub(super) fn excluded(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    sensitive(name)
        || matches!(
            lower.as_str(),
            ".svn"
                | ".hg"
                | ".idea"
                | ".vscode"
                | ".vs"
                | "node_modules"
                | "desktop.ini"
                | "thumbs.db"
                | ".ds_store"
        )
        || lower.starts_with(".notepaddot-")
        || lower.starts_with(".#")
        || lower.starts_with("~$")
        || [
            "~",
            ".tmp",
            ".temp",
            ".swp",
            ".swo",
            ".part",
            ".crdownload",
            ".bak",
        ]
        .iter()
        .any(|s| lower.ends_with(s))
}
fn nested(child: &str, parent: &str) -> bool {
    child == parent
        || child
            .strip_prefix(parent)
            .is_some_and(|s| s.starts_with('/'))
}
impl Link {
    pub(super) fn allowed(&self, a: &Account) -> bool {
        self.account == a.id
            && !a.readonly
            && a.protocol != Protocol::Ssh
            && self.endpoint == endpoint(a)
            && self.local.is_absolute()
            && local_name(&self.local).is_ok_and(|n| !excluded(n))
            && valid_target(&self.target)
    }
    pub(super) fn destination(&self, path: &Path) -> Option<String> {
        let mut dest = self.target.clone();
        for part in path.strip_prefix(&self.local).ok()?.components() {
            let std::path::Component::Normal(name) = part else {
                return None;
            };
            let name = name.to_str()?;
            if !server::windows_component(name) || excluded(name) {
                return None;
            }
            dest = join(&dest, name);
        }
        Some(dest)
    }
    fn matches(&self, job: &Job) -> bool {
        matches!(&job.action,Action::Linked(batch) if batch.link.id==self.id)
    }
}
pub(super) struct Offer {
    pub(super) link: Link,
    pub(super) folder: AtomicBool,
    enabled: AtomicBool,
    mirror_deletes: AtomicBool,
}
impl Offer {
    pub(in crate::remote) fn enabled(&self) -> bool {
        self.enabled.load(Ordering::Acquire)
    }
    pub(in crate::remote) fn set_enabled(&self, on: bool) {
        if !on {
            self.mirror_deletes.store(false, Ordering::Release);
        }
        self.enabled.store(on, Ordering::Release);
    }
    pub(super) fn new(path: &Path, a: &Account, target: &str) -> Self {
        Self {
            link: Link {
                id: vault::unique(),
                account: a.id.clone(),
                name: a.name.clone(),
                endpoint: endpoint(a),
                local: path.to_owned(),
                target: target.into(),
                paused: false,
                mirror_deletes: false,
            },
            folder: AtomicBool::default(),
            enabled: AtomicBool::default(),
            mirror_deletes: AtomicBool::default(),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Command {
    Follow(PathBuf),
    Send(String, PathBuf),
    Pause(String, bool),
    MirrorDeletes(String, bool),
    Remove(String),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Mode {
    Manual,
    Upload,
    Delete,
}
pub(super) struct Delivery {
    pub(super) link: Link,
    pub(super) paths: Vec<PathBuf>,
    pub(super) mode: Mode,
}
impl Delivery {
    fn automatic(&self) -> bool {
        self.mode != Mode::Manual
    }
    pub(super) fn deleting(&self) -> bool {
        self.mode == Mode::Delete && self.link.mirror_deletes
    }
    pub(super) fn refresh_dirs(&self, view: &super::View) -> Vec<String> {
        let paths: Vec<_> = self
            .paths
            .iter()
            .filter_map(|path| self.link.destination(path))
            .collect();
        std::iter::once(&view.dir)
            .chain(view.branches.keys())
            .filter(|dir| {
                nested(dir, &self.link.target)
                    && paths
                        .iter()
                        .any(|path| nested(dir, path) || super::parent_dir(path) == dir.as_str())
            })
            .cloned()
            .collect()
    }
    pub(super) fn label(&self) -> &'static str {
        if self.mode == Mode::Delete {
            tr!("Auto delete", "Otomatik silme")
        } else if self.automatic() {
            tr!("Auto upload", "Otomatik yükleme")
        } else {
            tr!("Send to FTP", "FTP’ye gönder")
        }
    }
    pub(super) fn endpoints(&self) -> (String, String) {
        let from = if self.paths.len() == 1 {
            &self.paths[0]
        } else {
            &self.link.local
        };
        (
            from.display().to_string(),
            self.link.destination(from).unwrap_or_default(),
        )
    }
}
enum Hold {
    Disconnected,
    Problem(String),
}
#[derive(Default)]
pub(super) struct State {
    watchers: HashMap<String, watch::Watch>,
    held: HashMap<String, Hold>,
    pub(super) dirty: bool,
}
impl Remote {
    pub(super) fn retry_link(&mut self, batch: &Delivery) {
        if batch.automatic() {
            self.links.held.remove(&batch.link.id);
        }
    }
    pub(super) fn can_pair(&self, path: &Path, a: &Account, target: &str) -> bool {
        path.is_absolute()
            && valid_target(target)
            && !a.readonly
            && a.protocol != Protocol::Ssh
            && local_name(path).is_ok_and(|name| !excluded(name))
            && !self.desktop.places.links.iter().any(|l| {
                path.starts_with(&l.local)
                    || l.local.starts_with(path)
                    || (l.account == a.id
                        && (nested(target, &l.target) || nested(&l.target, target)))
            })
    }
    pub(super) fn link_result(&mut self, j: &Job, p: &Progress, result: &super::Result<Outcome>) {
        if let Action::Linked(batch) = &j.action
            && batch.automatic()
            && let Err(e) = result
        {
            self.hold_link(&batch.link, Hold::Problem(e.clone()));
        }
        if !matches!(result, Ok(Outcome::Done)) || p.cancel.load(Ordering::Acquire) {
            return;
        }
        if let Some(offer) = p.offer.as_ref()
            && offer.folder.load(Ordering::Acquire)
            && offer.enabled()
            && self.get(&j.account).is_some_and(|a| {
                offer.link.allowed(a) && self.can_pair(&offer.link.local, a, &j.path)
            })
        {
            let mut link = offer.link.clone();
            link.mirror_deletes = offer.mirror_deletes.load(Ordering::Acquire);
            self.desktop.places.links.push(link);
            self.links.dirty = true;
            self.message = format!(
                "✓ {} · {}",
                tr!("Linked folders", "Eşleşmiş klasörler"),
                j.path
            );
        }
    }
    fn enabled_link(&self, l: &Link) -> bool {
        !l.paused && !self.links.held.contains_key(&l.id)
    }
    fn stop_jobs(&mut self, l: &Link, cancel: impl Fn(&Delivery) -> bool) {
        let stop =
            |j: &Job| matches!(&j.action,Action::Linked(b) if l.id == b.link.id && cancel(b));
        self.queue.retain(|job| !stop(job));
        if self.login.as_ref().is_some_and(stop) {
            self.login = None;
            self.login_secret = zeroize::Zeroizing::default();
        }
        if self.trust.as_ref().is_some_and(|(j, _)| stop(j)) {
            self.trust = None;
        }
        if self.failed.as_ref().is_some_and(stop) {
            self.failed = None;
            self.failure_notice = None;
        }
        if self.running.as_ref().is_some_and(|r| stop(&r.job)) {
            self.cancel_current();
        }
    }
    fn hold_link(&mut self, l: &Link, reason: Hold) {
        self.links.watchers.remove(&l.id);
        self.links.held.insert(l.id.clone(), reason);
        self.stop_jobs(l, Delivery::automatic);
    }
    pub(super) fn hold_links(&mut self, account: Option<&str>) {
        for l in self.desktop.places.links.clone() {
            if account.is_none_or(|id| id == l.account) {
                self.hold_link(&l, Hold::Disconnected);
            }
        }
    }
    pub(super) fn resume_connected_links(&mut self, account: &Account) {
        // Only a successful listing proves the connection was established.
        // A pause or error is not a disconnect. Never replay old deletions.
        for link in &self.desktop.places.links {
            if !link.paused
                && link.account == account.id
                && matches!(self.links.held.get(&link.id), Some(Hold::Disconnected))
                && link.allowed(account)
            {
                self.links.held.remove(&link.id);
            }
        }
    }
    pub(super) fn allow_linked_job(&mut self, j: &Job) -> bool {
        let Action::Linked(b) = &j.action else {
            return true;
        };
        let valid = self.desktop.places.links.iter().any(|l| {
            l.id == b.link.id
                && l.local == b.link.local
                && l.target == j.path
                && b.link.target == l.target
                && (b.mode != Mode::Delete || (b.deleting() && l.mirror_deletes))
                && self.get(&j.account).is_some_and(|a| l.allowed(a))
                && (!b.automatic()
                    || self.enabled_link(l)
                        && self.get(&j.account).is_some_and(|a| !a.needs_login()))
        });
        if !valid {
            self.message = tr!(
                "Check connection settings",
                "Bağlantı ayarlarını kontrol edin"
            )
            .into();
            self.log_transfer(j, None, Some(self.message.clone()));
        }
        valid
    }
    fn send_linked(&mut self, link: &Link, paths: Vec<PathBuf>, mode: Mode) {
        if paths.is_empty() || paths.iter().any(|p| link.destination(p).is_none()) {
            return;
        }
        let batch = Delivery {
            link: link.clone(),
            paths,
            mode,
        };
        self.enqueue(
            &link.account,
            link.target.clone(),
            Action::Linked(Arc::new(batch)),
        );
    }
}
impl RustdownApp {
    pub(crate) fn link_command(&mut self, cmd: Command) {
        let r = &mut self.remote;
        let links = &r.desktop.places.links;
        let Some(l) = links
            .iter()
            .find(|l| match &cmd {
                Command::Follow(p) => l.destination(p).is_some(),
                Command::Send(id, _)
                | Command::MirrorDeletes(id, _)
                | Command::Pause(id, _)
                | Command::Remove(id) => *id == l.id,
            })
            .cloned()
        else {
            return;
        };
        match cmd {
            Command::Remove(_) => {
                r.desktop.places.links.retain(|v| v.id != l.id);
                r.links.watchers.remove(&l.id);
                r.links.held.remove(&l.id);
                r.stop_jobs(&l, |_| true);
                self.save_preferences();
            }
            Command::Pause(_, pause) => {
                if let Some(link) = r.desktop.places.links.iter_mut().find(|v| v.id == l.id) {
                    link.paused = pause;
                }
                r.links.held.remove(&l.id);
                if pause {
                    r.links.watchers.remove(&l.id);
                    r.stop_jobs(&l, Delivery::automatic);
                }
                self.save_preferences();
            }
            Command::MirrorDeletes(_, on) => {
                if l.mirror_deletes == on {
                    return;
                }
                if let Some(link) = r.desktop.places.links.iter_mut().find(|v| v.id == l.id) {
                    link.mirror_deletes = on;
                }
                if let Some(watch) = r.links.watchers.get_mut(&l.id) {
                    watch.mirror_deletes(on);
                }
                if !on {
                    r.stop_jobs(&l, Delivery::deleting);
                }
                self.save_preferences();
            }
            Command::Send(_, path) => r.send_linked(&l, vec![path], Mode::Manual),
            Command::Follow(path) => {
                if !r.enabled_link(&l)
                    || !r.get(&l.account).is_some_and(|a| l.allowed(a) && a.visible)
                {
                    return;
                }
                let Some(dest) = l.destination(&path) else {
                    return;
                };
                if r.peer.as_ref() == Some(&l.account) {
                    r.peer = None;
                }
                r.active = Some(l.account.clone());
                r.accounts_panel = true;
                // A later click supersedes pending navigation, never a transfer.
                let list = |j: &Job| j.account == l.account && matches!(j.action, Action::List);
                r.queue.retain(|j| !list(j));
                let visible = r.views.get_mut(&l.account).is_some_and(|v| {
                    v.filter.clear();
                    v.visible.take();
                    v.dir == dest
                });
                let pending = r
                    .running
                    .iter()
                    .map(|run| &run.job)
                    .chain(&r.login)
                    .chain(r.trust.iter().map(|(j, _)| j))
                    .find(|j| list(j));
                if pending.map_or(!visible, |j| j.path != dest) {
                    r.browse(&l.account, dest);
                }
                self.show_remote_sidebar();
            }
        }
    }
    pub(super) fn tick_links(&mut self, ctx: &egui::Context) {
        if std::mem::take(&mut self.remote.links.dirty) {
            self.save_preferences();
        }
        if !self.windows.is_primary() || self.remote.desktop.places.links.is_empty() {
            return;
        }
        self.process_links(ctx);
    }
    fn process_links(&mut self, ctx: &egui::Context) {
        let r = &mut self.remote;
        for l in r.desktop.places.links.clone() {
            if !r.enabled_link(&l) {
                continue;
            }
            let Some(a) = r.get(&l.account).filter(|a| l.allowed(a)) else {
                r.hold_link(
                    &l,
                    Hold::Problem(
                        tr!(
                            "Check connection settings",
                            "Bağlantı ayarlarını kontrol edin"
                        )
                        .into(),
                    ),
                );
                continue;
            };
            let logged_in = !a.needs_login();
            let watch = r
                .links
                .watchers
                .entry(l.id.clone())
                .or_insert_with(|| watch::Watch::start(&l, ctx));
            if let Err(e) = watch.poll() {
                r.hold_link(&l, Hold::Problem(e.clone()));
                r.message = format!("{} · {e}", l.local.display());
                r.failure_notice = Some(r.message.clone());
                continue;
            }
            if !logged_in
                || watch.pending.is_empty()
                || r.queue.len() >= 1000
                || r.queue
                    .iter()
                    .chain(r.running.iter().map(|run| &run.job))
                    .any(|j| l.matches(j))
            {
                continue;
            }
            let (mode, files) = watch.take_batch();
            if self
                .tabs
                .iter()
                .filter(|tab| tab.doc.dirty)
                .filter_map(|t| t.remote.as_ref())
                .any(|o| {
                    o.account == l.account
                        && files
                            .iter()
                            .any(|path| l.destination(path).is_some_and(|d| nested(&o.path, &d)))
                })
            {
                let reason = tr!(
                    "Close files and transfers first",
                    "Önce dosyaları ve aktarımları kapatın"
                );
                r.hold_link(&l, Hold::Problem(reason.into()));
                r.failure_notice = Some(format!("{} · {reason}", l.target));
                continue;
            }
            r.send_linked(&l, files, mode);
        }
    }
}

#[cfg(test)]
pub(super) mod tests;
