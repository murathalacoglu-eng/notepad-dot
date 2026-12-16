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
    accounts: Vec<Record>,
}
#[derive(Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct Record {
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
        })
        .collect::<Vec<_>>();
    Document { accounts }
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
    pub preview: Option<Vec<Account>>,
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
        })
    }

    pub fn from_file(path: PathBuf) -> Result<Self> {
        let accounts = match vault::load_local(&path) {
            Ok(accounts) => accounts,
            Err(error) => match vault::import(&path, None) {
                Ok(vault::Import::Accounts(accounts)) => accounts,
                _ => return Err(error),
            },
        };
        let source = Snapshot { path, accounts };
        let mut edit = Self::new(&source.accounts, false)?;
        edit.source = Some(source);
        Ok(edit)
    }

    pub fn source_path(&self) -> Option<&std::path::Path> {
        self.source.as_ref().map(|s| s.path.as_path())
    }

    pub fn saved<'a>(&'a self, local: &'a [Account]) -> &'a [Account] {
        self.source.as_ref().map_or(local, |s| &s.accounts)
    }

    pub fn set_include(&mut self, local: &[Account], include: bool) -> Result<()> {
        self.text = render(self.saved(local), include)?;
        self.widget = eframe::egui::Id::new(vault::unique());
        self.include = include;
        self.copied_until = f64::NEG_INFINITY;
        Ok(())
    }

    pub fn backup(&self, local: &[Account]) -> Result<String> {
        // Never use an unsaved, possibly incomplete draft as a backup.
        if self.dirty {
            return Ok(render(self.saved(local), self.include)?.as_str().to_owned());
        }
        Ok(self.text.as_str().to_owned())
    }
}

impl Remote {
    pub(super) fn text_changes(&self, text: &str) -> Result<Vec<Account>> {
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
        let mut current = HashMap::new();
        let mut duplicates = HashSet::new();
        for a in &self.accounts {
            if current.insert(a.name.as_str(), a).is_some() {
                duplicates.insert(a.name.as_str());
            }
        }
        let mut names = HashSet::new();
        let mut changes = Vec::new();
        for (index, row) in doc.accounts.into_iter().enumerate() {
            if duplicates.contains(row.name.as_str()) || !names.insert(row.name.clone()) {
                return Err(format!(
                    "{} · #{}",
                    tr!("Duplicate account name", "Yinelenen hesap adı"),
                    index + 1
                ));
            }
            let old = current.get(row.name.as_str()).copied();
            let account = row
                .merge(old)
                .map_err(|e| format!("#{} · {e}", index + 1))?;
            if old != Some(&account) {
                changes.push(account);
            }
        }
        Ok(changes)
    }
    pub(super) fn save_text_changes(&mut self, changes: &[Account], open: &[String]) -> bool {
        let mut next = self.accounts.clone();
        let mut reset = Vec::new();
        for new in changes {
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
        if !self.save() {
            self.accounts = before;
            return false;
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
