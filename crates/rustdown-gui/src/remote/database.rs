//! Local database workspace. Connections are opened only on explicit requests.
#![allow(clippy::struct_excessive_bools, clippy::wildcard_imports)]
mod catalog;
mod certificate;
mod designer;
mod driver;
mod forms;
pub(crate) mod glyph;
mod grid;
mod panel;
mod scheduled;
mod sql;
mod tabs;
mod transfer;
use super::{
    Account,
    ui::dialog,
    work::tree::{Node, row},
};
use super::{Remote, Result, vault};
use crate::{RustdownApp, tab::Tab};
use catalog::{Kind, Object, Table};
use designer::Design;
use driver::{Grid, Job, Query, Reply, Row, Worker};
use egui::{Color32, Context, RichText, TextEdit, Ui};
use forms::Dialog;
use grid::Browser;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
pub(super) use transfer::DUMP_OPTIONS;
use zeroize::Zeroize as _;
fn ssh(accounts: &[Account], p: &Profile) -> Option<Account> {
    accounts
        .iter()
        .find(|a| a.id == p.ssh && a.protocol.ssh())
        .cloned()
}
fn field(ui: &mut Ui, title: &str, s: &mut String) {
    ui.label(title);
    ui.add(crate::dialog::input(s));
    ui.end_row();
}
fn strong(ui: &mut Ui, label: &str, enabled: bool) -> bool {
    dialog::primary(ui, label, enabled, false)
}
/// Keep the destination visible without letting a long file path push actions away.
fn target_bar(ui: &mut Ui, p: &Profile, o: Option<&Object>) {
    let ink = if p.environment == Environment::Live {
        ui.visuals().error_fg_color
    } else {
        ui.visuals().hyperlink_color
    };
    let mut path = p.name.clone();
    if p.engine != Engine::SQLite && !p.database.is_empty() && p.name != p.database {
        path.push_str("  ›  ");
        path.push_str(&p.database);
    }
    if p.engine == Engine::PostgreSQL && !p.schema.is_empty() {
        path.push_str("  ›  ");
        path.push_str(&p.schema);
    }
    if let Some(obj) = o.filter(|obj| !obj.kind.container()) {
        path.push_str("  ›  ");
        path.push_str(&obj.name);
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.;
        egui::Frame::new()
            .fill(ink.gamma_multiply(0.11))
            .corner_radius(5.)
            .inner_margin(egui::Margin::symmetric(7, 3))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(p.environment.title())
                        .strong()
                        .size(12.)
                        .color(ink),
                );
            });
        if ui.available_width() > 300. {
            ui.weak(format!("{:?}", p.engine));
        }
        ui.add(egui::Label::new(RichText::new(&path).strong()).truncate())
            .on_hover_text(format!("{path}\n{:?}  ·  {}", p.engine, p.endpoint()));
    });
}
fn folded(s: &str) -> String {
    s.to_lowercase().replace('ı', "i").replace('\u{307}', "")
}
fn parent(s: &str) -> &str {
    s.rsplit_once('/').map_or("", |p| p.0)
}

