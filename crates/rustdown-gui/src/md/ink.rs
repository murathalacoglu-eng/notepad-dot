//! Only accept the exact, data-only subset of inline HTML that the toolbar emits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(crate) struct Ink {
    pub text: Option<[u8; 3]>,
    pub background: Option<[u8; 3]>,
}
#[derive(Clone, Default, Debug)]
pub(crate) struct Palette {
    pub colors: Vec<Ink>,
}
impl Ink {
    pub fn tag(self) -> String {
        use std::fmt::Write;
        let mut css = String::new();
        for (key, value) in [("color", self.text), ("background-color", self.background)] {
            if let Some([r, g, b]) = value {
                let _ = write!(css, "{key}:#{r:02X}{g:02X}{b:02X};");
            }
        }
        format!("<span style=\"{css}\">")
    }
    pub fn parse(tag: &str) -> Option<Self> {
        let css = tag.strip_prefix("<span style=\"")?.strip_suffix("\">")?;
        let mut ink = Self::default();
        for entry in css.trim_end_matches(';').split(';') {
            let (field, value) = entry.trim().split_once(':')?;
            let hex = value.trim().strip_prefix('#')?;
            if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                return None;
            }
            let [_, r, g, b] = u32::from_str_radix(hex, 16).ok()?.to_be_bytes();
            match field {
                "color" => ink.text = Some([r, g, b]),
                "background-color" => ink.background = Some([r, g, b]),
                _ => return None,
            }
        }
        Some(ink)
    }
    pub fn consume(stack: &mut Vec<Self>, html: &str) -> bool {
        if html == "</span>" {
            return stack.pop().is_some();
        }
        if let Some(mut ink) = Self::parse(html) {
            if let Some(parent) = stack.last() {
                ink.text = ink.text.or(parent.text);
                ink.background = ink.background.or(parent.background);
            }
            stack.push(ink);
            return true;
        }
        false
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Justify {
    #[default]
    Left,
    Center,
    Right,
}
impl Justify {
    pub const fn tag(self) -> &'static str {
        match self {
            Self::Left => "<div align=\"left\">",
            Self::Center => "<div align=\"center\">",
            Self::Right => "<div align=\"right\">",
        }
    }
    pub fn parse(tag: &str) -> Option<Self> {
        [Self::Left, Self::Center, Self::Right]
            .into_iter()
            .find(|v| v.tag() == tag)
    }
}
