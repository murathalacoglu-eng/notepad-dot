use super::{RustdownApp, Tool, parser};
use crate::ui_style::controls::Controls as _;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::Path};
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Preferences {
    pub(super) save: bool,
    default: Style,
    languages: BTreeMap<String, Style>,
    pub(crate) snippets: BTreeMap<String, BTreeMap<String, String>>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Style {
    pub(super) width: u8,
    pub(super) tabs: bool,
    pub(super) columns: u16,
    pub(super) config: bool,
    pub(super) prettier: Prettier,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Prettier {
    pub(super) semi: bool,
    pub(super) single_quote: bool,
}
impl Default for Prettier {
    fn default() -> Self {
        Self {
            semi: true,
            single_quote: false,
        }
    }
}
impl Default for Style {
    fn default() -> Self {
        Self {
            width: 0,
            tabs: false,
            columns: 100,
            config: true,
            prettier: Prettier::default(),
        }
    }
}
impl Preferences {
    pub(super) fn for_lang(&self, lang: &str) -> Style {
        let mut style = self.languages.get(lang).copied().unwrap_or(self.default);
        if style.width == 0 {
            style.width = match lang {
                "Python" | "C#" | "C" | "C++" | "Rust" | "Java" | "PHP" | "Go" => 4,
                _ => 2,
            };
            style.tabs |= lang == "Go";
        }
        style
    }
}
fn read(path: &Path) -> Option<String> {
    use std::io::Read as _;
    let mut file = std::fs::File::open(path).ok()?.take(65537);
    let mut s = String::new();
    file.read_to_string(&mut s).ok()?;
    (s.len() <= 65536).then_some(s)
}
impl Style {
    pub(super) fn unit(self) -> String {
        if self.tabs {
            "\t".into()
        } else {
            " ".repeat(self.width as usize)
        }
    }
    pub(super) fn resolve(&mut self, path: Option<&Path>, custom: Option<crate::editing::Indent>) {
        if self.config
            && let Some(path) = path
        {
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default();
            let mut rules = Vec::new();
            let mut prettier = None;
            for dir in path.ancestors().skip(1) {
                if prettier.is_none() {
                    prettier = [".prettierrc.json", ".prettierrc"].iter().find_map(|f| {
                        serde_json::from_str::<serde_json::Value>(&read(&dir.join(f))?).ok()
                    });
                }
                if let Some(config) = read(&dir.join(".editorconfig")) {
                    let root = config.lines().any(|l| {
                        l.split_once('=')
                            .is_some_and(|(k, v)| k.trim() == "root" && v.trim() == "true")
                    });
                    rules.push(config);
                    if root {
                        break;
                    }
                }
            }
            for config in rules.iter().rev() {
                let mut active = false;
                for l in config.lines().map(str::trim) {
                    if let Some(pattern) = l.strip_prefix('[').and_then(|p| p.strip_suffix(']')) {
                        active = crate::format::section_match(pattern, name);
                    } else if active && let Some((k, v)) = l.split_once('=') {
                        match k.trim() {
                            "indent_style" => self.tabs = v.trim() == "tab",
                            "indent_size" => self.width = v.trim().parse().unwrap_or(self.width),
                            "max_line_length" => {
                                self.columns = v.trim().parse().unwrap_or(self.columns);
                            }
                            _ => {}
                        }
                    }
                }
            }
            if let Some(p) = prettier {
                self.prettier.semi = p["semi"].as_bool().unwrap_or(self.prettier.semi);
                self.prettier.single_quote = p["singleQuote"]
                    .as_bool()
                    .unwrap_or(self.prettier.single_quote);
                if let Some(w) = p["tabWidth"].as_u64() {
                    self.width = w.min(16) as u8;
                }
                if let Some(t) = p["useTabs"].as_bool() {
                    self.tabs = t;
                }
                if let Some(w) = p["printWidth"].as_u64() {
                    self.columns = w.min(500) as u16;
                }
            }
        }
        if let Some(i) = custom {
            self.width = i.width as u8;
            self.tabs = i.tabs;
        }
        self.width = self.width.clamp(1, 16);
        self.columns = self.columns.clamp(40, 500);
    }
}
impl RustdownApp {
    pub(crate) fn default_code_indent(&self, lang: &str) -> crate::editing::Indent {
        let s = self.code.settings.formatting.for_lang(lang);
        crate::editing::Indent {
            width: usize::from(s.width.clamp(1, 16)),
            tabs: s.tabs,
        }
    }
    pub(crate) fn format_settings_item(&mut self, ui: &mut egui::Ui) {
        if crate::menu::plain_row(
            ui,
            tr!("Code formatting", "Kod biçimlendirme"),
            crate::menu::Mark::Action(crate::menu::Symbol::Code),
        ) {
            self.code.formatter.settings = true;
            ui.close();
        }
    }
    pub(super) fn format_settings(&mut self, ctx: &egui::Context) {
        if !self.code.formatter.settings {
            return;
        }
        let lang = self.language();
        let mut open = true;
        let mut update = false;
        let local = self.tab().remote.is_none();
        egui::Window::new(tr!("Code formatting", "Kod biçimlendirme"))
            .id(egui::Id::new("code-format-settings"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                crate::dialog::form(ui);
                let prefs = &mut self.code.settings.formatting;
                ui.horizontal(|ui| {
                    ui.selectable_value(
                        &mut self.code.formatter.per_language,
                        false,
                        tr!("All languages", "Tüm diller"),
                    );
                    ui.selectable_value(&mut self.code.formatter.per_language, true, lang);
                });
                ui.separator();
                let scoped = self.code.formatter.per_language;
                if local
                    && scoped
                    && let Some(exe) = super::tool::tool(lang)
                {
                    let tools = &mut self.code.formatter.external;
                    ui.horizontal(|ui| {
                        let active = tools.contains_key(lang);
                        if ui
                            .selectable_label(!active, tr!("Default", "Varsayılan"))
                            .clicked()
                        {
                            tools.remove(lang);
                        }
                        if ui
                            .selectable_label(active, format!("{exe} …"))
                            .on_hover_text(tr!(
                                "Choose a trusted formatter for this session",
                                "Bu oturum için güvendiğiniz bir biçimlendirici seçin"
                            ))
                            .clicked()
                            && let Some(path) = rfd::FileDialog::new()
                                .set_file_name(exe)
                                .add_filter(exe, &["exe"])
                                .pick_file()
                            && super::tool::valid(&path, lang)
                        {
                            tools.insert(lang.into(), path);
                        }
                    });
                }
                let mut style = if scoped {
                    prefs.languages.get(lang).copied().unwrap_or(prefs.default)
                } else {
                    prefs.default
                };
                ui.horizontal(|ui| {
                    ui.label(tr!("Spaces", "Boşluk"));
                    update |= ui
                        .selectable_value(
                            &mut style.width,
                            0,
                            tr!("Auto detect", "Otomatik algıla"),
                        )
                        .changed();
                    for n in [2, 4, 8] {
                        update |= ui
                            .selectable_value(&mut style.width, n, n.to_string())
                            .changed();
                    }
                    update |= ui.check(&mut style.tabs, "Tab").changed();
                });
                update |= ui
                    .add(
                        egui::Slider::new(&mut style.columns, 40..=240)
                            .text(tr!("Line width", "Satır genişliği")),
                    )
                    .changed();
                update |= ui
                    .check(&mut style.config, ".editorconfig · .prettierrc (JSON)")
                    .changed();
                if update {
                    if scoped {
                        prefs.languages.insert(lang.into(), style);
                    } else {
                        prefs.default = style;
                    }
                }
                update |= ui
                    .check(
                        &mut prefs.save,
                        tr!("Format on save", "Kaydederken biçimlendir"),
                    )
                    .changed();
                ui.collapsing(
                    format!("{} · {lang}", tr!("My snippets", "Kod parçacıklarım")),
                    |ui| {
                        let (scope, name, body) = &mut self.code.formatter.snippet;
                        if scope != lang {
                            lang.clone_into(scope);
                            name.clear();
                            body.clear();
                        }
                        if let Some(list) = prefs.snippets.get(lang) {
                            egui::ScrollArea::vertical().max_height(88.).show(ui, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    for (key, snippet) in list {
                                        if ui.selectable_label(key == name, key).clicked() {
                                            name.clone_from(key);
                                            body.clone_from(snippet);
                                        }
                                    }
                                });
                            });
                        }
                        ui.add(
                            egui::TextEdit::singleline(name)
                                .hint_text(tr!("Name", "Ad"))
                                .char_limit(64),
                        );
                        let content = ui.add(
                            egui::TextEdit::multiline(body)
                                .hint_text("Tab → «1» → «2»")
                                .code_editor()
                                .desired_rows(4)
                                .char_limit(16384),
                        );
                        crate::ui_style::paste::literal(&content);
                        ui.horizontal(|ui| {
                            let ok = !body.trim().is_empty()
                                && !name.is_empty()
                                && name.chars().all(crate::code::scan::ident);
                            if ui
                                .add_enabled(ok, egui::Button::new(tr!("Save", "Kaydet")))
                                .clicked()
                            {
                                prefs
                                    .snippets
                                    .entry(lang.into())
                                    .or_default()
                                    .insert(name.clone(), body.clone());
                                update = true;
                            }
                            if ui
                                .add_enabled(
                                    prefs
                                        .snippets
                                        .get(lang)
                                        .is_some_and(|l| l.contains_key(name)),
                                    egui::Button::new(tr!("Remove", "Kaldır")),
                                )
                                .clicked()
                                && let Some(l) = prefs.snippets.get_mut(lang)
                            {
                                l.remove(name);
                                name.clear();
                                body.clear();
                                update = true;
                            }
                            if ui
                                .button("+")
                                .on_hover_text(tr!("Insert", "Ekle"))
                                .clicked()
                            {
                                name.clear();
                                body.clear();
                            }
                        });
                    },
                );
                ui.separator();
                ui.horizontal(|ui| {
                    let provider = match parser(lang) {
                        Some("native") => "Tree-sitter",
                        Some("indent") => Tool::Indent.label(),
                        Some("sql") => "SQL Formatter",
                        Some(_) => "Prettier",
                        None if lang == "Markdown" => "Markdown",
                        None => Tool::Service.label(),
                    };
                    let provider = if local && self.code.formatter.external.contains_key(lang) {
                        super::tool::tool(lang).unwrap_or(provider)
                    } else {
                        provider
                    };
                    ui.weak(format!("{lang} · {provider}"));
                    if ui.button(tr!("Reset", "Sıfırla")).clicked() {
                        if scoped {
                            prefs.languages.remove(lang);
                        } else {
                            prefs.default = Style::default();
                            prefs.save = false;
                        }
                        update = true;
                    }
                });
            });
        self.code.formatter.settings = open;
        if update {
            self.save_preferences();
        }
    }
}
