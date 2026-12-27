mod manager;
use super::{Event, Item, Kind, Result, Run, Sheet, cmd, runner, script};
use crate::remote::database::{Book, DUMP_OPTIONS};
pub(super) use manager::Manager;
use serde::{Deserialize, Serialize};
use std::sync::atomic::AtomicBool;

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(super) struct Definition {
    pub name: String,
    pub params: String,
    pub body: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Library(pub Vec<Definition>);

pub(super) fn key(name: &str) -> String {
    match name.trim().to_uppercase().as_str() {
        "GİT" => "GIT".into(),
        "CALISTIR" => "ÇALIŞTIR".into(),
        name => name.into(),
    }
}
impl Item {
    pub(super) fn verb(&self) -> &str {
        if self.template.is_empty() {
            match self.kind {
                Kind::Database => "YEDEKLE",
                Kind::Git => "GIT",
                Kind::Command => "ÇALIŞTIR",
                Kind::Custom => "",
            }
        } else {
            &self.template
        }
    }
}
fn builtin(name: &str) -> Option<Kind> {
    match name {
        "GIT" => Some(Kind::Git),
        "YEDEKLE" => Some(Kind::Database),
        "ÇALIŞTIR" => Some(Kind::Command),
        _ => None,
    }
}
const fn params(kind: Kind) -> &'static str {
    match kind {
        Kind::Git => "depo dal klasör arşiv",
        Kind::Database => "sunucu veritabanı klasör hedef",
        Kind::Command => "dosya",
        Kind::Custom => "",
    }
}
impl Default for Library {
    fn default() -> Self {
        Self(
            [
                ("YEDEKLE", format!("@YEDEKLE {}", DUMP_OPTIONS.join(" "))),
                ("GIT", "@GIT --single-branch".into()),
                ("ÇALIŞTIR", "@ÇALIŞTIR".into()),
            ]
            .into_iter()
            .map(|(name, body)| Definition {
                name: name.into(),
                params: params(builtin(name).unwrap_or(Kind::Custom)).into(),
                body,
            })
            .collect(),
        )
    }
}
fn identifier(s: &str) -> bool {
    s.starts_with(char::is_alphabetic)
        && s.chars().count() <= 32
        && s.chars().all(|c| c.is_alphanumeric() || c == '_')
}
fn cmd_block(body: &str) -> bool {
    body.lines()
        .any(|s| !s.trim().is_empty() && !s.trim_start().starts_with('#'))
}
struct Steps<'a> {
    before: &'a str,
    native: Option<(Kind, Vec<&'a str>)>,
    after: &'a str,
}
impl Definition {
    fn steps(&self) -> Result<Steps<'_>> {
        let mut steps = Steps {
            before: &self.body,
            native: None,
            after: "",
        };
        let mut offset = 0;
        for line in self.body.split_inclusive('\n') {
            let start = offset;
            offset += line.len();
            let mut fields = line.split_whitespace();
            let Some(tag) = fields.next().and_then(|s| s.strip_prefix('@')) else {
                continue;
            };
            let Some(kind) = builtin(&key(tag)) else {
                continue;
            };
            if steps.native.is_some() || builtin(&self.name).is_some_and(|k| k != kind) {
                return Err("Bir komutta yalnızca bir uyumlu hazır işlem kullanılabilir.".into());
            }
            let flags = fields.collect::<Vec<_>>();
            for flag in &flags {
                let allowed = match kind {
                    Kind::Git => matches!(
                        *flag,
                        "--single-branch" | "--no-tags" | "--quiet" | "--depth=1"
                    ),
                    Kind::Database => {
                        DUMP_OPTIONS.contains(flag)
                            || matches!(
                                *flag,
                                "--no-data"
                                    | "--skip-comments"
                                    | "--skip-triggers"
                                    | "--complete-insert"
                                    | "--add-drop-table"
                            )
                    }
                    _ => false,
                };
                if !allowed {
                    return Err(format!("Desteklenmeyen seçenek · {flag}"));
                }
            }
            steps = Steps {
                before: &self.body[..start],
                native: Some((kind, flags)),
                after: &self.body[offset..],
            };
        }
        Ok(steps)
    }
    pub fn kind(&self) -> Kind {
        builtin(&self.name)
            .or_else(|| self.steps().ok()?.native.map(|n| n.0))
            .unwrap_or(Kind::Custom)
    }
    fn validate(&self) -> Result<()> {
        if !identifier(&self.name) || key(&self.name) != self.name {
            return Err("Komut adı harfle başlamalı. Harf, sayı ve alt çizgi kullanın.".into());
        }
        if !cmd_block(&self.body) || self.body.len() > 65_536 || self.body.contains('\0') {
            return Err("En az bir çalıştırılabilir satır yazın. Üst sınır 64 KB.".into());
        }
        let mut keys = Vec::new();
        for p in self.params.split_whitespace() {
            if !identifier(p) || keys.contains(&p) || keys.len() >= 12 {
                return Err(
                    "En fazla 12 farklı parametre yazın. Aralarında boşluk bırakın.".into(),
                );
            }
            keys.push(p);
        }
        self.steps()?;
        let kind = self.kind();
        if kind != Kind::Custom && self.params != params(kind) {
            return Err(format!("Bu işlemin parametreleri · {}", params(kind)));
        }
        self.expand(&self.body, &vec![String::new(); keys.len()])?;
        Ok(())
    }
    fn expand(&self, mut text: &str, values: &[String]) -> Result<String> {
        let mut result = String::new();
        while let Some((before, tail)) = text.split_once('{') {
            result.push_str(before);
            if let Some((word, rest)) = tail.split_once('}')
                && identifier(word)
            {
                let index = self
                    .params
                    .split_whitespace()
                    .position(|p| p == word)
                    .ok_or_else(|| format!("Bilinmeyen parametre · {{{word}}}"))?;
                let value = values.get(index).map_or("", String::as_str);
                if value.contains([
                    '"', '%', '!', '^', '&', '|', '<', '>', '(', ')', '\n', '\r', '\0', '\x1a',
                ]) {
                    return Err(format!(
                        "{word} alanında CMD özel karakterleri kullanılamaz."
                    ));
                }
                result.push_str(value);
                text = rest;
            } else {
                result.push('{');
                text = tail;
            }
        }
        result.push_str(text);
        Ok(result)
    }
    pub fn check_values(&self, values: &[String]) -> Result<()> {
        let max = self.params.split_whitespace().count();
        let min = if matches!(self.kind(), Kind::Git | Kind::Database) {
            3
        } else {
            max
        };
        if !(min..=max).contains(&values.len())
            || values.iter().take(min).any(|s| s.trim().is_empty())
        {
            return Err(format!("Beklenen kullanım · {} {}", self.name, self.params));
        }
        self.expand(&self.body, values)?;
        Ok(())
    }
}
impl Library {
    pub fn get(&self, name: &str) -> Option<&Definition> {
        let name = key(name);
        self.0.iter().find(|d| d.name == name)
    }
    pub fn validate(&self) -> Result<()> {
        if self.0.len() > 100
            || ["GIT", "YEDEKLE", "ÇALIŞTIR"]
                .iter()
                .any(|name| self.get(name).is_none())
        {
            return Err("Komut listesi geçersiz veya 100 komut sınırı aşıldı.".into());
        }
        for (i, d) in self.0.iter().enumerate() {
            if self.0[..i].iter().any(|old| old.name == d.name) {
                return Err("Bu komut adı zaten kullanılıyor.".into());
            }
            d.validate()?;
        }
        Ok(())
    }
    pub fn execute(
        &self,
        item: &Item,
        book: &Book,
        stamp: &str,
        stop: &AtomicBool,
        report: &dyn Fn(Event),
    ) -> Result<String> {
        let d = self.get(item.verb()).ok_or("Komut tanımı bulunamadı.")?;
        let steps = d.steps()?;
        let mut bound;
        let item =
            if item.kind == Kind::Database && item.source.is_empty() && steps.native.is_some() {
                let address = item
                    .values
                    .first()
                    .cloned()
                    .unwrap_or_else(|| format!("{}:{}", item.source_host, item.source_port));
                let id = book.task_source(&address, &item.database)?;
                bound = item.clone();
                bound.source = id;
                &bound
            } else {
                item
            };
        if d.kind() != item.kind {
            return Err("Görev türü değişti. Satırı yeniden düzenleyin.".into());
        }
        let values = if item.values.is_empty() && item.kind != Kind::Custom {
            script::words(&script::render(item, book))?
                .into_iter()
                .skip(1)
                .collect()
        } else {
            item.values.clone()
        };
        let before = d.expand(steps.before, &values)?;
        let after = d.expand(steps.after, &values)?;
        let run = |text: String| {
            let file = Sheet {
                text,
                ..Sheet::console(d.name.clone())
            };
            cmd::execute(&file, Run::All, stop, report)
        };
        let Some((_, flags)) = steps.native else {
            return run(before);
        };
        if cmd_block(&before) {
            run(before)?;
        }
        let detail = runner::execute(item, book, stamp, stop, &flags, report)?;
        if cmd_block(&after) {
            run(after).map_err(|e| format!("{detail} · Son komut başarısız · {e}"))?;
        }
        Ok(detail)
    }
}
