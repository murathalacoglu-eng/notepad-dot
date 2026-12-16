//! Offline dictionaries run only on the spell worker. Turkish and English
//! work even if Windows has no optional proofing pack installed.
use super::{Checker, Found};
use crate::i18n::Language;
use spellbook::Dictionary;
use std::{
    cell::RefCell,
    collections::HashSet,
    io::{Read, Write},
    sync::OnceLock,
};
use unicode_segmentation::UnicodeSegmentation;

type Book = OnceLock<Option<Dictionary>>;
static TR: Book = OnceLock::new();
static EN: Book = OnceLock::new();
fn inflate(data: &[u8]) -> Option<String> {
    let mut out = String::new();
    flate2::read::GzDecoder::new(data)
        .read_to_string(&mut out)
        .ok()?;
    Some(out)
}
fn load(aff: &[u8], dic: &[u8]) -> Option<Dictionary> {
    Dictionary::new(&inflate(aff)?, &inflate(dic)?).ok()
}
struct Embedded(&'static Dictionary);
fn embedded(language: Language) -> Option<Embedded> {
    let dict = match language {
        Language::Turkish => TR.get_or_init(|| {
            load(
                include_bytes!("../../../../assets/spelling/tr.aff.gz"),
                include_bytes!("../../../../assets/spelling/tr.dic.gz"),
            )
        }),
        Language::English => EN.get_or_init(|| {
            load(
                include_bytes!("../../../../assets/spelling/en.aff.gz"),
                include_bytes!("../../../../assets/spelling/en.dic.gz"),
            )
        }),
        _ => return None,
    };
    dict.as_ref().map(Embedded)
}
impl Checker for Embedded {
    fn check(&self, text: &[u16]) -> Vec<Found> {
        let s = String::from_utf16_lossy(text);
        let mut out = Vec::new();
        let mut prev = "";
        let mut pos = 0;
        let mut units = 0;
        for (i, word) in s.unicode_word_indices() {
            units += s[pos..i].encode_utf16().count();
            let repeated = prev == word && s[pos..i].trim().is_empty();
            let len = word.encode_utf16().count();
            if len <= 64
                && word
                    .chars()
                    .all(|c| c.is_alphabetic() || matches!(c, '\'' | '’'))
                && (repeated || !self.0.check(word))
            {
                out.push(Found {
                    start: units,
                    len,
                    repeated,
                });
            }
            pos = i + word.len();
            units += len;
            prev = word;
        }
        out
    }
    fn suggest(&self, word: &str) -> Vec<String> {
        let mut out = Vec::new();
        if word.chars().count() <= 32 {
            self.0.suggest(word, &mut out);
        }
        out.truncate(6);
        out
    }
    fn add(&self, _: &str) {}
    fn ignore(&self, _: &str) {}
}

pub(super) struct Combined {
    first: Box<dyn Checker>,
    second: Option<Box<dyn Checker>>,
    accepted: RefCell<HashSet<String>>,
}
fn dictionary_path() -> Option<std::path::PathBuf> {
    if cfg!(test) {
        return None;
    }
    Some(crate::preferences::config_file_path()?.with_file_name("dictionary.txt"))
}
impl Combined {
    pub(super) fn new(first: Box<dyn Checker>, second: Option<Box<dyn Checker>>) -> Self {
        let extra = dictionary_path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .unwrap_or_default();
        Self {
            first,
            second,
            accepted: RefCell::new(extra.lines().map(str::to_owned).collect()),
        }
    }
}
impl Checker for Combined {
    fn check(&self, text: &[u16]) -> Vec<Found> {
        let mut errors = self.first.check(text);
        if let Some(other) = &self.second
            && !errors.is_empty()
        {
            let rejected = other.check(text);
            // Both checkers emit ordered UTF-16 ranges. A word accepted by
            // either language must not have a red underline.
            let mut i = 0;
            errors.retain_mut(|a| {
                while i < rejected.len() && rejected[i].start + rejected[i].len <= a.start {
                    i += 1;
                }
                let Some(b) = rejected.get(i).filter(|b| b.start < a.start + a.len) else {
                    return false;
                };
                a.repeated &= b.repeated;
                true
            });
        }
        let accepted = self.accepted.borrow();
        if !accepted.is_empty() {
            errors.retain(|a| {
                text.get(a.start..a.start + a.len)
                    .is_some_and(|v| !accepted.contains(&String::from_utf16_lossy(v)))
            });
        }
        errors
    }
    fn suggest(&self, word: &str) -> Vec<String> {
        let a = self.first.suggest(word);
        let b = self
            .second
            .as_ref()
            .map(|other| other.suggest(word))
            .unwrap_or_default();
        let mut result = Vec::new();
        for i in 0..6 {
            for v in [a.get(i), b.get(i)].into_iter().flatten() {
                if !result.contains(v) {
                    result.push(v.clone());
                }
                if result.len() == 6 {
                    return result;
                }
            }
        }
        result
    }
    fn add(&self, word: &str) {
        self.first.add(word);
        if self.accepted.borrow_mut().insert(word.into())
            && let Some(path) = dictionary_path()
        {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if let Ok(mut file) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
            {
                let _ = writeln!(file, "{word}");
            }
        }
    }
    fn ignore(&self, word: &str) {
        self.first.ignore(word);
        self.accepted.borrow_mut().insert(word.into());
    }
}
pub(super) fn checker(lang: Language) -> Option<Box<dyn Checker>> {
    if let Some(engine) = embedded(lang) {
        return Some(Box::new(engine));
    }
    #[cfg(windows)]
    {
        crate::win_spell::WinSpellChecker::new(lang).map(|v| Box::new(v) as Box<dyn Checker>)
    }
    #[cfg(not(windows))]
    {
        None
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn save_language_pair_and_single_language() -> Result<(), Box<dyn std::error::Error>> {
        use crate::preferences::UserPreferences;
        let mut prefs: UserPreferences = toml::from_str("spell_check = true")?;
        assert_eq!(prefs.spell_languages, super::super::Languages::default());
        for other in [Some(Language::German), None] {
            prefs.spell_languages.secondary = other;
            let saved: UserPreferences = toml::from_str(&toml::to_string(&prefs)?)?;
            assert_eq!(saved.spell_languages, prefs.spell_languages);
        }
        Ok(())
    }
    #[test]
    fn mixed_turkish_and_english() -> Result<(), String> {
        let tr = embedded(Language::Turkish).ok_or("Turkish dictionary")?;
        let en = embedded(Language::English).ok_or("English dictionary")?;
        let mixed = Combined::new(Box::new(tr), Some(Box::new(en)));
        let s = "Merhaba dünya hello world 🌎 yanlıış mispelledd";
        let errors = super::super::find_misspellings(s, &mixed);
        let words = errors
            .iter()
            .map(|e| &s[e.bytes.clone()])
            .collect::<Vec<_>>();
        assert_eq!(words, ["yanlıış", "mispelledd"]);
        mixed.ignore("yanlıış");
        assert_eq!(super::super::find_misspellings(s, &mixed).len(), 1);
        assert!(!mixed.suggest("helllo").is_empty());
        Ok(())
    }
}
