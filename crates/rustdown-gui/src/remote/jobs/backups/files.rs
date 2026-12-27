use super::{Batch, Book, Database, Result, now_local, stamp};
use crate::remote::{
    database::DUMP_OPTIONS,
    err,
    jobs::{day, runner},
};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};
use tempfile::NamedTempFile;

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Artifact {
    pub(super) file: String,
    hash: String,
}

pub(super) fn allowed(name: &str) -> bool {
    !name.is_empty()
        && name.trim() == name
        && !name.starts_with('-')
        && !name.ends_with('.')
        && !name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        && !name.contains(char::is_control)
        && !matches!(
            name.to_ascii_lowercase().as_str(),
            "mysql" | "sys" | "information_schema" | "performance_schema"
        )
        && !matches!(
            name.split('.')
                .next()
                .unwrap_or_default()
                .to_ascii_uppercase()
                .as_str(),
            "CON"
                | "PRN"
                | "AUX"
                | "NUL"
                | "COM1"
                | "COM2"
                | "COM3"
                | "COM4"
                | "COM5"
                | "COM6"
                | "COM7"
                | "COM8"
                | "COM9"
                | "LPT1"
                | "LPT2"
                | "LPT3"
                | "LPT4"
                | "LPT5"
                | "LPT6"
                | "LPT7"
                | "LPT8"
                | "LPT9"
        )
}

fn check(stop: &AtomicBool) -> Result<()> {
    if stop.load(Ordering::Acquire) {
        Err("Durduruldu".into())
    } else {
        Ok(())
    }
}
fn stream(mut input: impl io::Read, mut output: impl io::Write, stop: &AtomicBool) -> Result<u64> {
    let mut buf = vec![0; 128 * 1024];
    let mut size = 0;
    loop {
        check(stop)?;
        let n = input.read(&mut buf).map_err(err)?;
        if n == 0 {
            return Ok(size);
        }
        output.write_all(&buf[..n]).map_err(err)?;
        size += n as u64;
    }
}
fn archive(sql: &Path, out: &mut File, entry: &str, stop: &AtomicBool) -> Result<()> {
    let mut zip = zip::ZipWriter::new(out);
    let size = fs::metadata(sql).map_err(err)?.len();
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .large_file(size >= u64::from(u32::MAX));
    zip.start_file(entry, options).map_err(err)?;
    stream(File::open(sql).map_err(err)?, &mut zip, stop)?;
    let finished = zip.finish().map_err(err)?;
    finished.sync_all().map_err(err)?;
    let mut reader = zip::ZipArchive::new(finished).map_err(err)?;
    let item = reader.by_name(entry).map_err(err)?;
    if stream(item, io::sink(), stop)? != size {
        return Err("ZIP doğrulanamadı.".into());
    }
    Ok(())
}
fn publish(
    sql: &Path,
    folder: &Path,
    name: &str,
    zip: bool,
    stop: &AtomicBool,
) -> Result<Artifact> {
    if fs::metadata(sql).map_err(err)?.len() == 0 {
        return Err("Boş yedek kaydedilmedi.".into());
    }
    let stem = format!("{}-{name}", day(now_local()));
    let ext = if zip { "zip" } else { "sql" };
    let mut out = NamedTempFile::new_in(folder).map_err(err)?;
    if zip {
        archive(sql, out.as_file_mut(), &format!("{stem}.sql"), stop)?;
    } else {
        stream(File::open(sql).map_err(err)?, out.as_file_mut(), stop)?;
    }
    out.as_file().sync_all().map_err(err)?;
    let hash = runner::fingerprint(out.path())?;
    for n in 1..=10000 {
        check(stop)?;
        let file = if n == 1 {
            format!("{stem}.{ext}")
        } else {
            format!("{stem}-{n:02}.{ext}")
        };
        let path = folder.join(&file);
        if !path.try_exists().map_err(err)? {
            out.persist_noclobber(path).map_err(err)?;
            return Ok(Artifact { file, hash });
        }
    }
    Err("Aynı gün için boş dosya adı bulunamadı.".into())
}
impl Database {
    fn prune(&mut self, folder: &Path, keep: usize, stop: &AtomicBool) -> Result<()> {
        while self.files.len() > keep {
            check(stop)?;
            let old = &self.files[0];
            if Path::new(&old.file)
                .file_name()
                .is_none_or(|v| v != old.file.as_str())
                || old.file.contains(':')
                || !matches!(
                    Path::new(&old.file).extension().and_then(|v| v.to_str()),
                    Some("zip" | "sql")
                )
            {
                return Err("Güvenli olmayan dosya adı. Temizlik durduruldu.".into());
            }
            let path = folder.join(&old.file);
            if path.try_exists().map_err(err)? {
                let meta = path.symlink_metadata().map_err(err)?;
                if !meta.is_file()
                    || meta.file_type().is_symlink()
                    || runner::fingerprint(&path)? != old.hash
                {
                    self.files.remove(0);
                    return Err("Değiştirilen eski yedek korundu.".into());
                }
                fs::remove_file(&path).map_err(err)?;
            }
            self.files.remove(0);
        }
        Ok(())
    }
}

