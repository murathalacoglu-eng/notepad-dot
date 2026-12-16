//! Windows display language, user override and embedded UI catalogs.
use crate::translations::MESSAGES;
use serde::{Deserialize, Serialize};
use std::fmt::{Display, Write as _};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[repr(u8)]
pub(crate) enum Language {
    English,
    Turkish,
    German,
    Spanish,
    French,
    Portuguese,
    Russian,
    Chinese,
    Japanese,
    Hindi,
    Arabic,
    Indonesian,
    #[default]
    #[serde(other)]
    System,
}

#[cfg(not(test))]
static ACTIVE: std::sync::atomic::AtomicU8 =
    std::sync::atomic::AtomicU8::new(Language::English as u8);

#[cfg(test)]
thread_local! {
    static ACTIVE: std::cell::Cell<u8> = const { std::cell::Cell::new(Language::Turkish as u8) };
}

pub(crate) fn current() -> u8 {
    #[cfg(not(test))]
    {
        ACTIVE.load(std::sync::atomic::Ordering::Relaxed)
    }
    #[cfg(test)]
    {
        ACTIVE.get()
    }
}

impl Language {
    pub(crate) const ALL: [Self; 13] = [
        Self::System,
        Self::English,
        Self::Turkish,
        Self::German,
        Self::Spanish,
        Self::French,
        Self::Portuguese,
        Self::Russian,
        Self::Chinese,
        Self::Japanese,
        Self::Hindi,
        Self::Arabic,
        Self::Indonesian,
    ];
    const fn resolve(self, lang_id: u16) -> Self {
        if !matches!(self, Self::System) {
            return self;
        }
        match lang_id & 0x03ff {
            0x1f => Self::Turkish,
            0x07 => Self::German,
            0x0a => Self::Spanish,
            0x0c => Self::French,
            0x16 => Self::Portuguese,
            0x19 => Self::Russian,
            0x04 => Self::Chinese,
            0x11 => Self::Japanese,
            0x39 => Self::Hindi,
            0x01 => Self::Arabic,
            0x21 => Self::Indonesian,
            _ => Self::English,
        }
    }
    pub(crate) fn apply(self) {
        #[cfg(windows)]
        let lang_id = crate::win_ffi::ui_language();
        #[cfg(not(windows))]
        let lang_id = 0;
        let value = self.resolve(lang_id) as u8;
        #[cfg(not(test))]
        ACTIVE.store(value, std::sync::atomic::Ordering::Relaxed);
        #[cfg(test)]
        ACTIVE.set(value);
    }
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::English => "English",
            Self::Turkish => "Türkçe",
            Self::German => "Deutsch",
            Self::Spanish => "Español",
            Self::French => "Français",
            Self::Portuguese => "Português",
            Self::Russian => "Русский",
            Self::Chinese => "简体中文",
            Self::Japanese => "日本語",
            Self::Hindi => "हिन्दी",
            Self::Arabic => "ﺔﻴﺑﺮﻌﻟﺍ",
            Self::Indonesian => "Bahasa Indonesia",
            Self::System => tr!("System (automatic)", "Sistem (otomatik)"),
        }
    }
}

pub(crate) fn translate<'a>(english: &'a str, turkish: &'a str) -> &'a str {
    match current() {
        0 => english,
        1 => turkish,
        n => MESSAGES
            .binary_search_by_key(&english, |(source, _)| *source)
            .ok()
            .and_then(|i| MESSAGES[i].1.get(usize::from(n) - 2))
            .copied()
            .unwrap_or(english),
    }
}

// Resolve placeholders in the template only. User text, paths and errors are opaque.
pub(crate) fn interpolate(mut text: &str, args: &[(&str, &dyn Display)]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut positional = args.iter().filter(|(key, _)| key.is_empty());
    while let Some((head, rest)) = text.split_once('{') {
        let Some((name, tail)) = rest.split_once('}') else {
            break;
        };
        out.push_str(head);
        let entry = if name.is_empty() {
            positional.next()
        } else {
            args.iter().find(|(key, _)| *key == name)
        };
        if let Some((_, value)) = entry {
            let _ = write!(out, "{value}");
        }
        text = tail;
    }
    out.push_str(text);
    out
}

pub(crate) fn menu_label(label: &str) -> &str {
    let english = match label {
        "Geri al" => "Undo",
        "Yinele" => "Redo",
        "Kes" => "Cut",
        "Kopyala" => "Copy",
        "Biçimlendirilmiş kopyala" => "Copy as formatted text",
        "Yapıştır" => "Paste",
        "Resim yapıştır" => "Paste image",
        "Sil" => "Delete",
        "Satırı veya seçimi çoğalt" => "Duplicate line or selection",
        "Bul…" => "Find…",
        "Sonrakini bul" => "Find next",
        "Öncekini bul" => "Find previous",
        "Değiştir…" => "Replace…",
        "Klasörde ara" => "Search in folder",
        "Satıra git…" => "Go to…",
        "Tümünü seç" => "Select all",
        "Tüm eşleşmeleri seç" => "Select all occurrences",
        "Satır sonlarına imleç ekle" => "Add cursors to line ends",
        "Saat ve tarih ekle" => "Insert time/date",
        "Belgeyi biçimlendir" => "Format document",
        "Örnek belge" => "Demo document",
        "Doğrulama belgesi" => "Verification document",
        "Notepad. Hakkında" => "About Notepad.",
        "Metin ve kod için Notepad. varsayılan olsun…" => {
            "Make Notepad. the default for text and code…"
        }
        "Metin dosyası ilişkilendirmelerini kaldır" => "Remove text file associations",
        _ => label,
    };
    translate(english, label)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{RustdownApp, commands::AppCommand, preferences::UserPreferences};

    #[test]
    fn system_follows_windows_and_manual_language_survives_restart() {
        for (&lang, id) in Language::ALL[1..].iter().zip([
            0x0409, 0x041f, 0x0407, 0x080a, 0x040c, 0x0416, 0x0419, 0x0804, 0x0411, 0x0439, 0x0401,
            0x0421,
        ]) {
            assert_eq!(Language::System.resolve(id), lang);
            assert_eq!(lang.resolve(0x041f), lang);
            lang.apply();
            assert!(!lang.label().is_empty());
            if lang != Language::English {
                assert_ne!(
                    tr!("Keyboard shortcuts", "Klavye kısayolları"),
                    "Keyboard shortcuts",
                    "{lang:?}"
                );
            }
        }
        assert_eq!(Language::System.resolve(0x0410), Language::English);
        assert!(MESSAGES.windows(2).all(|rows| rows[0].0 < rows[1].0));
        assert_eq!(UserPreferences::from_toml("").language, Language::System);
        let mut app = RustdownApp::default();
        let ctx = eframe::egui::Context::default();
        for (language, title) in [
            (Language::English, "Untitled"),
            (Language::Turkish, "Adsız"),
        ] {
            app.execute(AppCommand::SetLanguage(language), &ctx);
            assert_eq!(app.tab().title().as_ref(), title);
            let saved = toml::to_string(&app.preferences()).unwrap_or_default();
            assert_eq!(UserPreferences::from_toml(&saved).language, language);
        }
    }
}
