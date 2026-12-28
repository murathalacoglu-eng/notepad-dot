mod files;
mod panel;
use super::{
    Center, DateTime, Event, FILE, Log, Outcome, Result, lock, now_local, root, schedule::Repeat,
    stamp, vault,
};
use crate::remote::database::Book;
pub(super) use panel::Dashboard;
use serde::{Deserialize, Serialize};
use std::sync::atomic::Ordering;

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Batch {
    name: String,
    source: String,
    folder: String,
    target: String,
    zip: bool,
    keep: usize,
    pub(super) databases: Vec<Database>,
    pub(super) enabled: bool,
    repeat: Repeat,
    hour: u32,
    minute: u32,
    last: String,
}

#[derive(Default, Clone, Serialize, Deserialize)]
pub(super) struct Database {
    name: String,
    last: Option<Log>,
    saved: String,
    files: Vec<files::Artifact>,
}
impl Database {
    fn failed(&self) -> bool {
        self.last.as_ref().is_some_and(|l| !l.success)
    }
}
impl Default for Batch {
    fn default() -> Self {
        Self {
            name: String::new(),
            source: String::new(),
            folder: String::new(),
            target: String::new(),
            zip: true,
            keep: 7,
            databases: Vec::new(),
            enabled: false,
            repeat: Repeat::Daily,
            hour: 12,
            minute: 0,
            last: String::new(),
        }
    }
}
impl Batch {
    pub(super) fn has_errors(&self) -> bool {
        self.databases.iter().any(Database::failed)
    }
    pub(super) const fn count(&self) -> usize {
        self.databases.len()
    }
    // Rotation must never delete existing files on the destination PC.
    pub(super) fn forget_local_files(&mut self) {
        for db in &mut self.databases {
            db.files.clear();
        }
    }
    pub(super) fn validate(&self) -> Result<()> {
        if self.source.is_empty() || self.source == self.target {
            return Err("Kaynak sunucuyu seçin. Kopya hedefi farklı bir bağlantı olmalı.".into());
        }
        if self.databases.is_empty() || self.count() > 1000 {
            return Err("1 ile 1000 arasında veritabanı seçin.".into());
        }
        if self.folder.trim().is_empty() {
            return Err("Yedeklerin kaydedileceği klasörü seçin.".into());
        }
        if self.hour > 23
            || self.minute > 59
            || !(1..=999).contains(&self.keep)
            || matches!(self.repeat,Repeat::Weekly(n) if n>6)
        {
            return Err("Saat veya saklama sayısı geçersiz.".into());
        }
        let mut seen = std::collections::HashSet::new();
        for db in &self.databases {
            if !files::allowed(&db.name) || !seen.insert(db.name.to_lowercase()) {
                return Err(format!(
                    "Veritabanı adı geçersiz veya yineleniyor · {}",
                    db.name
                ));
            }
        }
        Ok(())
    }
    pub(super) fn due(&self, now: DateTime) -> bool {
        self.enabled && self.repeat.due(self.hour, self.minute, &self.last, now)
    }
}
impl Center {
    pub(super) fn run_batch(
        &mut self,
        ctx: &egui::Context,
        index: usize,
        only: Option<usize>,
        now: DateTime,
    ) {
        if self.worker.is_some() {
            return;
        }
        let mut plan = self.plan.clone();
        let Some(batch) = plan.batches.get_mut(index) else {
            return;
        };
        if only.is_none() && batch.due(now) {
            batch.last = batch.repeat.slot(now);
        }
        self.plan.batches[index].last.clone_from(&batch.last);
        let count = batch.count();
        self.start(ctx, move |stop, report| {
            let dir = root()?;
            let _guard = lock(&dir)?;
            let file = dir.join(FILE);
            plan.save(&file)?;
            let book =
                vault::load_store(&super::super::vault_path()?).map(|(_, store)| store.databases);
            let mut success = 0;
            let mut failed = 0;
            for i in 0..count {
                if only.is_some_and(|n| n != i) {
                    continue;
                }
                if stop.load(Ordering::Acquire) {
                    break;
                }
                let batch = &mut plan.batches[index];
                let name = batch.databases[i].name.clone();
                report(Event::Backing(
                    index,
                    i,
                    format!("{} / {count} · {name} yedekleniyor…", i + 1),
                ));
                let result = book
                    .as_ref()
                    .map_err(Clone::clone)
                    .and_then(|book| batch.backup(i, book, stop));
                let ok = result.is_ok();
                if ok {
                    success += 1;
                } else {
                    failed += 1;
                }
                let log = Log {
                    name: format!("{} · {name}", batch.name),
                    stamp: stamp(now_local()),
                    success: ok,
                    detail: result.unwrap_or_else(|e| e),
                };
                batch.databases[i].last = Some(log.clone());
                plan.record(None, log);
                plan.save(&file)?;
                report(Event::Saved(
                    index,
                    i,
                    Box::new(plan.batches[index].databases[i].clone()),
                ));
            }
            let state = if stop.load(Ordering::Acquire) {
                "Durduruldu"
            } else {
                "Tamamlandı"
            };
            Ok(Outcome::Run(
                Box::new(plan),
                format!("{state} · {success} başarılı · {failed} hata"),
            ))
        });
    }
}

#[cfg(test)]
pub(in crate::remote) fn exercise_backup(
    book: &Book,
    source: &str,
    folder: &std::path::Path,
) -> Result<()> {
    let stop = std::sync::atomic::AtomicBool::new(false);
    let mut batch = Batch {
        name: "test".into(),
        source: source.into(),
        target: "local".into(),
        folder: folder.display().to_string(),
        keep: 1,
        databases: vec![
            Database {
                name: "example".into(),
                ..Database::default()
            },
            Database {
                name: "missing".into(),
                ..Database::default()
            },
        ],
        ..Batch::default()
    };
    batch.validate()?;
    assert!(batch.backup(1, book, &stop).is_err());
    assert!(batch.backup(0, book, &stop)?.contains("np_example_"));
    assert!(!batch.databases[0].saved.is_empty());
    let first = folder
        .join("example")
        .join(&batch.databases[0].files[0].file);
    assert!(first.is_file());
    batch.target.clear();
    batch.backup(0, book, &stop)?;
    assert!(!first.exists());
    "missing_target".clone_into(&mut batch.target);
    let failure = batch.backup(0, book, &stop);
    assert!(matches!(failure,Err(e) if e.contains("Kopyalama hatası")));
    assert!(
        folder
            .join("example")
            .join(&batch.databases[0].files[0].file)
            .is_file()
    );
    let mut plan = super::Plan::default();
    plan.batches.push(batch);
    plan.save(&folder.join("plan.bin"))?;
    let loaded = super::Plan::load(&folder.join("plan.bin"))?;
    assert_eq!(loaded.batches[0].databases[0].files.len(), 1);
    Ok(())
}
