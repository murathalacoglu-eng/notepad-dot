//! Text exchange works on a draft. Never put the encrypted account store,
//! SSH pins or machine-local key paths into a normal editor tab or session.
use super::{Account, MAX_PARALLEL, Protocol, Remote, Result, vault};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use zeroize::{Zeroize, Zeroizing};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    #[cfg(windows)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    directory: Option<super::work::directory::Directory>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    accounts: Vec<Record>,
    #[cfg(windows)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    workspace: Option<super::work::portable::Portable>,
    #[cfg(windows)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    databases: Option<super::database::Book>,
}
#[derive(Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct Record {
    #[serde(skip_serializing_if = "Option::is_none")]
    ftp_folder: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ssh_folder: Option<String>,
    name: String,
    protocol: String,
    host: String,
    port: Option<u16>,
    #[serde(alias = "username")]
    user: String,
    #[serde(alias = "secret")]
    password: Option<String>,
    root: Option<String>,
    parallel: Option<u8>,
    timeout: Option<u16>,
    visible: Option<bool>,
    readonly: Option<bool>,
    // Older text backups used this flag. Accept it without exporting it again.
    #[serde(rename = "live", skip_serializing)]
    _legacy_live: Option<bool>,
    environment: Option<String>,
    remember: Option<bool>,
    codec: Option<String>,
    filename_codec: Option<String>,
    startup: Option<bool>,
    upload_policy: Option<super::server::Decision>,
    download_policy: Option<super::server::Decision>,
    local: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    favorites: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    links: Vec<Mapping>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Mapping {
    local: PathBuf,
    target: String,
    #[serde(default)]
    mirror_deletes: bool,
}
#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum Scope {
    #[default]
    All,
    Files,
    Ssh,
    #[cfg(windows)]
    Desktop(super::work::Kind),
    #[cfg(windows)]
    Database,
}
impl Scope {
    pub(super) fn accepts(self, account: &Account) -> bool {
        match self {
            Self::All => true,
            Self::Files => account.protocol != Protocol::Ssh,
            Self::Ssh => account.protocol == Protocol::Ssh,
            #[cfg(windows)]
            Self::Desktop(_) | Self::Database => false,
        }
    }
}
pub(super) struct Changes {
    pub accounts: Vec<Account>,
    pub details: Vec<String>,
    pub links: Vec<super::links::Link>,
    favorites: Vec<(String, Vec<String>)>,
    #[cfg(windows)]
    book: Option<super::work::Book>,
}
impl Changes {
    pub const fn len(&self) -> usize {
        self.accounts.len() + self.details.len()
    }
}
fn invalid() -> String {
    tr!(
        "Check connection settings",
        "Bağlantı ayarlarını kontrol edin"
    )
    .into()
}
fn document(items: &[Account], include: bool) -> Document {
    let accounts = items
        .iter()
        .map(|a| Record {
            name: a.name.clone(),
            host: a.host.clone(),
            user: a.user.clone(),
            port: Some(a.port),
            protocol: a.protocol.label().into(),
            root: Some(a.root.clone()),
            parallel: Some(a.parallel),
            timeout: Some(a.timeout),
            visible: Some(a.visible),
            readonly: Some(a.readonly),
            _legacy_live: None,
            environment: (!a.environment.is_empty()).then(|| a.environment.clone()),
            remember: Some(a.remember),
            password: (include && a.remember && a.key.is_empty()).then(|| a.secret.clone()),
            codec: (!a.codec.is_empty()).then(|| a.codec.clone()),
            filename_codec: (!a.filename_codec.is_empty()).then(|| a.filename_codec.clone()),
            upload_policy: a.upload_policy,
            download_policy: a.download_policy,
            ..Record::default()
        })
        .collect::<Vec<_>>();
    Document {
        #[cfg(windows)]
        directory: None,
        accounts,
        #[cfg(windows)]
        workspace: None,
        #[cfg(windows)]
        databases: None,
    }
}
fn render(items: &[Account], include: bool) -> Result<Zeroizing<String>> {
    if items.is_empty() {
        return Ok(Zeroizing::default());
    }
    toml::to_string_pretty(&document(items, include))
        .map(Zeroizing::new)
        .map_err(|_| invalid())
}
impl Record {
    fn merge(self, old: Option<&Account>) -> Result<Account> {
        let protocol = match self.protocol.to_ascii_uppercase().as_str() {
            "SFTP" | "" => Protocol::Sftp,
            "SSH" => Protocol::Ssh,
            "FTP" => Protocol::Ftp,
            "FTPS" => Protocol::Ftps,
            _ => return Err(invalid()),
        };
        let port = self
            .port
            .unwrap_or_else(|| if protocol.ssh() { 22 } else { 21 });
        // Omitted passwords and machine-specific options survive an edit only
        // if the server, port, username and protocol are unchanged.
        let matched = old
            .filter(|a| a.endpoint() == (self.host.as_str(), self.user.as_str(), port, protocol));
        let mut a = matched.cloned().unwrap_or_else(Account::new);
        a.name = self.name;
        a.host = self.host;
        a.user = self.user;
        a.port = port;
        a.protocol = protocol;
        if let Some(value) = self.password {
            if !a.key.is_empty() {
                return Err(invalid());
            }
            a.secret = value;
        }
        if let Some(root) = self.root {
            a.root = root;
        }
        if let Some(codec) = self.codec {
            a.codec = codec;
        }
        if let Some(codec) = self.filename_codec {
            a.filename_codec = codec;
        }
        if let Some(local) = self.local {
            a.local = local;
        }
        if let Some(startup) = self.startup {
            a.startup = startup;
        }
        a.upload_policy = self.upload_policy.or(a.upload_policy);
        a.download_policy = self.download_policy.or(a.download_policy);
        a.visible = self.visible.unwrap_or(a.visible);
        a.readonly = self.readonly.unwrap_or(a.readonly);
        if let Some(environment) = self.environment {
            a.environment = environment;
        }
        a.remember = self.remember.unwrap_or(a.remember);
        a.parallel = self.parallel.unwrap_or(a.parallel);
        a.timeout = self.timeout.unwrap_or(a.timeout);
        if !(1..=MAX_PARALLEL).contains(&a.parallel)
            || !(3..=120).contains(&a.timeout)
            || [&a.codec, &a.filename_codec]
                .iter()
                .any(|c| !c.is_empty() && super::Encoding::named(c).is_none())
        {
            return Err(invalid());
        }
        a.validate()?;
        Ok(a)
    }
}
// A file opened for backup is a snapshot, never the active account store.
struct Snapshot {
    path: PathBuf,
    accounts: Vec<Account>,
}
impl Drop for Snapshot {
    fn drop(&mut self) {
        for account in &mut self.accounts {
            account.secret.zeroize();
        }
    }
}

