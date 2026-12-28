use super::{Batch, Book, Center, DANGER, Database, ScrollArea, Ui, block, save_button};
use crate::remote::jobs::{Result, backups::files, runner, ui::pick_folder};
use crate::ui_style::controls::Controls as _;
use std::{collections::BTreeSet, path::Path, sync::mpsc};

pub(super) struct Form {
    index: Option<usize>,
    batch: Batch,
    selected: BTreeSet<String>,
    names: Vec<String>,
    filter: String,
    pending: Option<mpsc::Receiver<Result<Vec<String>>>>,
    fetch: bool,
    hint: String,
    error: String,
}
impl Form {
    pub(super) fn open(index: Option<usize>, batch: Batch) -> Self {
        let names = batch
            .databases
            .iter()
            .map(|d| d.name.clone())
            .collect::<Vec<_>>();
        Self {
            index,
            batch,
            selected: names.iter().cloned().collect(),
            names,
            filter: String::new(),
            pending: None,
            fetch: true,
            hint: String::new(),
            error: String::new(),
        }
    }
    fn lookup(&mut self, ui: &Ui, book: &Book) {
        if self.fetch && !self.batch.source.is_empty() {
            self.fetch = false;
            self.hint.clear();
            let (tx, rx) = mpsc::channel();
            let book = book.clone();
            let ctx = ui.ctx().clone();
            let id = self.batch.source.clone();
            self.pending = Some(rx);
            if std::thread::Builder::new()
                .name("backup-database-list".into())
                .spawn(move || {
                    let _ = tx.send(book.list_for_task(&id));
                    ctx.request_repaint();
                })
                .is_err()
            {
                self.pending = None;
                self.hint = "Liste alınamadı.".into();
            }
        }
        if let Some(rx) = &self.pending {
            let result = match rx.try_recv() {
                Ok(r) => r,
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => Err("Bağlantı kesildi.".into()),
            };
            self.pending = None;
            match result {
                Ok(mut names) => {
                    names.retain(|name| files::allowed(name));
                    if names.is_empty() {
                        self.hint = "Bu hesapla erişilebilen kullanıcı veritabanı yok.".into();
                    }
                    for name in &self.selected {
                        if !names.contains(name) {
                            names.push(name.clone());
                            self.hint = "Kayıtlı seçimlerden bazıları sunucuda görünmüyor.".into();
                        }
                    }
                    names.sort();
                    self.names = names;
                }
                Err(e) => self.hint = e,
            }
        }
    }
    fn build(&self, book: &Book, previous: Option<&Batch>) -> Result<Batch> {
        let mut b = self.batch.clone();
        let servers = book.backup_servers(None);
        let Some((_, label)) = servers.iter().find(|(id, _)| id == &b.source) else {
            return Err("Kayıtlı kaynak sunucuyu seçin.".into());
        };
        if !b.target.is_empty()
            && !book
                .backup_servers(Some(&b.source))
                .iter()
                .any(|(id, _)| id == &b.target)
        {
            return Err("Yazılabilir bir hedef seçin veya yalnız dosyaya kaydedin.".into());
        }
        if b.name.trim().is_empty() {
            label
                .split(" · ")
                .next()
                .unwrap_or("Yedek")
                .clone_into(&mut b.name);
        }
        self.batch.folder.trim().clone_into(&mut b.folder);
        if let Some(old) = previous {
            b.last.clone_from(&old.last);
        }
        b.databases = self
            .selected
            .iter()
            .map(|name| {
                if let Some(prev) = previous
                    .filter(|p| p.source == b.source && p.folder == b.folder)
                    .and_then(|p| p.databases.iter().find(|db| &db.name == name))
                {
                    return prev.clone();
                }
                Database {
                    name: name.clone(),
                    ..Database::default()
                }
            })
            .collect();
        b.validate()?;
        runner::safe_dir(Path::new(&b.folder))?;
        Ok(b)
    }
    fn draw(&mut self, ui: &mut Ui, book: &Book) -> bool {
        let mut add = false;
        block(ui, |ui| {
            let servers = book.backup_servers(None);
            ui.horizontal_wrapped(|ui| {
                ui.strong("1   Kaynak sunucu");
                let old = self.batch.source.clone();
                select_server(
                    ui,
                    "backup_source",
                    &mut self.batch.source,
                    &servers,
                    "Sunucu seçin",
                    false,
                );
                if self.batch.source != old {
                    self.selected.clear();
                    self.names.clear();
                    self.filter.clear();
                    self.batch.target.clear();
                    self.fetch = true;
                }
                if ui
                    .add_enabled(
                        self.pending.is_none() && !self.batch.source.is_empty(),
                        egui::Button::new("Yenile"),
                    )
                    .clicked()
                {
                    self.fetch = true;
                }
                add = ui.button("Bağlantı ekle").clicked();
            });
            if servers.is_empty() {
                ui.weak("Doğrudan MySQL veya MariaDB bağlantısı ekleyin. Zamanlanmış görevler kayıtlı hesapla çalışır.");
            }
            self.lookup(ui, book);
            if self.pending.is_some() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Veritabanları alınıyor…");
                });
            }
            if !self.hint.is_empty() {
                ui.colored_label(DANGER, &self.hint);
            }
            if !self.names.is_empty() {
                let filter = self.filter.trim().to_lowercase();
                let names = self
                    .names
                    .iter()
                    .filter(|n| n.to_lowercase().contains(&filter))
                    .collect::<Vec<_>>();
                ui.horizontal_wrapped(|ui| {
                    ui.strong(format!("{} seçili", self.selected.len()));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.filter)
                            .hint_text("Veritabanı ara")
                            .desired_width(138.),
                    );
                    if ui.button("Görünenleri seç").clicked() {
                        self.selected.extend(names.iter().copied().cloned());
                    }
                    if ui.button("Temizle").clicked() {
                        self.selected.clear();
                    }
                });
                let columns = (ui.available_width() / 234.).floor().clamp(1., 4.) as usize;
                ScrollArea::vertical()
                    .id_salt("schema_multi")
                    .max_height(174.)
                    .show(ui, |ui| {
                        for row in names.chunks(columns) {
                            ui.columns(columns, |uis| {
                                for (col, name) in uis.iter_mut().zip(row) {
                                    let mut value = self.selected.contains(*name);
                                    if col.check(&mut value, name.as_str()).changed() {
                                        if value {
                                            self.selected.insert((*name).clone());
                                        } else {
                                            self.selected.remove(*name);
                                        }
                                    }
                                }
                            });
                        }
                    });
            }
        });
        let b = &mut self.batch;
        block(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.strong("2   Kayıt klasörü");
                ui.add(
                    egui::TextEdit::singleline(&mut b.folder)
                        .hint_text(r"D:\Yedekler")
                        .desired_width((ui.available_width() - 248.).clamp(156., 455.)),
                );
                if ui.button("Klasör seç").clicked()
                    && let Some(dir) = pick_folder(&b.folder)
                {
                    b.folder = dir.display().to_string();
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.check(&mut b.zip, "ZIP olarak kaydet");
                ui.label("Veritabanı başına son");
                ui.add(egui::DragValue::new(&mut b.keep).range(1..=999));
                ui.label("dosyayı sakla");
            });
            let db = self.selected.first().map_or("veritabani", String::as_str);
            let ext = if b.zip { "zip" } else { "sql" };
            ui.weak(format!(
                r"{db}\{}-{db}.{ext}   ·   Sınır aşılırsa en eski görev yedeği silinir.",
                crate::remote::jobs::day(crate::edit_ops::now_local())
            ));
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                ui.strong("Sunucuya kopyala");
                select_server(
                    ui,
                    "backup_destination",
                    &mut b.target,
                    &book.backup_servers(Some(&b.source)),
                    "Yalnız dosyaya kaydet",
                    true,
                );
            });
            if b.target.is_empty() {
                ui.weak("İsteğe bağlı olarak farklı bir yazılabilir yerel veya uzak sunucu seçebilirsiniz.");
            } else {
                ui.label("Her çalışmada hedefte yeni bir np_… şeması oluşturulur. Mevcut şemalar korunur. Saklama sınırı yalnızca dosyalar için geçerlidir.");
            }
        });
        block(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.strong("3   Zamanlama");
                b.repeat
                    .controls(ui, &mut b.enabled, &mut b.hour, &mut b.minute);
            });
            if b.enabled {
                ui.weak(
                    "Windows yerel saati · Program açıkken veya sistem tepsisindeyken çalışır.",
                );
            }
            ui.horizontal_wrapped(|ui| {
                ui.label("Görev adı");
                ui.add(
                    egui::TextEdit::singleline(&mut b.name)
                        .hint_text("Boşsa sunucu adı kullanılır")
                        .desired_width(270.)
                        .char_limit(72),
                );
            });
        });
        add
    }
}

