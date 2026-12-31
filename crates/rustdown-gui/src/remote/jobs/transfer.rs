#[cfg(test)]
mod coverage;
mod notes;
mod portable;

use super::{Plan, Result, err, vault};
use crate::session::backup::Snapshot;
use crate::{
    preferences::UserPreferences,
    remote::{Account, work::Book},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};
use zeroize::Zeroizing;

pub(super) const LIMIT: u64 = 128 * 1024 * 1024;
const SIGN: &[u8] = b"NPD-BACKUP-1";
const PENDING: &str = "restore-pending.bin";
const PREVIOUS: &str = "restore-previous.bin";
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Bundle {
    version: u8,
    settings: String,
    accounts: Vec<Account>,
    book: Book,
    plan: Plan,
    dictionary: Option<String>,
    network: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    notes: Vec<notes::Saved>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    portable: Option<portable::Portable>,
}
pub(super) struct Paths {
    settings: PathBuf,
    vault: PathBuf,
    root: PathBuf,
    drafts: PathBuf,
    system: bool,
}
impl Paths {
    pub fn current() -> Result<Self> {
        Ok(Self {
            settings: crate::preferences::config_file_path().ok_or("Ayar klasörü yok")?,
            vault: crate::remote::vault_path()?,
            root: super::root()?,
            drafts: crate::tab::draft_dir(),
            system: true,
        })
    }
    fn pending(&self) -> PathBuf {
        self.root.join(PENDING)
    }
    fn previous(&self) -> PathBuf {
        self.root.join(PREVIOUS)
    }
    fn dictionary(&self) -> PathBuf {
        self.settings.with_file_name("dictionary.txt")
    }
    fn db(&self) -> PathBuf {
        self.root.join("network.sqlite3")
    }
    fn plan(&self) -> PathBuf {
        self.root.join(super::FILE)
    }
    fn snapshot(&self, settings: Option<String>, live: Option<Snapshot>) -> Result<Bundle> {
        let (accounts, book) = vault::load_store(&self.vault)?;
        let network = if self.db().try_exists().map_err(err)? {
            let file = tempfile::NamedTempFile::new().map_err(err)?;
            let db = rusqlite::Connection::open_with_flags(
                self.db(),
                rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
            )
            .map_err(err)?;
            db.backup("main", file.path(), None::<fn(rusqlite::backup::Progress)>)
                .map_err(err)?;
            Some(STANDARD.encode(read(file.path())?))
        } else {
            None
        };
        let settings = match settings {
            Some(s) => s,
            None if self.settings.try_exists().map_err(err)? => {
                fs::read_to_string(&self.settings).map_err(err)?
            }
            None => toml::to_string(&UserPreferences::default()).map_err(err)?,
        };
        let dictionary = if self.dictionary().try_exists().map_err(err)? {
            Some(fs::read_to_string(self.dictionary()).map_err(err)?)
        } else {
            None
        };
        let b = Bundle {
            version: 3,
            accounts,
            book: book.stored(),
            settings,
            plan: Plan::load(&self.plan())?,
            network,
            dictionary,
            notes: notes::collect(&self.root.join("Notes"), false)?,
            portable: Some(portable::Portable::collect(self, live)?),
        };
        b.check()?;
        Ok(b)
    }
    fn apply(&self, b: &Bundle, local: Option<&Bundle>) -> Result<()> {
        b.check()?;
        let network = b.database()?;
        let added = notes::merge(&self.root.join("Notes"), &b.notes)?;
        if let Some(previous) = local {
            let mut incoming: UserPreferences = toml::from_str(&b.settings).map_err(err)?;
            let mut groups = toml::from_str::<UserPreferences>(&previous.settings)
                .map_err(err)?
                .explorer
                .note_groups;
            groups.merge_notes(&incoming.explorer.note_groups, &added);
            incoming.explorer.note_groups = groups;
            vault::write(
                &self.settings,
                toml::to_string(&incoming).map_err(err)?.as_bytes(),
            )?;
        } else {
            vault::write(&self.settings, b.settings.as_bytes())?;
        }
        vault::save_store(&self.vault, &b.accounts, &b.book)?;
        b.plan.save(&self.plan())?;
        replace_optional(
            &self.dictionary(),
            b.dictionary.as_deref().map(str::as_bytes),
        )?;
        replace_optional(&self.db(), network.as_deref())?;
        if let Some(data) = &b.portable {
            data.restore(self, added)?;
        }
        Ok(())
    }
    fn protect(&self, b: &Bundle, path: &Path) -> Result<()> {
        fs::create_dir_all(&self.root).map_err(err)?;
        let raw = b.bytes()?;
        let locked = crate::win_ffi::protect_profile(&raw, true).map_err(err)?;
        vault::write(path, &locked)
    }
    fn protected(path: &Path) -> Result<Bundle> {
        let raw =
            Zeroizing::new(crate::win_ffi::protect_profile(&read(path)?, false).map_err(err)?);
        decode(&raw)
    }
    fn launch(&self) -> Result<String> {
        let marker = self.root.join("restore-applying");
        let _guard = super::lock(&self.root)?;
        for suffix in ["-wal", "-shm", "-journal"] {
            if self
                .root
                .join(format!("network.sqlite3{suffix}"))
                .try_exists()
                .map_err(err)?
            {
                return Err(
                    "Ağ veritabanı kullanımda. Tüm pencereleri kapatıp yeniden deneyin.".into(),
                );
            }
        }
        if marker.try_exists().map_err(err)? {
            self.apply(&Self::protected(&self.previous())?, None)?;
            replace_optional(&self.pending(), None)?;
            fs::remove_file(marker).map_err(err)?;
            return Ok("Yarım kalan yükleme geri alındı.".into());
        }
        let mut incoming = Self::protected(&self.pending())?;
        let previous = self.snapshot(None, None)?;
        if incoming.book.api.entries.is_empty()
            && incoming.book.api.history.is_empty()
            && incoming.book.api.reports.is_empty()
        {
            incoming.book.api.clone_from(&previous.book.api);
            incoming.book.sync_directory();
        }
        // Older profiles have paths but no labels, groups or view options.
        // Keep target metadata for matching paths and any target-only favorites.
        let doc = toml::from_str::<toml::Value>(&incoming.settings).map_err(err)?;
        let saved = doc.get("explorer").and_then(|v| v.get("places"));
        let keep_local = saved.and_then(|v| v.get("view")).is_none();
        let keep_remote = saved.and_then(|v| v.get("remote_tags")).is_none();
        let keep_languages = doc
            .get("code_settings")
            .and_then(|v| v.get("file_languages"))
            .is_none();
        if keep_local || keep_remote || keep_languages {
            let mut restored: UserPreferences = toml::from_str(&incoming.settings).map_err(err)?;
            let current: UserPreferences = toml::from_str(&previous.settings).map_err(err)?;
            if keep_languages {
                restored.code_settings.file_languages = current.code_settings.file_languages;
            }
            let target = &mut restored.explorer.places;
            let old = current.explorer.places;
            if keep_local {
                target.view = old.view;
                for p in old.favorites {
                    if !target.favorites.contains(&p) {
                        target.favorites.push(p);
                    }
                }
            }
            if keep_remote {
                target.remote_tags = old.remote_tags;
                for (id, paths) in old.remote {
                    let list = target.remote.entry(id).or_default();
                    for p in paths {
                        if !list.contains(&p) {
                            list.push(p);
                        }
                    }
                }
            }
            incoming.settings = toml::to_string(&restored).map_err(err)?;
        }
        if incoming.version < 3 {
            // Earlier archives had no concept of browser site logins.
            incoming.book.preserve_site_logins(&previous.book);
            incoming.check()?;
        }
        self.protect(&previous, &self.previous())?;
        vault::write(&marker, b"1")?;
        if let Err(e) = self.apply(&incoming, Some(&previous)) {
            self.apply(&previous, None)
                .map_err(|_| "Geri alma tamamlanamadı. Dosyalar korunuyor, yeniden açın.")?;
            replace_optional(&self.pending(), None)?;
            fs::remove_file(marker).map_err(err)?;
            return Err(format!("Yükleme geri alındı · {e}"));
        }
        fs::remove_file(self.pending()).map_err(err)?;
        fs::remove_file(marker).map_err(err)?;
        if self.system
            && let Some(enabled) = incoming.cmd_setting()
            && let Err(e) = crate::terminal::integration::configure(enabled)
        {
            return Ok(format!(
                "Yedek yüklendi. Windows CMD ayarı uygulanamadı · {}",
                crate::terminal::integration::message(&e)
            ));
        }
        Ok("Yedek geri yüklendi. Görevleri ve yerel yolları kontrol edin.".into())
    }
}
fn replace_optional(path: &Path, data: Option<&[u8]>) -> Result<()> {
    if let Some(bytes) = data {
        vault::write(path, bytes)
    } else if path.try_exists().map_err(err)? {
        fs::remove_file(path).map_err(err)
    } else {
        Ok(())
    }
}
fn read(path: &Path) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    fs::File::open(path)
        .map_err(err)?
        .take(LIMIT + 1_048_577)
        .read_to_end(&mut bytes)
        .map_err(err)?;
    if bytes.len() as u64 > LIMIT + 1_048_576 {
        return Err("Yedek boyut sınırını aşıyor.".into());
    }
    Ok(bytes)
}
fn decode(raw: &[u8]) -> Result<Bundle> {
    let b: Bundle = serde_json::from_slice(raw).map_err(|_| "Yedek biçimi geçersiz.")?;
    b.check()?;
    Ok(b)
}
impl Bundle {
    fn bytes(&self) -> Result<Zeroizing<Vec<u8>>> {
        let data = Zeroizing::new(serde_json::to_vec(self).map_err(err)?);
        if data.len() as u64 > LIMIT {
            return Err("Yedek içeriği 128 MB sınırını aşıyor.".into());
        }
        Ok(data)
    }
    fn database(&self) -> Result<Option<Vec<u8>>> {
        let Some(s) = &self.network else {
            return Ok(None);
        };
        let bytes = STANDARD.decode(s).map_err(err)?;
        let mut tmp = tempfile::NamedTempFile::new().map_err(err)?;
        tmp.write_all(&bytes).map_err(err)?;
        let db = rusqlite::Connection::open_with_flags(
            tmp.path(),
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .map_err(err)?;
        db.execute_batch("PRAGMA trusted_schema=OFF").map_err(err)?;
        let ok: String = db
            .query_row("PRAGMA quick_check(1)", [], |r| r.get(0))
            .map_err(err)?;
        let count:u32=db.query_row("SELECT count(*) FROM sqlite_master WHERE type='table' AND name IN ('org','device','history','preference')",[],|r|r.get(0)).map_err(err)?;
        if ok != "ok" || count != 4 {
            return Err("Ağ envanteri doğrulanamadı.".into());
        }
        Ok(Some(bytes))
    }
    fn check(&self) -> Result<()> {
        if !matches!(
            (self.version, self.portable.is_some()),
            (1, false) | (2 | 3, true)
        ) {
            return Err("Desteklenmeyen yedek sürümü.".into());
        }
        toml::from_str::<UserPreferences>(&self.settings).map_err(|_| "Ayarlar okunamadı.")?;
        vault::store_contents(&self.accounts, &self.book)
            .map_err(|_| "Bağlantı kasası geçersiz veya 4 MB sınırını aşıyor.")?;
        notes::validate(&self.notes, false)?;
        if let Some(data) = &self.portable {
            data.validate()?;
        }
        self.plan.validate()
    }
    pub fn cmd_setting(&self) -> Option<bool> {
        self.portable.as_ref()?.windows_cmd
    }
    pub fn summary(&self) -> String {
        let (profiles, web) = self.book.backup_counts();
        let api_count = self.book.api.entries.len();
        let sites = self.book.site_count();
        let extra = self.portable.as_ref().map_or_else(
            || "Eski yedek · sekme, taslak ve CMD geçmişi yok".to_owned(),
            portable::Portable::summary,
        );
        format!(
            "{} FTP/SSH · {profiles} RDP/VNC/Tarayıcı · {web} tarayıcı parolası · {sites} site girişi · {api_count} API · {} DB kaydı/grubu · {} görev · {} not · Klasör favorileri ve görünüm · Ağ envanteri {}\n{extra}",
            self.accounts.len(),
            self.book.databases.count(),
            self.plan.items.len()
                + self.plan.git.projects.len()
                + self
                    .plan
                    .batches
                    .iter()
                    .map(super::backups::Batch::count)
                    .sum::<usize>(),
            self.notes.len(),
            if self.network.is_some() { "var" } else { "yok" }
        )
    }
    fn unlock(path: &Path, password: &str) -> Result<Self> {
        let input = read(path)?;
        let payload = input.strip_prefix(SIGN).ok_or("Notepad yedeği seçin.")?;
        let decoded = Zeroizing::new(vault::unseal(password, payload)?);
        let b = decode(&decoded)?;
        b.database()?;
        Ok(b)
    }
    pub fn stage(&mut self, resume: bool, apply_cmd: bool) -> Result<()> {
        let paths = Paths::current()?;
        self.stage_to(&paths, resume, apply_cmd)
    }
    fn stage_to(&mut self, paths: &Paths, resume: bool, apply_cmd: bool) -> Result<()> {
        let _guard = super::lock(&paths.root)?;
        if paths.pending().exists() {
            return Err("Bekleyen geri yükleme var.".into());
        }
        if !apply_cmd && let Some(data) = &mut self.portable {
            data.windows_cmd = None;
        }
        if !resume {
            for sheet in std::iter::once(&mut self.plan.first).chain(&mut self.plan.extra) {
                sheet.enabled = false;
            }
            for batch in &mut self.plan.batches {
                batch.enabled = false;
            }
            self.plan.git.stop_timers();
        }
        for batch in &mut self.plan.batches {
            batch.forget_local_files();
        }
        paths.protect(self, &paths.pending())
    }
}
pub(super) fn export(
    path: &Path,
    password: &str,
    prefs: &UserPreferences,
    live: Snapshot,
    csv: Option<&Path>,
) -> Result<String> {
    if password.chars().count() < 12 {
        return Err("En az 12 karakterli bir yedek parolası seçin.".into());
    }
    save_to(&Paths::current()?, path, password, prefs, Some(live), csv)
}
fn save_to(
    paths: &Paths,
    path: &Path,
    password: &str,
    prefs: &UserPreferences,
    live: Option<Snapshot>,
    csv: Option<&Path>,
) -> Result<String> {
    let _guard = super::lock(&paths.root)?;
    let mut b = paths.snapshot(Some(toml::to_string(prefs).map_err(err)?), live)?;
    if let Some(csv) = csv {
        b.book.include_browser_csv(csv)?;
    }
    let data = b.bytes()?;
    let output = vault::seal(password, &data)?;
    let mut tmp =
        tempfile::NamedTempFile::new_in(path.parent().ok_or("Klasör seçin.")?).map_err(err)?;
    tmp.write_all(SIGN).map_err(err)?;
    tmp.write_all(&output).map_err(err)?;
    tmp.as_file().sync_all().map_err(err)?;
    let checked = Bundle::unlock(tmp.path(), password)?;
    tmp.persist_noclobber(path)
        .map_err(|_| "Dosya oluşturulamadı. Yeni bir dosya adı seçin.")?;
    Ok(format!(
        "Yedek doğrulandı · {} · {}",
        checked.summary(),
        path.display()
    ))
}
pub(super) fn inspect(path: Option<&Path>, password: &str) -> Result<Bundle> {
    if let Some(path) = path {
        Bundle::unlock(path, password)
    } else {
        Paths::protected(&Paths::current()?.previous())
    }
}
pub(super) fn pending() -> bool {
    Paths::current().is_ok_and(|p| p.pending().exists())
}
pub(super) fn cancel() -> Result<()> {
    let p = Paths::current()?;
    let _guard = super::lock(&p.root)?;
    fs::remove_file(p.pending()).map_err(err)
}
pub(super) fn previous() -> bool {
    Paths::current().is_ok_and(|p| p.previous().exists())
}
pub(super) fn launch() -> Option<Result<String>> {
    let paths = Paths::current().ok()?;
    (paths.pending().exists() || paths.root.join("restore-applying").exists())
        .then(|| paths.launch())
}

#[cfg(test)]
mod tests {
    use super::{
        Account, Book, Bundle, Paths, Plan, Result, UserPreferences, err, fs, save_to, vault,
    };
    use crate::remote::jobs::Item;
    #[test]
    fn migration_validates_archive_restore_and_rollback() -> Result<()> {
        let dir = tempfile::tempdir().map_err(err)?;
        let paths = |name: &str| {
            let root = dir.path().join(name);
            Paths {
                settings: root.join("settings.toml"),
                vault: root.join("accounts.npvault"),
                drafts: root.join("Drafts"),
                system: false,
                root,
            }
        };
        let a = paths("old");
        let b = paths("new");
        let account = Account {
            name: "Test".into(),
            user: "test".into(),
            host: "example.invalid".into(),
            secret: "fixture-saved-secret".into(),
            ..Account::new()
        };
        let workspace:Book=serde_json::from_value(serde_json::json!({
            "ssh_groups":{"folders":["Ofis","Ofis/Test"],"closed":["Ofis"],"members":{(account.id.clone()):"Ofis/Test"}},
            "ftp_groups":{"folders":["FTP","FTP/Siteler"],"closed":["FTP"],"members":{(account.id.clone()):"FTP/Siteler"}},
            "api":{"entries":[{"id":"abcdef0123456789abcdef0123456789","url":"{{baseUrl}}/test","name":"Ölçüm","group":"Ofis/Test","secret":"fixture-http","auth":2,"vars":[[{"name":"baseUrl","value":"https://example.invalid"}],[],[]],"checks":[{"kind":0,"value":"200"}],"plan":{"max_users":3}}],"history":["GET · 200"],"closed":["Ofis"],"reports":[{"target":"Demo","stamp":1,"profile":"test","steps":[],"reason":"OK"}]},
            "vnc_defaults":{"jpeg":3,"compression":7,"disable_clipboard":true,"scale":150},
            "sites":[{"site":"https://portal.invalid:8843","user":"demo","password":"test-site-only"}],
            "items":[
                {"id":"rd","kind":"Rdp","host":"example.invalid","password":"test-rdp","remember":true,"taskbar":true},
                {"id":"vn","kind":"Vnc","host":"example.invalid","password":"test-vnc","remember":true,"taskbar":false,
                 "vnc":{"jpeg":4,"compression":2,"swap":true,"scale":125,"readonly":true}},
                {"id":"web","kind":"Browser","host":"https://example.invalid","password":"test-web","remember":true,"browser_taskbar":true},
                {"id":"temp","kind":"Rdp","host":"example.invalid","password":"never-save","remember":false}
            ],
            "databases":{"entries":[{"id":"db","host":"example.invalid","user":"test","password":"test-mysql","remember":true}]}
        })).map_err(err)?;
        vault::save_store(&a.vault, &[account], &workspace)?;
        let plan = Plan {
            git: serde_json::from_value(serde_json::json!({
                "enabled":true,
                "projects":[{"repo":"example/repo","branch":"main","folder":"D:\\example","group":"Web","group_ids":["demo"],
                    "tasks":{"download":{"enabled":true,"hour":12},"upload":{"enabled":true,"hour":17}}}]
            }))
            .map_err(err)?,
            first: super::super::Sheet {
                enabled: true,
                text: "# Başlık\nGIT owner/site main D:\\site".into(),
                ..Default::default()
            },
            extra: vec![super::super::Sheet {
                enabled: true,
                text: "ÇALIŞTIR D:\\bakim.bat\n# Zaten kapalı".into(),
                ..Default::default()
            }],
            items: vec![Item {
                name: "örnek".into(),
                enabled: true,
                ..Item::default()
            }],
            ..Plan::default()
        };
        plan.save(&a.plan())?;
        fs::write(a.dictionary(), "Türkçe").map_err(err)?;
        let sql = rusqlite::Connection::open(a.db()).map_err(err)?;
        sql.execute_batch("create table org(id);create table device(id);create table history(id);create table preference(id);insert into org values(81)").map_err(err)?;
        let mut prefs = UserPreferences {
            quick_access:serde_json::from_value(serde_json::json!({"groups":[{"name":"Araçlar","links":[{"path":"D:\\Demo","label":"Örnek"}]}]})).map_err(err)?,
            zoom_factor: 1.25,
            ..Default::default()
        };
        use crate::explorer_ui::navigation::{Bookmark, Order, View};
        let sample = std::path::PathBuf::from(r"D:\siteler\örnek");
        prefs
            .code_settings
            .file_languages
            .insert("sample.txt".into(), "HTML".into());
        prefs.explorer.places.favorites.push(sample.clone());
        prefs.explorer.places.view = View {
            details: vec![Bookmark {
                path: sample,
                label: "Site".into(),
                group: "Web".into(),
                pinned: true,
            }],
            hidden: true,
            hide_extensions: true,
            lines: true,
            shallow: true,
            hide_pins: true,
            order: Order::Type,
        };
        let ftp = String::from("sample-ftp");
        let site = String::from("/www/Örnek");
        prefs
            .explorer
            .places
            .remote
            .insert(ftp.clone(), vec![site.clone()]);
        prefs
            .explorer
            .places
            .remote_tags
            .entry(ftp)
            .or_default()
            .insert(
                site,
                crate::remote::desktop::FavoriteInfo {
                    label: "Ana sayfa".into(),
                    group: "Web".into(),
                    pinned: true,
                },
            );
        prefs.explorer.note_groups = serde_json::from_value(serde_json::json!({
            "folders":["Firma","Firma/İş","Boş"],"closed":["Firma"],"members":{"Özel.md":"Firma/İş"}
        }))
        .map_err(err)?;
        let src = a.root.join("Notes");
        let dst = b.root.join("Notes");
        fs::create_dir_all(&src).map_err(err)?;
        let table = fs::read(crate::sheets::backup_fixture(&src)?).map_err(err)?;
        let current = src.join("Ornek.table");
        crate::sheets::create_at(&current)?;
        let modern = fs::read(current).map_err(err)?;
        fs::create_dir_all(&dst).map_err(err)?;
        fs::write(src.join("Özel.md"), "gizli içerik").map_err(err)?;
        fs::write(src.join("Tasarı.md"), "").map_err(err)?;
        fs::write(src.join("Uzantısız"), "örnek").map_err(err)?;
        fs::write(src.join("TatilUygula.gs"), "function run() {}").map_err(err)?;
        fs::write(dst.join("Özel.md"), "yerel").map_err(err)?;
        let archive = dir.path().join("transfer.npbackup");
        let pass = "synthetic-test-pass";
        use crate::{encoding::Encoding, remote::recovery, terminal::history};
        fs::create_dir_all(&a.drafts).map_err(err)?;
        fs::create_dir_all(&b.drafts).map_err(err)?;
        let draft = a.drafts.join("İş.sql");
        fs::write(&draft, "select 'İş'").map_err(err)?;
        fs::write(b.drafts.join("İş.sql"), "local").map_err(err)?;
        let mut tab = crate::tab::Tab::default();
        tab.init_document(Some(draft), "select 'İş'".into(), None);
        let mut other = crate::tab::Tab::default();
        other.init_document(None, "Kaydedilmedi ✓".into(), None);
        let live = super::Snapshot::capture(&[tab, other], 1, 65536).map_err(err)?;
        let key = format!("{}.npdraft", "a".repeat(64));
        recovery::store(
            &a.root.join("recovery").join(&key),
            Encoding::Other("Windows-1254"),
            "İçerik",
        )?;
        let copy = "TransferBackups/2026/test.sql";
        fs::create_dir_all(a.root.join("TransferBackups/2026")).map_err(err)?;
        fs::write(a.root.join(copy), "sql-copy").map_err(err)?;
        let commands = vec!["git status".to_string(), "cd örnek".to_string()];
        history::restore(&a.root.join("cmd-history.bin"), &commands).map_err(err)?;
        let csv = a.root.join("example.csv");
        fs::write(
            &csv,
            "name,url,username,password\nPortal,https://local.invalid,örnek,example-only\n",
        )
        .map_err(err)?;
        save_to(&a, &archive, pass, &prefs, Some(live), Some(&csv))?;
        drop(sql);
        fs::rename(&a.root, dir.path().join("offline-source")).map_err(err)?;
        assert!(Bundle::unlock(&archive, "invalid-credential").is_err());
        let mut data = fs::read(&archive).map_err(err)?;
        assert!(!String::from_utf8_lossy(&data).contains("fixture-saved-secret"));
        assert!(!String::from_utf8_lossy(&data).contains("test-site-only"));
        let mut incoming = Bundle::unlock(&archive, pass)?;
        assert!(incoming.summary().contains("1 site girişi"));
        assert!(incoming.summary().contains("2 tarayıcı parolası"));
        assert!(incoming.summary().contains("2 CMD komutu"));
        for secret in [
            "test-web",
            "git status",
            "İçerik",
            "Kaydedilmedi",
            "sql-copy",
        ] {
            assert!(!String::from_utf8_lossy(&data).contains(secret));
        }
        assert!(incoming.summary().contains("6 not"));
        let mut old = serde_json::to_value(&incoming).map_err(err)?;
        for (field, value) in [
            (
                "drafts",
                serde_json::json!([{"name":"..\\file","data":"","modified":null}]),
            ),
            ("commands", serde_json::json!(["git status & rem test"])),
            (
                "transfers",
                serde_json::json!([{"parts":["..","outside"],"data":""}]),
            ),
            (
                "recovery",
                serde_json::json!([{"name":"../file","codec":"UTF-8","text":""}]),
            ),
        ] {
            let mut bad = old.clone();
            bad["portable"][field] = value;
            assert!(super::decode(&serde_json::to_vec(&bad).map_err(err)?).is_err());
        }
        old.as_object_mut().ok_or("bundle")?.remove("portable");
        assert!(super::decode(&serde_json::to_vec(&old).map_err(err)?).is_err());
        old["version"] = 1.into();
        old.as_object_mut().ok_or("bundle")?.remove("notes");
        assert!(
            super::decode(&serde_json::to_vec(&old).map_err(err)?)?
                .notes
                .is_empty()
        );
        for name in [
            "../bad.md",
            "C:bad.md",
            r"..\bad.md",
            "evil.cmd",
            "NUL.md",
            "bad.nptab",
            "bad.table",
        ] {
            old["notes"] = serde_json::json!([{"name":name,"data":"","modified":null}]);
            assert!(super::decode(&serde_json::to_vec(&old).map_err(err)?).is_err());
        }
        if let Some(last) = data.last_mut() {
            *last ^= 1;
        }
        fs::write(&archive, data).map_err(err)?;
        assert!(Bundle::unlock(&archive, pass).is_err());
        fs::create_dir_all(&b.root).map_err(err)?;
        fs::write(b.dictionary(), "before").map_err(err)?;
        let c = paths("exact");
        let mut exact = super::decode(&incoming.bytes()?)?;
        if let Some(data) = &mut exact.portable {
            data.windows_cmd = Some(true);
        }
        exact.stage_to(&c, true, true)?;
        assert_eq!(Paths::protected(&c.pending())?.cmd_setting(), Some(true));
        c.launch()?;
        let restored: UserPreferences =
            toml::from_str(&fs::read_to_string(&c.settings).map_err(err)?).map_err(err)?;
        assert_eq!(
            restored.code_settings.file_languages,
            prefs.code_settings.file_languages
        );
        assert_eq!(restored.explorer.places, prefs.explorer.places);
        assert_eq!(restored.explorer.note_groups, prefs.explorer.note_groups);
        assert_eq!(
            fs::read(c.root.join("Notes/Ornek.table")).map_err(err)?,
            modern
        );
        assert_eq!(
            fs::read(c.root.join("Notes/Takip.nptab")).map_err(err)?,
            table
        );
        let (accounts, book) = vault::load_store(&c.vault)?;
        assert_eq!(book.api.entries[0].secret, "fixture-http");
        assert_eq!(book.api.entries[0].name, "Ölçüm");
        assert_eq!(book.api.entries[0].group, "Ofis/Test");
        assert_eq!(book.api.history, ["GET · 200"]);
        assert!(book.api.closed.contains("Ofis"));
        assert_eq!(book.api.reports.len(), 1);
        assert_eq!(book.ssh_groups.group(&accounts[0].id), "Ofis/Test");
        assert_eq!(book.ftp_groups.group(&accounts[0].id), "FTP/Siteler");
        assert_eq!(
            serde_json::to_value(Plan::load(&c.plan())?).map_err(err)?,
            serde_json::to_value(&plan).map_err(err)?
        );
        let mut legacy = serde_json::to_value(&exact).map_err(err)?;
        legacy["version"] = 2.into();
        legacy["settings"] = "[explorer.places]\nfavorites = []".into();
        legacy["book"]
            .as_object_mut()
            .ok_or("workspace")?
            .remove("sites");
        let mut legacy = super::decode(&serde_json::to_vec(&legacy).map_err(err)?)?;
        assert_eq!(legacy.book.site_count(), 0);
        legacy.stage_to(&c, false, false)?;
        c.launch()?;
        assert_eq!(vault::load_store(&c.vault)?.1.site_count(), 1);
        assert_eq!(
            fs::read(c.root.join("Notes/Takip.nptab")).map_err(err)?,
            table
        );
        let upgraded: UserPreferences =
            toml::from_str(&fs::read_to_string(&c.settings).map_err(err)?).map_err(err)?;
        assert_eq!(
            upgraded.explorer.places.favorites,
            prefs.explorer.places.favorites
        );
        assert_eq!(
            upgraded.code_settings.file_languages,
            prefs.code_settings.file_languages
        );
        assert_eq!(upgraded.explorer.places.view, prefs.explorer.places.view);
        assert_eq!(
            upgraded.explorer.places.remote_tags,
            prefs.explorer.places.remote_tags
        );
        assert_eq!(
            upgraded.explorer.places.remote,
            prefs.explorer.places.remote
        );
        let interrupted = paths("interrupted");
        fs::create_dir_all(&interrupted.root).map_err(err)?;
        fs::write(interrupted.dictionary(), "koru").map_err(err)?;
        let previous = interrupted.snapshot(None, None)?;
        interrupted.protect(&previous, &interrupted.previous())?;
        interrupted.protect(&incoming, &interrupted.pending())?;
        fs::write(interrupted.root.join("restore-applying"), "1").map_err(err)?;
        fs::write(interrupted.dictionary(), "incomplete").map_err(err)?;
        interrupted.launch()?;
        assert_eq!(
            fs::read_to_string(interrupted.dictionary()).map_err(err)?,
            "koru"
        );
        assert!(!interrupted.pending().exists());
        if let Some(data) = &mut incoming.portable {
            data.windows_cmd = Some(true);
        }
        incoming.stage_to(&b, false, false)?;
        assert_eq!(Paths::protected(&b.pending())?.cmd_setting(), None);
        assert!(incoming.stage_to(&b, false, false).is_err());
        assert!(!b.vault.exists());
        b.launch()?;
        assert_eq!(
            history::read(&b.root.join("cmd-history.bin")).map_err(err)?,
            commands
        );
        assert_eq!(
            recovery::read(&b.root.join("recovery").join(key))?.1,
            "İçerik"
        );
        assert_eq!(fs::read(b.root.join(copy)).map_err(err)?, b"sql-copy");
        assert_eq!(fs::read(b.drafts.join("İş.sql")).map_err(err)?, b"local");
        assert_eq!(
            fs::read_to_string(b.drafts.join("İş (2).sql")).map_err(err)?,
            "select 'İş'"
        );
        let session = super::Snapshot::from_disk(&b.root.join("session")).map_err(err)?;
        let doc = serde_json::to_value(session).map_err(err)?;
        assert_eq!(
            doc["tabs"][0]["meta"]["path"],
            b.drafts.join("İş (2).sql").to_string_lossy().as_ref()
        );
        assert_eq!(doc["tabs"][1]["text"], "Kaydedilmedi ✓");
        assert_eq!(
            vault::load_store(&b.vault)?.0[0].secret,
            "fixture-saved-secret"
        );
        assert_eq!(fs::read_to_string(b.dictionary()).map_err(err)?, "Türkçe");
        assert_eq!(
            fs::read_to_string(dst.join("Özel.md")).map_err(err)?,
            "yerel"
        );
        assert_eq!(
            fs::read_to_string(dst.join("Özel (2).md")).map_err(err)?,
            "gizli içerik"
        );
        assert_eq!(fs::read(dst.join("Tasarı.md")).map_err(err)?.len(), 0);
        super::notes::merge(&dst, &incoming.notes)?;
        assert_eq!(fs::read_dir(&dst).map_err(err)?.count(), 7);
        assert_eq!(
            fs::read_to_string(dst.join("Uzantısız")).map_err(err)?,
            "örnek"
        );
        assert_eq!(
            fs::read_to_string(dst.join("TatilUygula.gs")).map_err(err)?,
            "function run() {}"
        );
        assert_eq!(fs::read(dst.join("Ornek.table")).map_err(err)?, modern);
        let restored = dst.join("Takip.nptab");
        assert_eq!(table, fs::read(&restored).map_err(err)?);
        crate::sheets::Sheet::open(&restored).map_err(err)?;
        let restored = serde_json::to_value(vault::load_store(&b.vault)?.1).map_err(err)?;
        assert_eq!(restored["items"][0]["taskbar"], true);
        assert_eq!(restored["items"][1]["taskbar"], false);
        assert_eq!(restored["vnc_defaults"]["jpeg"], 3);
        assert_eq!(restored["vnc_defaults"]["compression"], 7);
        assert_eq!(restored["vnc_defaults"]["disable_clipboard"], true);
        assert_eq!(restored["vnc_defaults"]["scale"], 150);
        let options = &restored["items"][1]["vnc"];
        assert_eq!(options["jpeg"], 4);
        assert_eq!(options["compression"], 2);
        assert_eq!(options["swap"], true);
        assert_eq!(options["scale"], 125);
        assert_eq!(options["readonly"], true);
        assert_eq!(restored["items"][2]["browser_taskbar"], true);
        assert_eq!(restored["sites"][0]["site"], "https://portal.invalid:8843");
        assert_eq!(restored["sites"][0]["user"], "demo");
        assert_eq!(restored["sites"][0]["password"], "test-site-only");
        for (index, value) in ["test-rdp", "test-vnc", "test-web"].iter().enumerate() {
            assert_eq!(restored["items"][index]["password"], *value);
        }
        assert!(restored["items"][3].get("password").is_none());
        assert_eq!(restored["items"][4]["password"], "example-only");
        assert_eq!(restored["items"][4]["user"], "örnek");
        assert_eq!(
            restored["databases"]["entries"][0]["password"],
            "test-mysql"
        );
        let saved = Plan::load(&b.plan())?;
        assert_eq!(saved.git.projects.len(), 1);
        assert!(!saved.git.enabled);
        assert!(!saved.git.active());
        let restored_git = serde_json::to_value(&saved.git).map_err(err)?;
        assert_eq!(restored_git["projects"][0]["tasks"]["upload"]["hour"], 17);
        assert_eq!(restored_git["projects"][0]["group_ids"][0], "demo");
        assert!(!saved.first.enabled && saved.items[0].enabled);
        assert!(!saved.extra[0].enabled);
        assert_eq!(saved.first.text, plan.first.text);
        assert_eq!(saved.extra[0].text, plan.extra[0].text);
        let imported: UserPreferences =
            toml::from_str(&fs::read_to_string(&b.settings).map_err(err)?).map_err(err)?;
        assert_eq!(imported.explorer.places, prefs.explorer.places);
        assert_eq!(
            imported.explorer.note_groups.group("Özel (2).md"),
            "Firma/İş"
        );
        assert_eq!(imported.explorer.note_groups.group("Özel.md"), "");
        assert!((imported.zoom_factor - 1.25).abs() < f32::EPSILON);
        assert_eq!(
            serde_json::to_value(imported.quick_access).map_err(err)?["groups"][0]["links"][0]["label"],
            "Örnek"
        );
        let id: i32 = rusqlite::Connection::open(b.db())
            .map_err(err)?
            .query_row("SELECT id FROM org", [], |r| r.get(0))
            .map_err(err)?;
        assert_eq!(id, 81);
        Paths::protected(&b.previous())?.stage_to(&b, false, false)?;
        b.launch()?;
        assert!(
            history::read(&b.root.join("cmd-history.bin"))
                .map_err(err)?
                .is_empty()
        );
        let rollback: UserPreferences =
            toml::from_str(&fs::read_to_string(&b.settings).map_err(err)?).map_err(err)?;
        assert!(rollback.code_settings.file_languages.is_empty());
        assert_eq!(rollback.explorer.places.view, View::default());
        assert!(rollback.explorer.places.remote_tags.is_empty());
        assert!(rollback.explorer.places.remote.is_empty());
        assert_eq!(fs::read_to_string(b.dictionary()).map_err(err)?, "before");
        assert!(vault::load_store(&b.vault)?.0.is_empty());
        assert_eq!(vault::load_store(&b.vault)?.1.site_count(), 0);
        assert!(!b.db().exists());
        assert_eq!(fs::read(dst.join("Takip.nptab")).map_err(err)?, table);
        Ok(())
    }
}
