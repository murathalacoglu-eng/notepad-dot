mod notes;

use super::{Plan, Result, err, vault};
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

const LIMIT: u64 = 128 * 1024 * 1024;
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
}
pub(super) struct Paths {
    settings: PathBuf,
    vault: PathBuf,
    root: PathBuf,
}
impl Paths {
    pub fn current() -> Result<Self> {
        Ok(Self {
            settings: crate::preferences::config_file_path().ok_or("Ayar klasörü yok")?,
            vault: crate::remote::vault_path()?,
            root: super::root()?,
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
    fn snapshot(&self, settings: Option<String>) -> Result<Bundle> {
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
            version: 1,
            accounts,
            book: book.stored(),
            settings,
            plan: Plan::load(&self.plan())?,
            network,
            dictionary,
            notes: notes::collect(&self.root.join("Notes"))?,
        };
        b.check()?;
        Ok(b)
    }
    fn apply(&self, b: &Bundle) -> Result<()> {
        b.check()?;
        let network = b.database()?;
        vault::write(&self.settings, b.settings.as_bytes())?;
        vault::save_store(&self.vault, &b.accounts, &b.book)?;
        b.plan.save(&self.plan())?;
        replace_optional(
            &self.dictionary(),
            b.dictionary.as_deref().map(str::as_bytes),
        )?;
        replace_optional(&self.db(), network.as_deref())?;
        notes::merge(&self.root.join("Notes"), &b.notes)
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
            self.apply(&Self::protected(&self.previous())?)?;
            replace_optional(&self.pending(), None)?;
            fs::remove_file(marker).map_err(err)?;
            return Ok("Yarım kalan yükleme geri alındı.".into());
        }
        let incoming = Self::protected(&self.pending())?;
        let previous = self.snapshot(None)?;
        self.protect(&previous, &self.previous())?;
        vault::write(&marker, b"1")?;
        if let Err(e) = self.apply(&incoming) {
            self.apply(&previous)
                .map_err(|_| "Geri alma tamamlanamadı. Dosyalar korunuyor, yeniden açın.")?;
            replace_optional(&self.pending(), None)?;
            fs::remove_file(marker).map_err(err)?;
            return Err(format!("Yükleme geri alındı · {e}"));
        }
        fs::remove_file(self.pending()).map_err(err)?;
        fs::remove_file(marker).map_err(err)?;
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
        if self.version != 1 {
            return Err("Desteklenmeyen yedek sürümü.".into());
        }
        toml::from_str::<UserPreferences>(&self.settings).map_err(|_| "Ayarlar okunamadı.")?;
        notes::validate(&self.notes)?;
        self.plan.validate()
    }
    pub fn summary(&self) -> String {
        format!(
            "{} FTP/SSH hesabı · {} veritabanı kaydı veya grubu · {} görev · {} not · Ağ envanteri {}",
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
    pub fn stage(&mut self) -> Result<()> {
        let paths = Paths::current()?;
        self.stage_to(&paths)
    }
    fn stage_to(&mut self, paths: &Paths) -> Result<()> {
        let _guard = super::lock(&paths.root)?;
        if paths.pending().exists() {
            return Err("Bekleyen geri yükleme var.".into());
        }
        for sheet in std::iter::once(&mut self.plan.first).chain(&mut self.plan.extra) {
            sheet.enabled = false;
            sheet.last.clear();
            sheet.text = sheet
                .text
                .split('\n')
                .map(|line| {
                    if line.trim().is_empty() || line.trim_start().starts_with('#') {
                        line.to_owned()
                    } else {
                        format!("# {line}")
                    }
                })
                .collect::<Vec<_>>()
                .join("\n");
        }
        for item in &mut self.plan.items {
            item.enabled = false;
        }
        for batch in &mut self.plan.batches {
            batch.reset_for_restore();
        }
        self.plan.git.enabled = false;
        paths.protect(self, &paths.pending())
    }
}
pub(super) fn export(path: &Path, password: &str, prefs: &UserPreferences) -> Result<String> {
    if password.chars().count() < 12 {
        return Err("En az 12 karakterli bir yedek parolası seçin.".into());
    }
    save_to(&Paths::current()?, path, password, prefs)
}
fn save_to(paths: &Paths, path: &Path, password: &str, prefs: &UserPreferences) -> Result<String> {
    let _guard = super::lock(&paths.root)?;
    let b = paths.snapshot(Some(toml::to_string(prefs).map_err(err)?))?;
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
            "items":[
                {"id":"rd","kind":"Rdp","host":"example.invalid","password":"test-rdp","remember":true},
                {"id":"vn","kind":"Vnc","host":"example.invalid","password":"test-vnc","remember":true},
                {"id":"web","kind":"Browser","host":"https://example.invalid","password":"test-web","remember":true},
                {"id":"temp","kind":"Rdp","host":"example.invalid","password":"never-save","remember":false}
            ],
            "databases":{"entries":[{"id":"db","host":"example.invalid","user":"test","password":"test-mysql","remember":true}]}
        })).map_err(err)?;
        vault::save_store(&a.vault, &[account], &workspace)?;
        let plan = Plan {
            git: serde_json::from_value(serde_json::json!({
                "enabled":true,
                "projects":[{"repo":"example/repo","branch":"main","folder":"D:\\example"}]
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
        let prefs = UserPreferences {
            quick_access:serde_json::from_value(serde_json::json!({"groups":[{"name":"Araçlar","links":[{"path":"D:\\Demo","label":"Örnek"}]}]})).map_err(err)?,
            zoom_factor: 1.25,
            ..Default::default()
        };
        let src = a.root.join("Notes");
        let dst = b.root.join("Notes");
        fs::create_dir_all(&src).map_err(err)?;
        fs::create_dir_all(&dst).map_err(err)?;
        fs::write(src.join("Özel.md"), "gizli içerik").map_err(err)?;
        fs::write(src.join("Tasarı.md"), "").map_err(err)?;
        fs::write(dst.join("Özel.md"), "yerel").map_err(err)?;
        let archive = dir.path().join("transfer.npbackup");
        let pass = "synthetic-test-pass";
        save_to(&a, &archive, pass, &prefs)?;
        assert!(Bundle::unlock(&archive, "invalid-credential").is_err());
        let mut data = fs::read(&archive).map_err(err)?;
        assert!(!String::from_utf8_lossy(&data).contains("fixture-saved-secret"));
        let mut incoming = Bundle::unlock(&archive, pass)?;
        assert!(incoming.summary().contains("2 not"));
        let mut old = serde_json::to_value(&incoming).map_err(err)?;
        old.as_object_mut().ok_or("bundle")?.remove("notes");
        assert!(
            super::decode(&serde_json::to_vec(&old).map_err(err)?)?
                .notes
                .is_empty()
        );
        for name in ["../bad.md", "C:bad.md", r"..\bad.md", "evil.cmd", "NUL.md"] {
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
        incoming.stage_to(&b)?;
        assert!(!b.vault.exists());
        b.launch()?;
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
        assert_eq!(fs::read_dir(&dst).map_err(err)?.count(), 3);
        let restored = serde_json::to_value(vault::load_store(&b.vault)?.1).map_err(err)?;
        for (index, value) in ["test-rdp", "test-vnc", "test-web"].iter().enumerate() {
            assert_eq!(restored["items"][index]["password"], *value);
        }
        assert!(restored["items"][3].get("password").is_none());
        assert_eq!(
            restored["databases"]["entries"][0]["password"],
            "test-mysql"
        );
        let saved = Plan::load(&b.plan())?;
        assert_eq!(saved.git.projects.len(), 1);
        assert!(!saved.git.enabled);
        assert!(!saved.first.enabled && !saved.items[0].enabled);
        assert!(!saved.extra[0].enabled);
        assert_eq!(saved.first.text, "# Başlık\n# GIT owner/site main D:\\site");
        assert_eq!(
            saved.extra[0].text,
            "# ÇALIŞTIR D:\\bakim.bat\n# Zaten kapalı"
        );
        let imported: UserPreferences =
            toml::from_str(&fs::read_to_string(&b.settings).map_err(err)?).map_err(err)?;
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
        Paths::protected(&b.previous())?.stage_to(&b)?;
        b.launch()?;
        assert_eq!(fs::read_to_string(b.dictionary()).map_err(err)?, "before");
        assert!(vault::load_store(&b.vault)?.0.is_empty());
        assert!(!b.db().exists());
        Ok(())
    }
}
