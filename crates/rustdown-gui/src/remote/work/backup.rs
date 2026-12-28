//! An optional password CSV explicitly selected by the user. Only the copy
//! inside the encrypted export changes. Never inspect browser profile files.
use super::{Book, Kind, Profile, Result};
use std::{fs, io::Read as _, path::Path};
use zeroize::Zeroizing;

impl Book {
    pub(in crate::remote) fn include_browser_csv(&mut self, path: &Path) -> Result<()> {
        const ERROR: &str =
            "CSV okunamadı. UTF-8 ve url, username, password başlıklarını kontrol edin.";
        let mut bytes = Zeroizing::new(Vec::new());
        fs::File::open(path)
            .map_err(|_| ERROR)?
            .take(4_194_305)
            .read_to_end(&mut bytes)
            .map_err(|_| ERROR)?;
        if bytes.len() > 4_194_304 {
            return Err("Parola CSV dosyası 4 MB sınırını aşıyor.".into());
        }
        let mut csv = csv::Reader::from_reader(bytes.as_slice());
        let headers = csv.headers().map_err(|_| ERROR)?;
        let column = |key: &str| {
            headers
                .iter()
                .position(|s| s.trim().eq_ignore_ascii_case(key))
        };
        let url = column("url").ok_or(ERROR)?;
        let user = column("username").ok_or(ERROR)?;
        let password = column("password").ok_or(ERROR)?;
        let name = column("name");
        let mut added = Vec::new();
        let mut rows = 0;
        for (i, row) in csv.records().enumerate() {
            let error = || {
                format!(
                    "CSV satırı {} geçersiz. Site adresini ve parolayı kontrol edin.",
                    i + 2
                )
            };
            let row = row.map_err(|_| error())?;
            let mut p = Profile::new(Kind::Browser);
            row[url].clone_into(&mut p.host);
            row[user].clone_into(&mut p.user);
            row[password].clone_into(&mut p.password);
            p.name = name.map_or_else(String::new, |n| row[n].to_owned());
            p.group = "CSV".into();
            if p.password.is_empty() || !p.host.contains("://") {
                return Err(error());
            }
            p.normalize().map_err(|_| error())?;
            rows += 1;
            if !self
                .items
                .iter()
                .chain(&added)
                .any(|other| other.same(&p) && other.password == p.password)
            {
                added.push(p);
            }
        }
        if rows == 0 {
            return Err("CSV dosyasında site hesabı yok.".into());
        }
        self.items.extend(added);
        Ok(())
    }
}
#[test]
fn csv_is_explicit_atomic_and_errors_never_include_secrets() -> Result<()> {
    let mut book = Book::default();
    let dir = tempfile::tempdir().map_err(super::err)?;
    let file = dir.path().join("fixture.csv");
    let valid = "url,username,password\nhttps://example.invalid/,ü,\"one,two\"\n";
    fs::write(&file, format!("{valid}file:///invalid,name,private123\n")).map_err(super::err)?;
    let error = book
        .include_browser_csv(&file)
        .err()
        .ok_or("accepted invalid URL")?;
    assert!(!error.contains("private123") && book.items.is_empty());
    fs::write(&file, valid).map_err(super::err)?;
    for _ in 0..2 {
        book.include_browser_csv(&file)?;
    }
    assert_eq!(book.backup_counts(), (1, 1));
    assert_eq!(book.items[0].password, "one,two");
    Ok(())
}