pub(super) struct Edit {
    source: Option<Snapshot>,
    pub copied_until: f64,
    pub text: Zeroizing<String>,
    pub widget: eframe::egui::Id,
    pub include: bool,
    pub dirty: bool,
    pub preview: Option<Changes>,
    pub scope: Scope,
    pub count: usize,
    #[cfg(windows)]
    book: Option<super::work::Book>,
}
impl Edit {
    pub fn new(accounts: &[Account], include: bool) -> Result<Self> {
        Ok(Self {
            source: None,
            copied_until: f64::NEG_INFINITY,
            text: render(accounts, include)?,
            widget: eframe::egui::Id::new(vault::unique()),
            include,
            dirty: false,
            preview: None,
            scope: Scope::All,
            count: accounts.len(),
            #[cfg(windows)]
            book: None,
        })
    }

    pub fn from_file(path: PathBuf) -> Result<Self> {
        #[cfg(windows)]
        let mut book = None;
        #[cfg(windows)]
        let loaded = vault::load_store(&path).map(|(items, b)| {
            book = Some(b);
            items
        });
        #[cfg(not(windows))]
        let loaded = vault::load_local(&path);
        let accounts = match loaded {
            Ok(accounts) => accounts,
            Err(error) => match vault::import(&path, None) {
                Ok(vault::Import::Accounts(accounts)) => accounts,
                _ => return Err(error),
            },
        };
        let source = Snapshot { path, accounts };
        let mut edit = Self::new(&source.accounts, false)?;
        edit.source = Some(source);
        #[cfg(windows)]
        {
            edit.book = book;
        }
        Ok(edit)
    }

