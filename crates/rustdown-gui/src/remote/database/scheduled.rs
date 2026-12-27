use super::{Book, Environment, Profile, Result, driver, transfer};
use mysql::prelude::Queryable as _;
use std::{
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

fn local(p: &Profile) -> bool {
    matches!(p.host.as_str(), "127.0.0.1" | "::1")
        && p.environment == Environment::Local
        && !p.locked()
}
const fn direct(p: &Profile) -> bool {
    p.engine.mysql() && p.ssh.is_empty() && p.identity.is_empty()
}
impl super::Workspace {
    pub(in crate::remote) fn add_task_server(&mut self, address: &str, database: String) {
        let (host, port) = Book::task_address(address).unwrap_or(("", 3306));
        self.edit(&Profile {
            tls: false,
            name: host.to_owned(),
            host: host.to_owned(),
            port,
            database,
            ..Profile::default()
        });
    }
}
impl Book {
    pub(in crate::remote) fn task_address(address: &str) -> Result<(&str, u16)> {
        let address = address.trim();
        if let Some((host, raw)) = address.rsplit_once(':') {
            let port = raw
                .trim()
                .parse::<u16>()
                .ok()
                .filter(|p| *p != 0)
                .ok_or("Port 1–65535 arasında olmalı. Örnek 192.0.2.10:3306")?;
            if host.trim().is_empty() {
                return Err("Sunucu adresini girin.".into());
            }
            Ok((host.trim().trim_matches(['[', ']']), port))
        } else {
            Ok((address, 3306))
        }
    }
    pub(in crate::remote) fn task_source(&self, address: &str, db: &str) -> Result<String> {
        if address.trim().is_empty() {
            return Err("Sunucu seçin veya IP adresi yazın.".into());
        }
        if address.parse::<std::net::IpAddr>().is_err()
            && address.parse::<std::net::SocketAddr>().is_err()
        {
            let named = self.choices(false);
            let mut hits = named.iter().filter(|(_, label)| label == address);
            if let Some((id, _)) = hits.next()
                && hits.next().is_none()
            {
                return Ok(id.clone());
            }
        }
        let (host, port) = Self::task_address(address)?;
        let profiles = self
            .entries
            .iter()
            .filter(|p| {
                p.engine.mysql() && p.host.trim().eq_ignore_ascii_case(host) && p.port == port
            })
            .collect::<Vec<_>>();
        let candidates = profiles
            .iter()
            .copied()
            .filter(|p| direct(p))
            .collect::<Vec<_>>();
        if let [only] = candidates.as_slice() {
            return Ok(only.id.clone());
        }
        if !db.trim().is_empty() {
            let exact = candidates
                .iter()
                .filter(|p| p.database.trim() == db.trim())
                .collect::<Vec<_>>();
            if let [p] = exact.as_slice() {
                return Ok(p.id.clone());
            }
        }
        if !candidates.is_empty() {
            return Err(format!(
                "{host}:{port} için birden fazla hesap var. Sunucu menüsünden birini seçin."
            ));
        }
        if !profiles.is_empty() {
            return Err("Bu bağlantı SSH veya istemci sertifikası kullanıyor. Doğrudan MySQL veya MariaDB bağlantısı ekleyin.".into());
        }
        Err(format!(
            "{host}:{port} kayıtlı değil. Bağlantı ekle ile hesabı kaydedin."
        ))
    }

    pub(in crate::remote) fn choices(&self, local_only: bool) -> Vec<(String, String)> {
        self.entries
            .iter()
            .filter(|p| direct(p) && (!local_only || local(p)))
            .map(|p| {
                let unique = !p.name.trim().is_empty()
                    && p.name.parse::<std::net::IpAddr>().is_err()
                    && p.name.parse::<std::net::SocketAddr>().is_err()
                    && self
                        .entries
                        .iter()
                        .filter(|other| direct(other) && other.name == p.name)
                        .count()
                        == 1;
                let name = if unique {
                    p.name.clone()
                } else {
                    format!("{} · {} · {}", p.name, p.endpoint(), p.id)
                };
                (p.id.clone(), name.replace(['"', '\n', '\r'], "_"))
            })
            .collect()
    }
    pub(in crate::remote) fn backup_servers(&self, source: Option<&str>) -> Vec<(String, String)> {
        self.entries
            .iter()
            .filter(|p| direct(p) && source.is_none_or(|id| p.id != id && !p.locked()))
            .map(|p| {
                (
                    p.id.clone(),
                    format!("{} · {}:{} · {}", p.name, p.host, p.port, p.user),
                )
            })
            .collect()
    }
    pub(in crate::remote) fn list_for_task(&self, id: &str) -> Result<Vec<String>> {
        let mut profile = self
            .get(id)
            .filter(|p| direct(p))
            .ok_or("Kayıtlı sunucu bulunamadı.")?
            .clone();
        profile.database.clear();
        profile.normalize()?;
        let mut conn = mysql::Conn::new(driver::my_options(&profile, profile.port, false)?)
            .map_err(|_| "Sunucuya bağlanılamadı. Adres, TLS ve kayıtlı hesabı kontrol edin.")?;
        conn.query("SHOW DATABASES")
            .map_err(|_| "Veritabanları listelenemedi.".into())
    }
    pub(in crate::remote) fn matching(&self, host: &str, port: u16) -> Option<String> {
        let mut options = self
            .entries
            .iter()
            .filter(|p| direct(p) && p.host == host && p.port == port);
        let p = options.next()?;
        options.next().is_none().then(|| p.id.clone())
    }
    pub(in crate::remote) fn scheduled_dump(
        &self,
        source: &str,
        name: &str,
        target: &str,
        path: &Path,
        stop: &AtomicBool,
        flags: &[&str],
    ) -> Result<String> {
        let mut src = self
            .get(source)
            .filter(|p| direct(p))
            .ok_or("Doğrudan MySQL veya MariaDB profili seçin.")?
            .clone();
        if !name.is_empty() {
            name.clone_into(&mut src.database);
        }
        src.normalize()?;
        if src.database.is_empty() {
            return Err("Veritabanı adı eksik.".into());
        }
        let local_copy = if target.is_empty() {
            None
        } else {
            Some(
                self.get(target)
                    .filter(|p| direct(p) && local(p) && p.id != src.id)
                    .ok_or("Ayrı, yazılabilir yerel hedef seçin.")?
                    .clone(),
            )
        };
        transfer::dump_with_options(&src, path, false, stop, flags)?;
        let bytes = std::fs::metadata(path).map_err(super::super::err)?.len();
        if bytes == 0 {
            return Err("Yedek boş.".into());
        }
        let Some(dst) = local_copy else {
            return Ok(format!("{} KB · {}", bytes.div_ceil(1024), path.display()));
        };
        Self::import_copy(dst, &src.database, path, stop)
    }
    pub(in crate::remote) fn backup_copy(
        &self,
        source: &str,
        target: &str,
        name: &str,
        path: &Path,
        stop: &AtomicBool,
    ) -> Result<String> {
        let dst = self
            .get(target)
            .filter(|p| direct(p) && !p.locked() && p.id != source)
            .ok_or(
                "Yazılabilir ayrı bir hedef seçin. Canlı ve salt okunur hedefler kullanılamaz.",
            )?;
        Self::import_copy(dst.clone(), name, path, stop)
    }
    fn import_copy(mut dst: Profile, name: &str, path: &Path, stop: &AtomicBool) -> Result<String> {
        if stop.load(Ordering::Relaxed) {
            return Err("Durduruldu".into());
        }
        dst.database.clear();
        dst.normalize()?;
        let db = format!(
            "np_{}_{}",
            name.chars()
                .take(31)
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                .collect::<String>(),
            super::vault::unique().chars().take(12).collect::<String>()
        );
        let mut conn = mysql::Conn::new(driver::my_options(&dst, dst.port, false)?)
            .map_err(|_| "Dosya kaydedildi. Hedefe bağlanılamadı.")?;
        conn.query_drop(format!("CREATE DATABASE {db} CHARACTER SET utf8mb4"))
            .map_err(|_| "Dosya kaydedildi. Hedef şema oluşturulamadı.")?;
        dst.database.clone_from(&db);
        transfer::dump(&dst, path, true, stop)
            .map_err(|e| format!("Yedek alındı. {db} kısmi olabilir · {e}"))?;
        let tables: Option<u64> = conn
            .exec_first(
                "SELECT COUNT(*) FROM information_schema.tables WHERE table_schema=?",
                (&db,),
            )
            .map_err(|_| format!("{db} doğrulanamadı"))?;
        Ok(format!(
            "Kopya · {db} · {} tablo",
            tables.unwrap_or_default()
        ))
    }
}
#[cfg(test)]
mod tests {
    use super::{Book, Profile, driver, transfer};
    use crate::remote::database::Engine;
    use mysql::prelude::Queryable as _;
    use std::{
        os::windows::process::CommandExt as _,
        process::{Child, Command, Stdio},
        sync::atomic::AtomicBool,
        time::{Duration, Instant},
    };

    #[test]
    fn job_server_resolves_by_port_and_database() -> std::result::Result<(), String> {
        let source = Profile {
            host: "192.0.2.10".into(),
            database: "demo".into(),
            name: "Merkez".into(),
            ..Profile::default()
        };
        let other = Profile {
            database: "other".into(),
            name: "İkinci".into(),
            id: "other".into(),
            ..source.clone()
        };
        let alt = Profile {
            port: 3307,
            name: "Uzak".into(),
            id: "alt".into(),
            ..source.clone()
        };
        let book = Book {
            entries: vec![source.clone(), other, alt],
            ..Book::default()
        };
        assert_eq!(book.task_source("192.0.2.10:3306", "demo")?, source.id);
        assert_eq!(book.task_source("192.0.2.10", "demo")?, source.id);
        assert_eq!(book.task_source("192.0.2.10:3307", "demo")?, "alt");
        assert_eq!(book.task_source("İkinci", "demo")?, "other");
        assert!(book.task_source("192.0.2.10:3306", "unknown").is_err());
        assert!(book.task_source("192.0.2.10:3308", "demo").is_err());
        assert!(Book::task_address("192.0.2.10:65536").is_err());
        assert!(Book::task_address("192.0.2.10:0").is_err());
        Ok(())
    }

    struct Fixture(Child);
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    #[test]
    #[ignore = "Requires installed MariaDB server and clients. Uses its own temporary datadir and loopback port."]
    fn isolated_daily_copy() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let bin = transfer::installed_mariadb("mariadb").ok_or("MariaDB client")?;
        let dir = bin.parent().ok_or("bin")?;
        let tmp = tempfile::tempdir()?;
        let data = tmp.path().join("db");
        let sock = std::net::TcpListener::bind("127.0.0.1:0")?;
        let port = sock.local_addr()?.port();
        let password = crate::remote::vault::unique();
        let init = Command::new(dir.join("mariadb-install-db.exe"))
            .creation_flags(0x0800_0000)
            .current_dir(tmp.path())
            .arg(format!("--datadir={}", data.display()))
            .arg(format!("--port={port}"))
            .arg(format!("--password={password}"))
            .output()?;
        if !init.status.success() {
            return Err("Temporary database setup failed".into());
        }
        drop(sock);
        let mut server = Fixture(
            Command::new(dir.join("mariadbd.exe"))
                .creation_flags(0x0800_0000)
                .current_dir(tmp.path())
                .args([
                    "--no-defaults",
                    "--bind-address=127.0.0.1",
                    "--innodb-buffer-pool-size=32M",
                ])
                .arg(format!("--datadir={}", data.display()))
                .arg(format!("--port={port}"))
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()?,
        );
        let mut source = Profile {
            engine: Engine::MariaDB,
            host: "127.0.0.1".into(),
            port,
            password,
            user: "root".into(),
            readonly: false,
            tls: false,
            ..Profile::default()
        };
        source.database.clear();
        let start = Instant::now();
        let mut conn = loop {
            if server.0.try_wait()?.is_some() {
                return Err("Fixture exited".into());
            }
            match mysql::Conn::new(driver::my_options(&source, port, false)?) {
                Ok(c) => break c,
                Err(e) if start.elapsed() > Duration::from_secs(20) => return Err(e.into()),
                Err(_) => std::thread::sleep(Duration::from_millis(150)),
            }
        };
        let actual: String = conn
            .query_first("SELECT @@datadir")?
            .ok_or("Missing datadir")?;
        assert_eq!(
            std::fs::canonicalize(actual)?,
            std::fs::canonicalize(&data)?
        );
        conn.query_drop("CREATE DATABASE example CHARACTER SET utf8mb4")?;
        conn.query_drop("CREATE TABLE example.sample (k INT PRIMARY KEY,v BLOB)")?;
        conn.query_drop("INSERT INTO example.sample VALUES(1,0x00FF41)")?;
        let local = Profile {
            id: "local".into(),
            ..source.clone()
        };
        let id = source.id.clone();
        let book = Book {
            entries: vec![source, local],
            ..Book::default()
        };
        let path = tmp.path().join("sample.sql");
        assert!(
            book.list_for_task(&id)?
                .iter()
                .any(|name| name == "example")
        );
        book.scheduled_dump(
            &id,
            "example",
            "local",
            &path,
            &AtomicBool::new(false),
            transfer::DUMP_OPTIONS,
        )?;
        let copied:String=conn.query_first("SELECT table_schema FROM information_schema.tables WHERE table_name='sample' AND table_schema LIKE 'np_example_%'")?.ok_or("Missing copy")?;
        let bytes: Vec<u8> = conn
            .query_first(format!("SELECT v FROM {copied}.sample"))?
            .ok_or("Missing data")?;
        assert_eq!(bytes, [0, 255, 65]);
        crate::remote::jobs::exercise_backup(&book, &id, tmp.path())?;
        let schema_count: u64=conn.query_first("SELECT COUNT(*) FROM information_schema.tables WHERE table_name='sample' AND table_schema LIKE 'np_example_%'")?.ok_or("Missing copies")?;
        assert_eq!(schema_count, 2);
        Ok(())
    }
}
