//! Remote desktops and web panels. Profiles live in the local DPAPI store.
//! A document tab only holds a display label, never a credential or a URL.
mod backup;
pub(crate) mod directory;
mod display;
mod drop_files;
mod manager;
pub(super) mod portable;
mod rdp_bar;
mod sessions;
mod sites;
mod transfer;
pub(crate) mod tree;
mod viewer;
mod vnc_options;
#[derive(Clone)]
pub(crate) struct VncDrag {
    pub right: bool,
    pub id: egui::Id,
    pub count: usize,
}
use super::{Result, RustdownApp, err, vault};
use crate::explorer::SidebarPage;
use crate::win_ffi::workspace::{Rdp, Web, WebAction};
use eframe::egui;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};
use zeroize::Zeroize as _;
#[derive(
    Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug, Ord, PartialOrd, Hash,
)]
pub(crate) enum Kind {
    #[default]
    Rdp,
    Vnc,
    Browser,
}
impl Kind {
    pub(crate) const fn page(page: SidebarPage) -> Self {
        match page {
            SidebarPage::Rdp => Self::Rdp,
            SidebarPage::Vnc => Self::Vnc,
            _ => Self::Browser,
        }
    }
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Rdp => "RDP",
            Self::Vnc => "VNC",
            Self::Browser => tr!("BROWSER", "TARAYICI"),
        }
    }
    const fn port(self) -> u16 {
        match self {
            Self::Rdp => 3389,
            Self::Vnc => 5900,
            Self::Browser => 443,
        }
    }
    const fn index(self) -> usize {
        self as usize
    }
}
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Certificate {
    pub site: String,
    pub hash: String,
    pub status: i32,
}
#[derive(Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
enum OpenWith {
    #[default]
    Internal,
    Default,
    Chrome,
    Firefox,
    Edge,
    Brave,
}
impl OpenWith {
    fn title(self) -> &'static str {
        match self {
            Self::Internal => "Notepad.",
            Self::Default => tr!("Default browser", "Varsayılan tarayıcı"),
            Self::Chrome => "Chrome",
            Self::Firefox => "Firefox",
            Self::Edge => "Edge",
            Self::Brave => "Brave",
        }
    }
    fn path(self) -> Option<std::path::PathBuf> {
        let suffix = match self {
            Self::Chrome => r"Google\Chrome\Application\chrome.exe",
            Self::Firefox => r"Mozilla Firefox\firefox.exe",
            Self::Edge => r"Microsoft\Edge\Application\msedge.exe",
            Self::Brave => r"BraveSoftware\Brave-Browser\Application\brave.exe",
            _ => return None,
        };
        ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"]
            .iter()
            .filter_map(std::env::var_os)
            .map(|path| std::path::PathBuf::from(path).join(suffix))
            .find(|path| path.is_file())
    }
    fn open(self, address: &str) -> Result<()> {
        let url = web_url(address)?;
        if self == Self::Default {
            return crate::win_ffi::shell_open(&url).map_err(err);
        }
        let program = self
            .path()
            .ok_or_else(|| format!("{} · {}", self.title(), tr!("Not found", "Bulunamadı")))?;
        std::process::Command::new(program)
            .arg(url)
            .spawn()
            .map(drop)
            .map_err(err)
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub(crate) enum RdpColorDepth {
    Bpp8 = 8,
    Bpp15 = 15,
    #[default]
    Bpp16 = 16,
    Bpp24 = 24,
    Bpp32 = 32,
}

impl RdpColorDepth {
    pub(crate) const ALL: [Self; 5] = [
        Self::Bpp8,
        Self::Bpp15,
        Self::Bpp16,
        Self::Bpp24,
        Self::Bpp32,
    ];

    // Serde's skip_serializing_if predicate receives a borrowed field.
    #[allow(clippy::trivially_copy_pass_by_ref)]
    const fn is_default(&self) -> bool {
        matches!(self, Self::Bpp16)
    }

    fn label(self) -> &'static str {
        match self {
            Self::Bpp8 => tr!("256 Colours (8-bit)", "256 renk (8 bit)"),
            Self::Bpp15 => tr!("32768 Colours (15-bit)", "32.768 renk (15 bit)"),
            Self::Bpp16 => tr!("65536 Colours (16-bit)", "65.536 renk (16 bit)"),
            Self::Bpp24 => tr!("True Colour (24-bit)", "Gerçek renk (24 bit)"),
            Self::Bpp32 => tr!("Highest Quality (32-bit)", "En yüksek kalite (32 bit)"),
        }
    }
}