    pub fn source_path(&self) -> Option<&std::path::Path> {
        self.source.as_ref().map(|s| s.path.as_path())
    }

    pub fn saved<'a>(&'a self, local: &'a [Account]) -> &'a [Account] {
        self.source.as_ref().map_or(local, |s| &s.accounts)
    }

    fn snapshot(
        &self,
        remote: &Remote,
        scope: Scope,
        include: bool,
    ) -> Result<(usize, Zeroizing<String>)> {
        let items = self.saved(&remote.accounts);
        let mut doc = document(items, include);
        #[cfg(windows)]
        if let Some(book) = if self.source.is_some() {
            self.book.as_ref()
        } else {
            Some(&remote.work.book)
        } {
            if scope == Scope::All && book.directory.current() {
                doc.directory = Some(book.directory.portable());
            }
            for (row, account) in doc.accounts.iter_mut().zip(items) {
                for (slot, group) in [
                    (&mut row.ftp_folder, book.ftp_groups.group(&account.id)),
                    (&mut row.ssh_folder, book.ssh_groups.group(&account.id)),
                ] {
                    if !group.is_empty() {
                        *slot = Some(group.into());
                    }
                }
            }
        }
        if self.source.is_none() {
            for (row, account) in doc.accounts.iter_mut().zip(items) {
                row.startup = Some(account.startup);
                row.local = (!account.local.is_empty()).then(|| account.local.clone());
                row.favorites = remote
                    .desktop
                    .places
                    .remote
                    .get(&account.id)
                    .cloned()
                    .unwrap_or_default();
                row.links = remote
                    .desktop
                    .places
                    .links
                    .iter()
                    .filter(|l| l.account == account.id && l.allowed(account))
                    .map(|l| Mapping {
                        local: l.local.clone(),
                        target: l.target.clone(),
                        mirror_deletes: l.mirror_deletes,
                    })
                    .collect();
            }
        }
        let mut i = 0;
        doc.accounts.retain(|_| {
            let keep = scope.accepts(&items[i]);
            i += 1;
            keep
        });
        #[cfg(windows)]
        if matches!(scope, Scope::All | Scope::Desktop(_)) {
            let src = if self.source.is_some() {
                self.book.as_ref()
            } else {
                Some(&remote.work.book)
            };
            if let Some(book) = src {
                let data = book.portable(
                    if let Scope::Desktop(k) = scope {
                        Some(k)
                    } else {
                        None
                    },
                    include,
                );
                if data.count() > 0 {
                    doc.workspace = Some(data);
                }
            }
        }
        #[cfg(windows)]
        if matches!(scope, Scope::All | Scope::Database)
            && let Some(b) = if self.source.is_some() {
                self.book.as_ref()
            } else {
                Some(&remote.work.book)
            }
            && b.databases.count() > 0
        {
            doc.databases = Some(b.databases.stored(include));
        }
        let count = doc.accounts.len();
        #[cfg(windows)]
        let count = count
            + doc
                .databases
                .as_ref()
                .map_or(0, super::database::Book::count);
        #[cfg(windows)]
        let count = count
            + doc
                .workspace
                .as_ref()
                .map_or(0, super::work::portable::Portable::count);
        Ok((
            count,
            Zeroizing::new(toml::to_string_pretty(&doc).map_err(|_| invalid())?),
        ))
    }
    pub fn select(&mut self, remote: &Remote, scope: Scope, include: bool) -> Result<()> {
        let (count, text) = self.snapshot(remote, scope, include)?;
        self.count = count;
        self.scope = scope;
        self.include = include;
        self.text = text;
        self.widget = eframe::egui::Id::new(vault::unique());
        self.copied_until = f64::NEG_INFINITY;
        self.dirty = false;
        self.preview = None;
        Ok(())
    }
    pub fn copy_saved(&self, remote: &Remote) -> Result<String> {
        if self.dirty {
            return Ok(self
                .snapshot(remote, self.scope, self.include)?
                .1
                .as_str()
                .to_owned());
        }
        Ok(self.text.as_str().to_owned())
    }
    #[cfg(test)]
    pub fn set_include(&mut self, local: &[Account], include: bool) -> Result<()> {
        self.text = render(self.saved(local), include)?;
        self.widget = eframe::egui::Id::new(vault::unique());
        self.include = include;
        self.copied_until = f64::NEG_INFINITY;
        Ok(())
    }

