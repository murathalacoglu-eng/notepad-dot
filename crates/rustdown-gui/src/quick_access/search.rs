use super::{Board, Launcher};
use crate::ui_style::controls::Controls as _;
use egui::Ui;
use notepad_search::{Entry, Key, Options};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Default, PartialEq, Eq)]
pub(crate) enum Host {
    #[default]
    Secondary,
    Starting,
    Active(bool),
}
impl Host {
    pub(crate) const fn primary(&self) -> bool {
        !matches!(self, Self::Secondary)
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Binding {
    #[default]
    Automatic,
    CtrlAlt,
    CtrlShift,
    Button,
    Board,
}
impl Binding {
    fn label(self) -> &'static str {
        match self {
            Self::Automatic => tr!("Auto · Alt+Space", "Otomatik · Alt+Space"),
            Self::CtrlAlt => "Ctrl+Alt+Space",
            Self::CtrlShift => "Ctrl+Shift+Space",
            Self::Button => tr!("Button only", "Yalnızca düğme"),
            Self::Board => tr!("Original Quick Access tab", "Eski Hızlı Erişim sekmesi"),
        }
    }
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
#[allow(clippy::struct_excessive_bools)] // Independent preferences, one per checkbox.
pub(super) struct Settings {
    binding: Binding,
    only_board: bool,
    resume: bool,
    no_history: bool,
    excluded: String,
    folders: Vec<PathBuf>,
    skip_standard: bool,
}
impl Settings {
    fn roots(&self) -> Vec<PathBuf> {
        if self.only_board {
            return Vec::new();
        }
        let mut roots = self.folders.clone();
        if !self.skip_standard {
            static STANDARD: std::sync::OnceLock<Vec<PathBuf>> = std::sync::OnceLock::new();
            let standard = STANDARD.get_or_init(|| {
                [
                    dirs::desktop_dir(),
                    dirs::document_dir(),
                    dirs::download_dir(),
                ]
                .into_iter()
                .flatten()
                .collect()
            });
            for path in standard {
                if !roots.contains(path) {
                    roots.push(path.clone());
                }
            }
        }
        roots
    }
    pub(super) const fn use_card(&self) -> bool {
        !matches!(self.binding, Binding::Board)
    }
    pub(super) const fn automatic(&self) -> bool {
        matches!(self.binding, Binding::Automatic)
    }
}
impl Board {
    fn search_options(&self, default_key: bool) -> Options {
        let prefs = &self.search;
        let key = match prefs.binding {
            Binding::Automatic if default_key => Key::Auto,
            Binding::CtrlAlt => Key::CtrlAlt,
            Binding::CtrlShift => Key::CtrlShift,
            _ => Key::Off,
        };
        let entries = self
            .slots()
            .filter_map(|(slot, link)| {
                let group = &self.groups[slot.0];
                if group.skip_search {
                    return None;
                }
                Some(Entry {
                    path: link.path.to_string_lossy().into_owned(),
                    name: link.label.clone(),
                    group: group.title(slot.0).to_owned(),
                    last: link.usage.last,
                    count: link.usage.count,
                })
            })
            .collect();
        Options {
            key,
            entries,
            only_favorites: prefs.only_board,
            resume: prefs.resume && !prefs.no_history,
            no_history: prefs.no_history,
            recent_first: !self.frequent,
            excluded: prefs.excluded.clone(),
            folders: prefs.roots(),
        }
    }
}

impl Launcher {
    pub(super) fn sync_search(&self) {
        if self.search_host.primary() {
            notepad_search::configure(
                self.board
                    .search_options(self.search_host != Host::Active(false)),
            );
        }
    }
    pub(super) fn search_controls(&mut self, ui: &mut Ui) -> bool {
        if !self.search_host.primary() {
            return false;
        }
        let mut changed = false;
        let key = notepad_search::shortcut().unwrap_or("");
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.;
            let title = tr!("Search", "Hızlı ara");
            if ui
                .button(format!("{title}  {key}"))
                .on_hover_text(tr!(
                    "Search shortcuts, apps and files",
                    "Kısayol, uygulama ve dosya ara"
                ))
                .clicked()
            {
                notepad_search::toggle(false);
            }
            ui.menu_button("⚙", |ui| {
                changed |= self.search_settings(ui, key);
            })
            .response
            .on_hover_text(tr!("Search settings", "Arama ayarları"));
        });
        changed
    }
    fn search_settings(&mut self, ui: &mut Ui, key: &str) -> bool {
        let mut changed = false;
        ui.set_width(315.);
        ui.strong(tr!("Quick search", "Hızlı arama"));
        let prefs = &mut self.board.search;
        let original = prefs.binding;
        crate::ui_style::controls::Choice::from_id_salt("search_binding")
            .width(288.)
            .selected_text(prefs.binding.label())
            .show_ui(ui, |ui| {
                for b in [
                    Binding::Automatic,
                    Binding::CtrlAlt,
                    Binding::CtrlShift,
                    Binding::Button,
                    Binding::Board,
                ] {
                    ui.selectable_value(&mut prefs.binding, b, b.label());
                }
            });
        changed |= original != prefs.binding;
        if prefs.binding == Binding::Automatic && key == "Ctrl+Alt+Space" {
            ui.weak(tr!(
                "Alt+Space is taken. Use Ctrl+Alt+Space.",
                "Alt+Space kullanımda. Ctrl+Alt+Space ile açın."
            ));
        } else if key.is_empty()
            && matches!(
                prefs.binding,
                Binding::Automatic | Binding::CtrlAlt | Binding::CtrlShift
            )
        {
            ui.weak(tr!(
                "Shortcut unavailable. Use the button.",
                "Kısayol kullanılamıyor. Hızlı ara düğmesini kullanın."
            ));
        }
        ui.separator();
        changed |= ui
            .check(
                &mut prefs.only_board,
                tr!("Only Quick Access", "Yalnızca Hızlı Erişim"),
            )
            .changed();
        changed |= ui
            .check(
                &mut prefs.no_history,
                tr!(
                    "Hide and pause file history",
                    "Dosya geçmişini gizle ve durdur"
                ),
            )
            .changed();
        changed |= ui
            .add_enabled(
                !prefs.no_history,
                crate::ui_style::controls::Check::new(
                    &mut prefs.resume,
                    tr!("Resume previous query", "Son aramayı hatırla"),
                ),
            )
            .changed();
        ui.collapsing(tr!("Priority groups", "Öncelikli gruplar"), |ui| {
            egui::ScrollArea::vertical()
                .max_height(135.)
                .show(ui, |ui| {
                    for (i, g) in self.board.groups.iter_mut().enumerate() {
                        let mut included = !g.skip_search;
                        if ui
                            .check(
                                &mut included,
                                format!("{}  ·  {}", g.title(i), g.links.len()),
                            )
                            .changed()
                        {
                            g.skip_search = !included;
                            changed = true;
                        }
                    }
                });
        });
        if !prefs.only_board {
            ui.collapsing(tr!("Files and folders", "Dosyalar ve klasörler"), |ui| {
                let mut standard = !prefs.skip_standard;
                if ui
                    .check(
                        &mut standard,
                        tr!(
                            "Desktop, Documents, Downloads",
                            "Masaüstü, Belgeler, İndirilenler"
                        ),
                    )
                    .changed()
                {
                    prefs.skip_standard = !standard;
                    changed = true;
                }
                ui.weak(tr!(
                    "WinRust indexes are used when available.",
                    "Varsa WinRust disk dizini de kullanılır."
                ));
                let mut remove = None;
                for (i, folder) in prefs.folders.iter().enumerate() {
                    ui.horizontal(|ui| {
                        if ui.small_button("×").clicked() {
                            remove = Some(i);
                        }
                        ui.add(egui::Label::new(folder.display().to_string()).truncate())
                            .on_hover_text(folder.display().to_string());
                    });
                }
                if let Some(i) = remove {
                    prefs.folders.remove(i);
                    changed = true;
                }
                ui.horizontal(|ui| {
                    if ui.button(tr!("+ Folder", "+ Klasör")).clicked()
                        && let Some(dir) = rfd::FileDialog::new().pick_folder()
                        && !prefs.folders.contains(&dir)
                    {
                        prefs.folders.push(dir);
                        changed = true;
                    }
                    if (standard || !prefs.folders.is_empty())
                        && ui.button(tr!("Refresh", "Yenile")).clicked()
                    {
                        notepad_search::refresh_folders();
                    }
                });
                ui.label(tr!(
                    "Exclude from file results, one per line",
                    "Dosya sonuçlarında gizle, her satıra bir ad veya yol"
                ));
                changed |= ui
                    .add(
                        egui::TextEdit::multiline(&mut prefs.excluded)
                            .desired_rows(3)
                            .hint_text("node_modules\nD:\\Temp"),
                    )
                    .changed();
            });
        }
        ui.separator();
        if ui.button(tr!("Run…", "Çalıştır…")).clicked() {
            ui.close();
            notepad_search::toggle(true);
        }
        ui.weak(tr!(
            "Enter opens · Ctrl+Enter reveals · Esc closes",
            "Enter açar · Ctrl+Enter klasörde gösterir · Esc kapatır"
        ));

        changed
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn search_migrates_and_persists_options() -> Result<(), Box<dyn std::error::Error>> {
        let mut board: Board =
            toml::from_str("[[groups]]\nname='Tools'\nlinks=[{label='Work',path='C:\\work'}]")?;
        assert_eq!(board.search_options(true).entries[0].group, "Tools");
        assert!(board.search_options(true).key == Key::Auto);
        assert!(board.search_options(false).key == Key::Off);
        board.groups[0].skip_search = true;
        board.search.only_board = true;
        let restored: Board = toml::from_str(&toml::to_string(&board)?)?;
        let options = restored.search_options(true);
        assert!(options.only_favorites && options.entries.is_empty());
        Ok(())
    }
}
