//! F1 reads the dispatch table, including user overrides and extra tools.
use crate::{AppCommand, RustdownApp, commands, shortcuts};
use eframe::egui;

#[derive(Default)]
pub(crate) struct Help {
    pub(crate) open: bool,
    guide: bool,
    search: String,
}

fn actions(ctx: &egui::Context) -> Vec<(String, &'static str)> {
    let mut bindings = commands::bound_shortcuts();
    shortcuts::map_table(ctx, &mut bindings);
    bindings.extend(commands::editor_handled_shortcuts());
    let mut rows: Vec<_> = bindings
        .into_iter()
        .map(|(k, c)| (shortcuts::display(ctx, k), shortcuts::name(&c)))
        .collect();
    rows.extend([
        (
            "Tab".into(),
            tr!(
                "Accept suggestion or indent",
                "Öneriyi kabul et veya girinti ekle"
            ),
        ),
        (
            "Shift+Tab".into(),
            tr!("Decrease indent", "Girintiyi azalt"),
        ),
        (
            "F2".into(),
            tr!(
                "Rename file or folder",
                "Dosya veya klasörü yeniden adlandır"
            ),
        ),
        (
            "Delete".into(),
            tr!("Delete file or folder", "Dosya veya klasörü sil"),
        ),
        (
            "Shift+← / →".into(),
            tr!("Extend selection", "Seçimi genişlet"),
        ),
        ("Ctrl+Shift+Z".into(), shortcuts::name(&AppCommand::Redo)),
        ("Esc".into(), tr!("Cancel", "İptal")),
    ]);
    rows.sort_by_cached_key(|(_, name)| name.to_lowercase());
    rows
}

fn guide() -> [(&'static str, &'static str, AppCommand); 9] {
    use AppCommand as C;
    [
        (
            tr!("Open…", "Aç…"),
            tr!(
                "Open any file. Click an image or PDF to use the system viewer.",
                "Tüm dosyaları görebilirsiniz. Resim ve PDF’ler tıklayınca sistem görüntüleyicisinde açılır."
            ),
            C::OpenDialog,
        ),
        (
            tr!("Switch view", "Görünümü değiştir"),
            tr!(
                "Switch between editing, source, split view and preview for Markdown.",
                "Markdown belgelerinde düzenleme, kaynak, bölünmüş görünüm ve önizleme arasında geçiş yapın."
            ),
            C::CycleMode,
        ),
        (
            tr!("Quick open…", "Hızlı aç…"),
            tr!(
                "Search by file name. Large files open in pages for searching and editing.",
                "Dosya adına göre arayın. Büyük dosyalar arama ve düzenleme için sayfalar halinde açılır."
            ),
            C::QuickOpen,
        ),
        (
            tr!("Keyboard shortcuts", "Klavye kısayolları"),
            tr!(
                "Search for a command or change its shortcut in Settings.",
                "Komut arayın veya Ayarlar’dan kısayolunu değiştirin."
            ),
            C::Tool(crate::editing::Tool::Palette),
        ),
        (
            tr!("Select all occurrences", "Tüm eşleşmeleri seç"),
            tr!(
                "Select a word to edit all matches together. Shift and arrows extend each selection.",
                "Bir sözcüğü seçip tüm eşleşmeleri birlikte düzenleyin. Shift ve oklarla her seçimi genişletin."
            ),
            C::SelectOccurrences,
        ),
        (
            tr!(
                "Accept suggestion or indent",
                "Öneriyi kabul et veya girinti ekle"
            ),
            tr!(
                "Tab accepts the highlighted suggestion. Drop a file into code to insert its path.",
                "Tab vurgulanan öneriyi kabul eder. Yolunu eklemek için dosyayı kodun üzerine bırakın."
            ),
            C::Tool(crate::editing::Tool::Complete),
        ),
        (
            tr!("Spelling languages", "Yazım denetimi dilleri"),
            tr!(
                "In View, choose two dictionaries. Right-click an underlined word for suggestions.",
                "Görünüm’den iki sözlük seçin. Öneriler için altı çizili sözcüğe sağ tıklayın."
            ),
            C::ToggleSpellCheck,
        ),
        (
            tr!("Word wrap", "Satır kaydırma"),
            tr!(
                "Toggle line numbers and wrapping in View. Pin a folder panel to keep it open.",
                "Görünüm’den satır numaralarını ve kaydırmayı ayarlayın. Açık kalması için klasör panelini sabitleyin."
            ),
            C::ToggleWordWrap,
        ),
        (
            "FTP / SFTP · SSH",
            tr!(
                "Double-click a remote file to edit text or preview images and PDFs. Drop files to upload. Use SSH for commands.",
                "Uzak dosyaya çift tıklayın. Metinler düzenleme, resimler ve PDF’ler önizleme sekmesinde açılır. Yüklemek için sürükleyip bırakın. Komutlar için SSH kullanın."
            ),
            #[cfg(windows)]
            C::ToggleSsh,
            #[cfg(not(windows))]
            C::ToggleSpellCheck,
        ),
    ]
}