impl Batch {
    pub(super) fn backup(&mut self, i: usize, book: &Book, stop: &AtomicBool) -> Result<String> {
        let db = &mut self.databases[i];
        let folder = Path::new(&self.folder).join(&db.name);
        runner::safe_dir(&folder)?;
        fs::create_dir_all(&folder).map_err(err)?;
        let dir = tempfile::tempdir_in(&folder).map_err(err)?;
        let sql = dir.path().join("dump.sql");
        check(stop)?;
        let mut flags = DUMP_OPTIONS.to_vec();
        flags.extend(["--compress", "--default-character-set=utf8mb4"]);
        book.scheduled_dump(&self.source,&db.name,"",&sql,stop,&flags).map_err(|e|{
            if e.contains("exit code")||e.contains("exit status"){format!("{e} · Sunucu bağlantısını, kayıtlı parolayı ve yedekleme yetkisini kontrol edin.")}
            else if e.ends_with("· PATH"){format!("{e} · Veritabanı istemcisinin kurulumunu kontrol edin.")}
            else{e}
        })?;
        let artifact = publish(&sql, &folder, &db.name, self.zip, stop)?;
        let path = folder.join(&artifact.file);
        // A previously tracked file may have been removed outside the application.
        db.files.retain(|old| old.file != artifact.file);
        db.files.push(artifact);
        db.saved = stamp(now_local());
        let cleanup = db.prune(&folder, self.keep, stop);
        let mut detail = path.display().to_string();
        if !self.target.is_empty() {
            let copy = book
                .backup_copy(&self.source, &self.target, &db.name, &sql, stop)
                .map_err(|e| format!("Dosya kaydedildi · Kopyalama hatası · {e}"))?;
            detail = format!("{copy} · {detail}");
        }
        cleanup.map_err(|e| format!("Dosya kaydedildi · {e}"))?;
        Ok(detail)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read as _;
    #[test]
    fn verified_archive_collision_and_retention() -> Result<()> {
        let tmp = tempfile::tempdir().map_err(err)?;
        let dir = tmp.path();
        let sql = dir.join("input");
        let stop = AtomicBool::new(false);
        let mut db = Database::default();
        fs::write(sql.as_path(), b"").map_err(err)?;
        assert!(publish(&sql, dir, "esp", true, &stop).is_err());
        fs::write(&sql, b"SELECT 123;").map_err(err)?;
        let zip = publish(&sql, dir, "esp", true, &stop)?;
        let first = dir.join(&zip.file);
        let mut z = zip::ZipArchive::new(File::open(&first).map_err(err)?).map_err(err)?;
        let mut s = String::new();
        z.by_index(0)
            .map_err(err)?
            .read_to_string(&mut s)
            .map_err(err)?;
        assert_eq!(s, "SELECT 123;");
        drop(z);
        db.files.push(zip);
        let second = publish(&sql, dir, "esp", true, &stop)?;
        assert!(second.file.ends_with("-02.zip"));
        let path = dir.join(&second.file);
        db.files.push(second);
        db.prune(dir, 1, &stop)?;
        assert!(!first.exists() && path.exists() && sql.exists());
        fs::write(&path, b"replaced").map_err(err)?;
        db.files.push(publish(&sql, dir, "esp", false, &stop)?);
        assert!(db.prune(dir, 1, &stop).is_err() && path.exists());
        stop.store(true, Ordering::Release);
        assert!(publish(&sql, dir, "esp", true, &stop).is_err());
        for bad in ["..", "x/y", "aux", "mysql", "sys", "foo:bar"] {
            assert!(!allowed(bad));
        }
        Ok(())
    }
}
