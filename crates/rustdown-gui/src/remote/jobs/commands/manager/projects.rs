use super::{Action, BLUE, DANGER, INK, Manager, Result, RichText, Sheet, Ui, key, script};
use crate::remote::jobs::{overview::Editor, runner};
use std::fmt::Write as _;

struct Row {
    sheet: usize,
    line: usize,
    title: String,
    args: String,
}

pub(super) struct Projects {
    rows: Vec<Row>,
    selected: Option<usize>,
}

impl Projects {
    pub(super) fn collect(
        files: &[Sheet],
        name: &str,
        example: &str,
        active: (usize, usize),
    ) -> Self {
        let mut rows = Vec::new();
        let mut selected = None;
        for (sheet, file) in files.iter().enumerate().filter(|(_, f)| !f.cmd) {
            for (line, raw) in file.text.lines().enumerate() {
                let body = script::body(raw);
                if body
                    .split_whitespace()
                    .next()
                    .is_none_or(|v| key(v) != name)
                {
                    continue;
                }
                let Ok(values) = script::words(body) else {
                    continue;
                };
                let args = script::join(&values[1..]);
                if args == example && (selected.is_none() || (sheet, line) == active) {
                    selected = Some(rows.len());
                }
                let label = match &values[1..] {
                    [repo, branch, ..] if runner::git_valid(repo, branch) => {
                        format!("{repo}  ·  {branch}")
                    }
                    _ => "Eksik veya geçersiz görev".to_owned(),
                };
                let disabled = if raw.trim_start().starts_with('#') {
                    "  ·  Kapalı"
                } else {
                    ""
                };
                rows.push(Row {
                    sheet,
                    line,
                    args,
                    title: format!("{label}  ·  {} / {}{disabled}", file.name, line + 1),
                });
            }
        }
        if selected.is_none() && example.is_empty() && !rows.is_empty() {
            selected = Some(rows.iter().position(|r| r.sheet == active.0).unwrap_or(0));
        }
        Self { rows, selected }
    }
}

const SAMPLE: &str = r"ornek/site main D:\siteler\site";

