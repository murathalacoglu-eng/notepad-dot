use super::*;
use mysql::prelude::Queryable as _;
use postgres_native_tls::MakeTlsConnector;
use std::{sync::Mutex, thread};
use tokio_postgres as pg;
mod tunnel;
pub(super) type Row = Vec<Option<String>>;
pub(super) fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
#[allow(clippy::needless_pass_by_value)] // map_err takes ownership
fn pgerr(e: pg::Error) -> String {
    e.as_db_error().map_or_else(
        || {
            format!(
                "{e} · {}",
                std::error::Error::source(&e).map(err).unwrap_or_default()
            )
        },
        |d| format!("{} · {}", d.code().code(), d.message()),
    )
}
fn explain(message: &str) -> String {
    let msg = message.to_ascii_lowercase();
    let title = if [
        "28p01",
        "1045",
        "password authentication failed",
        "access denied for user",
    ]
    .iter()
    .any(|s| msg.contains(s))
    {
        tr!(
            "Check username and password",
            "Kullanıcı adı ve parolayı kontrol edin"
        )
    } else if ["certificate", "ssl", "tls", "sertifika"]
        .iter()
        .any(|s| msg.contains(s))
    {
        tr!(
            "Verify the server name and certificate chain",
            "Sunucu adını ve sertifika zincirini doğrulayın"
        )
    } else if ["1049", "3d000", "unknown database"]
        .iter()
        .any(|s| msg.contains(s))
    {
        tr!("Check the database name", "Veritabanı adını kontrol edin")
    } else if [
        "42501",
        "1142",
        "permission denied",
        "read-only",
        "readonly",
    ]
    .iter()
    .any(|s| msg.contains(s))
    {
        tr!(
            "Check account privileges and read-only mode",
            "Hesap yetkilerini ve salt okunur ayarını kontrol edin"
        )
    } else if msg.contains("not a database") || msg.contains("database disk image is malformed") {
        tr!(
            "Choose a valid SQLite database file",
            "Geçerli bir SQLite veritabanı dosyası seçin"
        )
    } else if msg.contains("unable to open database file") {
        tr!(
            "Check the SQLite file path and permissions",
            "SQLite dosyasının yolunu ve erişim izinlerini kontrol edin"
        )
    } else if msg.contains("database is locked") || msg.contains("database table is locked") {
        tr!(
            "Database busy. Finish the other transaction.",
            "Veritabanı kilitli. Diğer açık işlemi tamamlayın."
        )
    } else if ["11001", "dns", "resolve", "lookup address"]
        .iter()
        .any(|s| msg.contains(s))
    {
        tr!(
            "Check the host name and DNS",
            "Sunucu adını ve DNS ayarını kontrol edin"
        )
    } else if ["10061", "10060", "timed out", "refused"]
        .iter()
        .any(|s| msg.contains(s))
    {
        tr!(
            "Check server, port and network access",
            "Sunucuyu, portu ve ağ erişimini kontrol edin"
        )
    } else {
        return message.chars().take(1500).collect();
    };
    format!(
        "{title} · {}",
        message.chars().take(1200).collect::<String>()
    )
}
pub(super) fn cancelled() -> String {
    tr!("Cancelled", "İptal edildi").into()
}
#[derive(Default, Clone, Debug)]
pub(super) struct Grid {
    pub names: Vec<String>,
    pub rows: Vec<Row>,
    pub affected: u64,
    pub truncated: bool,
    pub binary: bool,
    bytes: usize,
}
impl Grid {
    pub fn val(&self, r: usize, c: usize) -> &str {
        self.rows
            .get(r)
            .and_then(|row| row.get(c))
            .and_then(Option::as_deref)
            .unwrap_or("")
    }
    pub fn push(&mut self, row: Row, limit: usize) {
        let n = row
            .iter()
            .map(|x| 24 + x.as_ref().map_or(0, String::len))
            .sum::<usize>();
        if self.rows.len() >= limit || self.bytes + n > 16 * 1024 * 1024 {
            self.truncated = true;
            return;
        }
        self.bytes += n;
        self.rows.push(row);
    }
}
pub(super) struct Query {
    pub text: String,
    pub params: Row,
}

