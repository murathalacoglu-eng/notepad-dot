use crate::ui_style::controls::Controls as _;
use crate::{
    RustdownApp,
    dialog::{self, Role},
    win_ffi::desktop,
};
use egui::{RichText, Ui};
use serde::{Deserialize, Serialize};

pub(crate) const NAMES: [&str; 6] = [
    "Renk seçici",
    "Ekran cetveli",
    "Metin yakala (OCR)",
    "Pano geçmişi",
    "Alan yakala",
    "Tam ekran kaydet",
];
const MODS: [(u32, &str); 7] = [
    (4, "Shift"),
    (1, "Alt"),
    (3, "Ctrl+Alt"),
    (5, "Alt+Shift"),
    (6, "Ctrl+Shift"),
    (12, "Win+Shift"),
    (7, "Ctrl+Alt+Shift"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Binding {
    pub enabled: bool,
    pub modifiers: u32,
    pub key: u8,
}
fn key_name(key: u8) -> String {
    match key {
        112..=123 => format!("F{}", key - 111),
        44 => "PrtSc".into(),
        _ => char::from(key).to_string(),
    }
}
impl Binding {
    pub(crate) fn label(self) -> String {
        let mods = MODS
            .iter()
            .find(|(m, _)| *m == self.modifiers)
            .map_or("?", |(_, s)| *s);
        format!("{mods}+{}", key_name(self.key))
    }
    fn draw(&mut self, ui: &mut Ui, i: usize) {
        ui.horizontal_wrapped(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(165., 28.),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_min_width(165.);
                    ui.check(&mut self.enabled, NAMES[i]);
                },
            );
            crate::ui_style::controls::Choice::from_id_salt(("desk_mod", i))
                .width(129.)
                .selected_text(
                    MODS.iter()
                        .find(|(m, _)| *m == self.modifiers)
                        .map_or("?", |(_, s)| *s),
                )
                .show_ui(ui, |ui| {
                    for (value, label) in MODS {
                        ui.selectable_value(&mut self.modifiers, value, label);
                    }
                });
            crate::ui_style::controls::Choice::from_id_salt(("desk_key", i))
                .width(68.)
                .selected_text(key_name(self.key))
                .show_ui(ui, |ui| {
                    for ch in (b'A'..=b'Z').chain(112..=123).chain([44]) {
                        ui.selectable_value(&mut self.key, ch, key_name(ch));
                    }
                });
            if self.enabled {
                if desktop::registered(i) {
                    ui.colored_label(egui::Color32::from_rgb(24, 155, 94), "●  Hazır");
                } else {
                    ui.colored_label(ui.visuals().warn_fg_color, "●  Kullanılamıyor");
                }
            } else {
                ui.weak("Kapalı");
            }
        });
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub(crate) struct Settings {
    pub keys: [Binding; 4],
    pub capture: Capture,
    #[serde(default)]
    clipboard_v2: bool,
    #[serde(default)]
    history_version: u8,
    #[serde(default)]
    capture_v2: bool,
    pub limit: usize,
    pub minutes: u32,
    pub format: usize,
    pub language: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            keys: [b'C', b'M', b'T', b'V'].map(|key| Binding {
                enabled: true,
                modifiers: if key == b'V' { 6 } else { 1 },
                key,
            }),
            capture: Capture::default(),
            clipboard_v2: true,
            history_version: 1,
            capture_v2: true,
            limit: 20,
            minutes: 120,
            format: 0,
            language: String::new(),
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
#[allow(clippy::struct_excessive_bools)] // Independent user preferences.
pub(crate) struct Capture {
    pub keys: [Binding; 2],
    pub folder: std::path::PathBuf,
    pub jpeg: bool,
    pub quality: u8,
    pub remember: bool,
    pub auto_copy: bool,
    pub cursor: bool,
    pub notices: bool,
}
impl Default for Capture {
    fn default() -> Self {
        Self {
            keys: [113, 112].map(|key| Binding {
                enabled: true,
                modifiers: 4,
                key,
            }),
            folder: dirs::desktop_dir().unwrap_or_default(),
            jpeg: true,
            quality: 80,
            remember: true,
            auto_copy: false,
            cursor: false,
            notices: true,
        }
    }
}
impl Capture {
    fn draw(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.label("Dosya biçimi");
            ui.selectable_value(&mut self.jpeg, true, "JPG");
            ui.selectable_value(&mut self.jpeg, false, "PNG");
            if self.jpeg {
                ui.label("JPG kalitesi");
                ui.add(egui::DragValue::new(&mut self.quality).range(1..=100));
            }
        });
        if self.jpeg {
            ui.weak("Özgün çözünürlük · JPG kayıplı sıkıştırır. Küçük dosyalar için 80 önerilir.");
        } else {
            ui.weak("Özgün çözünürlük · PNG tüm pikselleri kayıpsız korur. Yazı ve arayüzler için uygundur.");
        }
        ui.horizontal(|ui| {
            if ui.button("Klasör seç…").clicked()
                && let Some(dir) = rfd::FileDialog::new()
                    .set_directory(&self.folder)
                    .pick_folder()
            {
                self.folder = dir;
            }
            let path = self.folder.display().to_string();
            ui.add(egui::Label::new(&path).truncate())
                .on_hover_text(path);
        });
        ui.horizontal_wrapped(|ui| {
            ui.check(&mut self.notices, "Kaydetme bildirimi");
            ui.check(&mut self.cursor, "İmleci göster");
            ui.check(&mut self.remember, "Son alanı hatırla");
            ui.check(&mut self.auto_copy, "Seçince kopyala");
        });
        ui.weak("Ctrl+C her zaman tam boyutta kopyalar. Ctrl+S klasöre kaydeder. İnternete yükleme yapılmaz.");
    }
}
impl Settings {
    pub(crate) fn bindings(&self) -> impl Iterator<Item = &Binding> {
        self.keys.iter().chain(&self.capture.keys)
    }
    pub(crate) fn normalize(&mut self) {
        if self.history_version == 0 {
            if (self.limit, self.minutes) == (10, 60) {
                self.limit = 20;
                self.minutes = 120;
            }
            self.history_version = 1;
        }
        if !self.capture_v2 {
            self.capture.remember = true;
            self.capture_v2 = true;
        }
        if !self.clipboard_v2 {
            if self.keys[3].key == b'V' && self.keys[3].modifiers == 12 {
                self.keys[3] = Self::default().keys[3];
            }
            self.clipboard_v2 = true;
        }
        for (i, b) in self
            .keys
            .iter_mut()
            .chain(&mut self.capture.keys)
            .enumerate()
        {
            if (!(b.key.is_ascii_uppercase() || matches!(b.key, 44 | 112..=123))
                || !MODS.iter().any(|(m, _)| *m == b.modifiers))
                && let Some(default) = Self::default().bindings().nth(i)
            {
                *b = *default;
            }
        }
        self.capture.quality = self.capture.quality.clamp(1, 100);
        self.limit = self.limit.clamp(1, 100);
        self.minutes = self.minutes.clamp(1, 1440);
        self.format = self.format.min(2);
    }
    fn shortcuts(&mut self, ui: &mut Ui, languages: &mut Vec<(String, String)>) {
        ui.label("Kısayollar diğer uygulamalarda ve sistem tepsisinde de çalışır. Esc işlemi iptal eder.");
        for (i, b) in self
            .keys
            .iter_mut()
            .chain(&mut self.capture.keys)
            .enumerate()
        {
            b.draw(ui, i);
        }
        if self
            .bindings()
            .enumerate()
            .any(|(i, b)| b.enabled && !desktop::registered(i))
        {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                "Kısayol kullanımda olabilir. Diğer uygulama bıraktığında otomatik denenir.",
            );
        }
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            ui.strong("Renk biçimi");
            for (i, fmt) in ["HEX", "RGB", "HSL"].iter().enumerate() {
                ui.selectable_value(&mut self.format, i, *fmt);
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.strong("OCR dili").on_hover_text(
                "OCR için seçtiğiniz dilin metin tanıma paketi Windows’ta kurulu olmalıdır.",
            );
            let caption = if self.language.is_empty() {
                "Windows tercihi"
            } else {
                languages
                    .iter()
                    .find(|(id, _)| id == &self.language)
                    .map_or("Dil paketi eksik", |(_, label)| label)
            };
            crate::ui_style::controls::Choice::from_id_salt("ocr_language")
                .selected_text(caption)
                .width(205.)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.language, String::new(), "Windows tercihi");
                    for (id, label) in languages.iter() {
                        ui.selectable_value(&mut self.language, id.clone(), label);
                    }
                });
            if ui.button("Yenile").clicked() {
                *languages = desktop::languages();
            }
            if ui.link("Windows dil ayarları").clicked() {
                let _ = crate::win_ffi::shell_open("ms-settings:regionlanguage");
            }
        });
        if languages.is_empty()
            || (!self.language.is_empty() && !languages.iter().any(|(id, _)| id == &self.language))
        {
            ui.colored_label(ui.visuals().warn_fg_color, "OCR dili bulunamadı. Windows’ta dilin metin tanıma paketini kurup Yenile’ye basın.");
        }
    }
    fn history(&mut self, ui: &mut Ui) {
        ui.check(&mut self.keys[3].enabled, "Pano geçmişini etkinleştir");
        ui.label("Açtıktan sonra kopyaladığınız en fazla 2 MB boyutundaki metinler ve resimler bellekte tutulur. Hassas işaretli içerikler atlanır. İşaretlenmeyen parolalar kaydedilebilir.");
        ui.add_enabled_ui(self.keys[3].enabled, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label("En fazla");
                ui.add(egui::DragValue::new(&mut self.limit).range(1..=100));
                ui.label("kayıt  ·  Saklama süresi");
                ui.add(
                    egui::DragValue::new(&mut self.minutes)
                        .range(1..=1440)
                        .suffix(" dk"),
                );
            });
            ui.horizontal_wrapped(|ui| {
                if ui.button("Geçmişi temizle").clicked() {
                    desktop::clear();
                }
                ui.weak(format!("{} kayıt · Kapatınca temizlenir", desktop::count()));
            });
        });
        ui.weak("Windows’un kendi pano geçmişi ve eşitleme ayarları ayrıdır.");
    }
}

