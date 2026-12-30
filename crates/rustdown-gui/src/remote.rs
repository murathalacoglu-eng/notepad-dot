//! Remote documents belong to their opening account, not the current sidebar.
mod activity;
#[cfg(windows)]
pub(crate) mod api;
mod compare;
#[cfg(windows)]
mod credentials;
#[cfg(windows)]
pub(crate) mod database;
pub(crate) mod desktop;
pub(crate) mod drag;
#[cfg(windows)]
pub(crate) mod jobs;
pub(crate) mod links;
pub(crate) mod preview;
mod profiles_text;
#[cfg(windows)]
mod recovery;
mod rename;
mod server;
mod ui;
mod vault;
#[cfg(windows)]
pub(crate) mod work;
use crate::{RustdownApp, encoding::Encoding, tab::Tab};
use eframe::egui;
use serde::{Deserialize, Serialize};
use server::{Connection, Entry, Hash, Progress};
use std::{
    collections::{HashMap, VecDeque},
    fs,
    path::{Path, PathBuf},
    sync::{Arc, atomic::Ordering, mpsc},
    time::{Duration, Instant},
};
type Result<T> = std::result::Result<T, String>;
pub(crate) fn save_label() -> &'static str {
    tr!("Save to FTP/SFTP…", "FTP/SFTP’ye kaydet…")
}
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn safe_name(n: &str) -> bool {
    !n.is_empty()
        && !matches!(n, "." | "..")
        && !n.contains(['/', '\\', ':', '\0', '\r', '\n'])
        && !n.contains(char::REPLACEMENT_CHARACTER)
        && !n.chars().any(char::is_control)
}
fn valid_path(p: &str) -> bool {
    p.starts_with('/') && p.split('/').filter(|s| !s.is_empty()).all(safe_name)
}
fn local_name(p: &Path) -> Result<&str> {
    p.file_name()
        .and_then(|n| n.to_str())
        .filter(|n| safe_name(n))
        .ok_or_else(|| "Invalid name".to_owned())
}
fn sensitive(n: &str) -> bool {
    let n = n.to_ascii_lowercase();
    n.starts_with(".env")
        || matches!(
            n.as_str(),
            ".git"
                | ".ssh"
                | ".aws"
                | ".gnupg"
                | ".npmrc"
                | ".netrc"
                | "id_dsa"
                | "id_ecdsa"
                | "id_rsa"
                | "id_ed25519"
        )
        || [
            ".pem", ".key", ".ppk", ".pfx", ".p12", ".npvault", ".npdraft",
        ]
        .iter()
        .any(|s| n.ends_with(s))
}
fn parent_dir(path: &str) -> &str {
    path.trim_end_matches('/')
        .rsplit_once('/')
        .map_or("/", |(p, _)| if p.is_empty() { "/" } else { p })
}
fn join(p: &str, n: &str) -> String {
    format!("{}/{n}", p.trim_end_matches('/'))
}

fn destination(source: &str, folder: &str) -> Option<String> {
    if !valid_path(folder) || folder.contains("//") {
        return None;
    }
    let folder = folder.trim_end_matches('/');
    let name = source.rsplit('/').next()?;
    if !safe_name(name)
        || !valid_path(source)
        || source.contains("//")
        || source.contains(['*', '?', '[', ']'])
        || folder.contains(['*', '?', '[', ']'])
    {
        return None;
    }
    let target = join(folder, name);
    let from = source.to_lowercase();
    let to = target.to_lowercase();
    (!to.strip_prefix(&from)
        .is_some_and(|suffix| suffix.is_empty() || suffix.starts_with('/')))
    .then_some(target)
}
fn vault_path() -> Result<PathBuf> {
    crate::preferences::config_file_path()
        .map(|p| {
            p.with_file_name(if crate::app_identity::portable_dir().is_some() {
                // Never overwrite the original password-protected portable vault.
                "accounts.windows.npvault"
            } else {
                "accounts.npvault"
            })
        })
        .ok_or_else(|| "Data folder".to_owned())
}
#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
enum Protocol {
    #[default]
    Sftp,
    Ssh,
    Ftps,
    Ftp,
}
impl Protocol {
    const fn ssh(self) -> bool {
        matches!(self, Self::Sftp | Self::Ssh)
    }
    const fn label(self) -> &'static str {
        match self {
            Self::Sftp => "SFTP",
            Self::Ssh => "SSH",
            Self::Ftps => "FTPS",
            Self::Ftp => "FTP",
        }
    }
}
#[derive(Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(default)]
#[allow(clippy::struct_excessive_bools)]
struct Account {
    id: String,
    name: String,
    host: String,
    user: String,
    secret: String,
    remember: bool,
    startup: bool,
    key: String,
    pinned: String,
    port: u16,
    protocol: Protocol,
    root: String,
    visible: bool,
    readonly: bool,
    environment: String,
    timeout: u16,
    #[serde(default = "default_parallel")]
    parallel: u8,
    upload_policy: Option<server::Decision>,
    download_policy: Option<server::Decision>,
    local: String,
    codec: String,
    filename_codec: String,
}
const fn default_parallel() -> u8 {
    3
}
const MAX_PARALLEL: u8 = 8;
impl Account {
    fn new() -> Self {
        Self {
            id: vault::unique(),
            port: 22,
            timeout: 20,
            parallel: default_parallel(),
            visible: true,
            remember: true,
            root: "/".into(),
            ..Self::default()
        }
    }
    const fn shell_enabled(&self) -> bool {
        self.protocol.ssh() && !self.readonly
    }
    const fn needs_login(&self) -> bool {
        self.secret.is_empty() && (!self.protocol.ssh() || self.key.is_empty())
    }
    fn validate(&self) -> Result<()> {
        if self.name.trim().is_empty()
            || self.environment.chars().count() > 24
            || self.environment.chars().any(char::is_control)
            || self.host.trim().is_empty()
            || self.user.is_empty()
            || self.port == 0
            || !valid_path(&self.root)
            || self.host.contains(['@', '/', '\\'])
            || [&self.name, &self.user, &self.host, &self.secret]
                .iter()
                .any(|s| s.contains(['\0', '\r', '\n']))
        {
            return Err(tr!(
                "Check connection settings",
                "Bağlantı ayarlarını kontrol edin"
            )
            .to_owned());
        }
        Ok(())
    }
    fn endpoint(&self) -> (&str, &str, u16, Protocol) {
        (&self.host, &self.user, self.port, self.protocol)
    }
}
pub(crate) struct Origin {
    pub(crate) account: String,
    pub(crate) label: String,
    pub(crate) path: String,
    hash: Hash,
    #[cfg(windows)]
    recovery: Option<PathBuf>,
    pub(crate) folder: Arc<tempfile::TempDir>,
}
#[derive(Clone)]
enum Action {
    List,
    Reveal(String),
    Expand,
    Peek,
    Open,
    Download(PathBuf),
    Take(PathBuf),
    SendMove(PathBuf),
    DownloadTree(PathBuf),
    DownloadMany(PathBuf, DownloadItems),
    Compare(PathBuf, bool),
    UploadMany(Arc<Vec<PathBuf>>),
    Bridge(Arc<RemoteItem>),
    Upload(PathBuf),
    Linked(Arc<links::Delivery>),
    SaveAs(Option<u64>, Arc<String>, Encoding, String),
    Save(u64, Arc<String>, Encoding, Hash),
    Large(u64, PathBuf, Hash),
    Mkdir,
    Delete(bool),
    Rename(String),
    Move(String),
    Copy(String),
    New,
}
impl Action {
    const fn writes(&self) -> bool {
        !matches!(
            self,
            Self::List
                | Self::Reveal(_)
                | Self::Expand
                | Self::Peek
                | Self::Open
                | Self::Download(_)
                | Self::DownloadTree(_)
                | Self::DownloadMany(..)
                | Self::Compare(..)
        )
    }
    fn requires_confirmation(&self) -> bool {
        // The name and Save As forms already identify the exact destination.
        if let Self::Upload(path) = self {
            return local_name(path).map_or(true, sensitive);
        }
        matches!(
            self,
            Self::Delete(_)
                | Self::Take(_)
                | Self::SendMove(_)
                | Self::Rename(_)
                | Self::Move(_)
                | Self::Copy(_)
                | Self::UploadMany(_)
                | Self::Bridge(_)
        )
    }
    const fn tab(&self) -> Option<u64> {
        match self {
            Self::SaveAs(id, ..) => *id,
            Self::Save(id, ..) | Self::Large(id, ..) => Some(*id),
            _ => None,
        }
    }
}
#[derive(Clone)]
struct Job {
    account: String,
    path: String,
    action: Action,
}
impl Job {
    fn affected_suffix<'a>(&self, origin: &'a Origin) -> Option<&'a str> {
        if origin.account != self.account {
            return None;
        }
        origin
            .path
            .strip_prefix(&self.path)
            .filter(|s| s.is_empty() || s.starts_with('/'))
    }
}
enum Outcome {
    Compared(compare::Comparison),
    Listed(Vec<Entry>),
    Loaded(PathBuf, tempfile::TempDir, Hash),
    Written(Hash),
    Trust(String),
    Done,
}
struct TransferLog {
    time: String,
    account: String,
    operation: &'static str,
    source: String,
    target: String,
    skipped: bool,
    error: Option<String>,
}
struct Running {
    #[cfg(windows)]
    worker: Option<std::thread::JoinHandle<()>>,
    job: Job,
    rx: mpsc::Receiver<Result<Outcome>>,
    progress: Arc<Progress>,
    start: Instant,
}
struct FileRow {
    depth: usize,
    parent: Arc<str>,
    entry: Option<usize>,
}

impl FileRow {
    fn get<'a>(&self, view: &'a View) -> Option<&'a Entry> {
        let entries = if self.parent.as_ref() == view.dir {
            &view.rows
        } else {
            view.branches.get(self.parent.as_ref())?
        };
        entries.get(self.entry?)
    }
}

#[derive(Default)]
struct View {
    // Single transient breadcrumb listing, scoped to this account.
    siblings: Option<(String, Vec<Entry>)>,
    visible: std::cell::OnceCell<Vec<FileRow>>,
    offset: f32,
    restore_offset: bool,
    dir: String,
    rows: Vec<Entry>,
    branches: HashMap<String, Vec<Entry>>,
    // Breadth-first listing, only for an already connected file pane.
    expansion: std::collections::VecDeque<String>,
    expanding_path: Option<String>,
    cancelled_path: Option<String>,
    filter: String,
    hidden: bool,
    selected: String,
    marked: std::collections::HashSet<String>,
    anchor: String,
    scroll_to_selection: bool,
    clipboard: Option<RemoteClipboard>,
}

struct RemoteClipboard {
    source: String,
    cut: bool,
}

pub(crate) const fn clipboard_event(event: &egui::Event) -> bool {
    match event {
        egui::Event::Copy | egui::Event::Cut | egui::Event::Paste(_) => true,
        egui::Event::Key {
            key: egui::Key::C | egui::Key::X | egui::Key::V,
            modifiers,
            pressed: true,
            ..
        } => (modifiers.ctrl || modifiers.command) && !modifiers.shift && !modifiers.alt,
        _ => false,
    }
}

type DownloadItems = Arc<Vec<(String, bool)>>;

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct RemoteItem {
    pub(crate) account: String,
    pub(crate) path: String,
    pub(crate) dir: bool,
    group: Option<DownloadItems>,
}
impl RemoteItem {
    pub(crate) fn count(&self) -> usize {
        self.group.as_ref().map_or(1, |items| items.len())
    }
}
impl View {
    fn stop_expansion(&mut self) {
        self.expansion.clear();
        if let Some(p) = self.expanding_path.take() {
            self.cancelled_path = Some(p);
        }
    }
    fn expanded(&mut self, path: &str, rows: Vec<Entry>) {
        if self.cancelled_path.as_deref() == Some(path) {
            self.cancelled_path = None;
            return;
        }
        if self.expanding_path.as_deref() == Some(path) {
            self.expanding_path = None;
        }
        self.visible.take();
        if self.dir == path {
            self.rows = rows;
        } else if self.contains_directory(path) {
            self.branches.insert(path.to_owned(), rows);
        }
    }

