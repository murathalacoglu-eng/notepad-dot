use super::model::{Data, MAX_ROWS, MAX_SIZE, Result, err};
use super::protection::Key;
use rusqlite::{Connection, OpenFlags, params};
#[cfg(test)]
use std::path::PathBuf;
use std::{path::Path, sync::Arc};

fn db(path: &Path, write: bool) -> Result<Connection> {
    let flags = if write {
        OpenFlags::SQLITE_OPEN_READ_WRITE
    } else {
        OpenFlags::SQLITE_OPEN_READ_ONLY
    };
    let db = Connection::open_with_flags(path, flags).map_err(err)?;
    db.busy_timeout(std::time::Duration::from_millis(250))
        .map_err(err)?;
    db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA temp_store=MEMORY;")
        .map_err(err)?;
    Ok(db)
}
const CREATE: &str = "PRAGMA application_id=1313887298; PRAGMA user_version=2;
CREATE TABLE meta (rev INTEGER NOT NULL, cols BLOB NOT NULL, access BLOB NOT NULL, previous BLOB);
CREATE TABLE records (pos INTEGER PRIMARY KEY, cells BLOB NOT NULL);";

pub(super) fn create_at(path: &Path, data: &Data, key: &Key) -> Result<()> {
    data.validate()?;
    let file =
        tempfile::NamedTempFile::new_in(path.parent().ok_or("Klasör bulunamadı.")?).map_err(err)?;
    {
        let conn = db(file.path(), true)?;
        conn.execute_batch(CREATE).map_err(err)?;
        conn.execute("INSERT INTO meta VALUES(0,x'',?,NULL)", [&key.header])
            .map_err(err)?;
    }
    write(file.path(), 0, &Data::default(), data, key, key)?;
    let (_, check) = read_data(file.path(), Some(key))?;
    if check.rows != data.rows || check.cols != data.cols {
        return Err("Kayıt doğrulanamadı.".into());
    }
    file.as_file().sync_all().map_err(err)?;
    file.persist_noclobber(path).map_err(err)?;
    Ok(())
}
#[cfg(test)]
pub(super) fn create(dir: &Path, name: &str, data: &Data) -> Result<PathBuf> {
    let path = dir.join(format!("{name}.table"));
    create_at(&path, data, &Key::new(None)?)?;
    Ok(path)
}
#[cfg(test)]
pub(super) fn legacy(dir: &Path, name: &str, data: &Data) -> Result<PathBuf> {
    let path = dir.join(format!("{name}.nptab"));
    std::fs::File::create_new(&path).map_err(err)?;
    let conn = db(&path, true)?;
    conn.execute_batch("PRAGMA application_id=1313887298; PRAGMA user_version=1; CREATE TABLE meta(rev INTEGER NOT NULL,cols TEXT NOT NULL); CREATE TABLE records(pos INTEGER PRIMARY KEY,cells TEXT NOT NULL);").map_err(err)?;
    conn.execute(
        "INSERT INTO meta VALUES(1,?)",
        [serde_json::to_string(&data.cols).map_err(err)?],
    )
    .map_err(err)?;
    for (i, row) in data.rows.iter().enumerate() {
        conn.execute(
            "INSERT INTO records VALUES(?,?)",
            params![
                u32::try_from(i).map_err(err)?,
                serde_json::to_string(row.as_ref()).map_err(err)?
            ],
        )
        .map_err(err)?;
    }
    Ok(path)
}
fn verify(db: &Connection) -> Result<()> {
    let ok:bool=db.query_row("SELECT (SELECT application_id FROM pragma_application_id)=1313887298 AND (SELECT user_version FROM pragma_user_version) IN (1,2) AND (SELECT count(*) FROM sqlite_schema)=2 AND (SELECT count(*) FROM sqlite_schema WHERE type='table' AND name IN ('meta','records'))=2",[],|r|r.get(0)).map_err(err)?;
    if !ok {
        return Err("Geçersiz tablo veya desteklenmeyen sürüm.".into());
    }
    Ok(())
}
pub(crate) fn snapshot(path: &Path) -> Result<Vec<u8>> {
    let mut db = db(path, false)?;
    let tx = db.transaction().map_err(err)?;
    verify(&tx)?;
    let mode: String = tx
        .query_row("PRAGMA journal_mode", [], |r| r.get(0))
        .map_err(err)?;
    if mode != "delete" || path.metadata().map_err(err)?.len() > MAX_SIZE as u64 {
        return Err("Tablo boyutu veya günlük biçimi desteklenmiyor.".into());
    }
    // Keep the SQLite read lock until the entire rollback-journal database has been read.
    std::fs::read(path).map_err(err)
}
pub(crate) fn validate_snapshot(bytes: &[u8]) -> Result<()> {
    use std::io::Write as _;
    if bytes.len() > MAX_SIZE || !bytes.starts_with(b"SQLite format 3\0") {
        return Err("Geçersiz tablo yedeği.".into());
    }
    let mut file = tempfile::NamedTempFile::new().map_err(err)?;
    file.write_all(bytes).map_err(err)?;
    let conn = db(file.path(), false)?;
    verify(&conn)?;
    let ok: String = conn
        .query_row("PRAGMA quick_check(1)", [], |r| r.get(0))
        .map_err(err)?;
    if ok != "ok" {
        return Err("Tablo hasarlı.".into());
    }
    if matches!(open(file.path(), None)?, Opened::Locked) {
        let valid:bool=conn.query_row("SELECT (SELECT count(*)=1 AND min(length(cols))>=40 FROM meta) AND count(*)<=100000 AND (count(*)=0 OR (min(pos)=0 AND max(pos)=count(*)-1 AND min(length(cells))>=40)) FROM records",[],|r|r.get(0)).map_err(err)?;
        if !valid {
            return Err("Kilitli tablo hasarlı.".into());
        }
    }
    Ok(())
}
pub(super) enum Opened {
    Locked,
    Ready(i64, Data, Option<Key>),
}
pub(super) fn open(path: &Path, password: Option<&str>) -> Result<Opened> {
    if path.metadata().map_err(err)?.len() > MAX_SIZE as u64 {
        return Err("Tablo 64 MiB sınırını aşıyor.".into());
    }
    let conn = db(path, false)?;
    verify(&conn)?;
    let version: i64 = conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(err)?;
    let key = if version == 2 {
        let header: Vec<u8> = conn
            .query_row("SELECT access FROM meta", [], |r| r.get(0))
            .map_err(err)?;
        let Some(key) = Key::read(header, password)? else {
            return Ok(Opened::Locked);
        };
        Some(key)
    } else {
        None
    };
    let (rev, data) = read_data(path, key.as_ref())?;
    Ok(Opened::Ready(rev, data, key))
}
#[cfg(test)]
pub(super) fn load(path: &Path) -> Result<(i64, Data)> {
    match open(path, None)? {
        Opened::Ready(rev, data, _) => Ok((rev, data)),
        Opened::Locked => Err("Parola gerekli".into()),
    }
}
fn read_data(path: &Path, key: Option<&Key>) -> Result<(i64, Data)> {
    if path.metadata().map_err(err)?.len() > MAX_SIZE as u64 {
        return Err("Tablo 64 MiB sınırını aşıyor.".into());
    }
    let mut db = db(path, false)?;
    let tx = db.transaction().map_err(err)?;
    verify(&tx)?;
    let (rev, cols, count) = if let Some(k) = key {
        let (rev, bytes): (i64, Vec<u8>) = tx
            .query_row(
                "SELECT rev,cols FROM meta WHERE access=? AND (SELECT count(*) FROM meta)=1",
                [&k.header],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(err)?;
        if rev <= 0 {
            return Err("Geçersiz sürüm.".into());
        }
        let (cols, count) = k.decode::<(Vec<super::Column>, usize)>(-rev, &bytes)?;
        (rev, cols, Some(count))
    } else {
        let (rev, meta): (i64, String) = tx
            .query_row("SELECT rev,cols FROM meta", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .map_err(err)?;
        (rev, serde_json::from_str(&meta).map_err(err)?, None)
    };
    let mut data = Data {
        cols,
        rows: Vec::new(),
    };
    let mut stmt = tx
        .prepare("SELECT pos,cells FROM records ORDER BY pos LIMIT 100001")
        .map_err(err)?;
    let mut rows = stmt.query([]).map_err(err)?;
    while let Some(r) = rows.next().map_err(err)? {
        let i = usize::try_from(r.get::<_, u32>(0).map_err(err)?).map_err(err)?;
        if i != data.rows.len() {
            return Err("Satır sırası bozuk.".into());
        }
        let cells = if let Some(k) = key {
            k.decode(
                i64::try_from(i).map_err(err)?,
                &r.get::<_, Vec<u8>>(1).map_err(err)?,
            )?
        } else {
            serde_json::from_str(&r.get::<_, String>(1).map_err(err)?).map_err(err)?
        };
        data.rows.push(Arc::new(cells));
    }
    if count.is_some_and(|n| n != data.rows.len()) {
        return Err("Satır sayısı doğrulanamadı.".into());
    }
    data.validate()?;
    Ok((rev, data))
}
// A bounded, encrypted undo record for the last edit. Never carry it across
// password changes. It shares the write transaction and the same revision.
#[derive(serde::Serialize, serde::Deserialize)]
struct Delta {
    revision: i64,
    columns: Vec<super::Column>,
    count: usize,
    rows: Vec<(usize, Vec<super::Cell>)>,
}
fn history(old: &Data, new: &Data, key: &Key, revision: i64) -> Result<Option<Vec<u8>>> {
    let mut rows = Vec::new();
    let mut budget = 1024 * 1024_usize;
    for (i, row) in old.rows.iter().enumerate() {
        if new.rows.get(i).is_some_and(|other| Arc::ptr_eq(row, other)) {
            continue;
        }
        let size = row.iter().map(|v| v.v.len() + 32).sum::<usize>();
        let Some(remaining) = budget.checked_sub(size) else {
            return Ok(None);
        };
        budget = remaining;
        rows.push((i, (**row).clone()));
    }
    let bytes = key.encode(
        i64::MIN,
        &Delta {
            revision,
            columns: old.cols.clone(),
            count: old.rows.len(),
            rows,
        },
    )?;
    Ok((bytes.len() <= 1024 * 1024).then_some(bytes))
}
pub(super) fn previous(path: &Path, rev: i64, key: &Key, current: &Data) -> Result<Data> {
    let conn = db(path, false)?;
    verify(&conn)?;
    let bytes: Option<Vec<u8>> = conn
        .query_row(
            "SELECT previous FROM meta WHERE rev=? AND access=?",
            params![rev, &key.header],
            |r| r.get(0),
        )
        .map_err(err)?;
    let delta: Delta = key.decode(i64::MIN, &bytes.ok_or("Bu tabloda önceki kayıt yok.")?)?;
    if delta.count > MAX_ROWS || delta.revision != rev {
        return Err("Önceki kayıt doğrulanamadı.".into());
    }
    let mut data = Data {
        cols: delta.columns,
        rows: current.rows.clone(),
    };
    data.rows.resize_with(delta.count, Arc::default);
    for (i, cells) in delta.rows {
        *data.rows.get_mut(i).ok_or("Geçersiz satır.")? = Arc::new(cells);
    }
    data.validate()?;
    Ok(data)
}
pub(super) fn write(
    path: &Path,
    rev: i64,
    old: &Data,
    data: &Data,
    previous: &Key,
    key: &Key,
) -> Result<i64> {
    if data.cols != old.cols || data.rows.len() > MAX_ROWS {
        data.validate()?;
    }
    let mut db = db(path, true)?;
    verify(&db)?;
    db.execute_batch(
        "PRAGMA max_page_count=16384; PRAGMA secure_delete=ON; PRAGMA synchronous=FULL;",
    )
    .map_err(err)?;
    let tx = db.transaction().map_err(err)?;
    let next = rev.checked_add(1).ok_or("Sürüm sınırı")?;
    let undo = if rev > 0 && previous.header == key.header {
        history(old, data, key, next)?
    } else {
        None
    };
    let changed = tx
        .execute(
            "UPDATE meta SET rev=rev+1,cols=?,access=?,previous=? WHERE rev=? AND access=? AND (SELECT user_version FROM pragma_user_version)=2",
            params![key.encode(-next,&(&data.cols,data.rows.len()))?, &key.header,undo,rev,&previous.header],
        )
        .map_err(err)?;
    if changed != 1 {
        return Err("Tablo başka bir pencerede değişti. Kapatıp yeniden açın.".into());
    }
    {
        let mut stmt = tx
            .prepare("INSERT OR REPLACE INTO records(pos,cells) VALUES(?,?)")
            .map_err(err)?;
        for (i, row) in data.rows.iter().enumerate() {
            if previous.header == key.header && old.rows.get(i).is_some_and(|s| Arc::ptr_eq(row, s))
            {
                continue;
            }
            data.validate_row(i, row)?;
            stmt.execute(params![
                u32::try_from(i).map_err(err)?,
                key.encode(i64::try_from(i).map_err(err)?, row.as_ref())?
            ])
            .map_err(err)?;
        }
    }
    if data.rows.len() < old.rows.len() {
        tx.execute(
            "DELETE FROM records WHERE pos>=?",
            [u32::try_from(data.rows.len()).map_err(err)?],
        )
        .map_err(err)?;
    }
    let size: i64 = tx
        .query_row(
            "SELECT page_count*page_size FROM pragma_page_count,pragma_page_size",
            [],
            |r| r.get(0),
        )
        .map_err(err)?;
    if usize::try_from(size).map_err(err)? > MAX_SIZE {
        return Err("Tablo 64 MiB sınırını aşıyor.".into());
    }
    tx.commit().map_err(err)?;
    Ok(next)
}
