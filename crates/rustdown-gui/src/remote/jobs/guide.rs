use super::{RustdownApp, Tab};
use crate::{
    i18n::Language,
    ui_style::fluent::{BLUE, CANVAS, EDGE, HOVER, INK},
};
use egui::{RichText, Ui};

#[derive(Default)]
pub(super) struct Guide {
    pub tab: Option<u64>,
    language: Language,
}
fn lines(lang: Language) -> impl Iterator<Item = &'static str> {
    let index = if lang == Language::System {
        crate::i18n::current()
    } else {
        lang as u8
    };
    include_str!("guide.txt")
        .lines()
        .filter(|s| !s.is_empty())
        .skip(usize::from(index) * 7)
        .take(7)
}
pub(super) fn title() -> &'static str {
    lines(Language::System)
        .next()
        .and_then(|s| s.split('|').next())
        .unwrap_or("Tasks")
}
const EXAMPLES: [&[&str]; 6] = [
    &["echo Hello\nver"],
    &[],
    &[
        r"GIT  owner/project  main  D:\siteler\project",
        r#"ÇALIŞTIR  "D:\My Jobs\backup.cmd""#,
    ],
    &[r#"echo "Hello {ad}""#, "SELAM  Deniz"],
    &[],
    &[],
];
impl Guide {
    fn show(&mut self, ui: &mut Ui) -> bool {
        let mut back = false;
        let header = lines(self.language)
            .next()
            .unwrap_or_default()
            .split('|')
            .collect::<Vec<_>>();
        let [heading, return_label, copy] = header.as_slice() else {
            return false;
        };
        ui.spacing_mut().item_spacing = egui::vec2(8., 8.);
        ui.horizontal_wrapped(|ui| {
            ui.heading(*heading);
            egui::ComboBox::from_id_salt("task_help_language")
                .selected_text(self.language.label())
                .show_ui(ui, |ui| {
                    for lang in Language::ALL {
                        ui.selectable_value(&mut self.language, lang, lang.label());
                    }
                });
            back = ui.button(*return_label).clicked();
        });
        egui::ScrollArea::vertical()
            .id_salt(("task_guide", self.language as u8))
            .show(ui, |ui| {
                for (index, line) in lines(self.language).skip(1).enumerate() {
                    let Some((section, info)) = line.split_once('|') else {
                        continue;
                    };
                    super::ui::block(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.colored_label(
                                BLUE,
                                RichText::new(format!("{:02}", index + 1)).strong(),
                            );
                            ui.label(RichText::new(section).strong().color(INK).size(16.));
                        });
                        ui.add(egui::Label::new(info).wrap().selectable(true));
                        for example in EXAMPLES[index] {
                            egui::Frame::new()
                                .fill(HOVER)
                                .inner_margin(7)
                                .stroke((1., EDGE))
                                .corner_radius(5)
                                .show(ui, |ui| {
                                    ui.set_min_width(ui.available_width());
                                    ui.horizontal_wrapped(|ui| {
                                        if ui.small_button(*copy).clicked() {
                                            ui.ctx().copy_text((*example).into());
                                        }
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(*example).monospace().color(INK),
                                            )
                                            .selectable(true)
                                            .wrap(),
                                        );
                                    });
                                });
                        }
                    });
                }
            });
        back
    }
}
impl RustdownApp {
    pub(super) fn open_job_guide(&mut self) {
        if let Some(index) = self.jobs.guide.tab.and_then(|id| self.tab_index(id)) {
            self.activate_tab(index);
        } else {
            let tab = Tab {
                connection: Some(title().into()),
                ..Tab::default()
            };
            self.jobs.guide.tab = Some(tab.id);
            self.tabs.push(tab);
            self.activate_tab(self.tabs.len() - 1);
        }
        self.focus_editor = false;
    }
    pub(super) fn show_job_guide(&mut self, ctx: &egui::Context) {
        let back = egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(CANVAS).inner_margin(14))
            .show(ctx, |ui| {
                ui.style_mut().visuals = crate::ui_style::notepad_light_visuals();
                if self.dialog_open() {
                    ui.disable();
                }
                self.jobs.guide.show(ui)
            })
            .inner;
        if back {
            self.open_jobs();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_language_has_complete_guide() {
        for lang in Language::ALL {
            let mut parts = lines(lang);
            assert_eq!(parts.next().unwrap_or_default().split('|').count(), 3);
            assert_eq!(
                parts
                    .filter(|line| line
                        .split_once('|')
                        .is_some_and(|(title, body)| !title.is_empty() && !body.is_empty()))
                    .count(),
                6
            );
        }
    }
}