    fn reveal_file(&mut self, path: &str) -> bool {
        let parent = parent_dir(path);
        let rows = if self.dir == parent {
            Some(&self.rows)
        } else {
            self.branches.get(parent)
        };
        let name = path.rsplit('/').next();
        if !rows.is_some_and(|rows| rows.iter().any(|e| !e.dir && Some(e.name.as_str()) == name)) {
            return false;
        }
        self.filter.clear();
        self.visible.take();
        self.hidden |= path.split('/').any(|part| part.starts_with('.'));
        self.marked.clear();
        self.anchor.clear();
        path.clone_into(&mut self.selected);
        self.scroll_to_selection = true;
        true
    }
    fn contains_directory(&self, path: &str) -> bool {
        let parent = parent_dir(path);
        let rows = if parent == self.dir {
            Some(&self.rows)
        } else {
            self.branches.get(parent)
        };
        rows.is_some_and(|rows| {
            rows.iter()
                .any(|e| e.dir && path.rsplit('/').next() == Some(e.name.as_str()))
        })
    }
    fn collapse(&mut self, path: &str) {
        self.stop_expansion();
        self.visible.take();
        if path == self.dir {
            self.branches.clear();
            return;
        }
        self.branches
            .retain(|p, _| p != path && !p.strip_prefix(path).is_some_and(|s| s.starts_with('/')));
    }
}
#[derive(Default)]
#[allow(clippy::struct_excessive_bools)]
pub(crate) struct Remote {
    #[cfg(windows)]
    pub(crate) work: work::Workspace,
    #[cfg(windows)]
    pub(crate) api: api::Manager,
    #[cfg(windows)]
    pub(crate) db: database::Workspace,
    links: links::State,
    pub(crate) desktop: desktop::Desktop,
    pub(crate) edit_favorite: Option<(String, Option<String>)>,
    pub(crate) folder_prefs_changed: bool,
    peer: Option<String>,
    ftp_panel: crate::groups::Panel,
    ftp_filter: String,
    #[cfg(windows)]
    draft_ftp_group: Option<(String, String)>,
    comparison: Option<compare::Comparison>,
    #[cfg(windows)]
    pub(crate) ssh: ui::ssh::Workspace,
    accounts: Vec<Account>,
    store_error: Option<String>,
    rename_account: Option<rename::Prompt>,
    checked: bool,
    pub(crate) show_queue: bool,
    pub(crate) hide_transfers: bool,
    history: VecDeque<TransferLog>,
    // Offsets from the oldest record stay valid when new rows arrive at the front.
    problems: Vec<usize>,
    problems_only: bool,
    failure_notice: Option<String>,
    focus_name: bool,
    #[cfg(windows)]
    type_icons: Option<crate::shell_icons::Icons>,
    paired: Option<PathBuf>,
    save_as: Option<ui::SaveTarget>,
    filter: String,
    pub(crate) quick: HashMap<PathBuf, (String, String)>,
    manager: bool,
    manager_scope: profiles_text::Scope,
    archive: bool,
    text_edit: Option<profiles_text::Edit>,
    draft: Option<Account>,
    legacy: Option<PathBuf>,
    legacy_pass: zeroize::Zeroizing<String>,
    include: bool,
    imports: Vec<Account>,
    selected: Vec<String>,
    pub(crate) active: Option<String>,
    parked_account: Option<String>,
    views: HashMap<String, View>,
    pub(super) requested_file: Option<(String, String)>,
    queue: VecDeque<Job>,
    running: Option<Running>,
    confirm: Option<Job>,
    trust: Option<(Job, String)>,
    failed: Option<Job>,
    message: String,
    pub(crate) drag_pos: Option<egui::Pos2>,
    drop_target: Option<(egui::Rect, String, String)>,
    pub(crate) accounts_panel: bool,
    pub(crate) exit_after_replace: bool,
    new_name: String,
    rename: Option<(String, String, NameMode)>,
    remove: Option<String>,
    login: Option<Job>,
    login_secret: zeroize::Zeroizing<String>,
    remember_login: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum NameMode {
    Rename,
    Create,
    File,
    Folder,
}
#[cfg(windows)]
impl Remote {
    pub(crate) fn sheet_profiles(&self) -> Vec<(String, String)> {
        let mut profiles = self.work.sheet_profiles();
        profiles.extend(self.accounts.iter().map(|a| {
            (
                format!("a:{}", a.id),
                format!("{} · {}", a.protocol.label(), a.name),
            )
        }));
        profiles
    }
    pub(crate) fn sheet_credentials(&self, ui: &mut egui::Ui, key: &str) {
        if let Some(id) = key.strip_prefix("a:")
            && let Some(a) = self.get(id)
        {
            a.copy_fields().menu(ui);
        } else if let Some(id) = key.strip_prefix("w:") {
            self.work.sheet_credentials(ui, id);
        }
    }
}
#[cfg(windows)]
impl RustdownApp {
    pub(crate) fn open_sheet_link(&mut self, key: &str) -> Result<()> {
        let missing = "Kayıt bulunamadı. Bağlantıyı yeniden seçin.";
        if let Some(id) = key.strip_prefix("w:") {
            self.remote
                .work
                .sheet_open(id)
                .then_some(())
                .ok_or_else(|| missing.to_owned())
        } else if let Some(id) = key.strip_prefix("a:") {
            let a = self.remote.get(id).ok_or(missing)?;
            if a.protocol == Protocol::Ssh {
                self.remote.ssh.open(id, None, false);
            } else {
                if self.remote.active.as_deref() != Some(id) {
                    self.remote.open_panel(id.into());
                }
                self.show_remote_sidebar();
            }
            Ok(())
        } else if key.starts_with("https://") || key.starts_with("http://") {
            self.remote.work.connect(work::Kind::Browser, key)
        } else {
            Err(missing.into())
        }
    }
}
impl Remote {
    fn get(&self, id: &str) -> Option<&Account> {
        self.accounts.iter().find(|a| a.id == id)
    }
    fn save(&mut self) -> bool {
        if let Some(e) = &self.store_error {
            self.message.clone_from(e);
            return false;
        }
        #[cfg(windows)]
        let saved = vault_path().and_then(|p| {
            let mut candidate = self.work.book.clone();
            candidate.sync_directory();
            vault::save_store(&p, &self.accounts, &candidate)?;
            if !self
                .work
                .book
                .directory
                .same_assignments(&candidate.directory)
            {
                self.work.organizer.forget_moves();
            }
            self.work.book = candidate;
            self.work.organizer.invalidate();
            Ok(())
        });
        #[cfg(not(windows))]
        let saved = vault_path().and_then(|p| vault::save_local(&p, &self.accounts));
        match saved {
            Ok(()) => true,
            Err(e) => {
                self.message = e;
                false
            }
        }
    }
    pub(crate) fn read_only_account(&self, id: &str) -> bool {
        self.get(id).is_some_and(|a| a.readonly)
    }
    pub(crate) fn writing(&self, tab: u64) -> bool {
        self.running
            .as_ref()
            .is_some_and(|r| r.job.action.tab() == Some(tab))
            || self
                .trust
                .as_ref()
                .is_some_and(|(j, _)| j.action.tab() == Some(tab))
            || self
                .queue
                .iter()
                .chain(&self.confirm)
                .chain(&self.login)
                .any(|j| j.action.tab() == Some(tab))
    }
    pub(crate) fn keep_window_open(&self) -> bool {
        #[cfg(windows)]
        if self.ssh.keep_window_open() {
            return true;
        }
        self.panel_open() || self.running.is_some() || !self.queue.is_empty()
    }

