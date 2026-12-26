use super::*;

impl Design {
    pub(super) fn switch(&mut self, task: Task) {
        if self.task == task {
            return;
        }
        let next = self
            .drafts
            .remove(&task)
            .unwrap_or_else(|| Inputs::new(&self.p));
        let old = std::mem::replace(&mut self.input, next);
        self.drafts.insert(self.task, old);
        self.task = task;
    }

    pub(super) fn navigation(&mut self, ui: &mut Ui) {
        use Task::{
            Check, Code, Column, Convert, Database, Index, Key, Manage, Monitor, Schema, Table,
            Users, View,
        };
        let mut create = vec![Table, View, Code];
        let mut manage = Vec::new();
        let mut tools = vec![];
        if self.p.engine == Engine::SQLite {
            tools.push(Check);
        } else {
            create.insert(0, Database);
            if self.p.engine == Engine::PostgreSQL {
                create.insert(1, Schema);
            }
            tools.extend([Users, Monitor]);
        }
        if let Some(o) = &self.o {
            manage.push(Manage);
            if o.kind == Kind::Table {
                manage.extend([Column, Index, Key, Convert]);
            }
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().button_padding = egui::vec2(9., 5.);
            for (label, items) in [
                (tr!("Create", "Oluştur"), create),
                (tr!("Edit", "Düzenle"), manage),
                (tr!("Administration", "Yönetim"), tools),
            ] {
                if items.is_empty() {
                    continue;
                }
                let active = items.contains(&self.task);
                let title = if active {
                    format!("{label}  /  {}  ▾", self.task.title())
                } else {
                    format!("{label}  ▾")
                };
                let mut text = RichText::new(title);
                if active {
                    text = text.strong().color(ui.visuals().hyperlink_color);
                }
                ui.menu_button(text, |ui| {
                    ui.set_min_width(154.);
                    for item in items {
                        if ui
                            .selectable_label(self.task == item, item.title())
                            .clicked()
                        {
                            self.switch(item);
                            ui.close();
                        }
                    }
                });
            }
        });
    }
    pub(super) fn operations(&self) -> Vec<&'static str> {
        let pg = self.p.engine == Engine::PostgreSQL;
        let my = self.p.engine.mysql();
        match self.task {
            Task::Manage => {
                let mut ops = vec!["DDL"];
                if let Some(o) = &self.o {
                    if o.kind == Kind::Table {
                        ops.extend(["RENAME", "COPY", "COPY + DATA"]);
                        if pg {
                            ops.push("SET SCHEMA");
                        }
                        ops.push("DELETE");
                        if my || pg {
                            ops.push("TRUNCATE");
                        }
                    }
                    if o.kind == Kind::Materialized {
                        ops.push("REFRESH");
                    }
                    if !pg || !matches!(o.kind, Kind::Trigger | Kind::Function | Kind::Procedure) {
                        ops.push("DROP");
                    }
                }
                ops
            }
            Task::Database if my => vec!["CREATE", "ALTER", "DROP"],
            Task::Database => vec!["CREATE", "OWNER", "DROP", "RENAME"],
            Task::Schema => vec![
                "CREATE",
                "RENAME",
                "OWNER",
                "DROP",
                "SEQUENCE",
                "EXTENSION",
                "DOMAIN",
                "ENUM",
            ],
            Task::Column => vec!["ADD", "RENAME", "DROP"],
            Task::Index => vec!["INDEX", "UNIQUE", "DROP"],
            Task::Key if my || pg => vec!["PRIMARY KEY", "UNIQUE", "REFERENCES", "CHECK"],
            Task::Convert if my => vec![
                "CHECK", "MODIFY", "DEFAULT", "CONVERT", "ENGINE", "CHARSETS",
            ],
            Task::Convert if pg => vec!["CHECK", "TYPE"],
            Task::View if pg => vec!["CREATE", "REPLACE", "MATERIALIZED"],
            Task::View if my => vec!["CREATE", "REPLACE"],
            Task::Code if my || pg => vec!["TRIGGER", "FUNCTION", "PROCEDURE", "CALL", "SELECT"],
            Task::Code => vec!["TRIGGER"],
            Task::Users => vec![
                "LIST",
                "CREATE",
                "PASSWORD",
                "LOCK",
                "UNLOCK",
                "GRANT",
                "REVOKE",
                "DROP",
                "ROLE +",
                "ROLE −",
                "CREATE ROLE",
            ],
            _ => Vec::new(),
        }
    }
    pub(super) fn inputs(&mut self, ui: &mut Ui, ops: &[&str]) -> String {
        let my = self.p.engine.mysql();
        let pg = self.p.engine == Engine::PostgreSQL;
        let task = self.task;
        let table = self.o.as_ref().is_some_and(|o| o.kind == Kind::Table);
        let d = &mut self.input;
        if ops.len() > 1 && !self.embedded {
            let old = d.mode;
            choices(ui, &mut d.mode, ops);
            if d.mode != old {
                d.name.clear();
                d.other.clear();
                d.selected.clear();
                d.body.clear();
                if task == Task::Database && d.mode != 0 {
                    d.name.clone_from(&self.p.database);
                }
                if task == Task::Users {
                    d.permission.clear();
                }
            }
        }
        let op = ops.get(d.mode).copied().unwrap_or_default();
        let name = match task {
            Task::Monitor | Task::Check => false,
            Task::Key => (my || pg) && !(my && op == "PRIMARY KEY"),
            Task::Manage => matches!(op, "RENAME" | "COPY" | "COPY + DATA" | "SET SCHEMA"),
            Task::Users => !matches!(op, "LIST" | "CREATE ROLE"),
            Task::Convert => (my || pg) && d.mode <= 1,
            _ => true,
        };
        let extra = match (task, op) {
            (Task::Column | Task::Schema | Task::Database, "RENAME") => {
                Some(tr!("New name", "Yeni ad"))
            }
            (Task::Column, "ADD")
            | (Task::Convert, "TYPE" | "MODIFY")
            | (Task::Schema, "DOMAIN") => Some(tr!("Data type", "Veri tipi")),
            (Task::Database | Task::Schema, "OWNER") => Some(tr!("Owner", "Sahip")),
            (Task::Database, "CREATE") if pg => {
                Some(tr!("Owner (optional)", "Sahip (isteğe bağlı)"))
            }
            (Task::Code, "CALL" | "SELECT" | "FUNCTION" | "PROCEDURE") => {
                Some(tr!("Parameters", "Parametreler"))
            }
            (Task::Schema, "ENUM") => Some(tr!("Values", "Değerler")),
            (Task::Index, "INDEX" | "UNIQUE")
            | (Task::Key, "PRIMARY KEY" | "UNIQUE" | "REFERENCES") => {
                Some(tr!("Choose columns in order", "Sırayla sütun seçin"))
            }
            _ => None,
        };
        if matches!(op, "DROP" | "DELETE" | "TRUNCATE") {
            ui.colored_label(
                ui.visuals().error_fg_color,
                tr!(
                    "Review the target carefully. This operation can delete data.",
                    "Hedefi kontrol edin. Bu işlem veri silebilir."
                ),
            );
        }
        let mut options = String::new();
        egui::Grid::new(("design_fields", task, op))
            .num_columns(2)
            .spacing(egui::vec2(14., 7.))
            .show(ui, |ui| {
                if matches!(task, Task::Table | Task::View | Task::Code) {
                    field(
                        ui,
                        tr!("Database / schema", "Veritabanı / şema"),
                        &mut d.scope,
                    );
                }
                if name {
                    let label = match (task, op) {
                        (Task::Manage, "SET SCHEMA") => tr!("Target schema", "Hedef şema"),
                        (Task::Manage, _) => tr!("New name", "Yeni ad"),
                        (Task::Column | Task::Convert, _) => tr!("Column name", "Sütun adı"),
                        (Task::Users, _) => tr!("Username", "Kullanıcı"),
                        _ => tr!("Name", "Ad"),
                    };
                    if task == Task::Index && op == "DROP" {
                        ui.label(label);
                        selectors::combo(
                            ui,
                            "drop-index",
                            &mut d.name,
                            self.opts.table.index_names.iter().map(String::as_str),
                            false,
                        );
                        ui.end_row();
                    } else if matches!(task, Task::Column | Task::Convert) && op != "ADD" {
                        ui.label(label);
                        selectors::combo(
                            ui,
                            "alter-column",
                            &mut d.name,
                            self.opts.table.columns.iter().map(|c| c.name.as_str()),
                            false,
                        );
                        ui.end_row();
                    } else if self.embedded && task == Task::Database && op == "ALTER" {
                        ui.label(label);
                        ui.strong(&d.name);
                        ui.end_row();
                    } else {
                        field(ui, label, &mut d.name);
                    }
                }
                if let Some(label) = extra {
                    if matches!(task, Task::Key | Task::Index) {
                        ui.label(label);
                        selectors::multi(
                            ui,
                            &mut d.selected,
                            self.opts.table.columns.iter().map(|c| &c.name),
                        );
                        ui.end_row();
                        if d.name.is_empty() && !d.selected.is_empty() && name {
                            let prefix = if task == Task::Index {
                                "idx"
                            } else if op == "PRIMARY KEY" {
                                "pk"
                            } else {
                                "key"
                            };
                            d.name = format!(
                                "{prefix}_{}_{}",
                                self.o.as_ref().map_or("", |o| o.name.as_str()),
                                d.selected.join("_")
                            );
                        }
                    } else if matches!(
                        (task, op),
                        (Task::Column, "ADD") | (Task::Convert, "TYPE" | "MODIFY")
                    ) {
                        ui.label(label);
                        ui.horizontal(|ui| {
                            ui.add(
                                TextEdit::singleline(&mut d.other)
                                    .desired_width(170.)
                                    .hint_text("VARCHAR(255)"),
                            );
                            ui.menu_button(tr!("Types", "Tipler"), |ui| {
                                for ty in types(self.p.engine) {
                                    if ui.button(*ty).clicked() {
                                        d.other = (*ty).into();
                                        ui.close();
                                    }
                                }
                            });
                        });
                        ui.end_row();
                    } else {
                        field(ui, label, &mut d.other);
                    }
                }
                if task == Task::Users {
                    if my && name {
                        field(ui, "Host", &mut d.owner);
                    }
                    if matches!(op, "ROLE +" | "ROLE −" | "CREATE ROLE") {
                        field(ui, tr!("Role", "Rol"), &mut d.role);
                    }
                    if matches!(op, "GRANT" | "REVOKE") {
                        ui.label(tr!("Permissions", "Yetkiler"));
                        selectors::multi(ui, &mut d.selected, selectors::grants(my, table).iter());
                        ui.end_row();
                        d.permission = d.selected.join(", ");
                        if table {
                            d.scope = self
                                .o
                                .as_ref()
                                .map(|o| o.path(self.p.engine))
                                .unwrap_or_default();
                            ui.label(tr!("Table", "Tablo"));
                            ui.monospace(&d.scope);
                            ui.end_row();
                        } else {
                            field(ui, tr!("Scope", "Kapsam"), &mut d.scope);
                        }
                    }
                }
            });
        if my
            && (task == Task::Table
                || task == Task::Database && op != "DROP"
                || task == Task::Convert && matches!(op, "DEFAULT" | "CONVERT" | "ENGINE"))
        {
            egui::Grid::new(("storage", task))
                .num_columns(2)
                .show(ui, |ui| {
                    if task == Task::Table || op == "ENGINE" {
                        ui.label(tr!("Storage engine", "Depolama motoru"));
                        if !self.opts.engines.is_empty() && !self.opts.engines.contains(&d.storage)
                        {
                            d.storage.clone_from(&self.opts.engines[0]);
                        }
                        selectors::combo(
                            ui,
                            "engine",
                            &mut d.storage,
                            self.opts.engines.iter().map(String::as_str),
                            false,
                        );
                        ui.end_row();
                    }
                    if op != "ENGINE" {
                        ui.label(tr!("Character set", "Karakter kümesi"));
                        if !self.opts.collations.is_empty()
                            && !self.opts.collations.contains_key(&d.charset)
                        {
                            d.charset.clear();
                        }
                        selectors::combo(
                            ui,
                            "charset",
                            &mut d.charset,
                            self.opts.collations.keys().map(String::as_str),
                            false,
                        );
                        ui.end_row();
                        ui.label(tr!("Collation", "Karşılaştırma"));
                        if self.opts.collations.is_empty() {
                            ui.weak(&d.collation);
                        } else {
                            self.opts
                                .collation(ui, "collation", &d.charset, &mut d.collation);
                        }
                        ui.end_row();
                    }
                });
            options = format!(
                "{}{}",
                suffix("CHARACTER SET", &d.charset),
                suffix("COLLATE", &d.collation)
            );
        }
        self.missing = if my
            && ((task == Task::Table || op == "ENGINE") && !self.opts.engines.contains(&d.storage)
                || (task == Task::Table
                    || task == Task::Database && op != "DROP"
                    || matches!(op, "CONVERT" | "DEFAULT"))
                    && !self.opts.collations.contains_key(&d.charset))
        {
            Some(tr!(
                "Select server options",
                "Sunucu seçeneklerini belirleyin"
            ))
        } else if name && d.name.trim().is_empty() {
            Some(tr!("Enter a name", "Ad girin"))
        } else if extra.is_some()
            && (if matches!(task, Task::Key | Task::Index) {
                d.selected.is_empty()
            } else {
                d.other.trim().is_empty()
            })
            && !matches!((task, op), (Task::Database, "CREATE") | (Task::Code, _))
        {
            extra
        } else if task == Task::Users
            && matches!(op, "ROLE +" | "ROLE −" | "CREATE ROLE")
            && d.role.trim().is_empty()
        {
            Some(tr!("Enter a role", "Rol girin"))
        } else if task == Task::Users
            && matches!(op, "GRANT" | "REVOKE")
            && (d.scope.trim().is_empty() || d.permission.trim().is_empty())
        {
            Some(tr!(
                "Specify permissions and scope",
                "Yetki ve kapsam girin"
            ))
        } else if op == "ENGINE" && d.storage.trim().is_empty() {
            Some("ENGINE")
        } else if task == Task::Convert && matches!(op, "CONVERT" | "DEFAULT") && options.is_empty()
        {
            Some("CHARACTER SET")
        } else {
            None
        };
        options
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drafts_and_quick_columns_follow_engine() -> Result<()> {
        for engine in Engine::ALL {
            let p = Profile {
                engine,
                database: "catalog".into(),
                ..Profile::default()
            };
            let mut d = Design::new(p, None);
            d.input.name = "orders".into();
            for key in ["email", "email", "price", "active", "created_at"] {
                d.preset(key);
            }
            let sql = d.fields()?;
            assert!(sql.contains("email_2") && sql.contains("CURRENT_TIMESTAMP"));
            assert!(sql.contains(if engine == Engine::SQLite {
                "INTEGER NOT NULL DEFAULT 1"
            } else {
                "BOOLEAN NOT NULL DEFAULT TRUE"
            }));
            d.switch(Task::View);
            assert!(d.input.name.is_empty());
            d.input.body = "SELECT * FROM orders".into();
            d.switch(Task::Table);
            assert_eq!(d.input.name, "orders");
            assert_eq!(d.fields()?, sql);
            d.switch(Task::View);
            assert_eq!(d.input.body, "SELECT * FROM orders");
        }
        Ok(())
    }
}
