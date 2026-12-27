use super::{Item, Kind, Plan, Result, Sheet, runner};
use crate::remote::database::Book;
use std::path::Path;

pub(super) fn join(words: &[String]) -> String {
    join_with(words, "  ")
}
pub(super) fn join_with(words: &[String], separator: &str) -> String {
    words
        .iter()
        .map(|word| {
            if word.is_empty() || word.contains(char::is_whitespace) || word.contains('"') {
                format!("\"{}\"", word.replace('"', "\"\""))
            } else {
                word.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(separator)
}

pub(super) fn words(line: &str) -> Result<Vec<String>> {
    let mut out = Vec::new();
    let mut chars = line.trim().chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_whitespace() {
            continue;
        }
        let mut word = String::new();
        if c == '"' {
            loop {
                match chars.next() {
                    Some('"') if chars.next_if_eq(&'"').is_some() => word.push('"'),
                    Some('"') => break,
                    Some(ch) => word.push(ch),
                    None => return Err("Kapanış tırnağı eksik.".into()),
                }
            }
            if chars.peek().is_some_and(|c| !c.is_whitespace()) {
                return Err("Tırnaktan sonra boşluk bırakın.".into());
            }
        } else {
            word.push(c);
            while let Some(ch) = chars.next_if(|ch| !ch.is_whitespace()) {
                word.push(ch);
            }
        }
        if out.len() >= 13 {
            return Err("Satırda fazla alan var.".into());
        }
        out.push(word);
    }
    Ok(out)
}

fn profile(book: &Book, id: &str, fallback: String) -> String {
    book.choices(false)
        .into_iter()
        .find(|(key, _)| key == id)
        .map_or(fallback, |(_, name)| name)
}
pub(super) fn render(item: &Item, book: &Book) -> String {
    let mut fields = match item.kind {
        Kind::Custom => std::iter::once(item.template.clone())
            .chain(item.values.iter().cloned())
            .collect(),
        Kind::Git => vec![
            "GIT".into(),
            item.repo.clone(),
            item.branch.clone(),
            item.path.clone(),
        ],
        Kind::Command => vec!["ÇALIŞTIR".into(), item.path.clone()],
        Kind::Database => {
            let address = format!("{}:{}", item.source_host, item.source_port);
            let source = if item.source.is_empty() {
                book.matching(&item.source_host, item.source_port)
                    .unwrap_or_default()
            } else {
                item.source.clone()
            };
            let mut fields = vec![
                "YEDEKLE".into(),
                profile(book, &source, address),
                item.database.clone(),
                item.path.clone(),
            ];
            if !item.target.is_empty() {
                fields.push(profile(book, &item.target, item.target.clone()));
            }
            fields
        }
    };
    if item.kind == Kind::Git && item.archive {
        fields.push("ARŞİV".into());
    }
    item.verb().clone_into(&mut fields[0]);
    join(&fields)
}

impl Plan {
    pub(super) fn prepare(&mut self, book: &Book) {
        if self.first.cmd
            || !self.first.text.is_empty()
            || self.items.is_empty()
            || !self.extra.is_empty()
        {
            return;
        }
        let mut lines = Vec::new();
        let mut group = None;
        for item in &mut self.items {
            if group != Some(item.kind) {
                group = Some(item.kind);
                lines.push(
                    match item.kind {
                        Kind::Database => "# VERİTABANI YEDEKLERİ",
                        Kind::Git => "# GITHUB PROJELERİ",
                        Kind::Command | Kind::Custom => "# DİĞER İŞLEMLER",
                    }
                    .to_owned(),
                );
            }
            item.row = lines.len();
            let prefix = if item.enabled { "" } else { "# " };
            lines.push(format!("{prefix}{}", render(item, book)));
        }
        self.first.text = lines.join("\n");
    }
    pub(super) fn compile(&self, files: &[Sheet], book: &Book) -> Result<Self> {
        let mut next = Self {
            retired_daily: self.retired_daily.clone(),
            git: self.git.clone(),
            batches: self.batches.clone(),
            commands: self.commands.clone(),
            first: files.first().ok_or("Görev sekmesi gerekli.")?.clone(),
            extra: files[1..].to_vec(),
            history: self.history.clone(),
            items: vec![],
        };
        let old = self.sheets().collect::<Vec<_>>();
        for (index, file) in files.iter().enumerate() {
            let mut previous = std::collections::HashMap::<&str, Vec<&Item>>::new();
            if let Some(before) = old.get(index) {
                std::iter::once(&mut next.first)
                    .chain(&mut next.extra)
                    .nth(index)
                    .ok_or("Sekme bulunamadı.")?
                    .last
                    .clone_from(&before.last);
                let rows = before.text.split('\n').collect::<Vec<_>>();
                for item in self.items.iter().rev().filter(|j| j.sheet == index) {
                    if let Some(line) = rows.get(item.row) {
                        previous.entry(body(line)).or_default().push(item);
                    }
                }
            }
            if file.name.trim().is_empty() {
                return Err(format!("{}. sekmeye bir ad verin.", index + 1));
            }
            if file.cmd {
                if file.enabled {
                    file.check_folder()
                        .map_err(|e| format!("{} · {e}", file.name))?;
                }
                continue;
            }
            for (row, line) in file.text.split('\n').enumerate() {
                let enabled = !line.trim_start().starts_with('#');
                let text = body(line);
                if text.is_empty() {
                    continue;
                }
                let prior = previous.get_mut(text).and_then(Vec::pop);
                let parsed = if let Some(job) = prior.filter(|job| {
                    !enabled
                        || (job.enabled && !(job.kind == Kind::Database && job.source.is_empty()))
                }) {
                    Ok(job.clone())
                } else {
                    parse(text, book, enabled, &self.commands)
                };
                let mut item = match parsed {
                    Ok(i) => i,
                    Err(_) if !enabled => continue,
                    Err(e) => return Err(format!("{} · {}. satır · {e}", file.name, row + 1)),
                };
                item.sheet = index;
                item.row = row;
                item.enabled = enabled;
                next.items.push(item);
            }
        }
        next.validate()?;
        Ok(next)
    }
}

pub(super) fn body(line: &str) -> &str {
    let line = line.trim();
    line.strip_prefix('#').unwrap_or(line).trim_start()
}
pub(super) fn resolve(book: &Book, name: &str, local: bool) -> Result<String> {
    let choices = book.choices(local);
    let mut found = choices.iter().filter(|(_, label)| label == name);
    if let Some((id, _)) = found.next()
        && found.next().is_none()
    {
        return Ok(id.clone());
    }
    Err("Yerel kopya menüsünden yazılabilir bir bağlantı seçin.".into())
}
fn parse(
    line: &str,
    book: &Book,
    enabled: bool,
    commands: &super::commands::Library,
) -> Result<Item> {
    let fields = words(line)?;
    let mut item = Item::default();
    let Some((verb, args)) = fields.split_first() else {
        return Err("Boş satır.".into());
    };
    let d = commands
        .get(verb)
        .ok_or("Komut bulunamadı. Komutları yönet bölümünden ekleyin.")?;
    if enabled || d.kind() == Kind::Custom {
        d.check_values(args)?;
    }
    item.template.clone_from(&d.name);
    item.values = args.to_vec();
    match d.kind() {
        Kind::Git => {
            let [repo, branch, folder, ..] = args else {
                return Err("GIT  hesap/depo  dal  klasör".into());
            };
            if enabled && !runner::git_valid(repo, branch) {
                return Err("Depoyu hesap/depo biçiminde ve geçerli bir dal ile yazın.".into());
            }
            item.kind = Kind::Git;
            if let Some(flag) = args.get(3) {
                if flag != "ARŞİV" {
                    return Err("Son alanı boş bırakın veya ARŞİV yazın.".into());
                }
                item.archive = true;
            }
            item.name.clone_from(repo);
            item.repo.clone_from(repo);
            item.branch.clone_from(branch);
            item.path.clone_from(folder);
        }
        Kind::Database => {
            let [source, db, folder, ..] = args else {
                return Err("YEDEKLE  sunucu  veritabanı  klasör".into());
            };
            if let Ok(id) = book.task_source(source, db) {
                item.source = id;
            } else {
                let (host, port) = Book::task_address(source)?;
                host.clone_into(&mut item.source_host);
                item.source_port = port;
            }
            if let Some(target) = args.get(3) {
                item.target = resolve(book, target, true)?;
                if item.source == item.target {
                    return Err("Yerel kopya için farklı bir sunucu seçin.".into());
                }
            }
            item.database.clone_from(db);
            item.name.clone_from(db);
            item.path.clone_from(folder);
        }
        Kind::Command => {
            let [path] = args else {
                return Err("ÇALIŞTIR  dosya yolu (boşluk varsa tırnak kullanın)".into());
            };
            let p = Path::new(path);
            item.kind = Kind::Command;
            item.name = p
                .file_name()
                .ok_or("Dosya seçin.")?
                .to_string_lossy()
                .into_owned();
            if enabled {
                runner::safe_dir(p.parent().ok_or("Dosya yolu eksik.")?)?;
                if !matches!(
                    p.extension()
                        .and_then(|e| e.to_str())
                        .unwrap_or_default()
                        .to_ascii_lowercase()
                        .as_str(),
                    "cmd" | "bat" | "ps1" | "exe"
                ) {
                    return Err("BAT, CMD, PS1 veya EXE seçin.".into());
                }
                item.hash = runner::fingerprint(p)?;
            }
            item.path.clone_from(path);
        }
        Kind::Custom => {
            item.kind = Kind::Custom;
            item.name.clone_from(&d.name);
        }
    }
    if enabled && matches!(item.kind, Kind::Git | Kind::Database) {
        runner::safe_dir(Path::new(&item.path))?;
    }
    Ok(item)
}