    pub(crate) const fn panel_open(&self) -> bool {
        self.accounts_panel || self.active.is_some()
    }
    pub(crate) fn leave_panel(&mut self) -> bool {
        let open = self.panel_open();
        self.accounts_panel = false;
        if open {
            self.parked_account = self.active.take();
            if let Some(view) = self
                .parked_account
                .as_ref()
                .and_then(|id| self.views.get_mut(id))
            {
                view.restore_offset = true;
            }
        }
        self.drop_target = None;
        open
    }
    pub(crate) fn resume_panel(&mut self) {
        self.accounts_panel = true;
        if self.active.is_none() {
            self.active = self.parked_account.take().filter(|id| {
                self.get(id)
                    .is_some_and(|a| a.visible && a.protocol != Protocol::Ssh)
                    && (self.views.contains_key(id) || self.busy(id))
            });
        }
    }
    pub(crate) fn cancel_current(&mut self) -> bool {
        let Some(run) = self.running.take() else {
            return true;
        };
        if !run.progress.stop() {
            self.running = Some(run);
            return false;
        }
        #[cfg(windows)]
        if let Some(worker) = &run.worker {
            crate::win_ffi::interrupt_transfer(worker);
        }
        tr!("Cancelled", "İptal edildi").clone_into(&mut self.message);
        self.log_transfer(&run.job, Some(&run.progress), Some(self.message.clone()));
        true
    }
    pub(crate) fn disconnect_all(&mut self) -> bool {
        self.hold_links(None);
        self.desktop.places = self.locations();
        self.peer = None;
        self.comparison = None;
        self.cancel_queue(None);
        self.confirm = None;
        self.login = None;
        self.login_secret = zeroize::Zeroizing::default();
        self.trust = None;
        self.failed = None;
        self.failure_notice = None;
        self.drop_target = None;
        self.rename = None;
        self.save_as = None;
        self.views.clear();
        self.parked_account = None;
        self.active = None;
        for account in &mut self.accounts {
            if !account.remember {
                account.secret.clear();
            }
        }
        self.cancel_current()
    }
    pub(crate) fn stop_for_exit(&mut self) -> bool {
        if self.desktop.stopping() {
            self.exit_after_replace = true;
            return false;
        }
        #[cfg(windows)]
        if !self.ssh.confirm_exit() {
            return false;
        }
        self.manager = false;
        self.text_edit = None;
        self.draft = None;
        self.archive = false;
        self.exit_after_replace = !self.disconnect_all();
        !self.exit_after_replace
    }
    fn busy(&self, id: &str) -> bool {
        self.running.as_ref().is_some_and(|r| r.job.account == id)
            || self
                .queue
                .iter()
                .chain(&self.confirm)
                .chain(&self.login)
                .any(|j| j.account == id)
            || self.trust.as_ref().is_some_and(|(j, _)| j.account == id)
    }
    fn enqueue(&mut self, id: &str, path: String, action: Action) {
        if !valid_path(&path)
            || (action.tab().is_some() && path.ends_with('/'))
            || self.queue.len() >= 1000
        {
            self.message = tr!(
                "Invalid path or full queue",
                "Geçersiz yol veya kuyruk dolu"
            )
            .into();
            return;
        }
        if action.writes() && self.get(id).is_none_or(|a| a.readonly) {
            self.message = tr!("Read only", "Salt okunur").into();
            return;
        }
        if let Some(tab) = action.tab()
            && self.writing(tab)
        {
            self.message = tr!("Transfer in progress", "Aktarım sürüyor").into();
            return;
        }
        let job = Job {
            account: id.to_string(),
            path,
            action,
        };
        // Restoring expanded folders can queue a long tail of directory reads.
        // A user download can pass those reads, but never a pending write.
        if matches!(
            job.action,
            Action::Download(_) | Action::DownloadTree(_) | Action::DownloadMany(..)
        ) {
            let trailing = self
                .queue
                .iter()
                .rev()
                .take_while(|j| matches!(j.action, Action::Expand))
                .count();
            self.queue.insert(self.queue.len() - trailing, job);
        } else {
            self.queue.push_back(job);
        }
    }
    pub(crate) fn reveal_file(&mut self, id: &str, path: &str) -> bool {
        if self.get(id).is_none() {
            return false;
        }
        self.accounts_panel = true;
        self.active = Some(id.to_owned());
        if self.views.get_mut(id).is_some_and(|v| v.reveal_file(path)) {
            return true;
        }
        // Only list the parent. No download, upload or reconnect for a cached file.
        let pending = self
            .running
            .iter()
            .map(|run| &run.job)
            .chain(&self.queue)
            .chain(&self.login)
            .chain(self.trust.iter().map(|(job, _)| job))
            .any(|job| {
                job.account == id && matches!(&job.action, Action::Reveal(file) if file == path)
            });
        if !pending {
            self.enqueue(
                id,
                parent_dir(path).to_owned(),
                Action::Reveal(path.to_owned()),
            );
        }
        true
    }
    pub(crate) fn refresh_folder(&mut self, id: &str, path: String) {
        if self.active.as_deref() != Some(id) || self.busy(id) {
            return;
        }
        if self
            .views
            .get(id)
            .is_some_and(|v| v.dir == path || v.contains_directory(&path))
        {
            self.enqueue(id, path, Action::Expand);
        }
    }
    fn browse(&mut self, id: &str, path: String) {
        self.enqueue(id, path, Action::List);
    }
    fn last_dir(&self, a: &Account) -> String {
        self.desktop
            .places
            .sessions
            .get(&a.id)
            .filter(|v| valid_path(&v.dir))
            .map_or_else(|| a.root.clone(), |v| v.dir.clone())
    }
    pub(crate) fn locations(&self) -> desktop::Places {
        let mut places = self.desktop.places.clone();
        if let Some(id) = self.active.as_ref().or(self.parked_account.as_ref()) {
            places.account = Some(id.clone());
        }
        for (id, v) in &self.views {
            let mut expanded: Vec<_> = v.branches.keys().cloned().collect();
            expanded.sort();
            expanded.truncate(128);
            places.sessions.insert(
                id.clone(),
                desktop::Location {
                    dir: v.dir.clone(),
                    expanded,
                    selected: (!v.selected.is_empty()).then(|| v.selected.clone()),
                    offset: v.offset.max(0.) as u32,
                },
            );
        }
        places
    }
    pub(crate) fn tab_tooltip(&self, id: &str) -> String {
        self.get(id).map_or_else(String::new, |a| {
            format!(
                "{}  ·  {}\n{}:{}",
                a.name,
                a.protocol.label(),
                a.host,
                a.port
            )
        })
    }
    fn ftp_row(&self, a: &Account) -> bool {
        (a.visible && a.protocol != Protocol::Ssh) || self.active.as_ref() == Some(&a.id)
    }
    pub(crate) fn has_tab(&self) -> bool {
        self.accounts.iter().all(|a| a.protocol == Protocol::Ssh)
            || self.accounts.iter().any(|a| self.ftp_row(a))
    }
    pub(crate) fn labels(&self) -> Vec<(String, String)> {
        self.accounts
            .iter()
            .filter(|a| self.ftp_row(a))
            .map(|a| (a.id.clone(), a.name.clone()))
            .collect()
    }
    pub(crate) fn open_panel(&mut self, id: String) {
        self.accounts_panel = true;
        if self.active.as_ref() == Some(&id) {
            // Folding the account row is navigation. Only the explicit
            // disconnect controls should interrupt transfers and folder links.
            self.active = None;
            if !self.views.contains_key(&id) {
                self.queue
                    .retain(|j| j.account != id || !matches!(j.action, Action::List));
            }
            return;
        }
        if !self.busy(&id)
            && !self.views.contains_key(&id)
            && let Some(a) = self.get(&id)
        {
            self.browse(&id, self.last_dir(a));
        }
        self.active = Some(id);
    }
    fn connect_startup(&mut self) {
        for index in 0..self.accounts.len() {
            let account = &self.accounts[index];
            if account.protocol != Protocol::Ssh
                && account.startup
                && account.visible
                && !account.needs_login()
            {
                let id = account.id.clone();
                let path = self.last_dir(account);
                if self.active.is_none() || self.desktop.places.account.as_ref() == Some(&id) {
                    self.active = Some(id.clone());
                }
                self.browse(&id, path);
            }
        }
    }
    fn next(&mut self, ctx: &egui::Context) {
        if self.running.is_some()
            || self.desktop.modal()
            || self.failure_notice.is_some()
            || self.confirm.is_some()
            || self.trust.is_some()
            || self.login.is_some()
        {
            return;
        }
        if let Some(j) = self.queue.pop_front() {
            if j.action.requires_confirmation() {
                self.confirm = Some(j);
            } else {
                self.start(ctx, j);
            }
        }
    }
    fn start(&mut self, ctx: &egui::Context, j: Job) {
        if !self.allow_linked_job(&j) {
            return;
        }
        let Some(a) = self.get(&j.account).cloned() else {
            return;
        };
        if j.action.writes() && a.readonly {
            return;
        }
        if a.needs_login() {
            self.login_secret = zeroize::Zeroizing::default();
            self.remember_login = a.remember;
            self.login = Some(j);
            return;
        }
        let (tx, rx) = mpsc::channel();
        let mut progress = Progress::default();
        progress.conflicts.ui = Some(ctx.clone());
        if let Action::Upload(path) = &j.action
            && self.can_pair(path, &a, &j.path)
        {
            progress.offer = Some(links::Offer::new(path, &a, &j.path));
        }
        progress.conflicts.policy = std::sync::Mutex::new(match j.action {
            Action::Linked(_) => Some(server::Decision::Different),
            Action::Upload(_) | Action::UploadMany(_) | Action::Bridge(_) => a.upload_policy,
            Action::Download(_) | Action::DownloadTree(_) | Action::DownloadMany(..) => {
                a.download_policy
            }
            _ => None,
        });
        if let Action::Bridge(item) = &j.action {
            progress.source = self.get(&item.account).cloned().map(Box::new);
        }
        let progress = Arc::new(progress);
        let repaint = ctx.clone();
        let job = j.clone();
        let worker_progress = progress.clone();
        let worker = std::thread::spawn(move || {
            let _ = tx.send(execute(&a, &job, &worker_progress));
            repaint.request_repaint();
        });
        #[cfg(not(windows))]
        drop(worker);
        self.running = Some(Running {
            #[cfg(windows)]
            worker: Some(worker),
            job: j,
            rx,
            progress,
            start: Instant::now(),
        });
    }
    fn upload_selection(&mut self, id: &str, dir: &str, mut paths: Vec<PathBuf>) {
        if paths.len() > 1 {
            self.enqueue(id, dir.to_owned(), Action::UploadMany(Arc::new(paths)));
        } else if let Some(path) = paths.pop()
            && let Ok(name) = local_name(&path)
        {
            self.enqueue(id, join(dir, name), Action::Upload(path));
        }
    }
    pub(crate) fn dropped(&mut self, ctx: &egui::Context) -> bool {
        if self.work.vnc_drop(ctx, self.drag_pos) {
            return true;
        }
        let Some((rect, id, path)) = self.drop_target.clone() else {
            return false;
        };
        let Some(files) = ctx.input(|i| {
            (!i.raw.dropped_files.is_empty()
                && self
                    .drag_pos
                    .or_else(|| i.pointer.hover_pos())
                    .is_some_and(|p| rect.contains(p)))
            .then(|| i.raw.dropped_files.clone())
        }) else {
            return false;
        };
        self.upload_selection(
            &id,
            &path,
            files.into_iter().filter_map(|f| f.path).collect(),
        );
        true
    }
}
fn working_file(remote_path: &str) -> Result<(PathBuf, tempfile::TempDir)> {
    let folder = tempfile::Builder::new()
        .prefix("notepaddot-remote-")
        .tempdir()
        .map_err(err)?;
    let ext = Path::new(remote_path)
        .extension()
        .and_then(|e| e.to_str())
        .filter(|e| e.len() < 15 && e.chars().all(|c| c.is_ascii_alphanumeric()))
        .unwrap_or("txt");
    Ok((folder.path().join(format!("document.{ext}")), folder))
}

fn execute(account: &Account, job: &Job, progress: &Progress) -> Result<Outcome> {
    let mut server = match server::connect(account, progress)? {
        Connection::Verify(pin) => return Ok(Outcome::Trust(pin)),
        Connection::Ready(server) => server,
    };
    progress.check()?;
    let remote_path = &job.path;
    match &job.action {
        Action::List | Action::Reveal(_) | Action::Expand | Action::Peek => {
            return server.list(remote_path).map(Outcome::Listed);
        }
        Action::Open => {
            let (path, folder) = working_file(remote_path)?;
            let hash =
                server.download(remote_path, fs::File::create(&path).map_err(err)?, progress)?;
            if !preview::supported(&path) {
                crate::explorer_fs::check_text_file(&path)?;
            }
            return Ok(Outcome::Loaded(path, folder, hash));
        }
        Action::Download(local) => server.download_file(remote_path, local, progress)?,
        Action::Take(local) => {
            let expected = server.download(remote_path, std::io::sink(), progress)?;
            server.download_file(remote_path, local, progress)?;
            if progress.conflicts.skipped.load(Ordering::Relaxed) == 0 {
                let dest = progress.conflicts.local_copy.get().unwrap_or(local);
                if server::batch::local_hash(dest, progress)? != expected
                    || server.download(remote_path, std::io::sink(), progress)? != expected
                {
                    return Err(tr!("File changed", "Dosya değişti").into());
                }
                progress.check()?;
                server.remove(remote_path, false)?;
            }
        }
        Action::SendMove(local) => {
            if !server::batch::existing_local(local, false)? {
                return Err("path".into());
            }
            let expected = server::batch::local_hash(local, progress)?;
            server.upload_path(account, remote_path, local, progress)?;
            if progress.conflicts.skipped.load(Ordering::Relaxed) == 0 {
                let target = progress.conflicts.renamed.get().unwrap_or(remote_path);
                if server.download(target, std::io::sink(), progress)? != expected
                    || server::batch::local_hash(local, progress)? != expected
                {
                    return Err(tr!("File changed", "Dosya değişti").into());
                }
                progress.check()?;
                #[cfg(windows)]
                crate::win_ffi::explorer_operation(local, None).map_err(err)?;
                #[cfg(not(windows))]
                fs::remove_file(local).map_err(err)?;
            }
        }
        Action::Compare(local, verify) => {
            return compare::scan(
                &mut server,
                &account.id,
                remote_path,
                local,
                *verify,
                progress,
            )
            .map(Outcome::Compared);
        }
        Action::DownloadMany(dir, items) => {
            server.download_roots(account, items, dir, progress)?;
        }
        Action::DownloadTree(parent) => {
            server.download_tree(account, remote_path, parent, progress)?;
        }
        Action::Upload(local) => server.upload_path(account, remote_path, local, progress)?,
        Action::Linked(batch) => server.sync_linked(account, batch, progress)?,
        Action::UploadMany(files) => server.upload_many(account, remote_path, files, progress)?,
        Action::Bridge(item) => {
            let source = progress
                .source
                .as_deref()
                .filter(|a| a.id == item.account && !a.needs_login())
                .ok_or_else(|| {
                    tr!("Connect to source first", "Önce kaynak sunucuya bağlanın").to_owned()
                })?;
            let Connection::Ready(mut input) = server::connect(source, progress)? else {
                return Err(tr!(
                    "Verify the source server first",
                    "Önce kaynak sunucuyu doğrulayın"
                )
                .into());
            };
            let folder = tempfile::tempdir().map_err(err)?;
            let name = item
                .path
                .rsplit('/')
                .next()
                .filter(|s| server::windows_component(s))
                .ok_or("path")?;
            let stage = folder.path().join(name);
            if item.dir {
                input.download_tree(source, &item.path, folder.path(), progress)?;
            } else {
                input.download_file(&item.path, &stage, progress)?;
            }
            drop(input);
            progress.check()?;
            server.upload_path(account, remote_path, &stage, progress)?;
        }
        Action::SaveAs(Some(_), text, enc, _) => {
            // Prepare the tab's private working file before publishing on the server.
            let (path, folder) = working_file(remote_path)?;
            crate::disk::io::atomic_write_text(&path, text, *enc).map_err(err)?;
            let Some(hash) = server.publish_transfer(
                remote_path,
                fs::File::open(&path).map_err(err)?,
                tr!("Save to FTP/SFTP…", "FTP/SFTP’ye kaydet…"),
                progress,
            )?
            else {
                return Ok(Outcome::Done);
            };
            return Ok(Outcome::Loaded(path, folder, hash));
        }
        Action::SaveAs(None, text, enc, _) => {
            let bytes = enc.checked(text).map_err(err)?;
            server.publish_transfer(
                remote_path,
                std::io::Read::chain(enc.bom(), bytes.as_ref()),
                tr!("Save remote copy", "Sunucuda farklı kaydet"),
                progress,
            )?;
        }
        Action::Save(_, text, enc, hash) => {
            let bytes = enc.checked(text).map_err(err)?;
            return server
                .publish(
                    remote_path,
                    std::io::Read::chain(enc.bom(), bytes.as_ref()),
                    Some(*hash),
                    progress,
                )
                .map(Outcome::Written);
        }
        Action::Large(_, path, hash) => {
            return server
                .publish(
                    remote_path,
                    fs::File::open(path).map_err(err)?,
                    Some(*hash),
                    progress,
                )
                .map(Outcome::Written);
        }
        Action::Mkdir => server.mkdir(remote_path)?,
        Action::Delete(true) => server.remove_tree(account, remote_path, progress)?,
        Action::Delete(false) => server.remove(remote_path, false)?,
        Action::Move(new) | Action::Copy(new) => {
            server.relocate(
                account,
                remote_path,
                new,
                matches!(job.action, Action::Copy(_)),
                progress,
            )?;
        }
        Action::Rename(new) => {
            server.rename_new(remote_path, new, progress)?;
        }
        Action::New => {
            let (path, folder) = working_file(remote_path)?;
            fs::File::create(&path).map_err(err)?;
            let hash = server.publish(remote_path, std::io::empty(), None, progress)?;
            return Ok(Outcome::Loaded(path, folder, hash));
        }
    }
    Ok(Outcome::Done)
}
impl RustdownApp {
    pub(crate) fn remote_save(&mut self, index: usize) {
        let tab = &self.tabs[index];
        if tab.media.is_some() {
            return;
        }
        let Some(o) = &tab.remote else {
            return;
        };
        let action = if let Some(reader) = &tab.reader {
            if reader.editing() || !tab.doc.dirty {
                return;
            }
            let Some(p) = tab.doc.path.clone() else {
                return;
            };
            Action::Large(tab.id, p, o.hash)
        } else {
            Action::Save(tab.id, tab.doc.text.clone(), tab.encoding, o.hash)
        };
        if self
            .remote
            .failed
            .as_ref()
            .is_some_and(|j| j.action.tab() == Some(tab.id))
        {
            self.remote.failed = None;
        }
        self.remote.enqueue(&o.account, o.path.clone(), action);
    }
    pub(crate) fn remote_frame(&mut self, ctx: &egui::Context) {
        #[cfg(windows)]
        if let Some(message) = credentials::take_notice(ctx) {
            self.notify(ctx, message);
        }
        if let Some((id, path)) = self.remote.requested_file.take() {
            self.open_remote(&id, path);
        }
        #[cfg(windows)]
        {
            self.remote.drag_pos = if !self.remote.dialog_open()
                && ctx.input(|i| !i.raw.hovered_files.is_empty() || !i.raw.dropped_files.is_empty())
            {
                ctx.request_repaint_after(Duration::from_millis(30));
                self.windows.drop_position(ctx.pixels_per_point())
            } else {
                None
            };
        }
        if !self.remote.checked {
            self.remote.checked = true;
            #[cfg(windows)]
            let loaded =
                vault_path()
                    .and_then(|path| vault::load_store(&path))
                    .map(|(accounts, book)| {
                        self.remote.work.book = book;
                        self.remote.work.book.sync_directory();
                        self.remote.work.organizer.invalidate();
                        self.remote.work.book.compact_history();
                        accounts
                    });
            #[cfg(not(windows))]
            let loaded = vault_path().and_then(|path| vault::load_local(&path));
            match loaded {
                Ok(accounts) => {
                    self.remote.accounts = accounts;
                    if self.windows.is_primary() {
                        self.remote.connect_startup();
                        if self.remote.active.is_some() {
                            self.show_remote_sidebar();
                        }
                    }
                }
                Err(e) => {
                    self.remote.store_error = Some(e.clone());
                    self.remote.message = e;
                }
            }
        }
        if let Some(r) = self.remote.running.take() {
            match r.rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => {
                    self.remote.running = Some(r);
                    ctx.request_repaint_after(Duration::from_millis(150));
                }
                other => {
                    let mut j = r.job;
                    if matches!(j.action, Action::SaveAs(..))
                        && let Some(actual) = r.progress.conflicts.renamed.get()
                    {
                        j.path.clone_from(actual);
                    }
                    let id = &j.account;
                    let path = &j.path;
                    let Some(a) = self.remote.get(id).cloned() else {
                        return;
                    };
                    self.remote.message = format!("✓ {} · {}", a.name, path);
                    let skipped = r.progress.conflicts.skipped.load(Ordering::Relaxed);
                    if skipped != 0 {
                        self.remote.message = format!(
                            "{} · {} {skipped}",
                            self.remote.message,
                            tr!("Skipped", "Atlandı")
                        );
                    }
                    let outcome = other.unwrap_or_else(|_| {
                        Err(tr!("Connection failed", "Bağlantı kurulamadı").to_owned())
                    });
                    self.remote.link_result(&j, &r.progress, &outcome);
                    if !matches!(outcome, Ok(Outcome::Trust(_) | Outcome::Listed(_))) {
                        self.remote.log_transfer(
                            &j,
                            Some(&r.progress),
                            outcome.as_ref().err().cloned(),
                        );
                    }
                    match outcome {
                        Err(e) => {
                            if matches!(j.action, Action::Expand)
                                && let Some(view) = self.remote.views.get_mut(id)
                            {
                                view.expansion.clear();
                                view.expanding_path = None;
                                view.cancelled_path = None;
                            }
                            self.remote.message = format!("{} · {path} · {e}", a.name);
                            #[cfg(windows)]
                            if let Action::Save(tab_id, ..) = &j.action
                                && let Some(tab) = self.tabs.iter().find(|t| t.id == *tab_id)
                                && let Some(dest) =
                                    tab.remote.as_ref().and_then(|o| o.recovery.as_ref())
                                && let Err(error) =
                                    recovery::store(dest, tab.encoding, &tab.doc.text)
                            {
                                self.remote.message.push_str(" · ");
                                self.remote.message.push_str(&error);
                            }
                            if !r.progress.cancel.load(Ordering::Relaxed) {
                                self.remote.failure_notice = Some(e);
                                self.remote.failed = Some(j);
                            }
                        }
                        Ok(Outcome::Trust(pin)) => self.remote.trust = Some((j, pin)),
                        Ok(Outcome::Compared(c)) => self.remote.comparison = Some(c),
                        Ok(Outcome::Listed(mut rows)) if matches!(j.action, Action::Peek) => {
                            if let Some(view) = self.remote.views.get_mut(id) {
                                rows.retain(|r| r.dir && !matches!(r.name.as_str(), "." | ".."));
                                view.siblings = Some((path.clone(), rows));
                            }
                        }
                        Ok(Outcome::Listed(rows)) => {
                            if !matches!(j.action, Action::Expand) {
                                self.remote.resume_connected_links(&a);
                            }
                            let restore = if matches!(j.action, Action::List)
                                && !self.remote.views.contains_key(id)
                            {
                                self.remote
                                    .desktop
                                    .places
                                    .sessions
                                    .get(id)
                                    .filter(|l| l.dir == *path)
                                    .cloned()
                            } else {
                                None
                            };
                            let v = self.remote.views.entry(id.clone()).or_default();
                            if matches!(j.action, Action::Expand) {
                                v.expanded(path, rows);
                            } else {
                                v.visible.take();
                                if v.dir != *path {
                                    // Entering a new directory sets a new search scope.
                                    v.filter.clear();
                                }
                                v.siblings = None;
                                v.expansion.clear();
                                v.expanding_path = None;
                                v.cancelled_path = None;
                                v.dir.clone_from(path);
                                v.rows = rows;
                                v.branches.clear();
                                v.marked.clear();
                                v.anchor.clear();
                                v.selected.clear();
                                v.scroll_to_selection = false;
                                if let Action::Reveal(file) = &j.action
                                    && !v.reveal_file(file)
                                {
                                    self.remote.failure_notice = Some(tr_format!(
                                        [],
                                        "{} no longer exists",
                                        "{} artık mevcut değil",
                                        file
                                    ));
                                    self.remote.failed = Some(j.clone());
                                }
                                if let Some(loc) = restore {
                                    v.selected = loc.selected.unwrap_or_default();
                                    v.offset = loc.offset as f32;
                                    v.restore_offset = true;
                                    for child in loc.expanded.into_iter().take(128).filter(|p| {
                                        p.starts_with(&format!("{}/", path.trim_end_matches('/')))
                                    }) {
                                        self.remote.enqueue(&a.id, child, Action::Expand);
                                    }
                                }
                            }
                        }
                        Ok(Outcome::Loaded(local, folder, hash)) => {
                            if matches!(j.action, Action::New) {
                                self.remote.refresh_after_write(&j);
                            }
                            if r.progress.cancel.load(Ordering::Acquire) {
                                return;
                            }
                            if let Action::SaveAs(Some(tab_id), text, enc, _) = &j.action {
                                if let Some(tab) = self
                                    .tabs
                                    .iter_mut()
                                    .find(|t| t.id == *tab_id && t.remote.is_none())
                                {
                                    tab.reset_disk_sync_state();
                                    tab.doc.disk_rev = crate::disk::io::disk_revision(&local).ok();
                                    tab.doc.image_uri_scheme =
                                        crate::default_image_uri_scheme(Some(&local));
                                    tab.doc.path = Some(local);
                                    tab.doc.base_text = text.clone();
                                    tab.original_encoding = Some(*enc);
                                    tab.doc.dirty = tab.doc.text != *text || tab.encoding != *enc;
                                    tab.remote = Some(Origin {
                                        account: id.clone(),
                                        #[cfg(windows)]
                                        recovery: recovery::location(&a, path),
                                        label: a.name,
                                        path: path.clone(),
                                        hash,
                                        folder: Arc::new(folder),
                                    });
                                    tab.bump_edit_seq();
                                }
                                self.remote.refresh_after_write(&j);
                            } else if let Some(idx) = self.tabs.iter().position(|t| {
                                t.remote
                                    .as_ref()
                                    .is_some_and(|o| o.account == *id && o.path == *path)
                            }) {
                                self.activate_tab(idx);
                                self.play_active_download();
                            } else {
                                match remote_tab(&local) {
                                    Ok(mut tab) => {
                                        if tab.text_editor()
                                            && let Some(enc) = Encoding::named(&a.codec)
                                            && tab.encoding.bom().is_empty()
                                            && !tab.encoding.is_utf8()
                                            && let Ok((text, rev, _)) =
                                                crate::disk::io::read_as(&local, 0, Some(enc))
                                        {
                                            tab.load_document(local, text, Some(rev));
                                            tab.encoding = enc;
                                            tab.original_encoding = Some(enc);
                                        }
                                        tab.remote = Some(Origin {
                                            account: id.clone(),
                                            #[cfg(windows)]
                                            recovery: recovery::location(&a, path),
                                            label: a.name,
                                            path: path.clone(),
                                            hash,
                                            folder: Arc::new(folder),
                                        });
                                        tab.mode = if tab.media.is_some() {
                                            crate::Mode::Preview
                                        } else {
                                            crate::Mode::Raw
                                        };
                                        self.add_tab(tab);
                                        self.play_active_download();
                                    }
                                    Err(e) => self.remote.message = err(e),
                                }
                            }
                        }
                        Ok(Outcome::Written(hash)) => {
                            if let Some(index) = j.action.tab().and_then(|n| self.tab_index(n)) {
                                let t = &mut self.tabs[index];
                                if let Some(o) = &mut t.remote {
                                    o.hash = hash;
                                    #[cfg(windows)]
                                    if let Some(path) = &o.recovery {
                                        let _ = fs::remove_file(path);
                                    }
                                    if let Action::Save(_, text, encoding, _) = j.action {
                                        t.doc.base_text = text;
                                        t.doc.dirty =
                                            t.doc.text != t.doc.base_text || encoding != t.encoding;
                                        if let Some(local) = &t.doc.path
                                            && crate::disk::io::atomic_write_text(
                                                local,
                                                &t.doc.base_text,
                                                encoding,
                                            )
                                            .is_ok()
                                        {
                                            t.doc.disk_rev =
                                                crate::disk::io::disk_revision(local).ok();
                                            t.original_encoding = Some(encoding);
                                        }
                                    } else {
                                        t.doc.dirty = false;
                                    }
                                }
                            }
                        }
                        Ok(Outcome::Done) => {
                            let downloaded = match &j.action {
                                Action::Download(file)
                                | Action::Take(file)
                                | Action::SendMove(file) => file.parent(),
                                Action::DownloadTree(folder) | Action::DownloadMany(folder, _) => {
                                    Some(folder.as_path())
                                }
                                _ => None,
                            };
                            if let Some(dir) = downloaded
                                && let Some(tree) = self.explorer.tree.as_mut()
                                && dir.starts_with(tree.root())
                            {
                                tree.refresh_dir(dir);
                            }
                            if let Action::Rename(new) | Action::Move(new) = &j.action {
                                for origin in self.tabs.iter_mut().filter_map(|t| t.remote.as_mut())
                                {
                                    if let Some(suffix) = j.affected_suffix(origin) {
                                        let renamed = format!("{new}{suffix}");
                                        for pending in &mut self.remote.queue {
                                            if pending.account == *id
                                                && pending.path == origin.path
                                                && pending.action.tab().is_some()
                                            {
                                                pending.path.clone_from(&renamed);
                                            }
                                        }
                                        origin.path = renamed;
                                        #[cfg(windows)]
                                        {
                                            origin.recovery = recovery::location(&a, &origin.path);
                                        }
                                    }
                                }
                            }
                            self.remote.refresh_after_write(&j);
                        }
                    }
                }
            }
        }
        if let Some(local) = self.remote.paired.take() {
            self.open_path(local);
        }
        if self.remote.exit_after_replace
            && self.remote.running.is_none()
            && !self.remote.desktop.stopping()
        {
            self.remote.exit_after_replace = false;
            self.request_exit();
            return;
        }
        self.tick_links(ctx);
        self.remote.next(ctx);
        if self.remote.confirm.is_some()
            || self.remote.login.is_some()
            || self.remote.trust.is_some()
        {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }
}

impl Remote {
    fn refresh_after_write(&mut self, job: &Job) {
        let id = &job.account;
        let Some(view) = self.views.get_mut(id) else {
            return;
        };
        if let Action::Linked(batch) = &job.action {
            // Refresh only folders already on screen, leaving selection and scroll alone.
            let dirs = batch.refresh_dirs(view);
            for dir in dirs {
                if !self.queue.iter().any(|j| {
                    j.account == *id && j.path == dir && matches!(j.action, Action::Expand)
                }) {
                    self.enqueue(id, dir, Action::Expand);
                }
            }
            return;
        }
        let path = job.path.as_str();
        let source = parent_dir(path);
        if matches!(
            job.action,
            Action::Move(_) | Action::Rename(_) | Action::Delete(_)
        ) {
            view.collapse(path);
            if view.clipboard.as_ref().is_some_and(|c| {
                c.source == path
                    || c.source
                        .strip_prefix(path)
                        .is_some_and(|s| s.starts_with('/'))
            }) {
                view.clipboard = None;
            }
        }
        let target = match &job.action {
            Action::Move(to) | Action::Copy(to) | Action::Rename(to) => to.as_str(),
            _ if job.action.writes() => path,
            _ => return,
        };
        let folder = if matches!(job.action, Action::UploadMany(_)) {
            target
        } else {
            parent_dir(target)
        };
        let show_target = view.dir == folder || view.contains_directory(folder);
        if show_target && !matches!(job.action, Action::Delete(_) | Action::UploadMany(_)) {
            target.clone_into(&mut view.selected);
        }
        if matches!(job.action, Action::Move(_))
            && source != folder
            && (view.dir == source || view.branches.contains_key(source))
        {
            self.enqueue(id, source.to_owned(), Action::Expand);
        }
        if show_target {
            self.enqueue(id, folder.to_owned(), Action::Expand);
        }
    }