fn select_server(
    ui: &mut Ui,
    id: &str,
    selected: &mut String,
    servers: &[(String, String)],
    empty: &str,
    optional: bool,
) {
    let label = servers.iter().find(|(key, _)| key == selected).map_or(
        if selected.is_empty() {
            empty
        } else {
            "Bağlantı bulunamadı"
        },
        |(_, s)| s.as_str(),
    );
    crate::ui_style::controls::Choice::from_id_salt(id)
        .selected_text(label)
        .width((ui.available_width() - 162.).clamp(155., 345.))
        .truncate()
        .show_ui(ui, |ui| {
            ui.set_max_width(460.);
            if optional {
                ui.selectable_value(selected, String::new(), empty);
            }
            for (key, title) in servers {
                ui.selectable_value(selected, key.clone(), title);
            }
        });
}

impl Center {
    pub(super) fn backup_form(&mut self, ui: &mut Ui, book: &Book) {
        let Some(mut form) = self.dashboard.form.take() else {
            return;
        };
        let mut close = false;
        let ready = self.worker.is_none() && ui.is_enabled();
        let mut save =
            ready && ui.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::S));
        ui.horizontal_wrapped(|ui| {
            ui.heading(if form.index.is_some() {
                "Yedeği düzenle"
            } else {
                "Yeni veritabanı yedeği"
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                save |= save_button(ui, ready);
                close = ui.button("Vazgeç").clicked();
            });
        });
        if !form.error.is_empty() {
            ui.colored_label(DANGER, &form.error);
        }
        ScrollArea::vertical()
            .id_salt("backup_edit")
            .show(ui, |ui| {
                if form.draw(ui, book) {
                    self.editor.add_server = Some((String::new(), String::new()));
                }
            });
        if save {
            match form.build(book, form.index.and_then(|i| self.plan.batches.get(i))) {
                Ok(batch) => {
                    let mut plan = self.plan.clone();
                    if let Some(i) = form.index {
                        plan.batches[i] = batch;
                    } else {
                        plan.batches.push(batch);
                    }
                    if self.store(plan) {
                        self.dashboard.failed = false;
                        self.dashboard.filter.clear();
                        close = true;
                    } else {
                        form.error.clone_from(&self.message);
                    }
                }
                Err(e) => form.error = e,
            }
        }
        if !close {
            self.dashboard.form = Some(form);
        }
    }
}

#[test]
fn editing_selection_preserves_matching_results() -> Result<()> {
    let book: Book = serde_json::from_str(
        r#"{"entries":[{"id":"a","name":"Site","host":"localhost","user":"test","port":3306}]}"#,
    )
    .map_err(crate::remote::err)?;
    let dir = tempfile::tempdir().map_err(crate::remote::err)?;
    let batch = Batch {
        source: "a".into(),
        folder: dir.path().display().to_string(),
        databases: vec![Database {
            name: "site".into(),
            saved: "2026-12-27 12:00".into(),
            ..Database::default()
        }],
        ..Batch::default()
    };
    let mut form = Form::open(Some(0), batch.clone());
    form.selected.insert("test".into());
    let saved = form.build(&book, Some(&batch))?;
    assert_eq!(saved.count(), 2);
    assert_eq!(saved.databases[0].saved, batch.databases[0].saved);
    assert!(saved.databases[1].saved.is_empty());
    form.batch.target = "a".into();
    assert!(form.build(&book, Some(&batch)).is_err());
    form.batch.target.clear();
    form.selected.clear();
    assert!(form.build(&book, Some(&batch)).is_err());
    Ok(())
}
