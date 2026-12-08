//! BOM-marked Windows text, especially registry exports. Never guess an ANSI
//! codepage or silently replace malformed characters on a round trip.
use std::{borrow::Cow, io, path::Path};

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(crate) enum Encoding {
    #[default]
    Utf8,
    Little,
    Big,
}

impl Encoding {
    pub(crate) fn detect(path: &Path, bytes: &[u8]) -> Self {
        if !crate::is_text_path(path) {
            return Self::Utf8;
        }
        match bytes {
            [0xff, 0xfe, ..] => Self::Little,
            [0xfe, 0xff, ..] => Self::Big,
            _ => Self::Utf8,
        }
    }

    pub(crate) const fn bom(self) -> &'static [u8] {
        match self {
            Self::Utf8 => &[],
            Self::Little => &[0xff, 0xfe],
            Self::Big => &[0xfe, 0xff],
        }
    }

    const fn word(self, bytes: [u8; 2]) -> u16 {
        if matches!(self, Self::Big) {
            u16::from_be_bytes(bytes)
        } else {
            u16::from_le_bytes(bytes)
        }
    }

    pub(crate) fn decode(self, bytes: &[u8]) -> io::Result<String> {
        if self == Self::Utf8 {
            return std::str::from_utf8(bytes)
                .map(str::to_owned)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e));
        }
        let (words, rest) = bytes.as_chunks::<2>();
        if !rest.is_empty() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        char::decode_utf16(words.iter().map(|&word| self.word(word)))
            .collect::<Result<String, _>>()
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
    }

    pub(crate) fn encode(self, text: &str) -> Cow<'_, [u8]> {
        match self {
            Self::Utf8 => Cow::Borrowed(text.as_bytes()),
            Self::Little => Cow::Owned(text.encode_utf16().flat_map(u16::to_le_bytes).collect()),
            Self::Big => Cow::Owned(text.encode_utf16().flat_map(u16::to_be_bytes).collect()),
        }
    }

    pub(crate) const fn utf16_boundary(self, bytes: &[u8], at: usize) -> usize {
        if at < 2 || at + 2 > bytes.len() {
            return at;
        }
        let prev = self.word([bytes[at - 2], bytes[at - 1]]);
        let next = self.word([bytes[at], bytes[at + 1]]);
        if matches!(prev, 0xd800..=0xdbff) || (prev == 13 && next == 10) {
            at - 2
        } else {
            at
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        explorer_fs::{check_text_file, test_temp_dir},
        tab::Tab,
    };
    use std::{fs, sync::Arc};

    #[test]
    fn registry_exports_round_trip_as_text_without_importing() -> io::Result<()> {
        let dir = test_temp_dir("reg-text");
        let path = dir.join("sample.reg");
        for enc in [Encoding::Little, Encoding::Big, Encoding::Utf8] {
            let original = "Windows Registry Editor Version 5.00\r\n\r\n; Türkçe 📝\r\n";
            fs::write(&path, [enc.bom(), &enc.encode(original)].concat())?;
            assert_eq!(check_text_file(&path), Ok(()));
            let mut tab = Tab::from_path(path.clone())?;
            assert_eq!(tab.doc.text.as_str(), original);
            let edited = format!("{original}; yeni\r\n");
            tab.doc.text = Arc::new(edited.clone());
            tab.note_text_changed(false);
            assert!(tab.save_doc(false));
            assert_eq!(fs::read(&path)?, [enc.bom(), &enc.encode(&edited)].concat());
        }
        fs::remove_dir_all(dir)
    }
}