#[cfg(test)]
mod tests;

pub(super) enum Job {
    Certificate,
    Test,
    Search(String),
    List(Option<Object>),
    Options(Option<Object>),
    Describe(Object),
    Run(Vec<String>, usize),
    Apply(Vec<Query>),
    ApplyAndRead(Vec<Query>, String),
    Backup(PathBuf),
    Export(Box<Browser>, Object, PathBuf),
    Import(PathBuf),
    Write(Arc<Grid>, PathBuf),
    Dump(PathBuf, bool),
}
pub(super) enum Reply {
    Certificate(String),
    Test(String),
    List(Vec<Object>),
    Options(Box<designer::Options>),
    Describe(Box<Table>),
    Rows(Vec<Grid>),
    Input(Grid),
    Done(String),
}
type Interrupt = Box<dyn Fn() + Send + Sync>;
#[derive(Default)]
struct Stop {
    cancel: AtomicBool,
    interrupt: Mutex<Option<Interrupt>>,
}
impl Stop {
    fn check(&self) -> Result<()> {
        if self.cancel.load(Ordering::Acquire) {
            Err(cancelled())
        } else {
            Ok(())
        }
    }
    fn set(&self, f: impl Fn() + Send + Sync + 'static) {
        if let Ok(mut m) = self.interrupt.lock() {
            *m = Some(Box::new(f));
        }
    }
}
pub(super) struct Worker {
    tx: mpsc::SyncSender<Job>,
    rx: mpsc::Receiver<Result<Reply>>,
    stop: Arc<Stop>,
    pub started: Option<Instant>,
    pub elapsed: Duration,
    pub lost: bool,
}
impl Worker {
    pub fn new(p: Profile, ssh: Option<super::super::Account>, ctx: &Context) -> Self {
        let (tx, jobs) = mpsc::sync_channel(1);
        let (out, rx) = mpsc::sync_channel(1);
        let stop = Arc::new(Stop::default());
        let ctl = stop.clone();
        let ctx = ctx.clone();
        let _ = thread::Builder::new()
            .name("db-session".into())
            .spawn(move || {
                let mut db = None;
                while let Ok(job) = jobs.recv() {
                    let response = (|| {
                        ctl.check()?;
                        if let Job::Import(path) = job {
                            return transfer::read(&path).map(Reply::Input);
                        }
                        if let Job::Write(g, path) = job {
                            return transfer::write(&g, &path, &ctl.cancel).map(Reply::Done);
                        }
                        if matches!(job, Job::Certificate) {
                            return certificate::inspect(&p).map(Reply::Certificate);
                        }
                        if db.is_none() {
                            db = Some(Db::connect(&p, ssh.as_ref(), &ctl)?);
                        }
                        let conn = db.as_mut().ok_or_else(invalid)?;
                        ctl.check()?;
                        conn.run(&p, job, &ctl)
                    })();
                    let response = response.map_err(|mut msg| {
                        if !p.password.is_empty() {
                            msg = msg.replace(&p.password, "••••");
                        }
                        if let Some(a) = &ssh
                            && !a.secret.is_empty()
                        {
                            msg = msg.replace(&a.secret, "••••");
                        }
                        explain(&msg)
                    });
                    // Do not start a subsequent request while a cancellation packet is in flight.
                    if ctl.cancel.load(Ordering::Acquire) {
                        drop(ctl.interrupt.lock());
                    }
                    if out.send(response).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
            });
        Self {
            tx,
            rx,
            stop,
            started: None,
            elapsed: Duration::ZERO,
            lost: false,
        }
    }
    pub fn submit(&mut self, job: Job) -> Result<()> {
        if self.started.is_some() {
            return Err(tr!("A job is already running", "İşlem devam ediyor").into());
        }
        self.stop.cancel.store(false, Ordering::Release);
        self.tx.try_send(job).map_err(|_| invalid())?;
        self.started = Some(Instant::now());
        Ok(())
    }
    pub fn poll(&mut self) -> Option<Result<Reply>> {
        let start = self.started?;
        let response = match self.rx.try_recv() {
            Ok(r) => r,
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(_) => {
                self.lost = true;
                Err(tr!(
                    "Connection lost. Verify changes before retrying.",
                    "Bağlantı kesildi. Yeniden denemeden önce değişiklikleri doğrulayın."
                )
                .into())
            }
        };
        self.elapsed = start.elapsed();
        self.started = None;
        Some(response)
    }
    pub fn cancel(&self) {
        if self.started.is_some() && !self.stop.cancel.swap(true, Ordering::AcqRel) {
            let stop = self.stop.clone();
            let _ = thread::Builder::new()
                .name("db-cancel".into())
                .spawn(move || {
                    if let Ok(m) = stop.interrupt.lock()
                        && let Some(f) = m.as_ref()
                        && stop.cancel.load(Ordering::Acquire)
                    {
                        f();
                    }
                });
        }
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.cancel();
    }
}
enum Backend {
    Lite(rusqlite::Connection),
    My(Box<mysql::Conn>),
    Pg(tokio::runtime::Runtime, pg::Client),
}
pub(super) struct Db {
    backend: Backend,
    pub engine: Engine,
    timeout: Duration,
    _tunnel: Option<tunnel::Tunnel>,
    _cert: Option<tempfile::NamedTempFile>,
}
pub(super) fn my_options(p: &Profile, port: u16, tunnel: bool) -> Result<mysql::OptsBuilder> {
    let timeout = Duration::from_secs(p.timeout.into());
    if tunnel && p.tls {
        return Err(tr!("MySQL over SSH requires a driver supporting a separate TLS name. Use a direct TLS connection.","SSH üzerinden MySQL için ayrı TLS sunucu adı gerekiyor. Doğrudan TLS bağlantısı kullanın.").into());
    }
    let mut b = mysql::OptsBuilder::new()
        .ip_or_hostname(Some(if tunnel { "127.0.0.1" } else { &p.host }))
        .tcp_port(port)
        .prefer_socket(false)
        .user(Some(&p.user))
        .pass(Some(&p.password))
        .tcp_connect_timeout(Some(timeout))
        .read_timeout(Some(Duration::from_secs(p.query_timeout.into())))
        .write_timeout(Some(timeout))
        .local_infile_handler(Some(mysql::LocalInfileHandler::new(|_, _| {
            Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "LOCAL INFILE",
            ))
        })));
    if !p.database.is_empty() {
        b = b.db_name(Some(&p.database));
    }
    if p.tls {
        let mut ssl = mysql::SslOpts::default();
        if !p.ca.is_empty() {
            ssl = ssl.with_root_cert_path(Some(PathBuf::from(&p.ca)));
        }
        if !p.identity.is_empty() {
            ssl = ssl
                .with_client_identity(Some(mysql::ClientIdentity::new(PathBuf::from(&p.identity))));
        }
        b = b.ssl_opts(ssl);
    }
    Ok(b)
}
impl Db {
    fn connect(p: &Profile, ssh: Option<&super::super::Account>, stop: &Arc<Stop>) -> Result<Self> {
        let timeout = Duration::from_secs(p.timeout.into());
        let tunnel = if p.ssh.is_empty() {
            None
        } else {
            Some(tunnel::Tunnel::start(
                ssh.ok_or_else(|| {
                    tr!("SSH account not found", "SSH hesabı bulunamadı").to_string()
                })?,
                p,
            )?)
        };
        let port = tunnel.as_ref().map_or(p.port, |t| t.port);
        let cert = certificate::mysql_file(p)?;
        let backend = match p.engine {
            Engine::SQLite => {
                use rusqlite::{OpenFlags as F, config::DbConfig};
                let flags = if p.readonly {
                    F::SQLITE_OPEN_READ_ONLY
                } else {
                    F::SQLITE_OPEN_READ_WRITE
                };
                let c = rusqlite::Connection::open_with_flags(&p.database, flags).map_err(err)?;
                c.set_db_config(DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true)
                    .map_err(err)?;
                c.set_db_config(DbConfig::SQLITE_DBCONFIG_TRUSTED_SCHEMA, false)
                    .map_err(err)?;
                c.busy_timeout(timeout.min(Duration::from_secs(5)))
                    .map_err(err)?;
                c.execute_batch("PRAGMA foreign_keys=ON;").map_err(err)?;
                // Opening the connection alone does not read the SQLite file header.
                c.query_row("PRAGMA schema_version", [], |r| r.get::<_, i64>(0))
                    .map_err(err)?;
                let handle = c.get_interrupt_handle();
                stop.set(move || handle.interrupt());
                Backend::Lite(c)
            }
            Engine::PostgreSQL => {
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(err)?;
                let mut conf = pg::Config::new();
                conf.host(&p.host)
                    .port(port)
                    .user(&p.user)
                    .password(&p.password)
                    .dbname(&p.database)
                    .connect_timeout(timeout)
                    .application_name("Notepad.");
                if tunnel.is_some() {
                    conf.hostaddr(std::net::Ipv4Addr::LOCALHOST.into());
                }
                conf.ssl_mode(if p.tls {
                    pg::config::SslMode::Require
                } else {
                    pg::config::SslMode::Disable
                });
                let mut builder = native_tls::TlsConnector::builder();
                if !p.trusted_server.is_empty() {
                    builder.add_root_certificate(
                        native_tls::Certificate::from_der(&certificate::der(&p.trusted_server)?)
                            .map_err(err)?,
                    );
                } else if !p.ca.is_empty() {
                    let data = std::fs::read(&p.ca).map_err(err)?;
                    builder.add_root_certificate(
                        native_tls::Certificate::from_pem(&data)
                            .or_else(|_| native_tls::Certificate::from_der(&data))
                            .map_err(err)?,
                    );
                }
                if !p.identity.is_empty() {
                    builder.identity(
                        native_tls::Identity::from_pkcs12(
                            &std::fs::read(&p.identity).map_err(err)?,
                            "",
                        )
                        .map_err(err)?,
                    );
                }
                let tls = MakeTlsConnector::new(builder.build().map_err(err)?);
                let (c, connection) = rt
                    .block_on(async {
                        tokio::time::timeout(timeout, conf.connect(tls.clone())).await
                    })
                    .map_err(err)?
                    .map_err(pgerr)?;
                rt.spawn(async move {
                    let _ = connection.await;
                });
                let token = c.cancel_token();
                stop.set(move || {
                    if let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                    {
                        let _ = rt.block_on(token.cancel_query(tls.clone()));
                    }
                });
                Backend::Pg(rt, c)
            }
            Engine::MySQL | Engine::MariaDB => {
                let mut profile = p.clone();
                if let Some(tmp) = &cert {
                    profile.ca = tmp.path().display().to_string();
                }
                let opts = my_options(&profile, port, tunnel.is_some())?;
                let c = mysql::Conn::new(opts.clone()).map_err(err)?;
                let id = c.connection_id();
                if tunnel.is_none() {
                    stop.set(move || {
                        if let Ok(mut other) = mysql::Conn::new(opts.clone()) {
                            let _ = other.query_drop(format!("KILL QUERY {id}"));
                        }
                    });
                }
                Backend::My(Box::new(c))
            }
        };
        let mut db = Self {
            backend,
            engine: p.engine,
            timeout: Duration::from_secs(p.query_timeout.into()),
            _tunnel: tunnel,
            _cert: cert,
        };
        if p.engine == Engine::PostgreSQL {
            db.one(&format!(
                "SET statement_timeout = {}",
                u32::from(p.query_timeout) * 1000
            ))?;
            if !p.schema.is_empty() {
                db.one(&format!("SET search_path TO {}", p.engine.ident(&p.schema)))?;
            }
        }
        if p.engine.mysql() {
            db.one("SET NAMES utf8mb4")?;
            let enc = db.one(
                "SELECT @@character_set_client,@@character_set_connection,@@character_set_results",
            )?;
            if !(0..3).all(|i| enc.val(0, i).eq_ignore_ascii_case("utf8mb4")) {
                return Err(
                    tr!("Unicode connection required", "Unicode bağlantı kurulamadı").into(),
                );
            }
            db.one("SET SESSION sql_mode=CONCAT_WS(',',NULLIF(@@SESSION.sql_mode,''),'STRICT_ALL_TABLES')")?;
        }
        if p.readonly {
            db.one(match p.engine {
                Engine::SQLite => "PRAGMA query_only=ON",
                Engine::PostgreSQL => "SET default_transaction_read_only=on",
                _ => "SET SESSION TRANSACTION READ ONLY",
            })?;
        }
        Ok(db)
    }
    pub fn one(&mut self, sql: &str) -> Result<Grid> {
        self.query(sql, 5000)?
            .into_iter()
            .next()
            .ok_or_else(invalid)
    }
    fn run(&mut self, p: &Profile, job: Job, ctl: &Arc<Stop>) -> Result<Reply> {
        if let Backend::Lite(c) = &mut self.backend {
            let stop = ctl.clone();
            let end = Instant::now() + self.timeout;
            c.progress_handler(
                5000,
                Some(move || stop.cancel.load(Ordering::Acquire) || Instant::now() > end),
            )
            .map_err(err)?;
        }
        match job {
            Job::Certificate => Err(invalid()),
            Job::Test => {
                let g = self.one(if self.engine == Engine::SQLite {
                    "SELECT sqlite_version()"
                } else {
                    "SELECT version()"
                })?;
                Ok(Reply::Test(if g.rows.is_empty() {
                    self.one("SELECT sqlite_version()")?.val(0, 0).into()
                } else {
                    g.val(0, 0).into()
                }))
            }
            Job::Search(term) => catalog::search(self, &term).map(Reply::List),
            Job::List(obj) => catalog::list(self, obj.as_ref()).map(Reply::List),
            Job::Options(obj) => designer::Options::read(self, obj.as_ref())
                .map(Box::new)
                .map(Reply::Options),
            Job::Describe(obj) => catalog::describe(self, &obj)
                .map(Box::new)
                .map(Reply::Describe),
            Job::Run(sql, limit) => {
                let mut results = Vec::new();
                let mut bytes = 0;
                for (i, q) in sql.iter().enumerate() {
                    ctl.check()?;
                    let frames = self
                        .query(q, limit)
                        .map_err(|e| format!("SQL #{} · {e}", i + 1))?;
                    for frame in frames {
                        bytes += frame.bytes;
                        if bytes > 32 * 1024 * 1024 || results.len() >= 64 {
                            return Err(format!(
                                "SQL #{} · {}",
                                i + 1,
                                tr!(
                                    "Result limit reached. Check completed statements.",
                                    "Sonuç limiti aşıldı. Çalıştırılan ifadeleri kontrol edin."
                                )
                            ));
                        }
                        results.push(frame);
                    }
                }
                Ok(Reply::Rows(results))
            }
            Job::ApplyAndRead(queries, read) => {
                if p.readonly {
                    return Err(invalid());
                }
                self.apply(&queries, ctl)?;
                // The write is already committed. A read failure must never retry it.
                Ok(Reply::Rows(self.one(&read).into_iter().collect()))
            }
            Job::Apply(queries) => {
                if p.readonly {
                    return Err(invalid());
                }
                self.apply(&queries, ctl)?;
                Ok(Reply::Done(format!("✓ {}", queries.len())))
            }
            Job::Backup(path) => {
                let Backend::Lite(c) = &self.backend else {
                    return Err(invalid());
                };
                let tmp = tempfile::NamedTempFile::new_in(path.parent().ok_or_else(invalid)?)
                    .map_err(err)?;
                c.backup("main", tmp.path(), None::<fn(rusqlite::backup::Progress)>)
                    .map_err(err)?;
                let check = rusqlite::Connection::open(tmp.path()).map_err(err)?;
                if check
                    .query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0))
                    .map_err(err)?
                    != "ok"
                {
                    return Err(invalid());
                }
                drop(check);
                tmp.persist_noclobber(&path).map_err(err)?;
                Ok(Reply::Done(path.display().to_string()))
            }
            Job::Export(mut cursor, obj, path) => {
                transfer::export(self, &mut cursor, &obj, &path, &ctl.cancel).map(Reply::Done)
            }
            Job::Import(path) => transfer::read(&path).map(Reply::Input),
            Job::Write(g, path) => transfer::write(&g, &path, &ctl.cancel).map(Reply::Done),
            Job::Dump(path, restore) => {
                transfer::dump(p, &path, restore, &ctl.cancel).map(Reply::Done)
            }
        }
    }
    fn apply(&mut self, queries: &[Query], stop: &Stop) -> Result<()> {
        self.one("BEGIN")?;
        let result = (|| {
            for (i, q) in queries.iter().enumerate() {
                stop.check()?;
                let count = self.execute(q).map_err(|e| format!("#{} · {e}", i + 1))?;
                if count != 1 {
                    return Err(format!(
                        "#{} · {}",
                        i + 1,
                        tr!(
                            "Record changed or no longer unique. Reload and compare.",
                            "Kayıt değişti veya benzersiz değil. Yenileyip karşılaştırın."
                        )
                    ));
                }
            }
            stop.check()
        })();
        if let Err(e) = result {
            let _ = self.one("ROLLBACK");
            return Err(e);
        }
        self.one("COMMIT").map_err(|e| {
            let _ = self.one("ROLLBACK");
            format!(
                "{} · {e}",
                tr!("Verify the commit outcome", "Kayıt sonucu doğrulanamadı")
            )
        })?;
        Ok(())
    }
    fn execute(&mut self, q: &Query) -> Result<u64> {
        match &mut self.backend {
            Backend::Lite(c) => c
                .execute(&q.text, rusqlite::params_from_iter(q.params.iter()))
                .map(|n| n as u64)
                .map_err(err),
            Backend::My(c) => {
                let params = mysql::Params::Positional(
                    q.params.iter().map(|v| v.as_deref().into()).collect(),
                );
                c.exec_drop(&q.text, params).map_err(err)?;
                Ok(c.affected_rows())
            }
            Backend::Pg(rt, c) => {
                let values: Vec<_> = q.params.iter().map(|s| Text(s.as_deref())).collect();
                rt.block_on(c.execute_raw(q.text.as_str(), values.iter()))
                    .map_err(pgerr)
            }
        }
    }
    pub fn query(&mut self, sql: &str, limit: usize) -> Result<Vec<Grid>> {
        let mut frames = vec![];
        match &mut self.backend {
            Backend::Lite(c) => {
                use rusqlite::types::ValueRef as V;
                let mut stmt = c.prepare(sql).map_err(err)?;
                let mut g = Grid {
                    names: stmt.column_names().map(str::to_string).collect(),
                    ..Grid::default()
                };
                let reading = stmt.readonly();
                let mut rs = stmt.query([]).map_err(err)?;
                while let Some(row) = rs.next().map_err(err)? {
                    let mut values = Vec::new();
                    for i in 0..g.names.len() {
                        values.push(match row.get_ref(i).map_err(err)? {
                            V::Null => None,
                            V::Integer(n) => Some(n.to_string()),
                            V::Real(v) => Some(v.to_string()),
                            V::Text(b) => Some(std::str::from_utf8(b).map_err(err)?.into()),
                            V::Blob(b) => {
                                g.binary = true;
                                Some(format!("BLOB · {} B", b.len()))
                            }
                        });
                    }
                    g.push(values, limit);
                    if g.truncated && reading {
                        break;
                    }
                }
                drop(rs);
                if !reading {
                    g.affected = c.changes();
                }
                frames.push(g);
            }
            Backend::My(c) => {
                let mut result = c.query_iter(sql).map_err(err)?;
                while let Some(mut set) = result.iter() {
                    use mysql::consts::ColumnType as T;
                    let binaries = set
                        .columns()
                        .as_ref()
                        .iter()
                        .map(|c| {
                            c.character_set() == 63
                                && matches!(
                                    c.column_type(),
                                    T::MYSQL_TYPE_TINY_BLOB
                                        | T::MYSQL_TYPE_BLOB
                                        | T::MYSQL_TYPE_MEDIUM_BLOB
                                        | T::MYSQL_TYPE_LONG_BLOB
                                        | T::MYSQL_TYPE_VAR_STRING
                                        | T::MYSQL_TYPE_STRING
                                        | T::MYSQL_TYPE_VARCHAR
                                        | T::MYSQL_TYPE_BIT
                                        | T::MYSQL_TYPE_GEOMETRY
                                )
                        })
                        .collect::<Vec<_>>();
                    let mut g = Grid {
                        names: set
                            .columns()
                            .as_ref()
                            .iter()
                            .map(|c| {
                                std::str::from_utf8(c.name_ref())
                                    .map(str::to_owned)
                                    .map_err(err)
                            })
                            .collect::<Result<Vec<_>>>()?,
                        affected: set.affected_rows(),
                        ..Grid::default()
                    };
                    for row in &mut set {
                        let row = row.map_err(err)?;
                        if g.truncated {
                            continue;
                        }
                        let mut values = vec![];
                        for (i, binary) in binaries.iter().enumerate() {
                            let v = row.as_ref(i).ok_or_else(invalid)?;
                            values.push(match v {
                                mysql::Value::NULL => None,
                                mysql::Value::Bytes(b) if *binary => {
                                    g.binary = true;
                                    Some(format!("BLOB · {} B", b.len()))
                                }
                                mysql::Value::Bytes(b) => {
                                    Some(std::str::from_utf8(b).map_err(err)?.to_owned())
                                }
                                _ => Some(v.as_sql(false)),
                            });
                        }
                        g.push(values, limit);
                    }
                    frames.push(g);
                    if frames.len() >= 64 {
                        break;
                    }
                }
            }
            Backend::Pg(rt, c) => {
                use futures_util::TryStreamExt as _;
                rt.block_on(async {
                    let stream = c.simple_query_raw(sql).await.map_err(pgerr)?;
                    tokio::pin!(stream);
                    let mut g = Grid::default();
                    while let Some(message) = stream.try_next().await.map_err(pgerr)? {
                        match message {
                            pg::SimpleQueryMessage::RowDescription(cols) => {
                                g.names = cols.iter().map(|c| c.name().into()).collect();
                            }
                            pg::SimpleQueryMessage::Row(row) => {
                                if !g.truncated {
                                    g.push(
                                        (0..row.len())
                                            .map(|i| row.get(i).map(str::to_owned))
                                            .collect(),
                                        limit,
                                    );
                                }
                            }
                            pg::SimpleQueryMessage::CommandComplete(n) => {
                                g.affected = n;
                                frames.push(std::mem::take(&mut g));
                            }
                            _ => {}
                        }
                    }
                    Ok::<(), String>(())
                })?;
            }
        }
        if frames.is_empty() {
            frames.push(Grid::default());
        }
        Ok(frames)
    }
}
#[derive(Debug)]
struct Text<'a>(Option<&'a str>);
impl pg::types::ToSql for Text<'_> {
    fn accepts(_: &pg::types::Type) -> bool {
        true
    }
    fn encode_format(&self, _: &pg::types::Type) -> pg::types::Format {
        pg::types::Format::Text
    }
    fn to_sql(
        &self,
        _: &pg::types::Type,
        out: &mut bytes::BytesMut,
    ) -> std::result::Result<pg::types::IsNull, Box<dyn std::error::Error + Sync + Send>> {
        if let Some(v) = self.0 {
            out.extend_from_slice(v.as_bytes());
            Ok(pg::types::IsNull::No)
        } else {
            Ok(pg::types::IsNull::Yes)
        }
    }
    pg::types::to_sql_checked!();
}