#[derive(Default, Clone, Copy, PartialEq, Eq, Hash)]
enum Page {
    #[default]
    Shortcuts,
    Screenshot,
    History,
}
#[derive(Default)]
pub(crate) struct Panel {
    pub settings: Settings,
    pub open: bool,
    languages: Option<Vec<(String, String)>>,
    page: Page,
}
impl Panel {
    pub(crate) fn new(mut settings: Settings) -> Self {
        settings.normalize();
        Self {
            settings,
            ..Self::default()
        }
    }
}
impl RustdownApp {
    pub(crate) fn desktop_settings(&mut self, ctx: &egui::Context) {
        if !self.desktop.open {
            return;
        }
        let old = self.desktop.settings.clone();
        let primary = self.windows.is_primary();
        let result = dialog::show_wide(
            ctx,
            "desktop_tools",
            590.,
            tr!("Desktop tools", "Masaüstü Araçları"),
            |ui| {
                if !primary {
                    ui.label(RichText::new("Ayarlar için ana pencereyi kullanın.").strong());
                    return;
                }
                ui.spacing_mut().item_spacing = egui::vec2(8., 7.);
                ui.spacing_mut().interact_size.y = 28.;
                ui.horizontal_wrapped(|ui| {
                    ui.selectable_value(
                        &mut self.desktop.page,
                        Page::Shortcuts,
                        "Kısayollar ve OCR",
                    );
                    ui.selectable_value(
                        &mut self.desktop.page,
                        Page::Screenshot,
                        "Ekran görüntüsü",
                    );
                    ui.selectable_value(&mut self.desktop.page, Page::History, "Pano geçmişi");
                });
                ui.separator();
                egui::ScrollArea::vertical()
                    .id_salt(("desktop_page", self.desktop.page))
                    .max_height((ctx.content_rect().height() - 208.).max(130.))
                    .show(ui, |ui| {
                        let settings = &mut self.desktop.settings;
                        match self.desktop.page {
                            Page::Shortcuts => {
                                let languages = self
                                    .desktop
                                    .languages
                                    .get_or_insert_with(desktop::languages);
                                settings.shortcuts(ui, languages);
                            }
                            Page::Screenshot => settings.capture.draw(ui),
                            Page::History => settings.history(ui),
                        }
                        ui.separator();
                        if ui.button("Tüm araçları varsayılana döndür").clicked() {
                            self.desktop.settings = Settings::default();
                        }
                    });
            },
            &[("Tamam", Role::Primary)],
            Some(0),
        );
        if self.desktop.settings != old {
            desktop::configure(&self.desktop.settings);
            self.save_preferences();
        }
        if result.is_some() {
            self.desktop.open = false;
            self.desktop.languages = None;
        }
    }
}
#[test]
fn defaults_and_validation() {
    let mut settings = Settings::default();
    assert!(settings.keys[3].enabled);
    assert_eq!((settings.limit, settings.minutes), (20, 120));
    assert_eq!(
        settings.keys.map(Binding::label),
        ["Alt+C", "Alt+M", "Alt+T", "Ctrl+Shift+V"]
    );
    settings.keys[3].key = 0;
    settings.keys[3].enabled = true;
    settings.limit = usize::MAX;
    settings.normalize();
    assert!(settings.keys[3] == Settings::default().keys[3] && settings.limit == 100);
}