use tabs::{Open, Page};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Engine {
    #[default]
    MySQL,
    MariaDB,
    PostgreSQL,
    SQLite,
}
impl Engine {
    const ALL: [Self; 4] = [Self::MySQL, Self::MariaDB, Self::PostgreSQL, Self::SQLite];
    const fn mysql(self) -> bool {
        matches!(self, Self::MySQL | Self::MariaDB)
    }
    const fn port(self) -> u16 {
        match self {
            Self::SQLite => 0,
            Self::PostgreSQL => 5432,
            _ => 3306,
        }
    }
    fn ident(self, name: &str) -> String {
        let c = if self.mysql() { '`' } else { '"' };
        format!("{c}{}{c}", name.replace(c, &format!("{c}{c}")))
    }
    fn table(self, schema: &str, name: &str) -> String {
        if schema.is_empty() {
            self.ident(name)
        } else {
            format!("{}.{}", self.ident(schema), self.ident(name))
        }
    }
    fn placeholder(self, n: usize) -> String {
        if self == Self::PostgreSQL {
            format!("${n}")
        } else {
            "?".into()
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
enum Environment {
    #[default]
    Local,
    Test,
    Live,
}
impl Environment {
    fn title(self) -> &'static str {
        match self {
            Self::Local => tr!("Local", "Yerel"),
            Self::Test => "Test",
            Self::Live => tr!("LIVE", "CANLI"),
        }
    }
}
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Profile {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) group: String,
    engine: Engine,
    host: String,
    port: u16,
    user: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    password: String,
    remember: bool,
    database: String,
    schema: String,
    notes: String,
    environment: Environment,
    tls: bool,
    ca: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    trusted_server: String,
    identity: String,
    readonly: bool,
    timeout: u16,
    query_timeout: u16,
    favorite: bool,
    ssh: String,
    charset: String,
}
impl Default for Profile {
    fn default() -> Self {
        Self {
            id: vault::unique(),
            name: String::new(),
            group: String::new(),
            engine: Engine::default(),
            host: String::new(),
            port: 3306,
            user: String::new(),
            password: String::new(),
            remember: true,
            database: String::new(),
            schema: String::new(),
            notes: String::new(),
            environment: Environment::Local,
            tls: true,
            ca: String::new(),
            trusted_server: String::new(),
            identity: String::new(),
            readonly: false,
            timeout: 8,
            query_timeout: 60,
            favorite: false,
            ssh: String::new(),
            charset: String::new(),
        }
    }
}
fn clean(s: &str) -> String {
    s.split('/')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("/")
}
fn under(s: &str, path: &str) -> bool {
    s == path || s.strip_prefix(path).is_some_and(|t| t.starts_with('/'))
}
fn invalid() -> String {
    tr!(
        "Check database connection settings",
        "Veritabanı bağlantı ayarlarını kontrol edin"
    )
    .into()
}
impl Profile {
    fn normalize(&mut self) -> Result<()> {
        self.group = clean(&self.group);
        self.name = self.name.trim().to_string();
        self.host = self.host.trim().to_string();
        self.database = self.database.trim().to_string();
        if self.engine == Engine::SQLite {
            if self.database.is_empty() {
                return Err(invalid());
            }
            self.host.clear();
            self.user.clear();
            self.password.zeroize();
            self.trusted_server.clear();
            self.port = 0;
            self.tls = false;
            self.ssh.clear();
            self.schema = "main".into();
        } else if self.host.is_empty()
            || self.port == 0
            || self.user.trim().is_empty()
            || self
                .host
                .chars()
                .any(|c| c.is_whitespace() || "/@?#\\".contains(c))
        {
            return Err(invalid());
        }
        if self.engine == Engine::PostgreSQL && self.database.is_empty() {
            self.database = "postgres".into();
        }
        if self.name.is_empty() {
            self.name = if self.engine == Engine::SQLite {
                Path::new(&self.database)
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned()
            } else {
                self.host.clone()
            };
        }
        if self.name.is_empty()
            || self.id.is_empty()
            || self.group.matches('/').count() > 32
            || [
                &self.name,
                &self.id,
                &self.group,
                &self.database,
                &self.host,
                &self.user,
                &self.schema,
            ]
            .iter()
            .any(|s| s.chars().any(char::is_control))
            || !self
                .charset
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            return Err(invalid());
        }
        self.timeout = self.timeout.clamp(1, 120);
        self.query_timeout = self.query_timeout.clamp(1, 3600);
        Ok(())
    }
    fn endpoint(&self) -> String {
        if self.engine == Engine::SQLite {
            self.database.clone()
        } else {
            format!("{}:{}  /  {}", self.host, self.port, self.database)
        }
    }
    fn same_host(&self, b: &Self) -> bool {
        self.engine == b.engine
            && self.host.eq_ignore_ascii_case(&b.host)
            && self.user == b.user
            && self.ssh == b.ssh
            && self.tls == b.tls
            && self.ca == b.ca
            && self.trusted_server == b.trusted_server
            && self.identity == b.identity
    }
    fn locked(&self) -> bool {
        self.readonly || self.environment == Environment::Live
    }
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Book {
    version: u8,
    pub(super) groups: BTreeSet<String>,
    pub(super) collapsed: BTreeSet<String>,
    pub(super) entries: Vec<Profile>,
    recent: Vec<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    favorites: BTreeMap<String, BTreeMap<String, String>>,
}
impl Book {
    pub(super) fn stored(&self, include: bool) -> Self {
        let mut b = self.clone();
        b.version = 1;
        if !include {
            b.favorites.clear();
        }
        for p in &mut b.entries {
            if !include || !p.remember {
                p.password.zeroize();
            }
        }
        b
    }
    pub(super) fn count(&self) -> usize {
        self.groups.len() + self.entries.len()
    }
    fn get(&self, id: &str) -> Option<&Profile> {
        self.entries.iter().find(|p| p.id == id)
    }
    fn put(&mut self, p: Profile) {
        if let Some(old) = self.entries.iter_mut().find(|a| a.id == p.id) {
            *old = p;
        } else {
            self.entries.push(p);
        }
    }
    pub(super) fn merge(&mut self, incoming: Self, details: &mut Vec<String>) -> Result<()> {
        if incoming.version > 1 {
            return Err(invalid());
        }
        for g in incoming.groups {
            let g = clean(&g);
            if g.is_empty() || g.matches('/').count() > 32 {
                return Err(invalid());
            }
            if self.groups.insert(g.clone()) {
                details.push(format!("+ DB / {g}"));
            }
        }
        let mut seen = BTreeSet::new();
        for mut p in incoming.entries {
            p.normalize()?;
            if !seen.insert(p.id.clone()) {
                return Err(invalid());
            }
            let old = self.get(&p.id);
            if p.password.is_empty() || p.password == "••••••••" {
                p.password = old
                    .filter(|o| o.same_host(&p) && o.port == p.port && p.remember)
                    .map(|o| o.password.clone())
                    .unwrap_or_default();
            }
            if !p.remember {
                p.password.zeroize();
            }
            let op = match old {
                None => "+",
                Some(o) if o.same_host(&p) => "↻",
                Some(_) => "⚠",
            };
            details.push(format!(
                "{op} DB / {} / {} · {}",
                p.group,
                p.name,
                p.endpoint()
            ));
            self.put(p);
        }
        for (id, items) in incoming.favorites {
            if self.get(&id).is_none()
                || items.values().any(|s| s.len() > 65536 || sql::sensitive(s))
            {
                return Err(invalid());
            }
            self.favorites.entry(id).or_default().extend(items);
        }
        self.collapsed.extend(incoming.collapsed);
        for id in incoming.recent {
            if self.get(&id).is_some() && !self.recent.contains(&id) {
                self.recent.push(id);
            }
        }
        Ok(())
    }
}
// None = no prompt. Some(None) = exit the application. Some(Some(id)) = close one tab.
#[allow(clippy::option_option)]
#[derive(Default)]
pub(crate) struct Workspace {
    pages: HashMap<u64, Page>,
    trees: HashMap<String, panel::Tree>,
    search: String,
    tree_focus: bool,
    tree_visible: bool,
    hide_props: bool,
    pub(crate) standard_dock: bool,
    find_object: bool,
    refresh: bool,
    pub(super) selected: String,
    pub(super) group: String,
    dialog: Option<Dialog>,
    rename: Option<super::rename::Prompt>,
    open: Option<Open>,
    notice: String,
    dirty: bool,
    close: Option<Option<u64>>,
    approved: Option<Option<u64>>,
    testing: Option<forms::Check>,
    trust: Option<forms::Trust>,
    focus: Option<u64>,
    compare: Option<(String, Table)>,
    secrets: HashMap<String, zeroize::Zeroizing<String>>,
}
impl Workspace {
    pub(crate) fn classic_layout(&self, id: u64) -> bool {
        !self.standard_dock && self.pages.contains_key(&id)
    }

    pub(super) fn invalidate_profiles(&mut self) {
        self.secrets.clear();
        self.trees.clear();
        self.selected.clear();
        self.group.clear();
        self.testing = None;
        self.trust = None;
    }
    pub(crate) const fn modal(&self) -> bool {
        self.dialog.is_some() || self.rename.is_some() || self.close.is_some()
    }
    pub(crate) fn confirm(&mut self, id: Option<u64>) -> bool {
        if self.approved == Some(id) {
            self.approved = None;
            return true;
        }
        if self
            .pages
            .iter()
            .any(|(tab, p)| id.is_none_or(|i| i == *tab) && p.pending())
        {
            self.close = Some(id);
            false
        } else {
            true
        }
    }
}
pub(crate) fn icon(paint: &egui::Painter, c: egui::Pos2, ink: Color32) {
    let pen = egui::Stroke::new(1.35, ink);
    for y in [-5., 0., 5.] {
        paint.add(egui::Shape::ellipse_stroke(
            c + egui::vec2(0., y),
            egui::vec2(7., 2.65),
            pen,
        ));
    }
    for x in [-7., 7.] {
        paint.vline(c.x + x, c.y - 5. ..=c.y + 5., pen);
    }
}