    #[cfg(test)]
    pub fn backup(&self, local: &[Account]) -> Result<String> {
        // Never use an unsaved, possibly incomplete draft as a backup.
        if self.dirty {
            return Ok(render(self.saved(local), self.include)?.as_str().to_owned());
        }
        Ok(self.text.as_str().to_owned())
    }
}

impl Remote {
    #[cfg(test)]
    pub(super) fn text_changes(&self, text: &str) -> Result<Vec<Account>> {
        Ok(self.preview_text(text)?.accounts)
    }
    pub(super) fn preview_text(&self, text: &str) -> Result<Changes> {
        if text.len() > 4_194_304 {
            return Err(invalid());
        }
        let text = text.trim_start_matches('\u{feff}').trim_start();
        let doc: Document = if let Some(export) = vault::pasted_export(text) {
            let mut pasted = document(&export?, true);
            for row in &mut pasted.accounts {
                // A password-free export cannot revoke an existing saved login.
                if row.password.is_none() {
                    row.remember = None;
                }
            }
            pasted
        } else {
            toml::from_str(text).map_err(|e| {
                let line = e.span().map_or(1, |s| {
                    text.as_bytes()
                        .iter()
                        .take(s.start)
                        .filter(|b| **b == b'\n')
                        .count()
                        + 1
                });
                // Do not echo the line, which may contain a pasted password.
                format!("TOML · {line} · {}", invalid())
            })?
        };
        let mut details = Vec::new();
        #[cfg(windows)]
        let mut book = if let Some(data) = doc.workspace {
            let plan = data.plan(&self.work.book)?;
            details = plan.rows;
            Some(plan.next)
        } else {
            None
        };
        #[cfg(windows)]
        if let Some(db) = doc.databases {
            book.get_or_insert_with(|| self.work.book.clone())
                .databases
                .merge(db, &mut details)?;
        }
        #[cfg(windows)]
        if let Some(d) = doc.directory
            && book
                .get_or_insert_with(|| self.work.book.clone())
                .directory
                .merge(d)?
        {
            details.push(tr!("Connection folders", "Bağlantı klasörleri").into());
        }
        let mut links = Vec::new();
        let mut favorites = Vec::new();
        let mut current = HashMap::new();
        let mut duplicates = HashSet::new();
        for a in &self.accounts {
            if current.insert(a.name.as_str(), a).is_some() {
                duplicates.insert(a.name.as_str());
            }
        }
        let mut names = HashSet::new();
        let mut changes = Vec::new();
        for (index, mut row) in doc.accounts.into_iter().enumerate() {
            if duplicates.contains(row.name.as_str()) || !names.insert(row.name.clone()) {
                return Err(format!(
                    "{} · #{}",
                    tr!("Duplicate account name", "Yinelenen hesap adı"),
                    index + 1
                ));
            }
            let old = current.get(row.name.as_str()).copied();
            let paths = std::mem::take(&mut row.favorites);
            let mappings = std::mem::take(&mut row.links);
            #[cfg(windows)]
            let folders = [
                (false, row.ftp_folder.take()),
                (true, row.ssh_folder.take()),
            ];
            let account = row
                .merge(old)
                .map_err(|e| format!("#{} · {e}", index + 1))?;
            #[cfg(windows)]
            for (ssh, folder) in folders {
                if let Some(g) = folder
                    && book
                        .get_or_insert_with(|| self.work.book.clone())
                        .set_folder(&account.id, ssh, &g)?
                {
                    details.push(format!("{} → {g}", account.name));
                }
            }
            let places = &self.desktop.places;
            let mut added = Vec::new();
            for path in paths {
                if !super::valid_path(&path) {
                    return Err(invalid());
                }
                if !places
                    .remote
                    .get(&account.id)
                    .is_some_and(|v| v.contains(&path))
                    && !added.contains(&path)
                {
                    added.push(path);
                }
            }
            if !added.is_empty() {
                details.push(format!("★ {} · {}", account.name, added.len()));
                favorites.push((account.id.clone(), added));
            }
            for m in mappings {
                let mut link = super::links::Offer::new(&m.local, &account, &m.target).link;
                if !link.allowed(&account) {
                    return Err(invalid());
                }
                let account_id = &account.id;
                if places
                    .links
                    .iter()
                    .chain(&links)
                    .any(|l| &l.account == account_id && l.local == m.local && l.target == m.target)
                {
                    continue;
                }
                link.paused = true;
                link.mirror_deletes = m.mirror_deletes;
                details.push(format!(
                    "⏸ {}  ·  {} → {}",
                    account.name,
                    m.local.display(),
                    m.target
                ));
                links.push(link);
            }
            if old != Some(&account) {
                changes.push(account);
            }
        }
        Ok(Changes {
            accounts: changes,
            details,
            links,
            favorites,
            #[cfg(windows)]
            book,
        })
    }
    pub(super) fn save_text_changes(&mut self, changes: &Changes, open: &[String]) -> bool {
        self.commit_text_changes(changes, open, Self::save)
    }
    fn commit_text_changes(
        &mut self,
        changes: &Changes,
        open: &[String],
        persist: impl FnOnce(&mut Self) -> bool,
    ) -> bool {
        let mut next = self.accounts.clone();
        let mut reset = Vec::new();
        for new in &changes.accounts {
            if let Some(old) = next.iter_mut().find(|a| a.name == new.name) {
                if open.contains(&old.id) || self.busy(&old.id) {
                    self.message = tr!(
                        "Close files and transfers first",
                        "Önce dosyaları ve aktarımları kapatın"
                    )
                    .into();
                    return false;
                }
                reset.push(old.id.clone());
                old.clone_from(new);
            } else {
                next.push(new.clone());
            }
        }
        let before = std::mem::replace(&mut self.accounts, next);
        #[cfg(windows)]
        let old_book = changes
            .book
            .as_ref()
            .map(|next| std::mem::replace(&mut self.work.book, next.clone()));
        if !persist(self) {
            #[cfg(windows)]
            if let Some(old) = old_book {
                self.work.book = old;
            }
            self.accounts = before;
            return false;
        }
        #[cfg(windows)]
        if old_book.is_some() {
            self.work.organizer.forget_moves();
            self.db.invalidate_profiles();
        }
        if !changes.links.is_empty() || !changes.favorites.is_empty() {
            self.desktop
                .places
                .links
                .extend(changes.links.iter().cloned());
            for (id, paths) in &changes.favorites {
                self.desktop
                    .places
                    .remote
                    .entry(id.clone())
                    .or_default()
                    .extend(paths.iter().cloned());
            }
            self.links.dirty = true;
        }
        for id in reset {
            self.views.remove(&id);
            if self.active.as_ref() == Some(&id) {
                self.active = None;
            }
            if self.failed.as_ref().is_some_and(|j| j.account == id) {
                self.failed = None;
                self.failure_notice = None;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(windows)]
    #[test]
    fn shared_directory_text_roundtrip_maps_new_ids() -> Result<()> {
        let mut source = Remote::default();
        let mut ftp = Account::new();
        ftp.name = "Host".into();
        ftp.host = "test.example".into();
        ftp.user = "test".into();
        source.work.book.set_folder(&ftp.id, false, "Site/FTP")?;
        source.work.book.set_folder(&ftp.id, true, "Site/SSH")?;
        source.work.book.ssh_groups.folders.insert("Empty".into());
        source.work.book.sync_directory();
        source.accounts.push(ftp);
        let mut edit = Edit::new(&[], false)?;
        edit.select(&source, Scope::All, true)?;
        let text = edit.copy_saved(&source)?;
        let mut target = Remote::default();
        let changes = target.preview_text(&text)?;
        assert!(target.commit_text_changes(&changes, &[], |r| {
            r.work.book.sync_directory();
            true
        }));
        let id = &target.accounts[0].id;
        assert_eq!(target.work.book.ftp_groups.group(id), "Site/FTP");
        assert_eq!(target.work.book.ssh_groups.group(id), "Site/SSH");
        assert!(target.work.book.databases.groups.contains("Empty"));
        assert_eq!(target.preview_text(&text)?.len(), 0);
        Ok(())
    }
    #[cfg(windows)]
    #[test]
    fn one_clipboard_restores_all_protocols_groups_and_paused_links() -> Result<()> {
        use crate::remote::work::Kind;
        let dir = tempfile::tempdir().map_err(crate::remote::err)?;
        let mut source = Remote::default();
        let mut ftp = Account::new();
        ftp.name = "Files".into();
        ftp.host = "files.example".into();
        ftp.user = "test".into();
        ftp.secret = "files-secret".into();
        ftp.startup = true;
        let mut shell = ftp.clone();
        shell.id = vault::unique();
        shell.name = "Shell".into();
        shell.protocol = Protocol::Ssh;
        shell.startup = false;
        source
            .desktop
            .places
            .remote
            .insert(ftp.id.clone(), vec!["/www".into()]);
        let mut link = super::super::links::Offer::new(&dir.path().join("site"), &ftp, "/www").link;
        link.mirror_deletes = true;
        source.desktop.places.links.push(link);
        source.accounts = vec![ftp, shell];
        let mut text = String::from(
            r#"
[[workspace.folders]]
kind="Vnc"
path="Company/Empty"
collapsed=true
"#,
        );
        for kind in ["Vnc", "Rdp", "Browser"] {
            use std::fmt::Write as _;
            write!(
                text,
                r#"
[[workspace.connections]]
kind="{kind}"
group="Company/Office"
name="Lab"
host="lab.example"
password="workspace-secret"
notes="İç ağ"
favorite=true
remember=true
clipboard=true
"#
            )
            .map_err(crate::remote::err)?;
        }
        let items = source.preview_text(&text)?;
        assert!(source.commit_text_changes(&items, &[], |_| true));
        let mut edit = Edit::new(&[], false)?;
        edit.select(&source, Scope::All, false)?;
        assert!(!edit.text.contains("secret"));
        edit.select(&source, Scope::Desktop(Kind::Vnc), true)?;
        assert!(
            edit.text.contains("Company/Empty")
                && !edit.text.contains("Rdp")
                && !edit.text.contains("files-secret")
        );
        edit.select(&source, Scope::All, true)?;
        let backup = edit.copy_saved(&source)?;
        assert!(backup.contains("files-secret") && backup.contains("workspace-secret"));
        let mut target = Remote::default();
        assert!(
            target
                .preview_text(&backup.replace("lab.example", "bad host"))
                .is_err()
        );
        let plan = target.preview_text(&backup)?;
        assert!(!target.commit_text_changes(&plan, &[], |_| false));
        assert!(
            target.accounts.is_empty()
                && target.work.book.portable(None, true).count() == 0
                && target.desktop.places.links.is_empty()
        );
        let path = dir.path().join("new-pc.npvault");
        assert!(target.commit_text_changes(&plan, &[], |r| {
            vault::save_store(&path, &r.accounts, &r.work.book).is_ok()
        }));
        let (accounts, book) = vault::load_store(&path)?;
        assert_eq!(accounts.len(), 2);
        assert_eq!(accounts[0].secret, "files-secret");
        assert!(accounts[0].startup);
        assert!(target.desktop.places.links[0].paused);
        assert!(target.desktop.places.links[0].mirror_deletes);
        assert!(target.desktop.places.links[0].allowed(&accounts[0]));
        assert_eq!(target.desktop.places.remote[&accounts[0].id], ["/www"]);
        target.accounts = accounts;
        target.work.book = book;
        assert_eq!(target.preview_text(&backup)?.len(), 0);
        edit.select(&target, Scope::All, true)?;
        assert_eq!(backup, edit.copy_saved(&target)?);
        edit.select(&target, Scope::All, false)?;
        assert_eq!(target.preview_text(&edit.text)?.len(), 0);
        Ok(())
    }

    #[test]
    fn legacy_live_field_is_accepted_and_retired() -> Result<()> {
        let old = r#"[[accounts]]
name = "Test"
host = "example.test"
user = "demo"
live = true
readonly = true
environment = "Staging"
"#;
        let rows = Remote::default().text_changes(old)?;
        assert!(rows[0].readonly);
        assert_eq!(rows[0].environment, "Staging");
        assert!(!render(&rows, false)?.contains("live ="));
        Ok(())
    }
    #[test]
    fn backup_draft_and_external_file_are_isolated() -> Result<()> {
        let folder = tempfile::tempdir().map_err(crate::remote::err)?;
        let path = folder.path().join("external.npvault");
        let mut a = Account::new();
        a.host = "one.example.org".into();
        a.name = "Bir".into();
        a.user = "demo".into();
        a.secret = "fixture-secret".into();
        let local = [a.clone()];
        let mut edit = Edit::new(&local, false)?;
        edit.text.clear();
        edit.dirty = true;
        assert!(edit.backup(&local)?.contains("one.example.org"));
        a.host = "two.example.org".into();
        vault::export(&path, &[a.clone()], true)?;
        let mut other = Edit::from_file(path.clone())?;
        assert_eq!(other.source_path(), Some(path.as_path()));
        assert!(!other.text.contains("fixture-secret"));
        other.set_include(&local, true)?;
        let copied = other.backup(&local)?;
        assert!(copied.contains("fixture-secret") && !copied.contains("one.example.org"));
        let restored = Remote::default().text_changes(&copied)?;
        assert_eq!(restored[0].host, a.host);
        assert_eq!(restored[0].secret, a.secret);
        other.set_include(&local, false)?;
        assert!(!other.backup(&local)?.contains("fixture-secret"));
        #[cfg(windows)]
        {
            let protected = folder.path().join("accounts.windows.npvault");
            vault::save_local(&protected, &[a])?;
            let mut stored = Edit::from_file(protected)?;
            assert!(!stored.text.contains("fixture-secret"));
            stored.set_include(&local, true)?;
            assert_eq!(stored.backup(&local)?, copied);
        }
        Ok(())
    }
    #[test]
    fn paste_export_preserves_omitted_passwords() -> Result<()> {
        let folder = tempfile::tempdir().map_err(crate::remote::err)?;
        let path = folder.path().join("export.npvault");
        let mut r = Remote::default();
        let mut a = Account::new();
        a.name = "Example".into();
        a.host = "example.org".into();
        a.user = "demo".into();
        a.secret = "example-only".into();
        r.accounts.push(a);
        for include in [false, true] {
            vault::export(&path, &r.accounts, include)?;
            let text = std::fs::read_to_string(&path)
                .map_err(crate::remote::err)?
                .replace('\n', "\r\n");
            assert!(r.text_changes(&text)?.is_empty());
            let rows = Remote::default().text_changes(&text)?;
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].secret.is_empty(), !include);
            assert!(!rows[0].startup);
        }
        Ok(())
    }
    #[test]
    fn paste_merges_by_name_and_cannot_redirect_hidden_secrets() -> Result<()> {
        let mut r = Remote::default();
        let mut first = Account::new();
        first.name = "Test".into();
        first.host = "one.test".into();
        first.user = "user".into();
        first.secret = "example-secret".into();
        first.pinned = "sample-pin".into();
        first.startup = true;
        r.accounts.push(first);
        let mut text = render(&r.accounts, false)?;
        assert!(!text.contains("example-secret") && !text.contains("sample-pin"));
        assert!(r.text_changes(&text)?.is_empty());
        let included = render(&r.accounts, true)?;
        assert!(included.contains("example-secret") && r.text_changes(&included)?.is_empty());
        let change = r.text_changes(&text.replace("one.test", "two.test"))?;
        assert!(change[0].secret.is_empty() && change[0].pinned.is_empty() && !change[0].startup);
        text.push_str("\n[[accounts]]\nname='İkinci'\nprotocol='ftp'\nhost='two.test'\nuser='user'\npassword='demo'\n");
        let rows = r.text_changes(&text)?;
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].port, 21);
        assert!(rows[0].visible && rows[0].remember);
        let duplicate = format!("{}\n{}", text.as_str(), text.as_str());
        assert!(r.text_changes(&duplicate).is_err());
        assert!(
            r.text_changes("password = 'bad secret")
                .is_err_and(|e| !e.contains("bad secret"))
        );
        assert_eq!(r.accounts.len(), 1);
        Ok(())
    }
}