#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
#[allow(clippy::struct_excessive_bools)]
pub(crate) struct Profile {
    #[serde(skip_serializing_if = "String::is_empty")]
    id: String,
    kind: Kind,
    name: String,
    group: String,
    pub host: String,
    pub port: u16,
    pub user: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub password: String,
    notes: String,
    pub remember: bool,
    pub clipboard: bool,
    #[serde(default = "separate_desktop")]
    taskbar: bool,
    // Browser windows are opt-in, including profiles from before window support.
    #[serde(default, skip_serializing_if = "browser_window_default")]
    browser_taskbar: bool,
    #[serde(skip_serializing_if = "vnc_options::Options::standard")]
    vnc: vnc_options::Options,
    #[serde(skip_serializing_if = "Option::is_none")]
    file_view: Option<viewer::FileView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    resolution: Option<[u16; 2]>,
    #[serde(skip_serializing_if = "RdpColorDepth::is_default")]
    pub color_depth: RdpColorDepth,
    favorite: bool,
    open: OpenWith,
    pub certificate: Option<Certificate>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    cookie_group: String,
    shared: bool,
}

#[allow(clippy::trivially_copy_pass_by_ref)] // Serde passes a reference to skip_serializing_if.
const fn browser_window_default(value: &bool) -> bool {
    !*value
}
const fn separate_desktop() -> bool {
    true
}

