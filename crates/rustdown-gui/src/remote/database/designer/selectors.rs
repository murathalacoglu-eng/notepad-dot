use super::*;

#[derive(Default)]
pub(in crate::remote::database) struct Options {
    pub(super) engines: Vec<String>,
    pub(super) collations: BTreeMap<String, Vec<String>>,
    pub(super) table: Table,
}
impl Options {
    pub(in crate::remote::database) fn read(
        db: &mut driver::Db,
        o: Option<&Object>,
    ) -> Result<Self> {
        let mut opts = Self::default();
        if db.engine.mysql() {
            let g=db.one("SELECT ENGINE FROM information_schema.ENGINES WHERE SUPPORT IN ('YES','DEFAULT') ORDER BY SUPPORT='DEFAULT' DESC, ENGINE")?;
            opts.engines = g
                .rows
                .into_iter()
                .filter_map(|r| r.into_iter().next().flatten())
                .collect();
            let g=db.one("SELECT CHARACTER_SET_NAME,COLLATION_NAME FROM information_schema.COLLATIONS ORDER BY CHARACTER_SET_NAME,COLLATION_NAME")?;
            for i in 0..g.rows.len() {
                let (cs, co) = (g.val(i, 0), g.val(i, 1));
                if [cs, co].iter().all(|s| {
                    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                }) {
                    opts.collations
                        .entry(cs.into())
                        .or_default()
                        .push(co.into());
                }
            }
        }
        if let Some(obj) = o.filter(|o| o.kind == Kind::Table) {
            opts.table = catalog::describe(db, obj)?;
        }
        Ok(opts)
    }
    pub(super) fn collation(
        &self,
        ui: &mut Ui,
        id: impl std::hash::Hash,
        charset: &str,
        current: &mut String,
    ) {
        let options = self.collations.get(charset);
        if !options.is_some_and(|v| v.contains(current)) {
            current.clear();
        }
        combo(
            ui,
            id,
            current,
            options.into_iter().flatten().map(String::as_str),
            true,
        );
    }
}
pub(super) fn combo<'a>(
    ui: &mut Ui,
    id: impl std::hash::Hash,
    value: &mut String,
    labels: impl Iterator<Item = &'a str>,
    default: bool,
) {
    let empty = if default {
        tr!("Default", "Varsayılan")
    } else {
        tr!("Choose…", "Seçin…")
    };
    crate::ui_style::controls::Choice::from_id_salt(id)
        .width(176.)
        .selected_text(if value.is_empty() {
            empty
        } else {
            value.as_str()
        })
        .show_ui(ui, |ui| {
            if default && ui.selectable_label(value.is_empty(), empty).clicked() {
                value.clear();
            }
            for s in labels {
                if ui.selectable_label(value == s, s).clicked() {
                    s.clone_into(value);
                }
            }
        });
}
impl Design {
    pub(super) fn load_options(&mut self, ui: &mut Ui, accounts: &[Account]) {
        if !self.fetched
            && (self.p.engine.mysql() || self.o.as_ref().is_some_and(|o| o.kind == Kind::Table))
        {
            self.fetched = true;
            let mut p = self.p.clone();
            p.readonly = true;
            let mut w = Worker::new(p, ssh(accounts, &self.p), ui.ctx());
            match w.submit(Job::Options(self.o.clone())) {
                Ok(()) => self.loading = Some(w),
                Err(s) => self.warning = s,
            }
        }
        if let Some(w) = &mut self.loading {
            if let Some(reply) = w.poll() {
                self.loading = None;
                match reply {
                    Ok(Reply::Options(opts)) => {
                        self.opts = opts;
                    }
                    Err(s) => self.warning = s,
                    _ => self.warning = invalid(),
                }
            } else {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.weak(tr!("Loading catalog…", "Katalog yükleniyor…"));
                });
                ui.ctx().request_repaint_after(Duration::from_millis(100));
            }
        }
        if !self.warning.is_empty() {
            ui.colored_label(ui.visuals().warn_fg_color, &self.warning);
            if ui.button(tr!("Retry", "Tekrar dene")).clicked() {
                self.warning.clear();
                self.fetched = false;
            }
        }
    }
}
pub(super) fn multi(
    ui: &mut Ui,
    selected: &mut Vec<String>,
    names: impl Iterator<Item = impl AsRef<str>>,
) {
    ui.horizontal_wrapped(|ui| {
        for s in names {
            let s = s.as_ref();
            let pos = selected.iter().position(|item| item == s);
            let mut on = pos.is_some();
            let label = pos.map_or_else(|| s.to_string(), |i| format!("{}. {s}", i + 1));
            if ui.check(&mut on, label).changed() {
                if let Some(i) = pos {
                    selected.remove(i);
                } else {
                    selected.push(s.to_owned());
                }
            }
        }
    });
}
pub(in crate::remote::database) const fn grants(my: bool, table: bool) -> &'static [&'static str] {
    if my && table {
        &[
            "SELECT",
            "INSERT",
            "UPDATE",
            "DELETE",
            "ALTER",
            "CREATE",
            "DROP",
            "INDEX",
            "REFERENCES",
            "SHOW VIEW",
            "TRIGGER",
        ]
    } else if my {
        &[
            "SELECT",
            "INSERT",
            "UPDATE",
            "DELETE",
            "ALTER",
            "ALTER ROUTINE",
            "CREATE",
            "CREATE ROUTINE",
            "CREATE TEMPORARY TABLES",
            "CREATE VIEW",
            "DROP",
            "EVENT",
            "EXECUTE",
            "INDEX",
            "LOCK TABLES",
            "REFERENCES",
            "SHOW VIEW",
            "TRIGGER",
        ]
    } else {
        &[
            "SELECT",
            "INSERT",
            "UPDATE",
            "DELETE",
            "TRUNCATE",
            "REFERENCES",
            "TRIGGER",
        ]
    }
}
