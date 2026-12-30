mod projects;
use super::super::{Center, Plan, Sheet};
use super::{Definition, Kind, Library, Result, builtin, key, params, script};
use crate::ui_style::fluent::{BLUE, DANGER, INK, primary};
use egui::{RichText, ScrollArea, TextEdit, Ui};
use std::fmt::Write as _;

pub(in crate::remote::jobs) struct Manager {
    original: Option<String>,
    draft: Definition,
    example: String,
    warning: String,
    confirm: Option<Action>,
    generation: u64,
    projects: Option<projects::Projects>,
    edit_git: bool,
}
#[derive(Clone, Copy, PartialEq)]
enum Action {
    Save,
    Delete,
    Close,
    Insert,
    Jump(usize, usize),
}

fn references(files: &[Sheet], name: &str) -> usize {
    files
        .iter()
        .filter(|s| !s.cmd)
        .flat_map(|s| s.text.lines())
        .filter(|line| {
            script::body(line)
                .split_whitespace()
                .next()
                .is_some_and(|s| key(s) == name)
        })
        .count()
}

impl Manager {
    pub(in crate::remote::jobs) fn open(lib: &Library, line: &str) -> Self {
        let values = script::words(script::body(line)).unwrap_or_default();
        let selected = values.first().and_then(|name| lib.get(name));
        let draft = selected.unwrap_or(&lib.0[0]).clone();
        let example = if selected.is_some() {
            script::join(&values[1..])
        } else {
            String::new()
        };
        Self {
            original: Some(draft.name.clone()),
            draft,
            example,
            warning: String::new(),
            confirm: None,
            generation: 0,
            projects: None,
            edit_git: false,
        }
    }
    fn switch(&mut self, draft: Definition, existing: bool) {
        self.original = existing.then(|| draft.name.clone());
        self.draft = draft;
        self.generation += 1;
        self.example.clear();
        self.projects = None;
        self.edit_git = !existing;
        self.warning.clear();
        self.confirm = None;
    }
    fn changed(&self, lib: &Library) -> bool {
        self.original.as_deref().and_then(|name| lib.get(name)) != Some(&self.draft)
    }
    fn apply(&self, plan: &Plan, files: &[Sheet], delete: bool) -> Result<Plan> {
        let mut next = plan.clone();
        let mut def = self.draft.clone();
        def.name = key(&def.name);
        def.params = def.params.split_whitespace().collect::<Vec<_>>().join(" ");
        if let Some(name) = &self.original {
            let pos = next
                .commands
                .0
                .iter()
                .position(|d| d.name == *name)
                .ok_or("Komut bulunamadı.")?;
            let prior = &next.commands.0[pos];
            let in_use = references(files, name) > 0 || plan.items.iter().any(|i| i.verb() == name);
            if builtin(name).is_some() && (delete || name != &def.name) {
                return Err("Hazır komutun adını koruyun.".into());
            }
            if in_use
                && (delete
                    || name != &def.name
                    || prior.params != def.params
                    || prior.kind() != def.kind())
            {
                return Err("Bu komut listelerde kullanılıyor. Satırları kaldırın veya yeni bir kopya oluşturun.".into());
            }
            if delete {
                next.commands.0.remove(pos);
            } else {
                next.commands.0[pos] = def;
                for item in &mut next.items {
                    if item.verb() == name {
                        item.last = None;
                    }
                }
            }
        } else {
            if delete {
                return Err("Önce bir komut seçin.".into());
            }
            next.commands.0.push(def);
        }
        next.validate()?;
        Ok(next)
    }
    fn preview(&self) -> Result<String> {
        let values = script::words(&self.example)?;
        self.draft.check_values(&values)?;
        self.draft.expand(&self.draft.body, &values)
    }
    fn form(
        &mut self,
        ui: &mut Ui,
        lib: &Library,
        uses: usize,
        editor: &super::super::overview::Editor,
    ) -> Option<Action> {
        let changed = self.changed(lib);
        let mut action = None;
        ui.horizontal_wrapped(|ui| {
            ui.heading("Komutları yönet");
            if ui.button("Listeye dön").clicked() {
                if changed {
                    self.confirm = Some(Action::Close);
                } else {
                    action = Some(Action::Close);
                }
            }
            if primary(ui, "Kaydet", changed, false)
                || changed
                    && ui.is_enabled()
                    && ui.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::S))
            {
                if uses > 0 {
                    self.confirm = Some(Action::Save);
                } else {
                    action = Some(Action::Save);
                }
            }
            if ui
                .add_enabled(!changed, egui::Button::new("Listeye ekle"))
                .clicked()
            {
                action = Some(Action::Insert);
            }
        });
        if let Some(confirm) = self.confirm {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(
                    DANGER,
                    match confirm {
                        Action::Delete => format!("{} komutu silinsin mi?", self.draft.name),
                        Action::Save => format!(
                            "Bu komutu kullanan {uses} satır var. Zamanlanmış işler de değişir."
                        ),
                        _ => "Kaydedilmeyen değişiklikler silinecek.".into(),
                    },
                );
                let button = ui.button(match confirm {
                    Action::Delete => "Evet, sil",
                    Action::Save => "Değişikliği uygula",
                    _ => "Kaydetmeden dön",
                });
                if crate::dialog::inline_confirm(ui, &button) {
                    action = Some(confirm);
                    self.confirm = None;
                }
                if ui.button("Vazgeç").clicked()
                    || crate::dialog::take_key(ui.ctx(), eframe::egui::Key::Escape)
                {
                    self.confirm = None;
                }
            });
            return action;
        }
        if !self.warning.is_empty() {
            ui.colored_label(DANGER, &self.warning);
        }
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled_ui(!changed, |ui| {
                crate::ui_style::controls::Choice::from_id_salt("select_task_command")
                    .selected_text(self.original.as_deref().unwrap_or("Yeni komut"))
                    .width(145.)
                    .show_ui(ui, |ui| {
                        for d in &lib.0 {
                            if ui
                                .selectable_label(d.name == self.draft.name, &d.name)
                                .clicked()
                            {
                                self.switch(d.clone(), true);
                            }
                        }
                    });
            });
            if ui
                .add_enabled(!changed, egui::Button::new("+ Yeni komut"))
                .clicked()
            {
                self.switch(
                    Definition {
                        name: String::new(),
                        params: String::new(),
                        body: String::new(),
                    },
                    false,
                );
            }
            if ui
                .add_enabled(!changed, egui::Button::new("Kopyasını oluştur"))
                .clicked()
            {
                let mut draft = self.draft.clone();
                draft.name.push_str("_YENI");
                self.switch(draft, false);
            }
            if let Some(name) = &self.original {
                if let Some(original) = Library::default().get(name) {
                    if ui.button("Varsayılana dön").clicked() {
                        self.draft = original.clone();
                        self.warning.clear();
                    }
                } else if ui
                    .add_enabled(
                        !changed,
                        egui::Button::new(RichText::new("Sil").color(DANGER)),
                    )
                    .clicked()
                {
                    self.confirm = Some(Action::Delete);
                }
                if changed
                    && ui.button("Geri al").clicked()
                    && let Some(old) = lib.get(name)
                {
                    self.switch(old.clone(), true);
                }
            }
        });
        ui.separator();
        if self.draft.kind() == Kind::Git {
            if let Some(jump) = self.project_picker(ui, editor, changed) {
                return Some(jump);
            }
            if !self.edit_git {
                self.show_git(ui);
                return action;
            }
        }
        let fixed = self.original.as_deref().and_then(builtin).is_some();
        ui.horizontal_wrapped(|ui| {
            ui.strong("Komut adı");
            ui.add_enabled(
                !fixed,
                TextEdit::singleline(&mut self.draft.name)
                    .hint_text("KOPYALA")
                    .desired_width(145.)
                    .char_limit(32),
            );
            ui.strong("Parametreler");
            ui.add_enabled(
                !fixed,
                TextEdit::singleline(&mut self.draft.params)
                    .hint_text("kaynak hedef")
                    .desired_width(265.)
                    .char_limit(390),
            );
        });
        let kind = self.draft.kind();
        if kind != Kind::Custom && !fixed {
            params(kind).clone_into(&mut self.draft.params);
        }
        let usage = format!("{}  {}", key(&self.draft.name), self.draft.params);
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(BLUE, RichText::new(usage).monospace());
            if matches!(kind, Kind::Git | Kind::Database) {
                ui.weak("Son alan isteğe bağlı.");
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.strong(if kind == Kind::Git {
                "Ortak Git şablonu"
            } else {
                "Çalışacak komutlar"
            });
            for name in self.draft.params.split_whitespace() {
                if ui
                    .small_button(format!("{{{name}}}"))
                    .on_hover_text("Komutun sonuna ekle")
                    .clicked()
                {
                    if self
                        .draft
                        .body
                        .lines()
                        .last()
                        .is_some_and(|l| l.trim_start().starts_with('@'))
                    {
                        self.draft.body.push_str("\necho");
                    }
                    let _ = write!(self.draft.body, " \"{{{name}}}\"");
                }
            }
        });
        let h = (ui.available_height() - 190.).clamp(110., 300.);
        ScrollArea::both()
            .id_salt(("task_command_body", self.generation))
            .max_height(h)
            .show(ui, |ui| {
                let content = ui.add(
                    TextEdit::multiline(&mut self.draft.body)
                        .code_editor()
                        .id_salt(("task_definition", self.generation))
                        .desired_width(ui.available_width())
                        .desired_rows(5)
                        .char_limit(65_536)
                        .hint_text("Örnek    copy /Y \"{kaynak}\" \"{hedef}\""),
                );
                crate::ui_style::paste::literal(&content);
            });
        ui.weak(match kind {
            Kind::Git=>"@GIT yerel dosyaları denetler ve gerekirse git clone çalıştırır. Seçenekler  --single-branch  --no-tags  --quiet  --depth=1",
            Kind::Database=>"@YEDEKLE kayıtlı bağlantıyla mysqldump veya mariadb-dump çalıştırır. Seçenekleri aynı satırda düzenleyin.",
            Kind::Command=>"@ÇALIŞTIR seçilen dosyanın içeriğini doğrulayıp çalıştırır.",
            Kind::Custom=>"Parametre adlarını boşlukla ayırın. Komut içinde örneğin \"{kaynak}\" yazın. Parola yazmayın.",
        });
        if kind != Kind::Custom {
            if self.draft.steps().is_ok_and(|s| s.native.is_none()) {
                ui.colored_label(
                    DANGER,
                    "Hazır işlem kaldırıldı. Yalnızca yazdığınız CMD satırları çalışacak.",
                );
            } else {
                ui.weak("Hazır işlemin önüne ve arkasına CMD satırları ekleyebilirsiniz. İki bölüm ayrı oturumlarda çalışır.");
            }
        }
        ui.horizontal_wrapped(|ui| {
            ui.strong("Önizleme");
            ui.add(
                TextEdit::singleline(&mut self.example)
                    .desired_width(350.)
                    .hint_text("Deneme değerlerini sırayla yazın"),
            );
        });
        if kind == Kind::Git {
            self.show_git(ui);
            return action;
        }
        match self.preview() {
            Ok(text) => {
                if ui.small_button("Komutları kopyala").clicked() {
                    ui.ctx().copy_text(text.clone());
                }
                ui.add(
                    egui::Label::new(RichText::new(text).monospace().color(INK))
                        .selectable(true)
                        .wrap(),
                );
            }
            Err(e) => {
                ui.weak(e);
            }
        }
        action
    }
}