fn rejected_message() -> &'static str {
    tr!(
        "VNC password rejected. Enter it again.",
        "VNC parolası kabul edilmedi. Parolayı yeniden girin."
    )
}
fn invalid() -> String {
    tr!(
        "Check connection settings",
        "Bağlantı ayarlarını kontrol edin"
    )
    .to_string()
}
fn web_url(input: &str) -> Result<String> {
    let text = input.trim();
    if text.is_empty() || text.chars().any(char::is_control) || text.contains('\\') {
        return Err(invalid());
    }
    let url = if text.contains("://") {
        text.to_owned()
    } else {
        format!("https://{text}")
    };
    let url = url::Url::parse(&url).map_err(|_| invalid())?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port() == Some(0)
    {
        return Err(invalid());
    }
    Ok(url.into())
}
fn clean_group(group: &str) -> String {
    group
        .split(['\\', '/'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("/")
}
fn within(path: &str, base: &str) -> bool {
    path == base || path.strip_prefix(base).is_some_and(|v| v.starts_with('/'))
}
impl Profile {
    fn separate_window(&self) -> bool {
        if self.kind == Kind::Browser {
            self.browser_taskbar
        } else {
            self.taskbar
        }
    }
    #[cfg(test)]
    pub(crate) fn test_key(&mut self) {
        self.id = vault::unique();
    }
    fn new(kind: Kind) -> Self {
        Self {
            kind,
            port: kind.port(),
            clipboard: true,
            taskbar: kind != Kind::Browser,
            remember: true,
            id: vault::unique(),
            ..Self::default()
        }
    }
    fn quick(kind: Kind, text: &str) -> Result<Self> {
        let mut p = Self::new(kind);
        let text = text.trim();
        if kind != Kind::Browser
            && let Some((user, host)) = text.rsplit_once('@')
        {
            user.clone_into(&mut p.user);
            p.host = host.into();
        } else {
            p.host = text.into();
        }
        p.normalize()?;
        Ok(p)
    }
    fn normalize(&mut self) -> Result<()> {
        if self.kind != Kind::Vnc {
            self.vnc = vnc_options::Options::default();
            self.file_view = None;
        } else if !self.vnc.valid() {
            return Err(invalid());
        }
        if self.kind == Kind::Browser {
            self.taskbar = false;
        }
        self.group = clean_group(&self.group);
        self.user = self.user.trim().to_owned();
        self.name = self.name.trim().to_owned();
        self.host = self.host.trim().to_owned();
        if self.kind != Kind::Rdp {
            self.resolution = None;
            self.color_depth = RdpColorDepth::default();
        }
        if let Some([w, h]) = self.resolution
            && (!(800..=4096).contains(&w) || !(600..=2160).contains(&h))
        {
            return Err(invalid());
        }
        if self.host.is_empty()
            || self.port == 0
            || [
                &self.host,
                &self.user,
                &self.name,
                &self.group,
                &self.password,
            ]
            .iter()
            .any(|v| v.chars().any(char::is_control))
        {
            return Err(invalid());
        }
        if self.kind == Kind::Browser {
            self.host = web_url(&self.host)?;
        } else {
            let (host, port) = if let Ok(ip) = self.host.parse::<std::net::IpAddr>() {
                (ip.to_string(), None)
            } else if let Some(addr) = self
                .host
                .strip_prefix('[')
                .and_then(|v| v.strip_suffix(']'))
            {
                (
                    addr.parse::<std::net::Ipv6Addr>()
                        .map_err(|_| invalid())?
                        .to_string(),
                    None,
                )
            } else if let Some((h, p)) = self.host.rsplit_once(':') {
                (
                    h.trim_matches(['[', ']']).to_owned(),
                    Some(p.parse::<u16>().map_err(|_| invalid())?),
                )
            } else {
                (self.host.clone(), None)
            };
            if host.is_empty()
                || host
                    .chars()
                    .any(|c| c.is_whitespace() || "@/\\?#[]".contains(c))
                || port == Some(0)
                || host.contains(':') && host.parse::<std::net::Ipv6Addr>().is_err()
            {
                return Err(invalid());
            }
            self.host = host.to_ascii_lowercase();
            if let Some(port) = port {
                self.port = port;
            }
        }
        if self.name.is_empty() {
            self.name = if self.kind == Kind::Browser {
                url::Url::parse(&self.host)
                    .ok()
                    .and_then(|v| v.host_str().map(str::to_owned))
                    .unwrap_or_default()
            } else {
                self.host.clone()
            };
        }
        Ok(())
    }
    fn address(&self) -> String {
        if self.kind == Kind::Browser {
            return self.host.clone();
        }
        if self.host.contains(':') {
            format!("[{}]:{}", self.host, self.port)
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }
    fn copy_address(&self) -> String {
        if self.kind == Kind::Browser
            && let Ok(mut url) = url::Url::parse(&self.host)
        {
            url.set_query(None);
            url.set_fragment(None);
            return url.into();
        }
        self.address()
    }
    fn copy_fields(&self) -> super::credentials::Fields<'_> {
        use super::credentials::Fields;
        if self.kind == Kind::Browser {
            Fields::url(&self.id, self.copy_address(), &self.user, &self.password)
        } else {
            Fields::server(&self.id, &self.host, self.port, &self.user, &self.password)
        }
    }
    pub(crate) fn browser_key(&self) -> String {
        use sha2::{Digest as _, Sha256};
        let key = if self.shared && (!self.group.is_empty() || !self.cookie_group.is_empty()) {
            format!(
                "group:{}",
                if self.cookie_group.is_empty() {
                    &self.group
                } else {
                    &self.cookie_group
                }
            )
        } else {
            format!("site:{}:{}", self.id, self.host)
        };
        format!("{:x}", Sha256::digest(format!("{key}:{}", self.remember)))
    }
    fn same(&self, b: &Self) -> bool {
        self.kind == b.kind && self.host == b.host && self.port == b.port && self.user == b.user
    }
    // Quick connections and imported bookmarks can have different IDs.
    // A bare address focuses an existing tab without starting another login.
    fn same_target(&self, other: &Self) -> bool {
        self.kind == other.kind
            && self.host == other.host
            && (self.kind == Kind::Browser || self.port == other.port)
            && (self.user.is_empty()
                || other.user.is_empty()
                || self.user.eq_ignore_ascii_case(&other.user))
    }
    fn public_copy(&self) -> Self {
        let mut copy = self.clone();
        copy.password.zeroize();
        copy.notes.clear();
        copy.certificate = None;
        copy.shared = false;
        if self.kind == Kind::Browser
            && let Ok(mut u) = url::Url::parse(&self.host)
        {
            u.set_query(None);
            u.set_fragment(None);
            copy.host = u.into();
        }
        copy
    }
}
#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Book {
    #[serde(skip_serializing_if = "Option::is_none")]
    vnc_defaults: Option<vnc_options::Options>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    sites: Vec<sites::Login>,
    pub(super) directory: directory::Directory,
    pub(super) api: super::api::Library,
    pub(super) databases: super::database::Book,
    pub(super) ssh_groups: crate::groups::Groups,
    pub(super) ftp_groups: crate::groups::Groups,
    items: Vec<Profile>,
    folders: BTreeSet<(Kind, String)>,
    collapsed: BTreeSet<(Kind, String)>,
    recent: Vec<Profile>,
}
impl Book {
    fn apply_vnc_settings(&self, p: &mut Profile) {
        if p.kind == Kind::Vnc
            && let Some(options) = self.vnc_defaults.filter(vnc_options::Options::valid)
        {
            p.vnc = options;
        }
    }
    pub(super) const fn site_count(&self) -> usize {
        self.sites.len()
    }
    pub(super) fn preserve_site_logins(&mut self, local: &Self) {
        self.sites.clone_from(&local.sites);
    }
    pub(super) fn backup_counts(&self) -> (usize, usize) {
        (
            self.items.len(),
            self.items
                .iter()
                .filter(|p| p.kind == Kind::Browser && p.remember && !p.password.is_empty())
                .count(),
        )
    }
    pub(super) fn compact_history(&mut self) {
        let old = std::mem::take(&mut self.recent);
        for item in old.into_iter().rev() {
            self.record(&item);
        }
    }
    pub(super) fn stored(&self) -> Self {
        let mut copy = self.clone();
        copy.databases = self.databases.stored(true);
        for p in &mut copy.items {
            if !p.remember {
                p.password.zeroize();
            }
        }
        copy
    }
    fn record(&mut self, p: &Profile) {
        let item = p.public_copy();
        self.recent
            .retain(|other| other.id != item.id && !other.same_target(&item));
        self.recent.insert(0, item);
        let mut count = 0;
        self.recent.retain(|entry| {
            if entry.kind != p.kind {
                return true;
            }
            count += 1;
            count <= 50
        });
    }
    fn find(&self, id: &str) -> Option<&Profile> {
        self.items.iter().chain(&self.recent).find(|p| p.id == id)
    }
    fn upsert(&mut self, p: Profile) {
        self.recent
            .retain(|r| r.id != p.id || r.same(&p.public_copy()));
        if let Some(existing) = self.items.iter_mut().find(|o| o.id == p.id) {
            *existing = p;
        } else {
            self.items.push(p);
        }
    }
    fn move_group(&mut self, _k: Kind, old: &str, new: &str) -> bool {
        self.sync_directory();
        let mut next = self.directory.clone();
        if old.is_empty() || next.change(old, Some(new)).is_err() {
            return false;
        }
        self.apply_directory(next);
        true
    }
}
#[derive(Default)]
struct Panel {
    quick: String,
    quick_profile: Option<String>,
    search: String,
    selected: String,
    group: String,
    history: bool,
}
impl Panel {
    fn select_profile(&mut self, profile: &Profile, saved: bool) {
        self.selected.clone_from(&profile.id);
        self.group.clone_from(&profile.group);
        self.quick_profile = None;
        if profile.kind == Kind::Vnc && saved {
            self.quick = profile.address();
            self.quick_profile = Some(profile.id.clone());
        }
    }
    fn explicit_vnc<'a>(&self, items: &'a [Profile]) -> Option<&'a Profile> {
        let id = self.quick_profile.as_ref()?;
        items.iter().find(|p| {
            p.kind == Kind::Vnc && p.id == *id && p.id == self.selected && p.address() == self.quick
        })
    }
}
enum Dialog {
    VncOptions(vnc_options::Options),
    Edit(Profile),
    Login {
        profile: Profile,
        rejected: bool,
        focus: bool,
    },
    Remove(Profile, bool),
    Folder(Kind, String, String, bool),