    pub(crate) fn drop_local(&mut self, id: &str, path: &Path) {
        if let Some(a) = self.get(id)
            && let Ok(n) = local_name(path)
        {
            let dir = self.views.get(id).map_or(&a.root, |v| &v.dir);
            self.enqueue(id, join(dir, n), Action::Upload(path.to_path_buf()));
        }
    }
    pub(crate) fn drop_remote(&mut self, item: &RemoteItem) {
        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
            self.download_into(item, &dir);
        }
    }

    pub(crate) fn download_into(&mut self, item: &RemoteItem, dir: &Path) {
        self.download_to(item, dir, false);
    }
    pub(crate) fn download_to(&mut self, item: &RemoteItem, dir: &Path, moving: bool) {
        let Some(name) = item
            .path
            .rsplit('/')
            .next()
            .filter(|s| server::windows_component(s))
        else {
            self.failure_notice = Some(tr!("Invalid file name", "Geçersiz dosya adı").to_owned());
            self.failed = None;
            return;
        };
        let action = if let Some(items) = &item.group {
            Action::DownloadMany(dir.to_path_buf(), items.clone())
        } else if item.dir {
            Action::DownloadTree(dir.to_path_buf())
        } else if moving {
            Action::Take(dir.join(name))
        } else {
            Action::Download(dir.join(name))
        };
        self.enqueue(&item.account, item.path.clone(), action);
    }
}
impl Remote {
    pub(crate) fn index_files(&mut self, tabs: &[Tab]) {
        self.quick.clear();
        for a in &self.accounts {
            let cached = self.views.get(&a.id).into_iter().flat_map(|v| {
                std::iter::once((&v.dir, &v.rows))
                    .chain(v.branches.iter())
                    .flat_map(|(dir, rows)| {
                        rows.iter()
                            .filter(|e| !e.dir)
                            .map(move |e| join(dir, &e.name))
                    })
            });
            let open = tabs
                .iter()
                .filter_map(|t| t.remote.as_ref())
                .filter(|o| o.account == a.id)
                .map(|o| o.path.clone());
            for path in open.chain(cached) {
                let label = PathBuf::from(format!(
                    "{} · {} [{}]{}",
                    a.protocol.label(),
                    a.name,
                    a.id.chars().take(5).collect::<String>(),
                    path
                ));
                self.quick.insert(label, (a.id.clone(), path));
            }
        }
    }
}
fn remote_tab(local: &Path) -> std::io::Result<Tab> {
    if preview::supported(local) {
        let mut tab = Tab::default();
        tab.doc.path = Some(local.to_owned());
        tab.media = Some(preview::Viewer::default());
        return Ok(tab);
    }
    Tab::from_path(local.to_owned())
}
impl RustdownApp {
    fn play_active_download(&mut self) {
        let tab = self.tab_mut();
        if let (Some(media), Some(local)) = (&mut tab.media, tab.doc.path.as_deref()) {
            media.play_if_media(local);
        }
    }