#[test]
fn old_clipboard_defaults_migrate_only_once() -> Result<(), serde_json::Error> {
    let mut old: Settings = serde_json::from_str(r#"{"limit":10,"minutes":60}"#)?;
    old.normalize();
    assert_eq!((old.limit, old.minutes), (20, 120));
    old.limit = 10;
    old.minutes = 60;
    let mut saved: Settings = serde_json::from_str(&serde_json::to_string(&old)?)?;
    saved.normalize();
    assert_eq!((saved.limit, saved.minutes), (10, 60));
    let mut custom: Settings = serde_json::from_str(r#"{"limit":10,"minutes":90}"#)?;
    custom.normalize();
    assert_eq!((custom.limit, custom.minutes), (10, 90));
    Ok(())
}

#[test]
fn clipboard_migrates_once_and_respects_custom_keys() -> Result<(), Box<dyn std::error::Error>> {
    let mut old = Settings::default();
    old.keys[3] = Binding {
        enabled: false,
        modifiers: 12,
        key: b'V',
    };
    let mut serialized = serde_json::to_value(old)?;
    serialized
        .as_object_mut()
        .ok_or("settings")?
        .remove("clipboard_v2");
    let mut upgraded: Settings = serde_json::from_value(serialized.clone())?;
    upgraded.normalize();
    assert!(upgraded.keys[3].enabled);
    assert_eq!(upgraded.keys[3].label(), "Ctrl+Shift+V");
    upgraded.keys[3].enabled = false;
    let mut restored: Settings = serde_json::from_value(serde_json::to_value(upgraded)?)?;
    restored.normalize();
    assert!(!restored.keys[3].enabled);
    let mut custom: Settings = serde_json::from_value(serialized)?;
    custom.keys[3].key = b'J';
    custom.normalize();
    assert_eq!(custom.keys[3].label(), "Win+Shift+J");
    Ok(())
}

#[test]
fn selected_language_and_limits_survive_restart() -> Result<(), Box<dyn std::error::Error>> {
    let (mut app, _tx) = crate::windows_integration::tests::primary_app();
    app.desktop.settings.language = "de-DE".into();
    app.desktop.settings.limit = 15;
    app.desktop.settings.minutes = 90;
    app.desktop.settings.capture.quality = 97;
    let serialized = toml::to_string(&app.preferences())?;
    let prefs: crate::preferences::UserPreferences = toml::from_str(&serialized)?;
    let mut panel = Panel::new(prefs.desktop_tools);
    assert_eq!(panel.settings, app.desktop.settings);
    panel.open = true;
    panel.languages = Some(vec![
        ("tr".into(), "Türkçe (tr)".into()),
        ("de-DE".into(), "Deutsch (de-DE)".into()),
    ]);
    app.desktop = panel;
    let h = crate::test_harness::Harness::new();
    let render = |app: &mut RustdownApp| {
        h.ctx.run(
            egui::RawInput {
                screen_rect: Some(crate::test_harness::SCREEN),
                ..Default::default()
            },
            |ctx| app.desktop_settings(ctx),
        )
    };
    let _ = render(&mut app);
    let output = render(&mut app);
    for label in [
        "Deutsch (de-DE)",
        "Pano geçmişi",
        "Renk biçimi",
        "Yenile",
        "Ekran görüntüsü",
    ] {
        assert!(
            crate::test_harness::find_text(&output, label).is_some(),
            "{label}"
        );
    }
    for (page, labels) in [
        (
            Page::Screenshot,
            ["JPG", "PNG", "Son alanı hatırla", "JPG kalitesi"],
        ),
        (
            Page::History,
            [
                "Pano geçmişini etkinleştir",
                "En fazla",
                "Geçmişi temizle",
                "kayıt  ·  Saklama süresi",
            ],
        ),
    ] {
        app.desktop.page = page;
        let _ = render(&mut app);
        let out = render(&mut app);
        for label in labels {
            assert!(
                crate::test_harness::find_text(&out, label).is_some(),
                "{label}"
            );
        }
    }
    Ok(())
}
