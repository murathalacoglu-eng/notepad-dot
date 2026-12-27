//! F1 reads the dispatch table, including user overrides and extra tools.
use crate::{AppCommand, RustdownApp, shortcuts};
use eframe::egui;

const BUTTON_ID: &str = "shortcut_keyboard_button";

pub(crate) fn contextual() -> [(&'static str, &'static str); 13] {
    [
        (
            "Tab",
            tr!(
                "Accept suggestion or indent",
                "Öneriyi kabul et veya girinti ekle"
            ),
        ),
        ("Shift+Tab", tr!("Decrease indent", "Girintiyi azalt")),
        (
            "F2",
            tr!(
                "Rename selected file, folder, shortcut, group or connection",
                "Seçili dosya, klasör, kısayol, grup veya bağlantıyı yeniden adlandır"
            ),
        ),
        (
            "Delete",
            tr!("Delete file or folder", "Dosya veya klasörü sil"),
        ),
        ("F5", tr!("Refresh folder", "Klasörü yenile")),
        ("Shift+← / →", tr!("Extend selection", "Seçimi genişlet")),
        ("Ctrl+Shift+Z", shortcuts::name(&AppCommand::Redo)),
        ("Esc", tr!("Cancel", "İptal")),
        (
            "Ctrl+Enter",
            tr!(
                "Run SQL selection or statement",
                "SQL seçimini veya imleçteki ifadeyi çalıştır"
            ),
        ),
        (
            "Ctrl+Shift+Enter",
            tr!("Run SQL script", "SQL betiğini çalıştır"),
        ),
        ("Ctrl+Shift+Space", tr!("SQL suggestions", "SQL önerileri")),
        (
            "Ctrl+S",
            tr!("Review table changes", "Tablo değişikliklerini incele"),
        ),
        (
            "F5",
            tr!("Refresh database page", "Veritabanı sayfasını yenile"),
        ),
    ]
}

pub(crate) fn guide() -> [(&'static str, &'static str, AppCommand); 11] {
    use AppCommand as C;
    [
        (
            tr!("Open…", "Aç…"),
            tr!(
                "Click a local file or double-click a remote file. Audio and video open in the default Windows player. Double-click a saved tab to show the file in its folder.",
                "Yerel dosyaya tek, uzak dosyaya çift tıklayın. Ses ve video dosyaları Windows’un varsayılan oynatıcısında açılır. Dosyayı klasöründe görmek için sekmesine çift tıklayın."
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
            tr!("Search in folder", "Klasörde ara"),
            tr!(
                "Search file and folder names. Click a result to open it. Esc clears the filter.",
                "Dosya ve klasörleri ada göre arayın. Açmak için sonuca tıklayın. Esc filtreyi temizler."
            ),
            C::Explorer(crate::explorer::ExplorerCommand::SearchInFolder(None)),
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
                "Search by command or keys. Click a row and press the new shortcut. Esc cancels.",
                "Komut veya tuş arayın. Satıra tıklayıp yeni tuşlara basın. Esc ile iptal edin."
            ),
            C::Help,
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
            tr!("Code formatting", "Kod biçimlendirme"),
            tr!(
                "Format the selection or the whole file. Undo once to restore it.",
                "Seçimi veya dosyanın tamamını biçimlendirin. Tek seferde geri alabilirsiniz."
            ),
            C::FormatDocument,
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
                "Double-click a remote file to edit text or preview images and PDFs. Drop files to upload. Use SSH for commands. Save sends edits directly to the original server path.",
                "Uzak dosyaya çift tıklayın. Metinler düzenleme, resimler ve PDF’ler önizleme sekmesinde açılır. Yüklemek için sürükleyip bırakın. Komutlar için SSH kullanın. Kaydet, değişiklikleri doğrudan sunucudaki aynı dosyaya gönderir."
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
        self.shortcuts.open_window();
    }

    pub(crate) fn help_button(&mut self, ui: &mut egui::Ui, size: egui::Vec2) {
        let (_, rect) = ui.allocate_space(size);
        let r = ui.interact(rect, egui::Id::new(BUTTON_ID), egui::Sense::click());
        let label = shortcuts::name(&AppCommand::Help);
        r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
        let active = self.shortcuts.open;
        let ink = if active {
            ui.visuals().hyperlink_color
        } else {
            ui.visuals().text_color()
        };
        let painter = ui.painter();
        if r.hovered() || r.has_focus() || active {
            painter.rect_filled(
                rect,
                5.,
                crate::ui_style::subtle_fill(ui.visuals(), r.is_pointer_button_down_on()),
            );
        }
        // A keyboard in line art, including the space bar. No symbol font required.
        let center = rect.center();
        painter.rect_stroke(
            egui::Rect::from_center_size(center, egui::vec2(20., 14.)),
            3.,
            (1.4, ink),
            egui::StrokeKind::Inside,
        );
        for y in [-3., 0.] {
            for x in [-6., -3., 0., 3., 6.] {
                painter.rect_filled(
                    egui::Rect::from_center_size(center + egui::vec2(x, y), egui::vec2(1.7, 1.6)),
                    0.,
                    ink,
                );
            }
        }
        painter.line_segment(
            [center + egui::vec2(-4., 3.), center + egui::vec2(4., 3.)],
            (1.5, ink),
        );
        if r.clicked() {
            if active {
                self.shortcuts.close_window();
            } else {
                self.open_help();
            }
        }
        let mut hint = label.to_owned();
        if let Some(key) = self.shortcuts.shortcut_for(&AppCommand::Help) {
            hint.push_str("  ·  ");
            hint.push_str(&shortcuts::display(ui.ctx(), key));
        }
        r.on_hover_text(hint);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands;
    #[test]
    fn shortcuts_and_guide_have_complete_catalogs() {
        crate::i18n::Language::English.apply();
        let ctx = egui::Context::default();
        let mut labels = shortcuts::catalog_labels(&ctx);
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
        let _ = ui.settle(&mut app);
        let pos = ui
            .ctx
            .read_response(egui::Id::new(BUTTON_ID))
            .map(|r| r.rect.center());
        assert!(pos.is_some());
        ui.click(&mut app, pos.unwrap_or_default());
        assert!(app.shortcuts.open && !app.shortcuts.guide);
        let ctx = &ui.ctx;
        let input = crate::diagnostics::diagnostics_raw_input();
        for _ in 0..3 {
            let _ = ctx.run(input.clone(), |ctx| app.show_shortcuts(ctx));
        }
        let frame = ctx.run(input.clone(), |ctx| app.show_shortcuts(ctx));
        assert!(
            crate::test_harness::find_text(&frame, tr!("Quick guide", "Kısa kılavuz")).is_some()
        );
        app.shortcuts.open = false;
        app.shortcuts.guide = true;
        let mut raw = input;
        raw.events.push(egui::Event::Key {
            key: egui::Key::F1,
            modifiers: egui::Modifiers::NONE,
            pressed: true,
            repeat: false,
            physical_key: None,
        });
        let _ = ctx.run(raw, |ctx| app.handle_keyboard_shortcuts(ctx));
        assert!(app.shortcuts.open && !app.shortcuts.guide);
    }
    #[test]
    fn every_registered_key_has_an_action() {
        let ctx = egui::Context::default();
        let mut commands = commands::bound_shortcuts();
        commands.extend(commands::editor_handled_shortcuts());
        for (_, cmd) in &commands {
            assert_ne!(shortcuts::name(cmd), "—", "{cmd:?}");
        }
        assert!(shortcuts::catalog_labels(&ctx).len() >= commands.len());
    }
}