impl RustdownApp {
    pub(crate) fn open_help(&mut self) {
        self.help = Help {
            open: true,
            ..Default::default()
        };
    }
    pub(crate) fn help_button(&mut self, ui: &mut egui::Ui, size: egui::Vec2) {
        let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click());
        let color = ui.visuals().text_color();
        if r.hovered() || self.help.open {
            ui.painter().rect_filled(
                rect,
                4.,
                crate::ui_style::subtle_fill(ui.visuals(), r.is_pointer_button_down_on()),
            );
        }
        ui.painter().circle_stroke(rect.center(), 8., (1.35, color));
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "?",
            egui::FontId::proportional(14.),
            color,
        );
        if r.clicked() {
            if self.help.open {
                self.help.open = false;
            } else {
                self.open_help();
            }
        }
        let mut hint = shortcuts::name(&AppCommand::Help).to_owned();
        if let Some(key) = self.shortcuts.shortcut_for(&AppCommand::Help) {
            hint.push_str("  ·  ");
            hint.push_str(&shortcuts::display(ui.ctx(), key));
        }
        r.on_hover_text(hint);
    }
    pub(crate) fn show_help(&mut self, ctx: &egui::Context) {
        if !self.help.open {
            return;
        }
        self.shortcuts.sync(ctx);
        let mut open = true;
        let mut change = false;
        let label = shortcuts::name(&AppCommand::Help);
        let state = &mut self.help;
        egui::Window::new(label)
            .id("quick_help".into())
            .open(&mut open)
            .collapsible(false)
            .default_size([560., 480.])
            .min_width(290.)
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let changed = ui
                        .selectable_value(
                            &mut state.guide,
                            false,
                            tr!("Keyboard shortcuts", "Klavye kısayolları"),
                        )
                        .changed();
                    let guide_changed = ui
                        .selectable_value(
                            &mut state.guide,
                            true,
                            tr!("Quick guide", "Kısa kılavuz"),
                        )
                        .changed();
                    if changed || guide_changed {
                        state.search.clear();
                    }
                });
                ui.add_space(5.);
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut state.search)
                            .hint_text(tr!("Search", "Ara"))
                            .desired_width((ui.available_width() - 100.).max(90.)),
                    );
                    if !state.guide {
                        change = ui.button(tr!("Edit", "Düzenle")).clicked();
                    }
                });
                ui.separator();
                let normalize = |s: &str| s.trim().to_lowercase().replace(['\u{307}', ' '], "");
                let q = normalize(&state.search);
                let matches = |s: &str| q.is_empty() || normalize(s).contains(&q);
                egui::ScrollArea::vertical()
                    .id_salt(("help_rows", state.guide, &q))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let mut found = false;
                        if state.guide {
                            for (title, body, c) in guide() {
                                if !matches(title) && !matches(body) {
                                    continue;
                                }
                                found = true;
                                ui.add_space(6.);
                                ui.horizontal_wrapped(|ui| {
                                    ui.strong(title);
                                    if let Some(key) = self.shortcuts.shortcut_for(&c) {
                                        ui.code(shortcuts::display(ctx, key));
                                    }
                                });
                                ui.label(body);
                                ui.add_space(6.);
                                ui.separator();
                            }
                        } else {
                            for (key, action) in actions(ctx) {
                                if !matches(action) && !matches(&key) {
                                    continue;
                                }
                                found = true;
                                ui.horizontal(|ui| {
                                    let width = (ui.available_width() * 0.40).min(185.);
                                    ui.allocate_ui_with_layout(
                                        egui::vec2(width, 26.),
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| {
                                            ui.code(key);
                                        },
                                    );
                                    ui.label(action);
                                });
                            }
                        }
                        if !found {
                            ui.weak(tr!("No results", "Sonuç yok"));
                        }
                    });
            });
        state.open = open && !change && !ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if change {
            self.shortcuts.open = true;
        } else if !state.open {
            self.focus_editor = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shortcuts_and_guide_have_complete_catalogs() {
        crate::i18n::Language::English.apply();
        let ctx = egui::Context::default();
        let mut labels = actions(&ctx)
            .into_iter()
            .map(|(_, name)| name)
            .collect::<Vec<_>>();
        for (title, body, _) in guide() {
            labels.extend([title, body]);
        }
        let missing: Vec<_> = labels
            .into_iter()
            .filter(|s| {
                !matches!(*s, "CMD" | "SSH" | "FTP / SFTP · SSH")
                    && crate::translations::MESSAGES
                        .binary_search_by_key(s, |(key, _)| *key)
                        .is_err()
            })
            .collect();
        assert!(missing.is_empty(), "{missing:?}");
    }
    #[test]
    fn help_icon_and_f1_open_the_shortcuts_first() {
        let mut app = RustdownApp::default();
        let mut ui = crate::test_harness::Harness::new();
        ui.click_text(&mut app, "?");
        assert!(app.help.open && !app.help.guide);
        let ctx = &ui.ctx;
        let input = crate::diagnostics::diagnostics_raw_input();
        for _ in 0..3 {
            let _ = ctx.run(input.clone(), |ctx| app.show_help(ctx));
        }
        let frame = ctx.run(input.clone(), |ctx| app.show_help(ctx));
        assert!(crate::test_harness::find_text(&frame, "Kısa kılavuz").is_some());
        app.help.open = false;
        app.help.guide = true;
        let mut raw = input;
        raw.events.push(egui::Event::Key {
            key: egui::Key::F1,
            modifiers: egui::Modifiers::NONE,
            pressed: true,
            repeat: false,
            physical_key: None,
        });
        let _ = ctx.run(raw, |ctx| app.handle_keyboard_shortcuts(ctx));
        assert!(app.help.open && !app.help.guide);
    }
    #[test]
    fn every_registered_key_has_an_action() {
        let ctx = egui::Context::default();
        let mut commands = commands::bound_shortcuts();
        commands.extend(commands::editor_handled_shortcuts());
        for (_, cmd) in &commands {
            assert_ne!(shortcuts::name(cmd), "—", "{cmd:?}");
        }
        assert!(actions(&ctx).len() >= commands.len());
    }
}
