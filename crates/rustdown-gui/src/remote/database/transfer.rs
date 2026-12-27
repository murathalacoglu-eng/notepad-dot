//! Data files are always parsed/written off the UI thread. Never replay console SQL.
use super::*;
use driver::{Db, cancelled, err};
use std::{
    fs::File,
    io::Write as _,
    os::windows::process::CommandExt,
    process::{Command, Stdio},
};
fn ext(path: &Path) -> String {
    path.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase()
}

pub fn data_file(path: &Path) -> bool {
    matches!(ext(path).as_str(), "csv" | "xlsx" | "xls" | "tsv" | "json")
}
pub fn insert_script(e: Engine, path: &str, grid: &Grid, create: bool) -> Result<String> {
    use std::fmt::Write as _;
    if grid.binary || grid.truncated && create || grid.names.iter().any(String::is_empty) {
        return Err(invalid());
    }
    let names = grid.names.iter().map(|s| e.ident(s)).collect::<Vec<_>>();
    let mut text = String::new();
    if create {
        // In a new table preserve leading zeros, exact decimals and source date strings.
        let columns = names
            .iter()
            .map(|s| format!("{s} TEXT"))
            .collect::<Vec<_>>()
            .join(",\n  ");
        let _ = writeln!(
            text,
            "CREATE TABLE {path} (\n  {columns}\n){};",
            if e.mysql() {
                " ENGINE=InnoDB DEFAULT CHARSET=utf8mb4"
            } else {
                ""
            }
        );
    }
    let names = names.join(", ");
    for rows in grid.rows.chunks(100) {
        let _ = writeln!(text, "INSERT INTO {path} ({names}) VALUES");
        for (i, row) in rows.iter().enumerate() {
            if row.iter().flatten().any(|s| s.contains('\0')) {
                return Err(invalid());
            }
            let values = row
                .iter()
                .map(|v| {
                    v.as_ref()
                        .map_or_else(|| "NULL".into(), |s| sql::literal(e, s))
                })
                .collect::<Vec<_>>()
                .join(", ");
            let _ = writeln!(
                text,
                "  ({values}){}",
                if i + 1 == rows.len() { ";" } else { "," }
            );
            if text.len() > 1_048_576 {
                return Err(tr!(
                    "SQL preview exceeds 1 MiB. Import into an existing table.",
                    "SQL önizlemesi 1 MiB üzerinde. Var olan tabloya aktarın."
                )
                .into());
            }
        }
    }
    Ok(text)
}
pub fn read(path: &Path) -> Result<Grid> {
    if std::fs::metadata(path).map_err(err)?.len() > 16 * 1024 * 1024 {
        return Err("16 MiB".into());
    }
    let mut data = Grid::default();
    match ext(path).as_str() {
        "xlsx" | "xls" => {
            use calamine::Reader as _;
            let mut file = calamine::open_workbook_auto(path).map_err(err)?;
            let sheet = file
                .worksheet_range_at(0)
                .ok_or_else(invalid)?
                .map_err(err)?;
            for (i, r) in sheet.rows().enumerate() {
                if i == 0 {
                    data.names = r.iter().map(ToString::to_string).collect();
                } else {
                    data.push(
                        r.iter()
                            .map(|v| (!matches!(v, calamine::Data::Empty)).then(|| v.to_string()))
                            .collect(),
                        5000,
                    );
                }
                if data.truncated {
                    break;
                }
            }
        }
        "json" => {
            let input: Vec<serde_json::Map<String, serde_json::Value>> =
                serde_json::from_reader(File::open(path).map_err(err)?).map_err(err)?;
            data.names = input.first().ok_or_else(invalid)?.keys().cloned().collect();
            for r in input {
                if r.len() != data.names.len() || data.names.iter().any(|c| !r.contains_key(c)) {
                    return Err(invalid());
                }
                data.push(
                    data.names
                        .iter()
                        .map(|c| match &r[c] {
                            serde_json::Value::Null => None,
                            serde_json::Value::String(v) => Some(v.clone()),
                            v => Some(v.to_string()),
                        })
                        .collect(),
                    5000,
                );
            }
        }
        _ => {
            let mut csv = csv::ReaderBuilder::new()
                .delimiter(if ext(path) == "tsv" { b'\t' } else { b',' })
                .from_path(path)
                .map_err(err)?;
            data.names = csv
                .headers()
                .map_err(err)?
                .iter()
                .map(ToString::to_string)
                .collect();
            for r in csv.records() {
                data.push(
                    r.map_err(err)?
                        .iter()
                        .map(|s| (s != "\\N").then(|| s.to_owned()))
                        .collect(),
                    5000,
                );
                if data.truncated {
                    break;
                }
            }
        }
    }
    if data.truncated
        || data.names.is_empty()
        || data.names.len() > 512
        || data.names.iter().collect::<BTreeSet<_>>().len() != data.names.len()
    {
        return Err(tr!(
            "Check headers and limits (5000 rows, 16 MiB)",
            "Başlıkları ve sınırları kontrol edin (5000 satır, 16 MiB)"
        )
        .into());
    }
    Ok(data)
}
pub fn picker() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter("CSV", &["csv"])
        .add_filter("TSV", &["tsv"])
        .add_filter("JSON", &["json"])
        .add_filter("Excel", &["xlsx"])
        .add_filter("Markdown", &["md"])
        .save_file()
}
fn safe(v: &str) -> String {
    if v.starts_with(['=', '+', '-', '@', '\t', '\r', '\n']) && v.parse::<f64>().is_err() {
        format!("'{v}")
    } else {
        v.into()
    }
}
pub fn write(grid: &Grid, path: &Path, stop: &AtomicBool) -> Result<String> {
    save(path, stop, |offset| Ok((offset == 0).then(|| grid.clone())))
}
pub fn export(
    db: &mut Db,
    cursor: &mut Browser,
    o: &Object,
    path: &Path,
    stop: &AtomicBool,
) -> Result<String> {
    let mut more = true;
    db.one(if db.engine == Engine::PostgreSQL {
        "BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY"
    } else {
        "BEGIN"
    })?;
    let result = save(path, stop, |_| {
        if !more {
            return Ok(None);
        }
        let page = db
            .query(&cursor.select(db.engine, o, false), cursor.limit)?
            .remove(0);
        more = page.truncated;
        if more && page.rows.is_empty() {
            return Err("16 MiB".into());
        }
        if page
            .names
            .iter()
            .ne(cursor.table.columns.iter().map(|c| &c.name))
        {
            return Err(tr!("Table changed. Reopen it.", "Tablo değişti. Yeniden açın.").into());
        }
        cursor.data = Arc::new(page);
        cursor.page(true);
        Ok(Some(Arc::unwrap_or_clone(std::mem::take(&mut cursor.data))))
    });
    db.one("ROLLBACK")?;
    result
}
fn save(
    path: &Path,
    stop: &AtomicBool,
    mut fetch: impl FnMut(usize) -> Result<Option<Grid>>,
) -> Result<String> {
    let mut temp =
        tempfile::NamedTempFile::new_in(path.parent().ok_or_else(invalid)?).map_err(err)?;
    let mut file = std::io::BufWriter::new(temp.as_file_mut());
    let kind = ext(path);
    let mut start = 0;
    let mut book = rust_xlsxwriter::Workbook::new();
    let sheet = book.add_worksheet();
    let mut bytes = 0;
    if kind == "json" {
        file.write_all(b"[\n").map_err(err)?;
    }
    loop {
        if stop.load(Ordering::Acquire) {
            return Err(cancelled());
        }
        let Some(g) = fetch(start)? else { break };
        if g.binary {
            return Err(tr!(
                "Binary fields require a native backup",
                "İkili alanlar için yerel yedekleme kullanın"
            )
            .into());
        }
        if kind == "json" && g.names.iter().collect::<BTreeSet<_>>().len() != g.names.len() {
            return Err(tr!(
                "Alias duplicate columns first",
                "Yinelenen sütunları AS ile adlandırın"
            )
            .into());
        }
        let mut csv = csv::WriterBuilder::new()
            .delimiter(if kind == "tsv" { b'\t' } else { b',' })
            .from_writer(Vec::new());
        let header = g.names.iter().cloned().map(Some).collect::<Row>();
        for (i, r) in std::iter::once(&header).chain(&g.rows).enumerate() {
            if i == 0 && start > 0 {
                continue;
            }
            if stop.load(Ordering::Acquire) {
                return Err(cancelled());
            }
            let items = || r.iter().map(|v| v.as_deref().unwrap_or("\\N"));
            match kind.as_str() {
                "json" => {
                    if i != 0 {
                        if start + i > 1 {
                            file.write_all(b",\n").map_err(err)?;
                        }
                        serde_json::to_writer(
                            &mut file,
                            &g.names.iter().zip(r).collect::<BTreeMap<_, _>>(),
                        )
                        .map_err(err)?;
                    }
                }
                "xlsx" => {
                    for (col, v) in items().enumerate() {
                        bytes += v.len() + 32;
                        if bytes > 64 * 1024 * 1024 {
                            return Err("XLSX · 64 MiB".into());
                        }
                        sheet
                            .write_string(
                                u32::try_from(start + i).map_err(err)?,
                                u16::try_from(col).map_err(err)?,
                                v,
                            )
                            .map_err(err)?;
                    }
                }
                "md" => {
                    writeln!(
                        file,
                        "| {} |",
                        items()
                            .map(|s| s.replace('|', "\\|").replace(['\r', '\n'], " "))
                            .collect::<Vec<_>>()
                            .join(" | ")
                    )
                    .map_err(err)?;
                    if i == 0 {
                        writeln!(file, "|{}", " --- |".repeat(r.len())).map_err(err)?;
                    }
                }
                "csv" | "tsv" => csv.write_record(items().map(safe)).map_err(err)?,
                _ => return Err(invalid()),
            }
        }
        file.write_all(&csv.into_inner().map_err(err)?)
            .map_err(err)?;
        start += g.rows.len();
        if g.rows.is_empty() {
            break;
        }
    }
    if kind == "json" {
        file.write_all(b"\n]").map_err(err)?;
    }
    if kind == "xlsx" {
        file.write_all(&book.save_to_buffer().map_err(err)?)
            .map_err(err)?;
    }
    file.flush().map_err(err)?;
    drop(file);
    if stop.load(Ordering::Acquire) {
        return Err(cancelled());
    }
    temp.persist_noclobber(path).map_err(err)?;
    Ok(format!("✓ {start} · {}", path.display()))
}
pub(in crate::remote) const DUMP_OPTIONS: &[&str] = &[
    "--single-transaction",
    "--quick",
    "--hex-blob",
    "--routines",
    "--events",
    "--triggers",
];
pub fn dump(p: &Profile, path: &Path, restore: bool, stop: &AtomicBool) -> Result<String> {
    dump_with_options(p, path, restore, stop, DUMP_OPTIONS)
}
pub(super) fn dump_with_options(
    p: &Profile,
    path: &Path,
    restore: bool,
    stop: &AtomicBool,
    flags: &[&str],
) -> Result<String> {
    if !p.ssh.is_empty()
        || !p.identity.is_empty()
        || p.database.is_empty()
        || p.database.starts_with('-')
        || restore && p.readonly
    {
        return Err(tr!(
            "Select a direct database connection without client identity",
            "İstemci sertifikası kullanmayan doğrudan veritabanı bağlantısı seçin"
        )
        .into());
    }
    let tool = match (p.engine, restore) {
        (Engine::PostgreSQL, false) => "pg_dump",
        (Engine::PostgreSQL, true) => "pg_restore",
        (Engine::MariaDB, false) => "mariadb-dump",
        (Engine::MariaDB, true) => "mariadb",
        (_, false) => "mysqldump",
        (_, true) => "mysql",
    };
    let exe = client_executable(tool)?;
    let mut cmd = Command::new(exe);
    cmd.creation_flags(0x0800_0000);
    if p.engine.mysql() {
        cmd.arg("--no-defaults")
            .arg("--protocol=TCP")
            .arg(format!("--host={}", p.host))
            .arg(format!("--port={}", p.port))
            .arg(format!("--user={}", p.user))
            .env("MYSQL_PWD", &p.password);
        if p.tls {
            cmd.arg(if p.engine == Engine::MariaDB {
                "--ssl-verify-server-cert"
            } else {
                "--ssl-mode=VERIFY_IDENTITY"
            });
            if !p.ca.is_empty() {
                cmd.arg(format!("--ssl-ca={}", p.ca));
            }
        }
        if restore {
            cmd.arg("--binary-mode");
        } else {
            cmd.args(flags);
        }
        cmd.arg(&p.database);
    } else {
        if p.database.contains('=') || p.database.contains("://") {
            return Err(invalid());
        }
        cmd.env("PGPASSWORD", &p.password)
            .env("PGSSLMODE", if p.tls { "verify-full" } else { "disable" })
            .env("PGCONNECT_TIMEOUT", p.timeout.to_string())
            .args([
                "-w",
                "-h",
                &p.host,
                "-p",
                &p.port.to_string(),
                "-U",
                &p.user,
            ]);
        if !p.ca.is_empty() {
            cmd.env("PGSSLROOTCERT", &p.ca);
        }
        if restore {
            cmd.args(["--single-transaction", "--exit-on-error", "-d", &p.database]);
        } else {
            cmd.args(["-Fc", &p.database]);
        }
    }
    let mut temp = None;
    if restore {
        cmd.stdin(File::open(path).map_err(err)?)
            .stdout(Stdio::null());
    } else {
        let output =
            tempfile::NamedTempFile::new_in(path.parent().ok_or_else(invalid)?).map_err(err)?;
        cmd.stdin(Stdio::null())
            .stdout(output.reopen().map_err(err)?);
        temp = Some(output);
    }
    let mut process = cmd.stderr(Stdio::null()).spawn().map_err(err)?;
    loop {
        if let Some(code) = process.try_wait().map_err(err)? {
            if !code.success() {
                return Err(format!("{tool} · {code}"));
            }
            break;
        }
        if stop.load(Ordering::Acquire) {
            let _ = process.kill();
            let _ = process.wait();
            return Err(cancelled());
        }
        std::thread::sleep(Duration::from_millis(80));
    }
    if let Some(output) = temp {
        output.persist_noclobber(path).map_err(err)?;
    }
    Ok(format!("✓ {tool} · {}", path.display()))
}
fn client_executable(name: &str) -> Result<PathBuf> {
    std::env::var_os("PATH")
        .and_then(|path| {
            std::env::split_paths(&path)
                .filter(|p| p.is_absolute())
                .map(|p| p.join(format!("{name}.exe")))
                .find(|p| p.is_file())
        })
        .or_else(|| installed_mariadb(name))
        .ok_or_else(|| format!("{name}.exe · PATH"))
}

// MariaDB's Windows installer can leave bin out of the user PATH.
pub(super) fn installed_mariadb(name: &str) -> Option<PathBuf> {
    if !matches!(name, "mariadb" | "mariadb-dump") {
        return None;
    }
    let root = PathBuf::from(std::env::var_os("ProgramFiles")?);
    if !root.is_absolute() {
        return None;
    }
    std::fs::read_dir(root)
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let folder = entry.file_name();
            let version = folder
                .to_str()?
                .strip_prefix("MariaDB ")?
                .split('.')
                .map(str::parse::<u32>)
                .collect::<std::result::Result<Vec<_>, _>>()
                .ok()?;
            let file = entry.path().join("bin").join(format!("{name}.exe"));
            file.is_file().then_some((version, file))
        })
        .max()
        .map(|(_, file)| file)
}