    pub(crate) fn open_remote(&mut self, id: &str, path: String) {
        if let Some(i) = self.tabs.iter().position(|t| {
            t.remote
                .as_ref()
                .is_some_and(|o| o.account == id && o.path == path)
        }) {
            self.activate_tab(i);
            self.play_active_download();
        } else if !self
            .remote
            .queue
            .iter()
            .chain(self.remote.running.iter().map(|r| &r.job))
            .any(|j| j.account == id && j.path == path && matches!(j.action, Action::Open))
        {
            self.remote.enqueue(id, path, Action::Open);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn new_file_save_is_a_single_action_and_opens_the_document() -> Result<()> {
        let mut app = RustdownApp::default();
        let account = Account::new();
        let id = account.id.clone();
        app.remote.accounts.push(account);
        app.remote.checked = true;
        app.remote.rename = Some((id.clone(), "/www".into(), NameMode::File));
        app.remote.new_name = "app.php".into();
        let driver = crate::test_harness::Harness::new();
        let mut frame = |events| {
            let mut raw = crate::diagnostics::diagnostics_raw_input();
            raw.events = events;
            driver.ctx.run(raw, |ctx| app.remote_dialogs(ctx))
        };
        let _ = frame(vec![]);
        let _ = frame(vec![]);
        let out = frame(vec![]);
        let pos = crate::test_harness::find_text(&out, tr!("Save", "Kaydet"))
            .ok_or("missing save button")?
            .center();
        let _ = frame(vec![egui::Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            let _ = frame(vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            }]);
        }
        assert!(app.remote.rename.is_none());
        let job = app.remote.queue.pop_front().ok_or("no job")?;
        assert!(matches!(job.action, Action::New) && !job.action.requires_confirmation());
        assert_eq!(job.path, "/www/app.php");
        let (local, folder) = working_file(&job.path)?;
        fs::write(&local, []).map_err(err)?;
        let (tx, rx) = mpsc::channel();
        tx.send(Ok(Outcome::Loaded(local, folder, [42; 32])))
            .map_err(err)?;
        app.remote.running = Some(Running {
            #[cfg(windows)]
            worker: None,
            job,
            rx,
            progress: Arc::default(),
            start: Instant::now(),
        });
        app.remote_frame(&driver.ctx);
        let origin = app.tab().remote.as_ref().ok_or("not opened")?;
        assert_eq!(origin.account, id);
        assert_eq!(origin.path, "/www/app.php");
        assert!(!app.tab().doc.dirty && app.remote.confirm.is_none());
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    fn ftp_group_drag_never_uploads_or_changes_ssh_membership() -> Result<()> {
        use crate::test_harness::{Harness, find_text};
        let mut app = RustdownApp::default();
        let mut h = Harness::with_sidebars();
        app.explorer.pinned = true;
        let a = Account {
            name: "SFTP Fixture".into(),
            host: "test.invalid".into(),
            ..Account::new()
        };
        let id = a.id.clone();
        app.remote.accounts.push(a);
        app.remote.work.book.ftp_groups = toml::from_str("folders = ['Siteler']").map_err(err)?;
        app.remote.work.book.ssh_groups = toml::from_str("folders = ['Kabuk']").map_err(err)?;
        app.remote.work.book.ssh_groups.assign(&id, "Kabuk");
        app.remote.work.book.sync_directory();
        app.remote.resume_panel();
        app.show_remote_sidebar();
        let frame = h.settle(&mut app);
        let from = find_text(&frame, "SFTP Fixture").ok_or("profile")?.center();
        let to = find_text(&frame, "Siteler").ok_or("folder")?.center();
        h.drag(&mut app, from, to - from);
        let remote = &mut app.remote;
        remote.directory_actions(&h.ctx);
        assert_eq!(remote.work.book.ftp_groups.group(&id), "Siteler");
        assert_eq!(remote.work.book.ssh_groups.group(&id), "Kabuk");
        assert!(remote.active.is_none() && remote.queue.is_empty() && remote.running.is_none());
        remote.ftp_filter = "siteler".into();
        assert!(find_text(&h.settle(&mut app), "SFTP Fixture").is_some());
        Ok(())
    }

    #[test]
    fn closing_and_reopening_ftp_tab_preserves_the_active_tree() -> Result<()> {
        let mut app = RustdownApp::default();
        let mut h = crate::test_harness::Harness::with_sidebars();
        app.explorer.pinned = true;
        let account = Account::new();
        let id = account.id.clone();
        app.remote.accounts.push(account);
        let mut view = View {
            dir: "/site".into(),
            filter: "www".into(),
            selected: "/site/www/file40".into(),
            rows: vec![Entry {
                modified: None,
                name: "www".into(),
                dir: true,
                size: 0,
            }],
            hidden: true,
            offset: 220.,
            restore_offset: true,
            ..Default::default()
        };
        view.branches.insert(
            "/site/www".into(),
            (0..100)
                .map(|n| Entry {
                    modified: None,
                    name: format!("file{n}"),
                    dir: false,
                    size: 0,
                })
                .collect(),
        );
        app.remote.views.insert(id.clone(), view);
        app.remote.open_panel(id.clone());
        app.show_remote_sidebar();
        h.settle(&mut app);
        let y = app.remote.views[&id].offset;
        assert!(y > 0.);
        for open in [false, true] {
            let tab = h
                .ctx
                .read_response(egui::Id::new(("sidebar_tab", "ftp")))
                .ok_or("no tab")?
                .rect
                .center();
            h.click(&mut app, tab);
            h.settle(&mut app);
            assert_eq!(app.remote.panel_open(), open);
        }
        assert_eq!(app.remote.active.as_ref(), Some(&id));
        let view = &app.remote.views[&id];
        assert_eq!(view.filter, "www");
        assert_eq!(view.selected, "/site/www/file40");
        assert!(view.branches.contains_key("/site/www") && view.hidden);
        assert!((view.offset - y).abs() < 1.);
        assert!(app.remote.queue.is_empty());
        Ok(())
    }

    #[test]
    fn sidebar_drop_copies_both_ways_without_changing_accounts() -> Result<()> {
        let folder = tempfile::tempdir().map_err(err)?;
        let file = folder.path().join("test.txt");
        let dest = folder.path().join("dest");
        std::fs::write(&file, "test").map_err(err)?;
        std::fs::create_dir(&dest).map_err(err)?;
        let mut h = crate::test_harness::Harness::with_sidebars();
        let mut app = RustdownApp::default();
        app.explorer.pinned = true;
        app.open_folder(folder.path());
        let account = Account::new();
        let id = account.id.clone();
        app.remote.accounts.push(account);
        app.remote.views.insert(
            id.clone(),
            View {
                dir: "/www".into(),
                rows: vec![
                    Entry {
                        modified: None,
                        name: "inbox".into(),
                        dir: true,
                        size: 0,
                    },
                    Entry {
                        modified: None,
                        name: "out.txt".into(),
                        dir: false,
                        size: 5,
                    },
                ],
                ..Default::default()
            },
        );
        app.remote.open_panel(id.clone());
        app.show_remote_sidebar();
        h.settle(&mut app);
        let center = |h: &crate::test_harness::Harness, widget| {
            h.ctx
                .read_response(widget)
                .map(|r| r.rect.center())
                .ok_or_else(|| format!("missing {widget:?}"))
        };
        let local = |path: &Path| egui::Id::new(("explorer_row", true, path));
        let remote = |path: &str| egui::Id::new(("ftp_entry", &id, path));
        for _ in 0..60 {
            h.settle(&mut app);
            if h.ctx.read_response(local(&file)).is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let source = center(&h, local(&file))?;
        let inbox = center(&h, remote("/www/inbox"))?;
        assert!(source.x < inbox.x);
        h.drag(&mut app, source, inbox - source);
        let up = app.remote.queue.pop_front().ok_or("missing upload")?;
        assert_eq!(up.account, id);
        assert_eq!(up.path, "/www/inbox/test.txt");
        assert!(matches!(up.action, Action::Upload(p) if p == file));
        for (name, tree) in [("/www/out.txt", false), ("/www/inbox", true)] {
            h.settle(&mut app);
            let from = center(&h, remote(name))?;
            let to = center(&h, local(&dest))?;
            h.drag(&mut app, from, to - from);
            let down = app.remote.queue.pop_front().ok_or("missing download")?;
            assert_eq!(down.account, id);
            assert_eq!(down.path, name);
            if tree {
                assert!(matches!(down.action, Action::DownloadTree(p) if p == dest));
            } else {
                assert!(matches!(down.action, Action::Download(p) if p == dest.join("out.txt")));
            }
        }
        assert!(app.remote.queue.is_empty() && file.exists());
        let view = app.remote.views.get_mut(&id).ok_or("no panel")?;
        view.rows.insert(
            1,
            Entry {
                name: "images".into(),
                dir: true,
                size: 0,
                modified: None,
            },
        );
        view.rows.insert(
            2,
            Entry {
                name: "scripts".into(),
                dir: true,
                size: 0,
                modified: None,
            },
        );
        view.visible.take();
        for (modifier, names) in [
            (egui::Modifiers::CTRL, vec!["/www/inbox", "/www/scripts"]),
            (
                egui::Modifiers::SHIFT,
                vec!["/www/inbox", "/www/images", "/www/scripts"],
            ),
        ] {
            let view = app.remote.views.get_mut(&id).ok_or("no panel")?;
            view.selected.clear();
            view.marked.clear();
            view.anchor.clear();
            h.settle(&mut app);
            for (name, modifiers) in [
                ("/www/inbox", egui::Modifiers::CTRL),
                ("/www/scripts", modifier),
            ] {
                let pos = center(&h, remote(name))?;
                h.wait(0.6);
                h.hover(&mut app, pos);
                for pressed in [true, false] {
                    h.frame_modified(
                        &mut app,
                        vec![egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers,
                        }],
                        modifiers,
                    );
                }
                assert!(
                    app.remote.queue.is_empty(),
                    "Selection must not expand folders"
                );
            }
            h.settle(&mut app);
            let from = center(&h, remote("/www/inbox"))?;
            let to = center(&h, local(&dest))?;
            h.drag(&mut app, from, to - from);
            let job = app.remote.queue.pop_front().ok_or("missing group")?;
            let Action::DownloadMany(folder, items) = job.action else {
                return Err("expected group".into());
            };
            assert_eq!(folder, dest);
            assert_eq!(
                items
                    .iter()
                    .filter(|t| t.1)
                    .map(|t| t.0.as_str())
                    .collect::<Vec<_>>(),
                names
            );
            assert!(app.remote.queue.is_empty());
        }
        // Dwell without releasing the mouse, then drop onto a nested child.
        let from = center(&h, remote("/www/out.txt"))?;
        let to = center(&h, local(&dest))?;
        let sub = dest.join("inner");
        fs::create_dir(&sub).map_err(err)?;
        h.hover(&mut app, from);
        h.button(&mut app, from, egui::PointerButton::Primary, true);
        h.hover(&mut app, to);
        h.hover(&mut app, to);
        h.wait(0.8);
        h.hover(&mut app, to);
        for _ in 0..50 {
            h.settle(&mut app);
            if h.ctx.read_response(local(&sub)).is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let inside = center(&h, local(&sub))?;
        h.hover(&mut app, inside);
        h.button(&mut app, inside, egui::PointerButton::Primary, false);
        let j = app.remote.queue.pop_front().ok_or("nested drop")?;
        assert!(matches!(j.action, Action::Download(p) if p==sub.join("out.txt")));
        let from = center(&h, local(&file))?;
        let to = center(&h, remote("/www/inbox"))?;
        h.hover(&mut app, from);
        h.button(&mut app, from, egui::PointerButton::Primary, true);
        h.hover(&mut app, to);
        h.hover(&mut app, to);
        h.wait(0.8);
        h.hover(&mut app, to);
        let j = app.remote.queue.pop_front().ok_or("remote dwell")?;
        assert!(matches!(j.action, Action::Expand) && j.path == "/www/inbox");
        h.button(&mut app, to, egui::PointerButton::Primary, false);
        Ok(())
    }

    #[test]
    fn downloads_can_pass_pending_expansions_but_not_writes() {
        let mut remote = Remote::default();
        let a = Account::new();
        let id = a.id.clone();
        remote.accounts.push(a);
        remote.enqueue(&id, "/dir".into(), Action::Expand);
        remote.enqueue(&id, "/note".into(), Action::Upload("test.txt".into()));
        remote.enqueue(&id, "/dir/sub".into(), Action::Expand);
        remote.enqueue(&id, "/dir/sub/child".into(), Action::Expand);
        remote.enqueue(&id, "/dir".into(), Action::DownloadTree("dest".into()));
        assert!(matches!(remote.queue[1].action, Action::Upload(_)));
        assert!(matches!(remote.queue[2].action, Action::DownloadTree(_)));
        assert_eq!(remote.queue[3].path, "/dir/sub");
    }

    #[test]
    fn drop_and_save_keep_their_own_account_even_after_a_panel_switch() -> Result<()> {
        let mut app = RustdownApp::default();
        let mut live = Account::new();
        live.name = "Live".into();
        live.visible = false;
        let mut staging = Account::new();
        staging.name = "Stage".into();
        app.remote.accounts = vec![live.clone(), staging.clone()];
        assert_eq!(
            app.remote.labels(),
            vec![(staging.id.clone(), staging.name)]
        );
        app.remote.active = Some(staging.id.clone());
        let folder = tempfile::tempdir().map_err(err)?;
        let file = folder.path().join("tr.php");
        fs::write(&file, b"sample").map_err(err)?;
        let mut tab = Tab::from_path(file.clone()).map_err(err)?;
        tab.remote = Some(Origin {
            account: live.id.clone(),
            label: live.name,
            path: "/tr.php".into(),
            hash: [1; 32],
            #[cfg(windows)]
            recovery: None,
            folder: Arc::new(folder),
        });
        app.add_tab(tab);
        let ctx = egui::Context::default();
        let input = egui::RawInput {
            dropped_files: vec![egui::DroppedFile {
                path: Some(file),
                ..Default::default()
            }],
            ..Default::default()
        };
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(180.0, 500.0));
        app.remote.drop_target = Some((rect, staging.id.clone(), "/web".into()));
        app.remote.drag_pos = Some(rect.center());
        let _ = ctx.run(input, |ctx| {
            assert!(app.remote.dropped(ctx));
        });
        assert_eq!(app.remote.queue[0].account, staging.id);
        assert_eq!(app.remote.queue[0].path, "/web/tr.php");
        app.remote_save(app.active);
        assert_eq!(app.remote.queue[1].account, live.id);
        assert_eq!(app.remote.queue[1].path, "/tr.php");
        app.remote.accounts[1].readonly = true;
        app.remote
            .enqueue(&staging.id, "/blocked".into(), Action::New);
        assert_eq!(app.remote.queue.len(), 2);
        Ok(())
    }
    #[test]
    fn connection_dialogs_distinguish_forms_and_do_not_paint_passwords() {
        use crate::test_harness::{Harness, SCREEN, find_text};
        let harness = Harness::new();
        let ctx = &harness.ctx;
        for theme in [egui::Theme::Light, egui::Theme::Dark] {
            ctx.set_theme(theme);
            let mut app = RustdownApp::default();
            app.remote.manager = true;
            let mut sample = Account::new();
            sample.name = "Example".to_owned();
            sample.secret = "secret-sample".to_owned();
            sample.host = "files.example.org".to_owned();
            app.remote.accounts.push(sample.clone());
            for label in [
                "Hesapları yönet",
                "Bağlantıyı düzenle",
                "İçe aktar / Dışa aktar",
            ] {
                app.remote.draft = (label == "Bağlantıyı düzenle").then(|| sample.clone());
                app.remote.archive = label == "İçe aktar / Dışa aktar";
                let mut frame = || {
                    ctx.run(
                        egui::RawInput {
                            screen_rect: Some(SCREEN),
                            ..Default::default()
                        },
                        |ctx| app.remote_dialogs(ctx),
                    )
                };
                let _ = frame();
                let _ = frame();
                let output = frame();
                assert!(
                    find_text(&output, label).is_some_and(|rect| SCREEN.contains_rect(rect)),
                    "{label}"
                );
                assert!(find_text(&output, "secret-sample").is_none());
                if label == "Bağlantıyı düzenle" {
                    assert!(
                        find_text(&output, "Kaydet ve bağlan")
                            .is_some_and(|rect| SCREEN.contains_rect(rect))
                    );
                }
            }
        }
    }
    #[test]
    fn account_titles_drag_and_double_click_to_center() {
        use crate::test_harness::{Harness, SCREEN, find_text};
        for title in ["Hesapları yönet", "Yeni bağlantı", "İçe aktar / Dışa aktar"] {
            // Each case gets an independent click history. Otherwise the next
            // pair falls within egui's triple-click interval in simulated time.
            let harness = Harness::new();
            let mut app = RustdownApp::default();
            app.remote.manager = true;
            app.remote.draft = (title == "Yeni bağlantı").then(Account::new);
            app.remote.archive = title == "İçe aktar / Dışa aktar";
            let mut frame = |events| {
                let output = harness.ctx.run(
                    egui::RawInput {
                        events,
                        screen_rect: Some(SCREEN),
                        ..Default::default()
                    },
                    |ctx| app.remote_dialogs(ctx),
                );
                find_text(&output, title).unwrap_or(egui::Rect::NOTHING)
            };
            let _ = frame(vec![]);
            let _ = frame(vec![]);
            let heading = frame(vec![]);
            assert!(heading.is_positive(), "{title}");
            let press = |pos, pressed| egui::Event::PointerButton {
                pos,
                pressed,
                button: egui::PointerButton::Primary,
                modifiers: egui::Modifiers::NONE,
            };
            let start = heading.center();
            let end = start + egui::vec2(73., 0.);
            frame(vec![egui::Event::PointerMoved(start)]);
            frame(vec![press(start, true)]);
            frame(vec![egui::Event::PointerMoved(end)]);
            frame(vec![press(end, false)]);
            let moved = frame(vec![]);
            assert!(
                (moved.center() - end).length() < 2.,
                "{title}: {heading:?} -> {moved:?}"
            );
            for _ in 0..2 {
                frame(vec![press(end, true)]);
                frame(vec![press(end, false)]);
            }
            let centered = frame(vec![]);
            assert!(
                (centered.center() - start).length() < 2.,
                "{title}: {centered:?}"
            );
        }
    }

    #[test]
    fn direct_login_and_startup_are_scoped_to_the_chosen_account() {
        let mut remote = Remote::default();
        for protocol in [Protocol::Ftp, Protocol::Ftps, Protocol::Sftp] {
            let mut account = Account::new();
            account.protocol = protocol;
            assert!(account.needs_login());
            account.secret = "fixture".into();
            assert!(!account.needs_login());
            remote.accounts.push(account);
        }
        remote.accounts[0].visible = false;
        remote.accounts[0].startup = true;
        remote.accounts[1].startup = true;
        remote.connect_startup();
        assert_eq!(remote.queue.len(), 1);
        assert_eq!(remote.queue[0].account, remote.accounts[1].id);
        assert_eq!(remote.active.as_ref(), Some(&remote.accounts[1].id));
    }
    #[test]
    fn hidden_transfers_stay_closed_on_failure_and_show_a_separate_alert() -> Result<()> {
        use crate::test_harness::{Harness, SCREEN, find_text};
        let mut app = RustdownApp::default();
        let mut a = Account::new();
        a.name = "Test".into();
        let job = Job {
            account: a.id.clone(),
            path: "/".into(),
            action: Action::List,
        };
        app.remote.accounts.push(a);
        app.remote.checked = true;
        app.remote.hide_transfers = true;
        let (tx, rx) = mpsc::channel();
        tx.send(Err("offline".into())).map_err(err)?;
        app.remote.running = Some(Running {
            #[cfg(windows)]
            worker: None,
            job,
            rx,
            progress: Arc::default(),
            start: Instant::now(),
        });
        assert!(!app.remote.panel_visible());
        let harness = Harness::new();
        let mut frame = || {
            harness.ctx.run(
                egui::RawInput {
                    screen_rect: Some(SCREEN),
                    ..Default::default()
                },
                |ctx| {
                    app.remote_frame(ctx);
                    app.remote_status(ctx);
                    app.remote_dialogs(ctx);
                },
            )
        };
        let _ = frame();
        let _ = frame();
        let output = frame();
        assert!(find_text(&output, "İşlem başarısız").is_some());
        assert!(find_text(&output, "Yeniden dene").is_some());
        assert!(app.remote.failed.is_some());
        assert!(!app.remote.panel_visible());
        assert!(app.preferences().hide_transfers);
        app.remote.hide_transfers = false;
        app.remote.show_queue = true;
        assert!(app.remote.panel_visible());
        assert!(app.preferences().expand_transfers);
        Ok(())
    }
    #[test]
    fn remote_preview_clicks_and_read_only_tab() -> Result<()> {
        use crate::{commands::AppCommand, test_harness::Harness};
        for name in ["resim.PNG", "belge.pdf", "song.MP3", "clip.mp4"] {
            let mut app = RustdownApp::default();
            let mut a = Account::new();
            a.name = "Fixture".into();
            let id = a.id.clone();
            let path = format!("/{name}");
            app.remote.accounts.push(a);
            app.remote.active = Some(id.clone());
            app.remote.checked = true;
            app.remote.views.insert(
                id.clone(),
                View {
                    dir: "/".to_owned(),
                    rows: vec![Entry {
                        modified: None,
                        name: name.into(),
                        dir: false,
                        size: 120,
                    }],
                    ..Default::default()
                },
            );
            let harness = Harness::new();
            let ctx = &harness.ctx;
            let frame = |r: &mut Remote, events| {
                let mut raw = crate::diagnostics::diagnostics_raw_input();
                raw.events = events;
                let _ = ctx.run(raw, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| r.panel(ui));
                });
            };
            frame(&mut app.remote, vec![]);
            frame(&mut app.remote, vec![]);
            let pos = ctx
                .read_response(egui::Id::new(("ftp_entry", &id, &path)))
                .ok_or("no media row")?
                .rect
                .center();
            for double in [false, true] {
                for pressed in [true, false] {
                    frame(
                        &mut app.remote,
                        vec![
                            egui::Event::PointerMoved(pos),
                            egui::Event::PointerButton {
                                pos,
                                pressed,
                                button: egui::PointerButton::Primary,
                                modifiers: egui::Modifiers::NONE,
                            },
                        ],
                    );
                }
                assert_eq!(app.remote.views[&id].selected, path);
                assert_eq!(app.remote.requested_file.is_some(), double);
            }
            let request = app
                .remote
                .requested_file
                .take()
                .ok_or("missing open request")?;
            app.open_remote(&request.0, request.1);
            app.open_remote(&id, path.clone());
            assert_eq!(app.remote.queue.len(), 1);
            let job = app.remote.queue.pop_front().ok_or("no download")?;
            assert!(matches!(job.action, Action::Open));
            let folder = tempfile::tempdir().map_err(err)?;
            let file = folder.path().join(name);
            let original = b"\0\xff\xfe not text";
            fs::write(&file, original).map_err(err)?;
            let (tx, rx) = mpsc::channel();
            tx.send(Ok(Outcome::Loaded(file.clone(), folder, [1; 32])))
                .map_err(err)?;
            app.remote.running = Some(Running {
                #[cfg(windows)]
                worker: None,
                job,
                rx,
                progress: Arc::default(),
                start: Instant::now(),
            });
            app.remote_frame(ctx);
            assert!(app.tab().media.is_some());
            assert_eq!(app.mode, crate::Mode::Preview);
            assert!(app.tab().doc.text.is_empty());
            assert_eq!(app.tab().title(), format!("{name} · Fixture"));
            app.execute(AppCommand::Save, ctx);
            app.execute(AppCommand::Duplicate, ctx);
            app.remote_save(app.active);
            app.open_remote(&id, path);
            assert!(app.remote.queue.is_empty());
            assert_eq!(app.tabs.len(), 1);
            assert!(!app.tab().doc.dirty);
            assert_eq!(fs::read(&file).map_err(err)?, original);
            drop(app);
            assert!(!file.exists());
        }
        Ok(())
    }
    #[test]
    fn focused_nested_entry_handles_delete_and_rename_but_read_only_does_not() {
        use crate::test_harness::{Harness, SCREEN, find_text};
        for (key, readonly) in [
            (egui::Key::Delete, false),
            (egui::Key::F2, false),
            (egui::Key::Delete, true),
            (egui::Key::F2, true),
        ] {
            let harness = Harness::new();
            let mut app = RustdownApp::default();
            let mut account = Account::new();
            account.name = "Example".into();
            account.readonly = readonly;
            let id = account.id.clone();
            app.remote.accounts.push(account);
            app.remote.active = Some(id.clone());
            app.show_explorer = true;
            let mut view = View {
                dir: "/".into(),
                rows: vec![Entry {
                    modified: None,
                    name: "src".into(),
                    dir: true,
                    size: 0,
                }],
                ..Default::default()
            };
            view.branches.insert(
                "/src".into(),
                vec![Entry {
                    modified: None,
                    name: "demo2.txt".into(),
                    dir: false,
                    size: 100,
                }],
            );
            app.remote.views.insert(id, view);
            let mut frame = |events| {
                harness.ctx.run(
                    egui::RawInput {
                        screen_rect: Some(SCREEN),
                        events,
                        ..Default::default()
                    },
                    |ctx| {
                        app.handle_keyboard_shortcuts(ctx);
                        app.show_explorer_panel(ctx);
                        egui::CentralPanel::default().show(ctx, |_| {});
                    },
                )
            };
            let _ = frame(vec![]);
            let _ = frame(vec![]);
            let rect = find_text(&frame(vec![]), "demo2.txt").unwrap_or(egui::Rect::NOTHING);
            assert!(rect.is_positive());
            let pos = rect.center();
            let _ = frame(vec![egui::Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                let _ = frame(vec![egui::Event::PointerButton {
                    pos,
                    pressed,
                    button: egui::PointerButton::Primary,
                    modifiers: egui::Modifiers::NONE,
                }]);
            }
            let _ = frame(vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }]);
            if readonly {
                assert!(app.remote.rename.is_none() && app.remote.queue.is_empty());
            } else if key == egui::Key::Delete {
                assert_eq!(app.remote.queue.len(), 1);
                assert_eq!(app.remote.queue[0].path, "/src/demo2.txt");
                app.remote.next(&harness.ctx);
                assert!(app.remote.confirm.is_some() && app.remote.running.is_none());
            } else {
                assert_eq!(app.remote.new_name, "demo2.txt");
                assert!(app.remote.rename.is_some());
            }
        }
    }
    #[test]
    fn hidden_history_keeps_all_actual_routes_for_this_session() -> Result<()> {
        let mut app = RustdownApp::default();
        let remote = &mut app.remote;
        remote.hide_transfers = true;
        let mut a = Account::new();
        a.name = "Site".into();
        let job = Job {
            account: a.id.clone(),
            path: "/www".into(),
            action: Action::Upload(PathBuf::from("source")),
        };
        remote.accounts.push(a);
        let progress = Progress::default();
        for n in 0..75 {
            progress.transferred(
                &format!("source/{n}.htm"),
                &format!("/www/{n} (2).htm"),
                n == 2,
            );
        }
        remote.log_transfer(&job, Some(&progress), None);
        assert_eq!(remote.history.len(), 75);
        assert_eq!(remote.history[0].target, "/www/74 (2).htm");
        assert_eq!(remote.history[74].source, "source/0.htm");
        assert!(remote.history[72].skipped);
        let down = Job {
            account: job.account.clone(),
            path: "/www/a.htm".into(),
            action: Action::Download(PathBuf::from("saved.htm")),
        };
        remote.log_transfer(&down, None, Some("timeout".into()));
        remote.queue.push_back(job);
        remote.disconnect_all();
        assert_eq!(remote.history.len(), 77);
        assert_eq!(remote.history[1].source, "/www/a.htm");
        assert_eq!(remote.history[1].target, "saved.htm");
        assert!(remote.history[0].error.is_some());
        assert_eq!(remote.problems.len(), 2);
        remote.problems_only = true;
        assert_eq!(
            remote.history_row(0).map(|r| r.source.as_str()),
            Some("source")
        );
        assert_eq!(
            remote.history_row(1).map(|r| r.target.as_str()),
            Some("saved.htm")
        );
        assert!(remote.history_row(2).is_none());
        remote.hide_transfers = false;
        remote.show_queue = true;
        let h = crate::test_harness::Harness::new();
        let frame = |app: &mut RustdownApp| {
            h.ctx
                .run(crate::diagnostics::diagnostics_raw_input(), |ctx| {
                    app.remote_status(ctx);
                })
        };
        let _ = frame(&mut app);
        let out = frame(&mut app);
        for label in [
            tr!("Source", "Kaynak"),
            tr!("Target", "Hedef"),
            "saved.htm",
            "/www/a.htm",
        ] {
            if crate::test_harness::find_text(&out, label).is_none() {
                return Err(label.into());
            }
        }
        app.remote.clear_history();
        assert!(!app.remote.problems_only && app.remote.problems.is_empty());
        assert!(app.remote.history.is_empty());
        assert!(Remote::default().history.is_empty());
        Ok(())
    }
    #[test]
    fn transfers_expand_and_reserve_no_space_when_closed() {
        use crate::test_harness::{Harness, SCREEN};
        let harness = Harness::new();
        let mut app = RustdownApp::default();
        app.remote.history.push_back(TransferLog {
            time: "10:20".into(),
            skipped: false,
            source: "/Example.txt".into(),
            account: "Test".into(),
            operation: "Open",
            target: "Example.txt".into(),
            error: None,
        });
        let mut height = |expanded, hidden| {
            app.remote.hide_transfers = hidden;
            app.remote.show_queue = expanded;
            let mut reserved = 0.;
            for _ in 0..3 {
                let _ = harness.ctx.run(
                    egui::RawInput {
                        screen_rect: Some(SCREEN),
                        ..Default::default()
                    },
                    |ctx| {
                        app.remote_status(ctx);
                        reserved = SCREEN.height() - ctx.available_rect().height();
                    },
                );
            }
            reserved
        };
        let small = height(false, false);
        assert!((25.0..55.).contains(&small), "{small}");
        let large = height(true, false);
        assert!(large > small + 70., "{large}");
        assert!(height(false, true) < 1.);
    }
    #[test]
    fn closing_a_transfer_stops_queued_work_without_skipping_unsaved_changes() {
        let mut app = RustdownApp::default();
        let a = Account::new();
        let job = Job {
            account: a.id.clone(),
            path: "/".into(),
            action: Action::List,
        };
        let (_tx, rx) = mpsc::channel();
        let progress = Arc::new(Progress::default());
        app.remote.active = Some(a.id.clone());
        app.remote.accounts.push(a);
        app.remote.running = Some(Running {
            #[cfg(windows)]
            worker: None,
            job: job.clone(),
            start: Instant::now(),
            progress: progress.clone(),
            rx,
        });
        app.remote.queue.push_back(job);
        app.tab_mut().doc.dirty = true;
        assert!(!app.begin_window_close());
        assert!(app.close_prompt.is_some());
        assert!(app.remote.queue.is_empty() && app.remote.running.is_none());
        assert!(progress.cancel.load(Ordering::Acquire));
        assert!(app.remote.active.is_none());
        app.remote.next(&egui::Context::default());
        assert!(app.remote.running.is_none());
    }
    #[test]
    fn account_selector_does_not_connect_until_a_profile_is_chosen() {
        let mut remote = Remote::default();
        let a = Account::new();
        let b = Account::new();
        remote.accounts = vec![a.clone(), b.clone()];
        remote.accounts_panel = true;
        assert!(remote.queue.is_empty());
        remote.open_panel(b.id.clone());
        assert_eq!(remote.queue.len(), 1);
        assert_eq!(remote.queue[0].account, b.id);
        remote.open_panel(b.id);
        assert!(remote.queue.is_empty() && remote.panel_open() && remote.active.is_none());
        remote.open_panel(a.id.clone());
        assert_eq!(remote.queue[0].account, a.id);
    }
    #[test]
    fn existing_remote_saves_skip_upload_confirmation_but_keep_login_and_read_only_checks() {
        let mut remote = Remote::default();
        let account = Account::new();
        let id = account.id.clone();
        assert!(account.needs_login());
        remote.accounts.push(account);
        let ctx = egui::Context::default();
        for action in [
            Action::Save(7, Arc::new("edited".into()), Encoding::Utf8, [1; 32]),
            Action::Large(7, PathBuf::from("large.txt"), [2; 32]),
        ] {
            assert!(action.writes());
            remote.enqueue(&id, "/src/file.txt".into(), action.clone());
            remote.next(&ctx);
            assert!(remote.confirm.is_none() && remote.running.is_none());
            assert!(remote.login.take().is_some_and(|j| {
                j.account == id && j.path == "/src/file.txt" && j.action.tab() == Some(7)
            }));
            remote.accounts[0].readonly = true;
            remote.enqueue(&id, "/src/file.txt".into(), action);
            assert!(remote.queue.is_empty());
            remote.accounts[0].readonly = false;
        }
        for action in [
            Action::New,
            Action::Mkdir,
            Action::SaveAs(None, Arc::new(String::new()), Encoding::Utf8, "doc".into()),
            Action::Upload(PathBuf::from("new.txt")),
        ] {
            assert!(!action.requires_confirmation());
            remote.enqueue(&id, "/src/file.txt".into(), action);
            remote.next(&ctx);
            assert!(remote.confirm.is_none() && remote.login.take().is_some());
        }
        for action in [Action::Upload(PathBuf::from(".env")), Action::Delete(false)] {
            remote.enqueue(&id, "/src/file.txt".into(), action);
            remote.next(&ctx);
            assert!(remote.confirm.take().is_some());
            assert!(remote.login.is_none() && remote.running.is_none());
        }
    }

    #[test]
    fn cancel_upload_confirmation_preserves_open_folders() {
        use crate::test_harness::{Harness, SCREEN, find_text};
        let mut app = RustdownApp::default();
        let mut a = Account::new();
        a.name = "Example".into();
        let id = a.id.clone();
        app.remote.accounts.push(a);
        app.remote.active = Some(id.clone());
        let mut view = View {
            dir: "/www".into(),
            selected: "/www/src/hello.txt".into(),
            filter: "hello".into(),
            ..Default::default()
        };
        view.branches.insert("/www/src".into(), Vec::new());
        app.remote.views.insert(id.clone(), view);
        app.remote.confirm = Some(Job {
            account: id.clone(),
            path: "/www/src/hello.txt".into(),
            action: Action::Upload(PathBuf::from("hello.txt")),
        });
        let harness = Harness::new();
        let mut frame = |events| {
            harness.ctx.run(
                egui::RawInput {
                    screen_rect: Some(SCREEN),
                    events,
                    ..Default::default()
                },
                |ctx| app.remote_dialogs(ctx),
            )
        };
        let _ = frame(vec![]);
        let _ = frame(vec![]);
        let rect = find_text(&frame(vec![]), "İptal").unwrap_or(egui::Rect::NOTHING);
        assert!(rect.is_positive());
        let pos = rect.center();
        let _ = frame(vec![egui::Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            let _ = frame(vec![egui::Event::PointerButton {
                pos,
                pressed,
                button: egui::PointerButton::Primary,
                modifiers: egui::Modifiers::NONE,
            }]);
        }
        assert!(app.remote.confirm.is_none() && app.remote.running.is_none());
        assert_eq!(app.remote.active.as_ref(), Some(&id));
        assert!(
            app.remote
                .views
                .get(&id)
                .is_some_and(|v| v.branches.contains_key("/www/src")
                    && v.filter == "hello"
                    && v.selected == "/www/src/hello.txt")
        );
    }

    #[test]
    fn folder_refresh_is_scoped_to_the_active_account_and_coalesces_repeats() {
        let mut remote = Remote::default();
        let account = Account::new();
        let id = account.id.clone();
        remote.accounts.push(account);
        remote.active = Some(id.clone());
        remote.views.insert(
            id.clone(),
            View {
                dir: "/www".into(),
                rows: vec![Entry {
                    modified: None,
                    name: "src".into(),
                    dir: true,
                    size: 0,
                }],
                ..Default::default()
            },
        );
        remote.refresh_folder("another-account", "/www".into());
        remote.refresh_folder(&id, "/not-listed".into());
        assert!(remote.queue.is_empty());
        for _ in 0..2 {
            remote.refresh_folder(&id, "/www/src".into());
        }
        assert_eq!(remote.queue.len(), 1);
        assert!(remote.queue.front().is_some_and(|job| {
            job.account == id && job.path == "/www/src" && matches!(job.action, Action::Expand)
        }));
    }

    #[test]
    fn tab_reveal_reuses_remote_branches_or_requests_only_the_parent() {
        let mut remote = Remote::default();
        let account = Account::new();
        let id = account.id.clone();
        remote.accounts.push(account);
        let mut view = View {
            dir: "/www".into(),
            rows: vec![Entry {
                modified: None,
                name: "src".into(),
                dir: true,
                size: 0,
            }],
            filter: "unrelated".into(),
            ..Default::default()
        };
        view.branches.insert(
            "/www/src".into(),
            vec![Entry {
                modified: None,
                name: ".env".into(),
                dir: false,
                size: 8,
            }],
        );
        remote.views.insert(id.clone(), view);
        assert!(remote.reveal_file(&id, "/www/src/.env"));
        assert_eq!(remote.active.as_ref(), Some(&id));
        assert!(remote.queue.is_empty());
        assert!(remote.views.get(&id).is_some_and(|v| {
            v.dir == "/www"
                && v.selected == "/www/src/.env"
                && v.filter.is_empty()
                && v.hidden
                && v.scroll_to_selection
        }));
        for _ in 0..2 {
            assert!(remote.reveal_file(&id, "/other/file.txt"));
        }
        assert_eq!(remote.queue.len(), 1);
        assert!(remote.queue.front().is_some_and(|job| {
            job.account == id
                && job.path == "/other"
                && !job.action.writes()
                && matches!(&job.action, Action::Reveal(file) if file == "/other/file.txt")
        }));
        assert!(!remote.reveal_file("removed", "/other/file.txt"));
    }

    #[test]
    fn invalid_paths_and_secrets_are_blocked() {
        for name in ["..", "/", "bad\r\nname", r"C:\x", "a/b"] {
            assert!(!safe_name(name));
        }
        assert!(!valid_path("/test/../dir"));
        for n in [".env", ".env.test", ".git", "id_ed25519", "secret.pem"] {
            assert!(sensitive(n));
        }
    }
    #[test]
    fn first_server_save_keeps_later_edits_and_routes_ctrl_s_to_the_new_path() -> Result<()> {
        let mut app = RustdownApp::default();
        app.remote.checked = true;
        let a = Account::new();
        let account = a.id.clone();
        app.remote.accounts.push(a);
        let id = app.tab().id;
        let path = "/site/file.php";
        let (local, folder) = working_file(path)?;
        fs::write(&local, "before").map_err(err)?;
        let job = Job {
            account: account.clone(),
            path: path.into(),
            action: Action::SaveAs(
                Some(id),
                Arc::new("before".into()),
                Encoding::Utf8,
                "doc".into(),
            ),
        };
        let (tx, rx) = mpsc::channel();
        tx.send(Ok(Outcome::Loaded(local, folder, [42; 32])))
            .map_err(err)?;
        app.remote.running = Some(Running {
            #[cfg(windows)]
            worker: None,
            job,
            rx,
            progress: Arc::default(),
            start: Instant::now(),
        });
        app.tab_mut().doc.text = Arc::new("after".into());
        let ctx = egui::Context::default();
        app.remote_frame(&ctx);
        let tab = app.tab();
        assert_eq!(tab.doc.base_text.as_str(), "before");
        assert!(tab.doc.dirty && tab.doc.text.as_str() == "after");
        assert_eq!(tab.remote.as_ref().map(|o| o.path.as_str()), Some(path));
        app.execute(crate::commands::AppCommand::Save, &ctx);
        let job = app.remote.queue.front().ok_or("missing save")?;
        assert_eq!(job.account, account);
        assert_eq!(job.path, path);
        assert!(
            matches!(&job.action,Action::Save(_,text, _, hash) if text.as_str()=="after" && *hash==[42;32])
        );
        Ok(())
    }

    #[test]
    fn transfer_paths_and_refresh_are_scoped_to_the_source_account() {
        for folder in [
            "/src",
            "/src/child",
            "/SRC/child",
            "/",
            "/foo/../bar",
            "/foo//bar",
        ] {
            assert!(destination("/src", folder).is_none());
        }
        assert_eq!(destination("/src", "/src2").as_deref(), Some("/src2/src"));
        assert_eq!(
            destination("/a/Türkçe.txt", "/").as_deref(),
            Some("/Türkçe.txt")
        );
        let mut remote = Remote::default();
        let a = Account::new();
        let id = a.id.clone();
        remote.accounts.push(a);
        let mut view = View {
            dir: "/".into(),
            rows: vec![Entry {
                modified: None,
                name: "dest".into(),
                dir: true,
                size: 0,
            }],
            clipboard: Some(RemoteClipboard {
                source: "/src".into(),
                cut: true,
            }),
            ..Default::default()
        };
        view.branches.insert("/src".into(), vec![]);
        view.branches.insert("/keep".into(), vec![]);
        remote.views.insert(id.clone(), view);
        remote.refresh_after_write(&Job {
            account: id.clone(),
            path: "/src".into(),
            action: Action::Move("/dest/src".into()),
        });
        let view = &remote.views[&id];
        assert!(view.clipboard.is_none() && !view.branches.contains_key("/src"));
        assert!(view.branches.contains_key("/keep"));
        assert_eq!(view.selected, "/dest/src");
        assert_eq!(remote.queue.len(), 2);
        assert_eq!(remote.queue[0].path, "/");
        assert_eq!(remote.queue[1].path, "/dest");
        assert!(
            remote
                .queue
                .iter()
                .all(|j| j.account == id && matches!(j.action, Action::Expand))
        );
    }

    #[test]
    #[ignore = "requires the isolated servers from tools/remote-fixture.py"]
    fn loopback_transfers() -> Result<()> {
        let progress = Progress::default();
        for (protocol, var) in [
            (Protocol::Ftp, "TEST_FTP_PORT"),
            (Protocol::Sftp, "TEST_SSH_PORT"),
            (Protocol::Ftps, "TEST_FTPS_PORT"),
        ] {
            let mut a = Account::new();
            a.host = "127.0.0.1".into();
            a.name = "fixture".into();
            a.user = a.name.clone();
            a.secret = std::env::var("TEST_TRANSFER_PASSWORD").map_err(err)?;
            a.protocol = protocol;
            a.port = std::env::var(var).map_err(err)?.parse().map_err(err)?;
            if protocol == Protocol::Ftp {
                a.filename_codec = "Windows-1254".into();
            }
            if protocol == Protocol::Ftps {
                a.host = "localhost".into();
                assert!(
                    server::connect(&a, &progress).is_err(),
                    "untrusted certificate must be rejected"
                );
            }
            if protocol == Protocol::Sftp {
                let Connection::Verify(pin) = server::connect(&a, &progress)? else {
                    return Err("Missing host verification".into());
                };
                a.pinned = "changed".into();
                assert!(server::connect(&a, &progress).is_err());
                a.pinned = pin;
            }
            // Only this test connector trusts the ephemeral loopback CA.
            let Connection::Ready(mut client) = server::connect_using(&a, &progress, || {
                use suppaftp::native_tls::{Certificate, TlsConnector};
                let path = std::env::var("TEST_TRANSFER_CA").map_err(err)?;
                let ca = Certificate::from_der(&fs::read(path).map_err(err)?).map_err(err)?;
                TlsConnector::builder()
                    .add_root_certificate(ca)
                    .build()
                    .map_err(err)
            })?
            else {
                return Err("Missing session".into());
            };
            let dir = format!("/{}", a.protocol.label());
            client.mkdir(&dir)?;
            if protocol != Protocol::Ftps {
                for attach in [Some(1), None] {
                    let path = join(&dir, "new.php");
                    let job = Job {
                        account: a.id.clone(),
                        path: path.clone(),
                        action: Action::SaveAs(
                            attach,
                            Arc::new("İçerik\r\n".into()),
                            Encoding::Utf8,
                            "doc".into(),
                        ),
                    };
                    let outcome = execute(&a, &job, &Progress::default())?;
                    assert_eq!(matches!(outcome, Outcome::Loaded(..)), attach.is_some());
                    assert!(execute(&a, &job, &Progress::default()).is_err());
                    let mut data = Vec::new();
                    client.download(&path, &mut data, &progress)?;
                    assert_eq!(data, "İçerik\r\n".as_bytes());
                    client.remove(&path, false)?;
                }
            }
            #[cfg(windows)]
            if protocol != Protocol::Ftps {
                let pictures = join(&dir, "img");
                client.mkdir(&pictures)?;
                let pdf = preview::sample_pdf();
                for (name, data) in [
                    (
                        "iuf.png",
                        include_bytes!("../../../assets/icon.png").as_slice(),
                    ),
                    ("pages.pdf", pdf.as_bytes()),
                    ("song.MP3", b"ID3\x04\0\0\0\0\0\0".as_slice()),
                    ("clip.mp4", b"\0\0\0\x14ftypisom\0\0\0\0isom".as_slice()),
                ] {
                    let path = join(&pictures, name);
                    let hash = client.publish(&path, data, None, &progress)?;
                    let job = Job {
                        account: a.id.clone(),
                        path: path.clone(),
                        action: Action::Open,
                    };
                    let Outcome::Loaded(file, _folder, downloaded) =
                        execute(&a, &job, &Progress::default())?
                    else {
                        return Err("preview download".into());
                    };
                    assert_eq!(hash, downloaded);
                    if name == "iuf.png" {
                        assert!(file.ends_with("document.png"));
                    }
                    assert!(remote_tab(&file).map_err(err)?.media.is_some());
                    assert_eq!(fs::read(file).map_err(err)?, data);
                    client.remove(&path, false)?;
                }
                client.remove(&pictures, true)?;
            }
            let file = join(&dir, "Şirket.txt");
            let bytes = Encoding::Other("Windows-1254")
                .checked("Şİğ\r\n")
                .map_err(err)?;
            let first = client.publish(&file, bytes.as_ref(), None, &progress)?;
            let items = client.list(&dir)?;
            assert!(items.iter().any(|e| e.name == "Şirket.txt"));
            let mut read = Vec::new();
            assert_eq!(client.download(&file, &mut read, &progress)?, first);
            assert_eq!(read, bytes.as_ref());
            assert!(
                client
                    .publish(&file, &b"wrong"[..], Some([0; 32]), &progress)
                    .is_err()
            );
            assert_eq!(client.download(&file, std::io::sink(), &progress)?, first);
            let updated = client.publish(&file, &b"edited"[..], Some(first), &progress)?;
            assert_ne!(updated, first);
            assert_eq!(client.download(&file, std::io::sink(), &progress)?, updated);
            let folder = tempfile::tempdir().map_err(err)?;
            fs::write(folder.path().join(".env"), b"excluded").map_err(err)?;
            fs::write(folder.path().join("note.txt"), bytes.as_ref()).map_err(err)?;
            let nested = join(&dir, "upload");
            client.upload_path(&a, &nested, folder.path(), &progress)?;
            let files = client.list(&nested)?;
            assert_eq!(files.len(), 1);
            let note = join(&nested, "note.txt");
            assert_eq!(client.download(&note, std::io::sink(), &progress)?, first);
            // The loopback FTPS CA is trusted only on the fixture connection.
            if protocol == Protocol::Ftps {
                a.parallel = 1;
            }
            links::tests::exercise(&mut client, &a, &dir, &progress)?;
            let paths =
                ["alpha.txt", "beta.txt", "type=cdir;.txt"].map(|name| folder.path().join(name));
            for path in &paths {
                fs::write(path, b"batch").map_err(err)?;
            }
            client.upload_many(&a, &nested, &paths, &progress)?;
            assert_eq!(client.list(&nested)?.len(), 4);
            let sub = join(&nested, "child");
            client.mkdir(&sub)?;
            client.mkdir(&join(&sub, "empty"))?;
            let hidden = join(&sub, ".hidden");
            client.publish(&hidden, &b"sample"[..], None, &progress)?;
            let dest_dir = join(&dir, "dest");
            client.mkdir(&dest_dir)?;
            let copied = join(&dest_dir, "upload");
            client.relocate(&a, &nested, &copied, true, &progress)?;
            assert!(
                client
                    .list(&join(&copied, "child"))?
                    .iter()
                    .any(|e| e.dir && e.name == "empty")
            );
            let mut data = Vec::new();
            client.download(&join(&copied, "child/.hidden"), &mut data, &progress)?;
            assert_eq!(data, b"sample");
            assert!(
                client
                    .relocate(&a, &nested, &copied, false, &progress)
                    .is_err()
            );
            assert!(
                client
                    .relocate(&a, &nested, &join(&sub, "upload"), true, &progress)
                    .is_err()
            );
            let grouped = tempfile::tempdir().map_err(err)?;
            let selected = vec![
                (nested.clone(), true),
                (dest_dir.clone(), true),
                (file.clone(), false),
            ];
            client.download_roots(&a, &selected, grouped.path(), &progress)?;
            let local_root = grouped.path().join("upload");
            assert!(local_root.join("child/empty").is_dir());
            assert_eq!(
                fs::read(grouped.path().join("dest/upload/child/.hidden")).map_err(err)?,
                b"sample"
            );
            assert_eq!(
                fs::read(grouped.path().join("Şirket.txt")).map_err(err)?,
                b"edited"
            );
            fs::write(local_root.join("note.txt"), b"local").map_err(err)?;
            fs::write(local_root.join("keep.txt"), b"keep").map_err(err)?;
            *progress.conflicts.policy.lock().map_err(err)? = Some(server::Decision::Replace);
            client.download_tree(&a, &nested, &local_root, &progress)?;
            assert!(!local_root.join("upload").exists());
            assert_eq!(
                fs::read(local_root.join("note.txt")).map_err(err)?,
                bytes.as_ref()
            );
            assert_eq!(fs::read(local_root.join("keep.txt")).map_err(err)?, b"keep");
            fs::write(local_root.join("note.txt"), b"local").map_err(err)?;
            client.download_roots(&a, &selected, grouped.path(), &progress)?;
            assert_eq!(
                fs::read(local_root.join("note.txt")).map_err(err)?,
                bytes.as_ref()
            );
            assert_eq!(fs::read(local_root.join("keep.txt")).map_err(err)?, b"keep");
            *progress.conflicts.policy.lock().map_err(err)? = None;
            let copy_file = join(&dest_dir, "Şirket.txt");
            client.relocate(&a, &file, &copy_file, true, &progress)?;
            assert_eq!(
                client.download(&copy_file, std::io::sink(), &progress)?,
                updated
            );
            let moved = join(&copied, "Şirket.txt");
            client.relocate(&a, &copy_file, &moved, false, &progress)?;
            assert_eq!(
                client.download(&moved, std::io::sink(), &progress)?,
                updated
            );
            let moved_folder = join(&nested, "dest");
            client.relocate(&a, &dest_dir, &moved_folder, false, &progress)?;
            assert!(!client.list(&dir)?.iter().any(|e| e.name == "dest"));
            client.remove_tree(&a, &moved_folder, &progress)?;
            let dest = tempfile::tempdir().map_err(err)?;
            client.download_tree(&a, &nested, dest.path(), &progress)?;
            assert!(dest.path().join("upload/child/empty").is_dir());
            for name in ["alpha.txt", "beta.txt", "type=cdir;.txt"] {
                assert_eq!(
                    fs::read(dest.path().join("upload").join(name)).map_err(err)?,
                    b"batch"
                );
            }
            assert_eq!(
                fs::read(dest.path().join("upload/note.txt")).map_err(err)?,
                bytes.as_ref()
            );
            assert_eq!(
                fs::read(dest.path().join("upload/child/.hidden")).map_err(err)?,
                b"sample"
            );
            assert!(
                client
                    .download_tree(&a, &nested, dest.path(), &progress)
                    .is_err()
            );
            assert!(client.remove_tree(&a, "/", &progress).is_err());
            // Re-upload and re-download a populated folder. Keep unrelated
            // children, cover both conflict choices and binary file replacement.
            // Keep the connection's progress object so FTP data sockets are closed on EOF.

            *progress.conflicts.policy.lock().map_err(err)? = Some(server::Decision::Skip);
            let existing = dest.path().join("upload/note.txt");
            fs::write(&existing, b"keep").map_err(err)?;
            client.download_file(&note, &existing, &progress)?;
            assert_eq!(fs::read(&existing).map_err(err)?, b"keep");
            fs::write(folder.path().join("note.txt"), b"new bytes").map_err(err)?;
            client.upload_path(&a, &nested, folder.path(), &progress)?;
            assert_eq!(client.download(&note, std::io::sink(), &progress)?, first);
            *progress.conflicts.policy.lock().map_err(err)? = Some(server::Decision::Replace);
            client.upload_path(&a, &nested, folder.path(), &progress)?;
            let other = dest.path().join("upload/local-only.txt");
            fs::write(&other, b"safe").map_err(err)?;
            client.download_tree(&a, &nested, dest.path(), &progress)?;
            assert_eq!(fs::read(&existing).map_err(err)?, b"new bytes");
            assert_eq!(fs::read(&other).map_err(err)?, b"safe");
            assert_eq!(
                fs::read(dest.path().join("upload/child/.hidden")).map_err(err)?,
                b"sample"
            );
            let binary = join(&nested, "image.gif");
            client.publish(&binary, &b"old"[..], None, &progress)?;
            client.publish_transfer(&binary, &b"GIF89a\0\xff"[..], "image.gif", &progress)?;
            let font = dest.path().join("font.woff");
            fs::write(&font, b"old").map_err(err)?;
            client.download_file(&binary, &font, &progress)?;
            assert_eq!(fs::read(&font).map_err(err)?, b"GIF89a\0\xff");
            assert!(
                client
                    .download_file(&binary, dest.path(), &progress)
                    .is_err()
            );
            *progress.conflicts.policy.lock().map_err(err)? = Some(server::Decision::Both);
            client.download_file(&note, &existing, &progress)?;
            assert_eq!(
                fs::read(existing.with_file_name("note (2).txt")).map_err(err)?,
                b"new bytes"
            );
            client.upload_path(&a, &note, &existing, &progress)?;
            assert_eq!(
                client.download(&join(&nested, "note (2).txt"), std::io::sink(), &progress)?,
                client.download(&note, std::io::sink(), &progress)?
            );
            *progress.conflicts.policy.lock().map_err(err)? = Some(server::Decision::Different);
            let skipped = progress.conflicts.skipped.load(Ordering::Relaxed);
            client.upload_path(&a, &note, &existing, &progress)?;
            assert_eq!(
                progress.conflicts.skipped.load(Ordering::Relaxed),
                skipped + 1
            );
            *progress.conflicts.policy.lock().map_err(err)? = None;
            let compared = compare::scan(
                &mut client,
                &a.id,
                &nested,
                &dest.path().join("upload"),
                true,
                &progress,
            )?;
            assert!(compared.identical("note.txt"));
            if protocol != Protocol::Ftps {
                let mut origin = a.clone();
                origin.id = vault::unique();
                let bridge = Job {
                    account: a.id.clone(),
                    path: join(&dir, "bridge.txt"),
                    action: Action::Bridge(Arc::new(RemoteItem {
                        account: origin.id.clone(),
                        path: note.clone(),
                        dir: false,
                        group: None,
                    })),
                };
                let mut stage = Progress::default();
                stage.source = Some(Box::new(origin));
                assert!(matches!(execute(&a, &bridge, &stage)?, Outcome::Done));
                let dest_file = dest.path().join("verified.txt");
                let take = Job {
                    account: a.id.clone(),
                    path: bridge.path,
                    action: Action::Take(dest_file.clone()),
                };
                assert!(matches!(
                    execute(&a, &take, &Progress::default())?,
                    Outcome::Done
                ));
                assert_eq!(fs::read(dest_file).map_err(err)?, b"new bytes");
                assert!(client.list(&dir)?.iter().all(|e| e.name != "bridge.txt"));
            }
            client.remove_tree(&a, &nested, &progress)?;
            assert!(!client.list(&dir)?.iter().any(|e| e.name == "upload"));
            assert_eq!(client.download(&file, std::io::sink(), &progress)?, updated);
            client.remove(&file, false)?;
            client.remove(&dir, true)?;
        }
        Ok(())
    }
}