    Import(Vec<Profile>, usize),
    Close,
}
#[derive(Default)]
#[allow(clippy::struct_excessive_bools)]
pub(crate) struct Workspace {
    pub(super) organizer: directory::Organizer,
    site_editor: Option<sites::Editor>,
    pub(super) book: Book,
    panels: [Panel; 3],
    rename: Option<super::rename::Prompt>,
    dialog: Option<Dialog>,
    editing_profile: Option<String>,
    editing_port: String,
    edit_error: String,
    password_edited: bool,
    reconnect: bool,
    launch: Option<Profile>,
    sessions: HashMap<u64, sessions::Session>,
    vnc_clipboard: Vec<tempfile::TempDir>,
    dirty: bool,
    error: String,
    focus_address: Option<u64>,
    return_to_window: Option<u64>,
    focus_quick: bool,
    paste_hint: Option<std::time::Instant>,
    shown: Vec<(u64, egui::Rect)>,
    split: Vec<u64>,
    vertical: bool,
    exit_ok: bool,
    fullscreen: Option<(u64, bool)>,
    desktop_cover: bool,
    stretch: bool,
    exit_bar_until: f64,
    rdp_keys: Option<crate::win_ffi::LocalKey>,
    expand: Option<u64>,
}
impl Workspace {
    pub(super) const fn mark_api_dirty(&mut self) {
        self.dirty = true;
    }
    pub(crate) fn rename_tab(&mut self, id: u64) {
        if let Some(session) = self.sessions.get(&id) {
            let p = &session.profile;
            self.rename = Some(super::rename::Prompt::new(&p.id, &p.name));
        }
    }