impl Manager {
    pub(super) fn project_picker(
        &mut self,
        ui: &mut Ui,
        editor: &Editor,
        changed: bool,
    ) -> Option<Action> {
        let list = self.projects.get_or_insert_with(|| {
            let projects = Projects::collect(
                &editor.files,
                self.original.as_deref().unwrap_or(&self.draft.name),
                &self.example,
                (editor.active, editor.row),
            );
            if let Some(index) = projects.selected {
                self.example.clone_from(&projects.rows[index].args);
            }
            projects
        });
        let mut action = None;
        if list
            .selected
            .is_some_and(|i| self.example != list.rows[i].args)
        {
            list.selected = None;
        }
        if !list.rows.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.strong(format!("{} Git görevi", list.rows.len()));
                let caption = list.selected.map_or("Önizleme için görev seçin", |i| {
                    list.rows[i].title.as_str()
                });
                crate::ui_style::controls::Choice::from_id_salt("git_project")
                    .selected_text(caption)
                    .width((ui.available_width() - 120.).clamp(180., 490.))
                    .truncate()
                    .show_ui(ui, |ui| {
                        ui.set_max_width(ui.ctx().content_rect().width().min(560.) - 40.);
                        for (i, r) in list.rows.iter().enumerate() {
                            if ui
                                .selectable_label(list.selected == Some(i), &r.title)
                                .clicked()
                            {
                                list.selected = Some(i);
                                self.example.clone_from(&r.args);
                            }
                        }
                    });
                if let Some(i) = list.selected
                    && ui
                        .add_enabled(!changed, egui::Button::new("Satıra git"))
                        .on_disabled_hover_text(
                            "Önce şablon değişikliğini kaydedin veya geri alın.",
                        )
                        .clicked()
                {
                    let row = &list.rows[i];
                    action = Some(Action::Jump(row.sheet, row.line));
                }
            });
        }
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.edit_git, false, "Git adımları");
            ui.selectable_value(&mut self.edit_git, true, "Şablonu düzenle");
        });
        action
    }

    pub(super) fn git_details(&self, input: &str) -> Result<Vec<(&'static str, String)>> {
        let values = script::words(input)?;
        self.draft.check_values(&values)?;
        let steps = self.draft.steps()?;
        let mut blocks = Vec::new();
        if super::super::cmd_block(steps.before) {
            blocks.push(("CMD", self.draft.expand(steps.before, &values)?));
        }
        if let Some((_, flags)) = steps.native {
            blocks.extend(runner::git_preview(&values, &flags)?);
        }
        if super::super::cmd_block(steps.after) {
            blocks.push((
                "Git başarılı olursa CMD",
                self.draft.expand(steps.after, &values)?,
            ));
        }
        Ok(blocks)
    }

    pub(super) fn show_git(&self, ui: &mut Ui) {
        let sample =
            self.example.is_empty() && self.projects.as_ref().is_none_or(|p| p.selected.is_none());
        let input = if sample { SAMPLE } else { &self.example };
        let mut summary = if sample {
            "Örnek görev".to_owned()
        } else {
            self.draft.name.clone()
        };
        let blocks = match self.git_details(input) {
            Ok(b) => b,
            Err(e) => {
                ui.colored_label(DANGER, e);
                return;
            }
        };
        let _ = write!(summary, "  {input}");
        ui.add(egui::Label::new(RichText::new(&summary).monospace().color(BLUE)).wrap());
        let native = self.draft.steps().is_ok_and(|s| s.native.is_some());
        ui.horizontal_wrapped(|ui| {
            ui.weak("Önizleme · Yalnızca koşulu sağlanan adımlar çalışır.");
            if ui.small_button("Adımları kopyala").clicked() {
                for (i, (title, code)) in blocks.iter().enumerate() {
                    let _ = write!(summary, "\n\n{}. {title}\n{}", i + 1, code.trim());
                }
                ui.ctx().copy_text(summary);
            }
        });
        ui.separator();
        for (i, (title, code)) in blocks.iter().enumerate() {
            ui.colored_label(BLUE, format!("{}. {title}", i + 1));
            ui.add(
                egui::Label::new(RichText::new(code.trim()).monospace().color(INK))
                    .selectable(true)
                    .wrap(),
            );
            ui.add_space(5.);
        }
        if native {
            ui.weak("XXXXXX her çalışmada değişir. İndirme bitince yeni kopya hedefe taşınır. Varsa eski klasör aynı dizinde .np- ile başlayan bir adla saklanır.");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_picker_includes_disabled_rows_and_prefers_the_current_line() {
        let mut sheets = vec![
            Sheet {
                text: "GIT a/b main D:\\b\n# GIT c/d master D:\\d\nYEDEKLE sunucu db D:\\db".into(),
                ..Sheet::default()
            },
            Sheet::console("CMD".to_owned()),
            Sheet::default(),
        ];
        sheets[1].text = "git status".into();
        sheets[2].text = "\n# git a/b main D:\\b".into();
        let current = Manager::open(
            &crate::remote::jobs::commands::Library::default(),
            &sheets[2].text,
        );
        let projects = Projects::collect(&sheets, "GIT", &current.example, (2, 1));
        assert_eq!(projects.rows.len(), 3);
        assert_eq!(projects.selected, Some(2));
        assert!(projects.rows[1].title.contains("Kapalı"));
        assert_eq!(projects.rows[2].line, 1);
        assert_eq!(projects.rows[2].sheet, 2);
        assert_eq!(
            Projects::collect(&sheets, "GIT", "", (0, 2)).selected,
            Some(0)
        );
        assert_eq!(Projects::collect(&[], "GIT", "", (0, 0)).selected, None);
    }
}
