use super::*;
use crate::ui_style::controls::Controls as _;
pub(super) struct Trust {
    certificate: String,
    connect: bool,
}
fn choose_ca(p: &mut Profile) -> bool {
    let Some(path) = rfd::FileDialog::new()
        .add_filter("CA", &["pem", "crt", "cer", "der"])
        .pick_file()
    else {
        return false;
    };
    p.ca = path.display().to_string();
    p.trusted_server.clear();
    true
}
pub(super) struct Check {
    worker: Worker,
    save: Option<Profile>,
}
pub enum Dialog {
    Add,
    Edit(Box<Profile>, bool),
    Group(String, String, bool),
    Remove(String),
    Design(Box<Design>),
}
impl Workspace {
    pub(in crate::remote) fn add_menu(&mut self) {
        self.dialog = Some(Dialog::Add);
        self.notice.clear();
    }
    pub(super) fn edit(&mut self, p: &Profile) {
        self.dialog = Some(Dialog::Edit(Box::new(self.credentials(p)), false));
        self.notice.clear();
    }
    pub(super) fn credentials(&self, p: &Profile) -> Profile {
        let mut p = p.clone();
        if !p.remember
            && let Some(secret) = self.secrets.get(&p.id)
        {
            p.password.clone_from(secret);
        }
        p
    }
    pub(super) fn choose(&self, ui: &mut Ui, sidebar: bool) -> Option<Dialog> {
        let mut p = Profile {
            tls: false,
            group: self.group.clone(),
            ..Profile::default()
        };
        let width = ui.available_width();
        let action = |ui: &mut Ui, label: &str, primary: bool| {
            let button = if primary {
                egui::Button::new(RichText::new(label).strong().color(Color32::WHITE))
                    .fill(crate::ui_style::fluent::BLUE)
            } else {
                egui::Button::new(RichText::new(label).strong())
            };
            ui.add(button.min_size(egui::vec2(width, 36.)).corner_radius(7.))
                .clicked()
        };
        ui.weak("MySQL  ·  MariaDB  ·  PostgreSQL");
        let connect = if sidebar {
            tr!("Connect to a server", "Sunucuya bağlan")
        } else {
            tr!("＋ New connection", "＋ Yeni bağlantı")
        };
        if action(ui, connect, true) {
            return Some(Dialog::Edit(Box::new(p), false));
        }
        ui.add_space(5.);
        ui.weak(tr!("Local file", "Yerel dosya"));
        for (new, label) in [
            (false, tr!("Open SQLite file", "SQLite dosyası aç")),
            (true, tr!("Create SQLite", "Yeni SQLite oluştur")),
        ] {
            if action(ui, label, false) {
                let picker = rfd::FileDialog::new()
                    .add_filter("SQLite", &["db", "sqlite", "sqlite3"])
                    .add_filter("*", &["*"]);
                if let Some(path) = if new {
                    picker.save_file()
                } else {
                    picker.pick_file()
                } {
                    p.engine = Engine::SQLite;
                    p.database = path.display().to_string();
                    p.charset = String::new();
                    return Some(Dialog::Edit(Box::new(p), new));
                }
            }
        }
        if sidebar {
            return None;
        }
        ui.separator();
        if ui.button(tr!("＋ New group", "＋ Yeni grup")).clicked() {
            return Some(Dialog::Group(
                String::new(),
                if self.group.is_empty() {
                    String::new()
                } else {
                    format!("{}/", self.group)
                },
                false,
            ));
        }
        None
    }
    fn group_form(
        &mut self,
        ui: &mut Ui,
        book: &mut Book,
        old: &str,
        s: &mut String,
        focus: bool,
    ) -> bool {
        ui.label(tr!("Group / Subgroup", "Grup / Alt grup"));
        let enter = crate::explorer_ui::label_input(ui, s, focus);
        let mut name = clean(s);
        let valid = !name.is_empty() && name != old && !under(&name, old);
        let save = strong(ui, tr!("Save", "Kaydet"), valid) || enter && valid;
        let remove = !old.is_empty()
            && ui
                .button(tr!(
                    "Remove group · move contents up",
                    "Grubu kaldır · içeriği üste taşı"
                ))
                .clicked();
        if remove {
            name = parent(old).into();
        }
        let apply = save || remove;
        if apply {
            if name.matches('/').count() > 32 {
                self.notice = invalid();
                return false;
            }
            if !old.is_empty() {
                let map = |g: &str| {
                    if under(g, old) {
                        clean(&format!("{}{}", name, &g[old.len()..]))
                    } else {
                        g.into()
                    }
                };
                book.groups = book
                    .groups
                    .iter()
                    .map(|g| map(g))
                    .filter(|g| !g.is_empty())
                    .collect();
                book.collapsed = book
                    .collapsed
                    .iter()
                    .map(|g| map(g))
                    .filter(|g| !g.is_empty())
                    .collect();
                for p in &mut book.entries {
                    p.group = map(&p.group);
                }
            }
            if !name.is_empty() {
                book.groups.insert(name.clone());
            }
            self.group = name;
            self.dirty = true;
        }
        apply
    }
    fn edit_form(
        &mut self,
        ui: &mut Ui,
        book: &mut Book,
        accounts: &[Account],
        p: &mut Profile,
        new: bool,
    ) -> Result<bool> {
        let max =
            (ui.available_height() - if self.trust.is_some() { 240. } else { 114. }).max(100.);
        egui::ScrollArea::vertical()
            .max_height(max.min(545.))
            .show(ui, |ui| {
                let before = p.clone();
                if !new {
                    ui.horizontal_wrapped(|ui| {
                        for e in Engine::ALL {
                            if ui
                                .selectable_value(&mut p.engine, e, format!("{e:?}"))
                                .changed()
                            {
                                p.port = e.port();
                                p.schema.clear();
                                p.database.clear();
                                p.charset.clear();
                                if e == Engine::SQLite {
                                    p.tls = false;
                                }
                            }
                        }
                    });
                }
                dialog::card(ui, |ui| {
                    egui::Grid::new("dbform")
                        .num_columns(2)
                        .min_col_width(92.)
                        .show(ui, |ui| {
                            field(ui, tr!("Display name", "Görünen ad"), &mut p.name);
                            ui.label(tr!("Group", "Grup"));
                            ui.horizontal(|ui| {
                                ui.add(
                                    TextEdit::singleline(&mut p.group)
                                        .desired_width(200.)
                                        .hint_text("A / B"),
                                );
                                ui.menu_button("▾", |ui| {
                                    for g in book.paths() {
                                        if ui.button(&g).clicked() {
                                            p.group = g;
                                            ui.close();
                                        }
                                    }
                                });
                            });
                            ui.end_row();
                            ui.label(tr!("Environment", "Ortam"));
                            ui.horizontal(|ui| {
                                for env in
                                    [Environment::Local, Environment::Test, Environment::Live]
                                {
                                    ui.selectable_value(&mut p.environment, env, env.title());
                                }
                            });
                            ui.end_row();
                            if p.engine == Engine::SQLite {
                                ui.label("SQLite");
                                ui.horizontal(|ui| {
                                    ui.add(
                                        TextEdit::singleline(&mut p.database).desired_width(255.),
                                    );
                                    if ui.button("…").clicked() {
                                        let picker = rfd::FileDialog::new();
                                        if let Some(path) = if new {
                                            picker.save_file()
                                        } else {
                                            picker.pick_file()
                                        } {
                                            p.database = path.display().to_string();
                                        }
                                    }
                                });
                                ui.end_row();
                                if new {
                                    ui.label(tr!("Encoding", "Kodlama"));
                                    ui.horizontal(|ui| {
                                        for (v, name) in [
                                            ("", "UTF-8"),
                                            ("UTF16le", "UTF-16 LE"),
                                            ("UTF16be", "UTF-16 BE"),
                                        ] {
                                            ui.selectable_value(
                                                &mut p.charset,
                                                v.to_string(),
                                                name,
                                            );
                                        }
                                    });
                                    ui.end_row();
                                }
                            } else {
                                ui.label(tr!("Server", "Sunucu"));
                                ui.horizontal(|ui| {
                                    ui.add(TextEdit::singleline(&mut p.host).desired_width(220.));
                                    ui.add(egui::DragValue::new(&mut p.port).range(1..=65535));
                                });
                                ui.end_row();
                                field(ui, tr!("Database", "Veritabanı"), &mut p.database);
                                field(ui, tr!("Username", "Kullanıcı"), &mut p.user);
                                if !p.same_host(&before) {
                                    p.password.zeroize();
                                }
                                ui.label(tr!("Password", "Parola"));
                                ui.add(
                                    TextEdit::singleline(&mut p.password)
                                        .password(true)
                                        .desired_width(f32::INFINITY),
                                );
                                ui.end_row();
                                ui.label("");
                                ui.check(
                                    &mut p.remember,
                                    tr!("Remember password", "Parolayı hatırla"),
                                );
                                ui.end_row();
                            }
                        });
                    ui.horizontal_wrapped(|ui| {
                        ui.check(&mut p.readonly, tr!("Read only", "Salt okunur"));
                        ui.check(&mut p.favorite, tr!("★ Favorite", "★ Favori"));
                    });
                });
                ui.collapsing(tr!("Advanced settings", "Gelişmiş ayarlar"), |ui| {
                    egui::Grid::new("dbadvanced").show(ui, |ui| {
                        if p.engine != Engine::SQLite {
                            ui.label("TLS");
                            ui.check(&mut p.tls, tr!("Verify server", "Sunucuyu doğrula"));
                            ui.end_row();
                            if p.tls {
                                ui.label("CA");
                                ui.horizontal(|ui| {
                                    if p.trusted_server.is_empty() {
                                        ui.add(
                                            TextEdit::singleline(&mut p.ca)
                                                .desired_width(200.)
                                                .hint_text("PEM / CRT / CER"),
                                        );
                                        if ui.button("…").clicked() {
                                            choose_ca(p);
                                        }
                                    } else {
                                        ui.label(tr!("Trusted certificate", "Güvenilen sertifika"))
                                            .on_hover_text(certificate::fingerprint(
                                                &p.trusted_server,
                                            ));
                                        if ui.button(tr!("Forget", "Unut")).clicked() {
                                            p.trusted_server.clear();
                                        }
                                    }
                                });
                                ui.end_row();
                                field(ui, "PKCS #12", &mut p.identity);
                            }
                            if p.engine == Engine::PostgreSQL {
                                field(ui, tr!("Schema", "Şema"), &mut p.schema);
                            }
                            ui.label("SSH");
                            let old = p.ssh.clone();
                            crate::ui_style::controls::Choice::from_id_salt("tunnel")
                                .selected_text(ssh(accounts, p).map_or_else(
                                    || if p.ssh.is_empty() { "—" } else { "⚠ SSH" },
                                    |a| {
                                        accounts
                                            .iter()
                                            .find(|k| k.id == a.id)
                                            .map_or("—", |k| k.name.as_str())
                                    },
                                ))
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(&mut p.ssh, String::new(), "—");
                                    for a in accounts.iter().filter(|a| a.protocol.ssh()) {
                                        ui.selectable_value(&mut p.ssh, a.id.clone(), &a.name);
                                    }
                                });
                            ui.end_row();
                            if old != p.ssh {
                                p.password.zeroize();
                            }
                            ui.label(tr!("Client encoding", "İstemci kodlaması"));
                            ui.label(if p.engine.mysql() { "utf8mb4" } else { "UTF-8" });
                            ui.end_row();
                        }
                        ui.label(tr!("Connection", "Bağlantı"));
                        ui.add(
                            egui::DragValue::new(&mut p.timeout)
                                .range(1..=120)
                                .suffix(" s"),
                        );
                        ui.end_row();
                        ui.label("SQL");
                        ui.add(
                            egui::DragValue::new(&mut p.query_timeout)
                                .range(1..=3600)
                                .suffix(" s"),
                        );
                        ui.end_row();
                        field(ui, tr!("Notes", "Notlar"), &mut p.notes);
                    });
                });
                if p.engine != before.engine
                    || !p.host.eq_ignore_ascii_case(&before.host)
                    || p.port != before.port
                    || p.ssh != before.ssh
                    || p.ca != before.ca
                {
                    p.trusted_server.clear();
                }
                if *p != before {
                    self.trust = None;
                    self.testing = None;
                    self.notice.clear();
                }
                if p.engine != Engine::SQLite && !p.tls {
                    ui.colored_label(
                        ui.visuals().warn_fg_color,
                        tr!("TLS disabled", "TLS devre dışı"),
                    );
                }
            });
        let mut test = false;
        let mut save = false;
        let mut connect = false;
        if self.testing.is_none()
            && let Some(t) = &self.trust
        {
            ui.strong(format!(
                "{}:{} · {}",
                p.host,
                p.port,
                tr!(
                    "Unknown certificate issuer",
                    "Sertifika veren kurum tanınmıyor"
                )
            ));
            if !t.certificate.is_empty() {
                ui.label(tr!(
                    "Verify this fingerprint with your administrator.",
                    "Parmak izini sunucu yöneticinizle doğrulayın."
                ));
                ui.monospace(format!(
                    "SHA-256  {}",
                    certificate::fingerprint(&t.certificate)
                ));
            }
            ui.horizontal_wrapped(|ui| {
                let approve = !t.certificate.is_empty()
                    && strong(
                        ui,
                        tr!("Trust for this connection", "Bu bağlantı için güven"),
                        true,
                    );
                if approve {
                    p.trusted_server.clone_from(&t.certificate);
                    p.ca.clear();
                }
                if approve
                    || (ui
                        .button(tr!("Select CA & retry", "CA seç ve yeniden dene"))
                        .clicked()
                        && choose_ca(p))
                {
                    connect = t.connect;
                    test = !connect;
                }
            });
        }
        ui.horizontal_wrapped(|ui| {
            if self.testing.is_some() {
                ui.spinner();
                if ui.button(tr!("Stop", "Durdur")).clicked() {
                    self.testing = None;
                }
                return;
            }
            if !new {
                test |= ui.button(tr!("Test", "Test et")).clicked();
            }
            save = ui.button(tr!("Save", "Kaydet")).clicked();
            connect |= strong(ui, tr!("Save & connect", "Kaydet ve bağlan"), true);
        });
        if !test && !save && !connect {
            return Ok(false);
        }
        self.trust = None;
        let mut entry = p.clone();
        entry.normalize()?;
        if !new && (test || connect || entry.engine == Engine::SQLite) {
            let mut target = entry.clone();
            target.readonly = target.locked();
            let mut worker = Worker::new(target, ssh(accounts, &entry), ui.ctx());
            worker.submit(if connect { Job::List(None) } else { Job::Test })?;
            self.testing = Some(Check {
                worker,
                save: (!test).then_some(entry),
            });
            self.notice.clear();
            return Ok(false);
        }
        if new {
            create_file(&entry)?;
        }
        self.save_profile(book, entry, connect.then(Vec::new));
        Ok(true)
    }
    fn save_profile(&mut self, book: &mut Book, mut entry: Profile, objects: Option<Vec<Object>>) {
        self.secrets.remove(&entry.id);
        if !entry.remember {
            self.secrets.insert(
                entry.id.clone(),
                zeroize::Zeroizing::new(std::mem::take(&mut entry.password)),
            );
        }
        self.selected.clone_from(&entry.id);
        self.group.clone_from(&entry.group);
        self.trees.remove(&entry.id);
        self.search.clear();
        book.collapsed.retain(|g| !under(&entry.group, g));
        if let Some(items) = objects {
            book.touch(&entry.id);
            self.trees
                .insert(entry.id.clone(), panel::Tree::loaded(items));
        }
        book.put(entry);
        self.notice.clear();
        self.dirty = true;
    }
    pub(super) fn review_server(&mut self, ctx: &Context, p: &Profile) {
        self.edit(p);
        self.trust = Some(Trust {
            certificate: String::new(),
            connect: true,
        });
        if p.ssh.is_empty() {
            let mut worker = Worker::new(p.clone(), None, ctx);
            if worker.submit(Job::Certificate).is_ok() {
                self.testing = Some(Check { worker, save: None });
            }
        }
    }
    fn dialogs(&mut self, ctx: &Context, book: &mut Book, accounts: &[Account]) {
        if self.rename.is_some() {
            if let Some((id, name)) = crate::remote::rename::Prompt::show(ctx, &mut self.rename)
                && let Some(p) = book.entries.iter_mut().find(|p| p.id == id)
            {
                p.name.clone_from(&name);
                for page in self.pages.values_mut().filter(|page| page.p.id == id) {
                    page.p.name.clone_from(&name);
                }
                self.dirty = true;
            }
            return;
        }
        if let Some(response) = self.testing.as_mut().and_then(|check| check.worker.poll()) {
            let Some(mut check) = self.testing.take() else {
                return;
            };
            if let Some(trust) = &mut self.trust {
                if let Ok(Reply::Certificate(cert)) = response {
                    trust.certificate = cert;
                }
                self.notice.clear();
                return;
            }
            if let Err(e) = &response
                && certificate::issuer_error(e)
                && let Some(Dialog::Edit(p, false)) = &self.dialog
                && p.tls
                && p.engine != Engine::SQLite
            {
                self.trust = Some(Trust {
                    certificate: String::new(),
                    connect: check.save.is_some(),
                });
                if p.ssh.is_empty() && check.worker.submit(Job::Certificate).is_ok() {
                    self.testing = Some(check);
                }
                self.notice.clear();
                return;
            }
            let save = check.save;
            self.notice = match (response, save) {
                (Ok(reply), Some(p)) if matches!(&self.dialog,Some(Dialog::Edit(current,false)) if current.id==p.id) =>
                {
                    let items = match reply {
                        Reply::List(items) => Some(items),
                        Reply::Test(_) => None,
                        _ => {
                            self.notice = invalid();
                            return;
                        }
                    };
                    self.save_profile(book, p, items);
                    self.dialog = None;
                    return;
                }
                (Ok(Reply::Test(version)), None) => format!("✓ {version}"),
                (Err(e), _) => e,
                _ => invalid(),
            };
        }
        let Some(mut dlg) = self.dialog.take() else {
            return;
        };
        let mut done = false;
        let mut next = None;
        let wide = matches!(dlg, Dialog::Design(_));
        let closed = dialog::sheet(
            ctx,
            "db_dialog",
            match &dlg {
                Dialog::Add => tr!("Add connection", "Bağlantı ekle"),
                Dialog::Design(_) => tr!("Database designer", "Veritabanı tasarımı"),
                Dialog::Edit(_, true) => tr!("Create SQLite", "Yeni SQLite oluştur"),
                Dialog::Edit(_, false) => tr!("Connection settings", "Bağlantı ayarları"),
                _ => tr!("Database", "Veritabanı"),
            },
            dialog::Mark::Server,
            if wide {
                1060.
            } else if matches!(dlg, Dialog::Add) {
                374.
            } else {
                530.
            },
            |ui| {
                match &mut dlg {
                    Dialog::Add => next = self.choose(ui, false),
                    Dialog::Edit(p, new) => match self.edit_form(ui, book, accounts, p, *new) {
                        Ok(v) => done = v,
                        Err(e) => self.notice = e,
                    },
                    Dialog::Group(old, s, first) => {
                        done = self.group_form(ui, book, old, s, std::mem::take(first));
                    }
                    Dialog::Remove(id) => {
                        if let Some(p) = book.get(id) {
                            ui.strong(&p.name);
                            ui.label(p.endpoint());
                        }
                        ui.label(tr!(
                            "Only the local connection is removed.",
                            "Yalnızca yerel bağlantı kaydı kaldırılır."
                        ));
                        if ui
                            .button(tr!("Remove from list", "Listeden kaldır"))
                            .clicked()
                        {
                            book.entries.retain(|p| p.id != *id);
                            book.recent.retain(|s| s != id);
                            book.favorites.remove(id);
                            self.trees.remove(id);
                            self.secrets.remove(id);
                            self.dirty = true;
                            done = true;
                        }
                    }
                    Dialog::Design(d) => {
                        if let Some(open) = d.show(ui, accounts) {
                            self.open = Some(open);
                            done = true;
                        }
                    }
                }
                if !self.notice.is_empty() {
                    ui.label(&self.notice);
                }
            },
        );
        if !done && !closed {
            self.dialog = Some(next.unwrap_or(dlg));
        } else {
            self.testing = None;
            self.trust = None;
            self.notice.clear();
        }
    }
}
pub fn create_file(p: &Profile) -> Result<()> {
    let path = Path::new(&p.database);
    let tmp =
        tempfile::NamedTempFile::new_in(path.parent().ok_or_else(invalid)?).map_err(driver::err)?;
    let c = rusqlite::Connection::open(tmp.path()).map_err(driver::err)?;
    c.execute_batch(match p.charset.as_str() {
        "UTF16le" => "PRAGMA encoding='UTF-16le';",
        "UTF16be" => "PRAGMA encoding='UTF-16be';",
        _ => "PRAGMA encoding='UTF-8';",
    })
    .map_err(driver::err)?;
    // SQLite stores the encoding when the first schema object is created.
    // Initialize only the new temporary database, leaving no user objects.
    c.execute_batch("BEGIN; CREATE TABLE np_init(id INTEGER); DROP TABLE np_init; COMMIT; VACUUM;")
        .map_err(driver::err)?;
    drop(c);
    tmp.persist_noclobber(path).map_err(|e| {
        if e.error.kind() == std::io::ErrorKind::AlreadyExists {
            tr!(
                "File already exists. Open it or choose a new name.",
                "Dosya zaten var. Dosyayı açın veya yeni bir ad seçin."
            )
            .to_string()
        } else {
            driver::err(e)
        }
    })?;
    Ok(())
}
impl RustdownApp {
    pub(crate) fn database_finish(&mut self, ctx: &Context) {
        let remote = &mut self.remote;
        let db = &mut remote.db;
        db.dialogs(ctx, &mut remote.work.book.databases, &remote.accounts);
        if std::mem::take(&mut db.dirty) && !cfg!(test) && !remote.save() {
            remote.db.notice = tr!(
                "Connection settings could not be saved",
                "Bağlantı ayarları kaydedilemedi"
            )
            .into();
        }
        if let Some(id) = remote.db.close {
            let mut discard = false;
            let mut cancel = false;
            let closed = dialog::sheet(
                ctx,
                "db_leave",
                tr!("Pending database work", "Bekleyen veritabanı işlemleri"),
                dialog::Mark::Alert,
                480.,
                |ui| {
                    ui.label(tr!("Unsaved changes, running requests or an open transaction. Closing the session cannot undo committed work.","Kaydedilmemiş değişiklikler, devam eden bir işlem veya açık transaction var. Kapatmak kalıcı işlemleri geri almaz."));
                    ui.horizontal(|ui| {
                        cancel = ui.button(tr!("Stay", "Geri dön")).clicked();
                        discard = ui
                            .button(tr!("Discard and close", "Vazgeç ve kapat"))
                            .clicked();
                    });
                },
            );
            if closed || cancel || discard {
                remote.db.close = None;
            }
            if discard {
                remote.db.approved = Some(id);
                if let Some(id) = id {
                    self.request_close_tab(id);
                } else {
                    self.request_exit();
                }
            }
        }
    }
}