    pub(crate) fn tab_heading(&self, id: u64) -> Option<(Kind, &str)> {
        self.sessions
            .get(&id)
            .map(|s| (s.profile.kind, s.profile.name.as_str()))
    }
    pub(super) fn sheet_profiles(&self) -> Vec<(String, String)> {
        self.book
            .items
            .iter()
            .map(|p| {
                (
                    format!("w:{}", p.id),
                    format!("{} · {}", p.kind.label(), p.name),
                )
            })
            .collect()
    }
    pub(super) fn sheet_credentials(&self, ui: &mut egui::Ui, id: &str) {
        if let Some(p) = self.book.items.iter().find(|p| p.id == id) {
            p.copy_fields().menu(ui);
        }
    }
    pub(super) fn sheet_open(&mut self, id: &str) -> bool {
        let Some(p) = self.book.items.iter().find(|p| p.id == id).cloned() else {
            return false;
        };
        self.open(p);
        true
    }
    pub(crate) fn reopen(&mut self, id: &str) -> bool {
        if let Some(mut p) = self
            .book
            .find(id)
            .filter(|p| p.kind == Kind::Browser)
            .cloned()
        {
            p.open = OpenWith::Internal;
            self.open(p);
            true
        } else {
            false
        }
    }
    pub(crate) const fn modal(&self) -> bool {
        self.site_editor.is_some()
            || self.dialog.is_some()
            || self.rename.is_some()
            || !self.error.is_empty()
    }
    fn save(&mut self, mut p: Profile) {
        if !p.remember {
            p.password.zeroize();
        }
        for session in self
            .sessions
            .values_mut()
            .filter(|s| s.profile.id == p.id && s.profile.kind == p.kind)
        {
            session.saved(&p);
        }
        self.book.upsert(p);
        self.dirty = true;
    }
    fn open(&mut self, p: Profile) {
        self.request_connection(p, false);
    }
    fn request_connection(&mut self, p: Profile, reconnect: bool) {
        if p.kind == Kind::Browser && p.open != OpenWith::Internal {
            if let Err(e) = p.open.open(&p.host) {
                self.error = e;
            }
        } else if matches!(p.kind, Kind::Vnc | Kind::Rdp)
            && p.password.is_empty()
            && (reconnect || !self.sessions.values().any(|s| s.matches(&p) && !s.failed()))
        {
            self.dialog = Some(Dialog::Login {
                profile: p,
                rejected: false,
                focus: true,
            });
        } else {
            self.reconnect = reconnect;
            self.launch = Some(p);
        }
    }
    pub(crate) fn connect(&mut self, k: Kind, text: &str) -> Result<()> {
        let mut p = Profile::quick(k, text)?;
        // Quick connections must not choose a customer's saved credentials by IP.
        if let Some(previous) = self.book.recent.iter().find(|item| item.same(&p)) {
            p.name.clone_from(&previous.name);
            if !self.book.items.iter().any(|item| item.id == previous.id) {
                p.id.clone_from(&previous.id);
            }
        }
        self.open(p);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn vnc_selection_fills_address_and_preserves_exact_identity() -> Result<()> {
        let mut panel = super::Panel::default();
        let a = Profile::quick(Kind::Vnc, "example.invalid:5912")?;
        let b = Profile::quick(Kind::Vnc, "example.invalid:5912")?;
        let saved = [a, b];
        panel.select_profile(&saved[1], true);
        assert_eq!(panel.quick, "example.invalid:5912");
        assert_eq!(
            panel.explicit_vnc(&saved).map(|p| &p.id),
            Some(&saved[1].id)
        );
        panel.quick.push('3');
        assert!(panel.explicit_vnc(&saved).is_none());
        Ok(())
    }
    #[test]
    fn vnc_defaults_cover_quick_saved_and_history_without_changing_rdp() -> Result<()> {
        let settings = vnc_options::Options {
            scale: 175,
            swap: true,
            disable_clipboard: true,
            ..vnc_options::Options::default()
        };
        let mut book = Book {
            vnc_defaults: Some(settings),
            ..Book::default()
        };
        let quick = Profile::quick(Kind::Vnc, "test.invalid")?;
        book.upsert(quick.clone());
        book.record(&quick);
        for mut p in [quick, book.items[0].clone(), book.recent[0].clone()] {
            book.apply_vnc_settings(&mut p);
            assert_eq!(p.vnc, settings);
        }
        let mut rdp = Profile::quick(Kind::Rdp, "test.invalid")?;
        book.apply_vnc_settings(&mut rdp);
        assert!(rdp.vnc.standard());
        let exported = book.portable(Some(Kind::Vnc), false);
        assert_eq!(
            exported.plan(&Book::default())?.next.vnc_defaults,
            Some(settings)
        );
        Ok(())
    }
    #[test]
    fn rdp_depth_defaults_for_old_and_quick_profiles_and_roundtrips() -> Result<()> {
        let old: Profile =
            serde_json::from_str(r#"{"kind":"Rdp","host":"lab.example","port":3389}"#)
                .map_err(err)?;
        assert_eq!(old.color_depth as u8, 16);
        assert!(old.taskbar);
        let mut docked = old.clone();
        docked.taskbar = false;
        let json = serde_json::to_string(&docked).map_err(err)?;
        assert!(!serde_json::from_str::<Profile>(&json).map_err(err)?.taskbar);
        assert!(
            !serde_json::to_string(&old)
                .map_err(err)?
                .contains("color_depth")
        );
        let mut p = Profile::quick(Kind::Rdp, "lab.example")?;
        assert_eq!(p.color_depth as u8, 16);
        for depth in RdpColorDepth::ALL {
            p.color_depth = depth;
            let json = serde_json::to_string(&p).map_err(err)?;
            let saved: Profile = serde_json::from_str(&json).map_err(err)?;
            assert_eq!(saved.color_depth, depth);
        }
        Ok(())
    }

    #[test]
    fn vnc_double_click_only_prompts_without_a_saved_password() -> Result<()> {
        let mut work = Workspace::default();
        let mut p = Profile::quick(Kind::Vnc, "lab.example")?;
        p.password = "fixture".into();
        work.save(p.clone());
        work.open(p.clone());
        assert!(work.dialog.is_none());
        assert!(work.launch.take().is_some_and(|v| v.password == "fixture"));
        p.password.clear();
        work.open(p);
        assert!(matches!(
            work.dialog,
            Some(Dialog::Login {
                rejected: false,
                ..
            })
        ));
        assert!(work.launch.is_none());
        Ok(())
    }
    #[test]
    fn quick_connect_does_not_reuse_credentials_or_mutate_saved_accounts() -> Result<()> {
        let mut work = Workspace::default();
        let mut item = Profile::quick(Kind::Vnc, "192.0.2.8:5901")?;
        item.password = "fixture".to_owned();
        item.name = "Lab PC".to_owned();
        work.book.record(&item);
        let id = item.id.clone();
        work.save(item);
        work.connect(Kind::Vnc, "192.0.2.8:5901")?;
        let Some(Dialog::Login {
            profile: p,
            rejected: false,
            ..
        }) = work.dialog
        else {
            return Err(invalid());
        };
        assert!(p.password.is_empty() && id != p.id);
        assert_eq!(p.name, "Lab PC");
        work.book.recent.clear();
        assert_eq!(work.book.items[0].password, "fixture");
        Ok(())
    }
    #[test]
    fn connection_forms_show_save_without_scrolling() -> Result<()> {
        let ctx = crate::test_harness::Harness::new().ctx;
        let mut work = Workspace::default();
        for k in [Kind::Rdp, Kind::Vnc, Kind::Browser] {
            let mut p = Profile::quick(k, "server.example")?;
            p.group = "Home/Office".into();
            work.dialog = Some(Dialog::Edit(p));
            for _ in 0..3 {
                let _ = ctx.run(crate::diagnostics::diagnostics_raw_input(), |ctx| {
                    work.dialogs(ctx);
                });
            }
            let out = ctx.run(crate::diagnostics::diagnostics_raw_input(), |ctx| {
                work.dialogs(ctx);
            });
            let rect =
                crate::test_harness::find_text(&out, tr!("Save and connect", "Kaydet ve bağlan"))
                    .ok_or("save action not visible")?;
            let area = ctx.content_rect();
            let depth = crate::test_harness::find_text(&out, RdpColorDepth::Bpp16.label());
            assert_eq!(depth.is_some_and(|r| area.contains_rect(r)), k == Kind::Rdp);
            let sheet = ctx.memory(|m| m.area_rect(egui::Id::new("workspace_profile")));
            assert!(
                area.contains_rect(rect),
                "{k:?}: save {rect:?}, viewport {area:?}, sheet {sheet:?}"
            );
            work.dialog = None;
        }
        Ok(())
    }
    #[test]
    fn repeated_addresses_reuse_even_a_failed_tab() -> Result<()> {
        let mut app = RustdownApp::default();
        let ctx = egui::Context::default();
        let mut rdp = Profile::quick(Kind::Rdp, "NAME@host.example:3389")?;
        rdp.password = "test".into();
        app.remote.work.open(rdp.clone());
        let _ = ctx.run(egui::RawInput::default(), |ctx| app.workspace_frame(ctx));
        let id = app.tab().id;
        assert!(app.remote.work.sessions[&id].failed());
        rdp.id = vault::unique();
        rdp.user = "name".into();
        app.remote.work.open(rdp);
        let _ = ctx.run(egui::RawInput::default(), |ctx| app.workspace_frame(ctx));
        assert_eq!(app.tab().id, id);
        assert_eq!(app.remote.work.sessions.len(), 1);
        let mut book = Book::default();
        let p = Profile::quick(Kind::Browser, "https://HOST.example")?;
        book.record(&p);
        let mut q = Profile::quick(Kind::Browser, "https://host.example:443/")?;
        q.user = "admin".into();
        book.record(&q);
        assert_eq!(book.recent.len(), 1);
        Ok(())
    }

    #[test]
    fn f2_renames_only_the_focused_profile_without_reconnecting() -> Result<()> {
        use crate::test_harness::Harness;
        let key = |key| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        for page in [SidebarPage::Rdp, SidebarPage::Vnc, SidebarPage::Browser] {
            let mut app = RustdownApp::default();
            let mut h = Harness::with_sidebars();
            let kind = Kind::page(page);
            let mut p = Profile::quick(kind, "lab.example")?;
            p.group = "Test/Lab".into();
            p.remember = true;
            p.password = "fixture".into();
            app.remote.work.save(p.clone());
            app.show_sidebar_page(page);
            h.click_text(&mut app, &tree::label(&p));
            h.frame(&mut app, vec![key(egui::Key::F2)]);
            assert!(app.remote.work.rename.is_some());
            let mut frame = |events| {
                let mut input = crate::diagnostics::diagnostics_raw_input();
                input.events = events;
                let _ = h.ctx.run(input, |ctx| app.workspace_finish(ctx));
            };
            frame(vec![]);
            frame(vec![]);
            frame(vec![egui::Event::Text("Çalışma".into())]);
            frame(vec![key(egui::Key::Enter)]);
            let work = &app.remote.work;
            let saved = &work.book.items[0];
            assert_eq!(saved.name, "Çalışma");
            assert_eq!(saved.id, p.id);
            assert_eq!(saved.group, p.group);
            assert_eq!(saved.address(), p.address());
            assert!(saved.password == p.password);
            assert!(work.sessions.is_empty() && !work.modal());
        }
        Ok(())
    }
    #[test]
    fn workspace_panels_and_connection_tabs_preserve_documents() -> Result<()> {
        let mut app = RustdownApp::default();
        let mut h = crate::test_harness::Harness::with_sidebars();
        for page in [SidebarPage::Rdp, SidebarPage::Vnc, SidebarPage::Browser] {
            let kind = Kind::page(page);
            let mut p = Profile::quick(kind, "demo.example")?;
            p.group = "Test/Lab".to_owned();
            p.notes = "QA notes".to_owned();
            app.remote.work.save(p.clone());
            app.remote.work.book.record(&p);
            app.remote.work.panels[kind.index()].selected = p.id;
            app.show_sidebar_page(page);
            h.settle(&mut app);
            assert!(app.page_open(page));
        }
        app.tab_mut().doc.text = "local changes".to_owned().into();
        let initial = app.tab().id;
        let p = Profile::quick(Kind::Browser, "https://example.invalid")?;
        app.remote.work.open(p);
        // Exercise tab activation without an HWND, network or real credentials.
        let _ = h
            .ctx
            .run(egui::RawInput::default(), |ctx| app.workspace_frame(ctx));
        assert!(app.tab().connection.is_some() && !app.tab().text_editor());
        let heading = app.remote.work.tab_heading(app.tab().id);
        assert_eq!(heading, Some((Kind::Browser, "example.invalid")));
        let output = h.settle(&mut app);
        assert!(crate::test_harness::find_text(&output, "example.invalid").is_some());
        assert!(app.tab_index(initial).is_some());
        app.close_tab_shortcut();
        let _ = h
            .ctx
            .run(egui::RawInput::default(), |ctx| app.workspace_frame(ctx));
        assert_eq!(app.tab().id, initial);
        assert!(app.remote.work.sessions.is_empty());
        Ok(())
    }
    #[test]
    fn new_store_retains_old_ftp_and_never_remembers_unchecked_secrets() -> Result<()> {
        let dir = tempfile::tempdir().map_err(err)?;
        let path = dir.path().join("accounts.npvault");
        let mut account = super::super::Account::new();
        account.user = "demo".into();
        account.host = "demo.invalid".into();
        account.name = "test".into();
        account.secret = "fixture-password".into();
        let accounts = vec![account];
        let mut book = Book::default();
        let mut saved = Profile::quick(Kind::Rdp, "user@host.example:33891")?;
        saved.password = "test-secret".into();
        saved.group = "Office/A".into();
        book.upsert(saved);
        let mut temp = Profile::quick(Kind::Vnc, "127.0.0.1")?;
        temp.remember = false;
        temp.password = "forget".into();
        book.upsert(temp);
        book.folders.insert((Kind::Browser, "sites".into()));
        vault::save_store(&path, &accounts, &book)?;
        let (ftp, restored) = vault::load_store(&path)?;
        assert!(ftp == accounts);
        assert_eq!(restored.items[0].password, "test-secret");
        assert!(restored.items[1].password.is_empty());
        assert_eq!(book.folders, restored.folders);
        Ok(())
    }
}