impl Center {
    pub(in crate::remote::jobs) fn manage_commands(&mut self, ui: &mut Ui) {
        let Some(mut m) = self.manager.take() else {
            return;
        };
        let uses = m.original.as_ref().map_or(0, |name| {
            references(&self.editor.files, name)
                .max(self.plan.items.iter().filter(|i| i.verb() == name).count())
        });
        let action = ScrollArea::vertical()
            .id_salt("manage_tasks")
            .show(ui, |ui| {
                ui.add_enabled_ui(self.worker.is_none(), |ui| {
                    m.form(ui, &self.plan.commands, uses, &self.editor)
                })
                .inner
            })
            .inner;
        match action {
            Some(Action::Close) => return,
            Some(Action::Jump(sheet, row)) => {
                if sheet != self.editor.active {
                    self.output.clear();
                }
                self.editor.focus_row(sheet, row);
                return;
            }
            Some(Action::Insert) => {
                let mut line = m.draft.name.clone();
                if !m.example.trim().is_empty() {
                    line.push_str("  ");
                    line.push_str(m.example.trim());
                } else if !m.draft.params.is_empty() {
                    line.push_str("  ");
                }
                self.editor.insert_task(&line);
                return;
            }
            Some(a) => match m.apply(&self.plan, &self.editor.files, a == Action::Delete) {
                Ok(plan) => {
                    if self.store(plan) {
                        self.message = if a == Action::Delete {
                            "Komut silindi.".into()
                        } else {
                            "Komut kaydedildi.".into()
                        };
                        return;
                    }
                    m.warning.clone_from(&self.message);
                }
                Err(e) => m.warning = e,
            },
            None => {}
        }
        self.manager = Some(m);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remote::{
        database::Book,
        jobs::{Event, Run, Work, err},
    };
    #[test]
    fn custom_command_edit_and_restore() -> Result<()> {
        let plan = Plan::default();
        let mut m = Manager::open(&plan.commands, "");
        m.switch(
            Definition {
                name: "kopyala".into(),
                params: "kaynak hedef".into(),
                body: r#"copy /Y "{kaynak}" "{hedef}""#.into(),
            },
            false,
        );
        let mut saved = m.apply(&plan, &[], false)?;
        let tmp = tempfile::tempdir().map_err(err)?;
        let source = tmp.path().join("örnek dosya.txt");
        let dest = tmp.path().join("kopya.txt");
        std::fs::write(&source, "merhaba").map_err(err)?;
        let line = script::join(&[
            "KOPYALA".into(),
            source.display().to_string(),
            dest.display().to_string(),
        ]);
        let file = Sheet {
            text: format!("{line}\n# {line}"),
            ..Sheet::default()
        };
        let book = Book::default();
        saved = saved.compile(std::slice::from_ref(&file), &book)?;
        let path = tmp.path().join("p.bin");
        saved.save(&path)?;
        let mut loaded = Plan::load(&path)?;
        assert_eq!(
            loaded.select(Run::All, 0, crate::edit_ops::now_local()),
            vec![Work::Item(0)]
        );
        let mut edit = Manager::open(&loaded.commands, &line);
        assert!(edit.preview()?.contains("örnek dosya.txt"));
        assert!(edit.apply(&loaded, &[], true).is_err());
        assert!(edit.apply(&loaded, &[], false).is_ok());
        edit.draft.body.push_str("\necho tamam");
        let changed = edit.apply(&loaded, &[], false)?;
        let out = std::cell::RefCell::new(String::new());
        changed.commands.execute(
            &changed.items[0],
            &book,
            "",
            &std::sync::atomic::AtomicBool::new(false),
            &|event| {
                if let Event::Output(s) = event {
                    out.borrow_mut().push_str(&s);
                }
            },
        )?;
        assert_eq!(std::fs::read_to_string(&dest).map_err(err)?, "merhaba");
        assert!(out.take().contains("tamam"));
        Ok(())
    }
    #[test]
    fn git_preview_matches_project_and_template() -> Result<()> {
        let plan = Plan::default();
        let mut m = Manager::open(
            &plan.commands,
            r#"# GIT team/web fix/ui "D:\Site files\web" ARŞİV"#,
        );
        let commands = m.git_details(&m.example)?;
        assert_eq!(commands.len(), 5);
        assert!(commands[0].0.contains("eski kopyayı"));
        assert!(commands[0].1.contains("status --porcelain --ignored"));
        assert_eq!(commands[0].1, commands[4].1);
        assert!(commands[1].1.contains(
            "ls-remote --exit-code --heads https://github.com/team/web.git refs/heads/fix/ui"
        ));
        assert!(commands[2].1.ends_with("rev-parse HEAD"));
        assert!(commands[3].1.ends_with(r#"clone --single-branch --branch fix/ui -- https://github.com/team/web.git "D:\Site files\.np-sync-XXXXXX\project""#));
        m.draft.body = "echo {depo}\n@GIT --no-tags --quiet\necho {dal}".into();
        let custom = m.git_details(&m.example)?;
        assert_eq!(custom[0].1, "echo team/web\n");
        assert!(custom[4].1.contains("clone --no-tags --quiet --branch"));
        assert_eq!(custom[6].1, "echo fix/ui");
        assert!(m.git_details(r"user:token@host/repo main D:\web").is_err());
        assert!(m.git_details(r"team/web main D:\web OTHER").is_err());
        m.draft.body = "echo {dal}".into();
        assert_eq!(
            m.git_details(&m.example)?,
            vec![("CMD", "echo fix/ui".into())]
        );
        Ok(())
    }
    #[test]
    fn template_validates_parameters_and_native_flags() -> Result<()> {
        let plan = Plan::default();
        let mut edit = Manager::open(&plan.commands, "git team/site main D:\\site");
        assert_eq!(edit.draft.name, "GIT");
        edit.draft.body =
            "echo \"{depo}\"\n@GIT --single-branch --no-tags\necho \"{klasör}\"".into();
        assert!(edit.preview()?.contains("team/site"));
        assert!(edit.apply(&plan, &[], false).is_ok());
        for bad in [
            "@GIT --not-real",
            "@GIT\n@GIT",
            "@YEDEKLE",
            "echo {unknown}",
            "",
        ] {
            bad.clone_into(&mut edit.draft.body);
            assert!(edit.apply(&plan, &[], false).is_err());
        }
        let mut backup = Manager::open(&plan.commands, "YEDEKLE sunucu db D:\\sql");
        backup.draft.body = "@YEDEKLE --single-transaction --quick --skip-comments".into();
        let updated = backup.apply(&plan, &[], false)?;
        assert!(updated.commands.get("YEDEKLE") == Some(&backup.draft));
        let mut new = Manager::open(&plan.commands, "");
        new.switch(
            Definition {
                name: "YAZ".into(),
                params: "ad".into(),
                body: "echo {ad}".into(),
            },
            false,
        );
        assert!(new.draft.check_values(&["a & b".into()]).is_err());
        assert!(new.draft.check_values(&[]).is_err());
        assert!(new.draft.check_values(&["örnek".into()]).is_ok());
        let created = new.apply(&plan, &[], false)?;
        assert!(new.apply(&created, &[], false).is_err());
        let removed = Manager::open(&created.commands, "YAZ").apply(&created, &[], true)?;
        assert!(removed.commands.get("YAZ").is_none());
        Ok(())
    }
}
