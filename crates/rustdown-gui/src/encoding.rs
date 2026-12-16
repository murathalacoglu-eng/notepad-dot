//! Lossless file codecs. The editor always works in Unicode.
use encoding_rs::Encoding as Codec;
use std::{borrow::Cow, io, path::Path};
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Encoding {
    #[default]
    Utf8,
    Utf8Bom,
    Little,
    Big,
    Le,
    Be,
    U32Le,
    U32Be,
    Raw32Le,
    Raw32Be,
    Ascii,
    Other(&'static str),
}
use Encoding::{Ascii, Be, Big, Le, Little, Other, Raw32Be, Raw32Le, U32Be, U32Le, Utf8, Utf8Bom};
pub(crate) const ALL: &[Encoding] = &[
    Utf8,
    Utf8Bom,
    Little,
    Big,
    Le,
    Be,
    U32Le,
    U32Be,
    Raw32Le,
    Raw32Be,
    Ascii,
    Other("Windows-1254"),
    Other("Windows-1252"),
    Other("Windows-1250"),
    Other("Windows-1251"),
    Other("Windows-1253"),
    Other("Windows-1255"),
    Other("Windows-1256"),
    Other("Windows-1257"),
    Other("Windows-1258"),
    Other("ISO-8859-9"),
    Other("ISO-8859-1"),
    Other("DOS-857"),
    Other("DOS-437"),
    Other("DOS-850"),
    Other("DOS-866"),
    Other("ISO-8859-11"),
    Other("ISO-8859-2"),
    Other("ISO-8859-3"),
    Other("ISO-8859-4"),
    Other("ISO-8859-5"),
    Other("ISO-8859-6"),
    Other("ISO-8859-7"),
    Other("ISO-8859-8"),
    Other("ISO-8859-10"),
    Other("ISO-8859-13"),
    Other("ISO-8859-14"),
    Other("ISO-8859-15"),
    Other("ISO-8859-16"),
    Other("KOI8-R"),
    Other("KOI8-U"),
    Other("Shift_JIS"),
    Other("EUC-JP"),
    Other("GB18030"),
    Other("Big5"),
    Other("EUC-KR"),
];
fn single(name: &str) -> Option<&'static [u16; 128]> {
    match name {
        "ISO-8859-9" => Some(&[
            128, 129, 130, 131, 132, 133, 134, 135, 136, 137, 138, 139, 140, 141, 142, 143, 144,
            145, 146, 147, 148, 149, 150, 151, 152, 153, 154, 155, 156, 157, 158, 159, 160, 161,
            162, 163, 164, 165, 166, 167, 168, 169, 170, 171, 172, 173, 174, 175, 176, 177, 178,
            179, 180, 181, 182, 183, 184, 185, 186, 187, 188, 189, 190, 191, 192, 193, 194, 195,
            196, 197, 198, 199, 200, 201, 202, 203, 204, 205, 206, 207, 286, 209, 210, 211, 212,
            213, 214, 215, 216, 217, 218, 219, 220, 304, 350, 223, 224, 225, 226, 227, 228, 229,
            230, 231, 232, 233, 234, 235, 236, 237, 238, 239, 287, 241, 242, 243, 244, 245, 246,
            247, 248, 249, 250, 251, 252, 305, 351, 255,
        ]),
        "ISO-8859-1" => Some(&[
            128, 129, 130, 131, 132, 133, 134, 135, 136, 137, 138, 139, 140, 141, 142, 143, 144,
            145, 146, 147, 148, 149, 150, 151, 152, 153, 154, 155, 156, 157, 158, 159, 160, 161,
            162, 163, 164, 165, 166, 167, 168, 169, 170, 171, 172, 173, 174, 175, 176, 177, 178,
            179, 180, 181, 182, 183, 184, 185, 186, 187, 188, 189, 190, 191, 192, 193, 194, 195,
            196, 197, 198, 199, 200, 201, 202, 203, 204, 205, 206, 207, 208, 209, 210, 211, 212,
            213, 214, 215, 216, 217, 218, 219, 220, 221, 222, 223, 224, 225, 226, 227, 228, 229,
            230, 231, 232, 233, 234, 235, 236, 237, 238, 239, 240, 241, 242, 243, 244, 245, 246,
            247, 248, 249, 250, 251, 252, 253, 254, 255,
        ]),
        "DOS-857" => Some(&[
            199, 252, 233, 226, 228, 224, 229, 231, 234, 235, 232, 239, 238, 305, 196, 197, 201,
            230, 198, 244, 246, 242, 251, 249, 304, 214, 220, 248, 163, 216, 350, 351, 225, 237,
            243, 250, 241, 209, 286, 287, 191, 174, 172, 189, 188, 161, 171, 187, 9617, 9618, 9619,
            9474, 9508, 193, 194, 192, 169, 9571, 9553, 9559, 9565, 162, 165, 9488, 9492, 9524,
            9516, 9500, 9472, 9532, 227, 195, 9562, 9556, 9577, 9574, 9568, 9552, 9580, 164, 186,
            170, 202, 203, 200, 65535, 205, 206, 207, 9496, 9484, 9608, 9604, 166, 204, 9600, 211,
            223, 212, 210, 245, 213, 181, 65535, 215, 218, 219, 217, 236, 255, 175, 180, 173, 177,
            65535, 190, 182, 167, 247, 184, 176, 168, 183, 185, 179, 178, 9632, 160,
        ]),
        "DOS-437" => Some(&[
            199, 252, 233, 226, 228, 224, 229, 231, 234, 235, 232, 239, 238, 236, 196, 197, 201,
            230, 198, 244, 246, 242, 251, 249, 255, 214, 220, 162, 163, 165, 8359, 402, 225, 237,
            243, 250, 241, 209, 170, 186, 191, 8976, 172, 189, 188, 161, 171, 187, 9617, 9618,
            9619, 9474, 9508, 9569, 9570, 9558, 9557, 9571, 9553, 9559, 9565, 9564, 9563, 9488,
            9492, 9524, 9516, 9500, 9472, 9532, 9566, 9567, 9562, 9556, 9577, 9574, 9568, 9552,
            9580, 9575, 9576, 9572, 9573, 9561, 9560, 9554, 9555, 9579, 9578, 9496, 9484, 9608,
            9604, 9612, 9616, 9600, 945, 223, 915, 960, 931, 963, 181, 964, 934, 920, 937, 948,
            8734, 966, 949, 8745, 8801, 177, 8805, 8804, 8992, 8993, 247, 8776, 176, 8729, 183,
            8730, 8319, 178, 9632, 160,
        ]),
        "DOS-850" => Some(&[
            199, 252, 233, 226, 228, 224, 229, 231, 234, 235, 232, 239, 238, 236, 196, 197, 201,
            230, 198, 244, 246, 242, 251, 249, 255, 214, 220, 248, 163, 216, 215, 402, 225, 237,
            243, 250, 241, 209, 170, 186, 191, 174, 172, 189, 188, 161, 171, 187, 9617, 9618, 9619,
            9474, 9508, 193, 194, 192, 169, 9571, 9553, 9559, 9565, 162, 165, 9488, 9492, 9524,
            9516, 9500, 9472, 9532, 227, 195, 9562, 9556, 9577, 9574, 9568, 9552, 9580, 164, 240,
            208, 202, 203, 200, 305, 205, 206, 207, 9496, 9484, 9608, 9604, 166, 204, 9600, 211,
            223, 212, 210, 245, 213, 181, 254, 222, 218, 219, 217, 253, 221, 175, 180, 173, 177,
            8215, 190, 182, 167, 247, 184, 176, 168, 183, 185, 179, 178, 9632, 160,
        ]),
        "DOS-866" => Some(&[
            1040, 1041, 1042, 1043, 1044, 1045, 1046, 1047, 1048, 1049, 1050, 1051, 1052, 1053,
            1054, 1055, 1056, 1057, 1058, 1059, 1060, 1061, 1062, 1063, 1064, 1065, 1066, 1067,
            1068, 1069, 1070, 1071, 1072, 1073, 1074, 1075, 1076, 1077, 1078, 1079, 1080, 1081,
            1082, 1083, 1084, 1085, 1086, 1087, 9617, 9618, 9619, 9474, 9508, 9569, 9570, 9558,
            9557, 9571, 9553, 9559, 9565, 9564, 9563, 9488, 9492, 9524, 9516, 9500, 9472, 9532,
            9566, 9567, 9562, 9556, 9577, 9574, 9568, 9552, 9580, 9575, 9576, 9572, 9573, 9561,
            9560, 9554, 9555, 9579, 9578, 9496, 9484, 9608, 9604, 9612, 9616, 9600, 1088, 1089,
            1090, 1091, 1092, 1093, 1094, 1095, 1096, 1097, 1098, 1099, 1100, 1101, 1102, 1103,
            1025, 1105, 1028, 1108, 1031, 1111, 1038, 1118, 176, 8729, 183, 8730, 8470, 164, 9632,
            160,
        ]),
        "ISO-8859-11" => Some(&[
            128, 129, 130, 131, 132, 133, 134, 135, 136, 137, 138, 139, 140, 141, 142, 143, 144,
            145, 146, 147, 148, 149, 150, 151, 152, 153, 154, 155, 156, 157, 158, 159, 160, 3585,
            3586, 3587, 3588, 3589, 3590, 3591, 3592, 3593, 3594, 3595, 3596, 3597, 3598, 3599,
            3600, 3601, 3602, 3603, 3604, 3605, 3606, 3607, 3608, 3609, 3610, 3611, 3612, 3613,
            3614, 3615, 3616, 3617, 3618, 3619, 3620, 3621, 3622, 3623, 3624, 3625, 3626, 3627,
            3628, 3629, 3630, 3631, 3632, 3633, 3634, 3635, 3636, 3637, 3638, 3639, 3640, 3641,
            3642, 65535, 65535, 65535, 65535, 3647, 3648, 3649, 3650, 3651, 3652, 3653, 3654, 3655,
            3656, 3657, 3658, 3659, 3660, 3661, 3662, 3663, 3664, 3665, 3666, 3667, 3668, 3669,
            3670, 3671, 3672, 3673, 3674, 3675, 65535, 65535, 65535, 65535,
        ]),
        _ => None,
    }
}
fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}
impl Encoding {
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Utf8 => "UTF-8",
            Utf8Bom => "UTF-8 BOM",
            Little => "UTF-16 LE",
            Big => "UTF-16 BE",
            Le => "UTF-16 LE (no BOM)",
            Be => "UTF-16 BE (no BOM)",
            U32Le => "UTF-32 LE",
            U32Be => "UTF-32 BE",
            Raw32Le => "UTF-32 LE (no BOM)",
            Raw32Be => "UTF-32 BE (no BOM)",
            Ascii => "ASCII",
            Other(n) => n,
        }
    }
    fn menu_name(self) -> Cow<'static, str> {
        match self {
            Other("ISO-8859-1") => "ISO-8859-1 · Latin-1".into(),
            Other("ISO-8859-9") => "ISO-8859-9 · Latin-5".into(),
            Other(label) if label.starts_with("Windows-") || label.starts_with("DOS-") => format!(
                "{label} · CP{}",
                label.split_once('-').map_or("", |(_, digits)| digits)
            )
            .into(),
            _ => self.label().into(),
        }
    }
    pub(crate) fn named(name: &str) -> Option<Self> {
        ALL.iter()
            .copied()
            .find(|c| c.label().eq_ignore_ascii_case(name))
    }
    pub(crate) fn detect(_path: &Path, bytes: &[u8]) -> Self {
        match bytes {
            [0xff, 0xfe, 0, 0, ..] => U32Le,
            [0, 0, 0xfe, 0xff, ..] => U32Be,
            [0xfe, 0xff, ..] => Big,
            [0xff, 0xfe, ..] => Little,
            [0xef, 0xbb, 0xbf, ..] => Utf8Bom,
            _ if std::str::from_utf8(bytes).is_ok() || bytes.contains(&0) => Utf8,
            _ => {
                // The short Turkish alphabet sample often looks like a mix
                // of unrelated scripts to a statistical detector.
                if bytes.windows(2).any(|pair| pair == [0xdd, 0xfd])
                    && bytes.windows(2).any(|pair| pair == [0xde, 0xfe])
                {
                    return Other("Windows-1254");
                }
                let mut detector = chardetng::EncodingDetector::new();
                detector.feed(bytes, true);
                let name = detector.guess(None, false).name();
                if bytes
                    .iter()
                    .any(|c| matches!(c, 0xd0 | 0xdd | 0xde | 0xf0 | 0xfd | 0xfe))
                    && matches!(name, "windows-1252" | "windows-1254" | "windows-1250")
                {
                    return Other("Windows-1254");
                }
                Self::named(name).unwrap_or(Other("Windows-1252"))
            }
        }
    }
    pub(crate) fn sample(path: &Path, file: &mut std::fs::File) -> io::Result<Self> {
        use std::io::Read as _;
        let mut bytes = Vec::new();
        file.take(65536).read_to_end(&mut bytes)?;
        if bytes.len() == 65536
            && let Err(err) = std::str::from_utf8(&bytes)
            && err.error_len().is_none()
        {
            bytes.truncate(err.valid_up_to());
        }
        Ok(Self::detect(path, &bytes))
    }
    pub(crate) const fn bom(self) -> &'static [u8] {
        match self {
            Utf8Bom => &[239, 187, 191],
            Little => &[255, 254],
            Big => &[254, 255],
            U32Le => &[255, 254, 0, 0],
            U32Be => &[0, 0, 254, 255],
            _ => &[],
        }
    }
    pub(crate) const fn width(self) -> usize {
        match self {
            Little | Big | Le | Be => 2,
            U32Le | U32Be | Raw32Le | Raw32Be => 4,
            _ => 1,
        }
    }
    pub(crate) const fn is_utf8(self) -> bool {
        matches!(self, Utf8 | Utf8Bom)
    }
    const fn big(self) -> bool {
        matches!(self, Big | Be | U32Be | Raw32Be)
    }
    const fn word(self, b: [u8; 2]) -> u16 {
        if self.big() {
            u16::from_be_bytes(b)
        } else {
            u16::from_le_bytes(b)
        }
    }
    pub(crate) fn decode(self, bytes: &[u8]) -> io::Result<String> {
        match self {
            Utf8 | Utf8Bom | Ascii => {
                if self == Ascii && !bytes.is_ascii() {
                    return Err(invalid());
                }
                std::str::from_utf8(bytes)
                    .map(str::to_owned)
                    .map_err(|_| invalid())
            }
            Little | Big | Le | Be => {
                let (words, rest) = bytes.as_chunks::<2>();
                if !rest.is_empty() {
                    return Err(invalid());
                }
                char::decode_utf16(words.iter().map(|&b| self.word(b)))
                    .collect::<Result<String, _>>()
                    .map_err(|_| invalid())
            }
            Other(name) => {
                if let Some(table) = single(name) {
                    return bytes
                        .iter()
                        .map(|&b| {
                            let v = if b < 128 {
                                u16::from(b)
                            } else {
                                table[usize::from(b) - 128]
                            };
                            if v == 65535 {
                                return Err(invalid());
                            }
                            char::from_u32(u32::from(v)).ok_or_else(invalid)
                        })
                        .collect();
                }
                Codec::for_label(name.as_bytes())
                    .and_then(|c| c.decode_without_bom_handling_and_without_replacement(bytes))
                    .map(Cow::into_owned)
                    .ok_or_else(invalid)
            }
            _ => {
                let (words, rest) = bytes.as_chunks::<4>();
                if !rest.is_empty() {
                    return Err(invalid());
                }
                words
                    .iter()
                    .map(|&b| {
                        char::from_u32(if self.big() {
                            u32::from_be_bytes(b)
                        } else {
                            u32::from_le_bytes(b)
                        })
                        .ok_or_else(invalid)
                    })
                    .collect()
            }
        }
    }
    pub(crate) fn encode(self, text: &str) -> Cow<'_, [u8]> {
        match self {
            Utf8 | Utf8Bom | Ascii => Cow::Borrowed(text.as_bytes()),
            Little | Le => Cow::Owned(text.encode_utf16().flat_map(u16::to_le_bytes).collect()),
            Big | Be => Cow::Owned(text.encode_utf16().flat_map(u16::to_be_bytes).collect()),
            Other(name) => {
                if let Some(table) = single(name) {
                    return Cow::Owned(
                        text.chars()
                            .map(|c| {
                                if c.is_ascii() {
                                    c as u8
                                } else {
                                    table
                                        .iter()
                                        .position(|&v| u32::from(v) == u32::from(c))
                                        .map_or(b'?', |n| 128 + n as u8)
                                }
                            })
                            .collect(),
                    );
                }
                Codec::for_label(name.as_bytes())
                    .map_or_else(|| Cow::Borrowed(&[][..]), |c| c.encode(text).0)
            }
            _ => Cow::Owned(
                text.chars()
                    .flat_map(|c| {
                        if self.big() {
                            u32::from(c).to_be_bytes()
                        } else {
                            u32::from(c).to_le_bytes()
                        }
                    })
                    .collect(),
            ),
        }
    }
    pub(crate) fn checked(self, text: &str) -> io::Result<Cow<'_, [u8]>> {
        let encoded = self.encode(text);
        if matches!(self, Other(_) | Ascii) && self.decode(&encoded).as_deref().ok() != Some(text) {
            let at = text
                .char_indices()
                .find(|&(_, c)| {
                    let mut tmp = [0; 4];
                    let s = c.encode_utf8(&mut tmp);
                    self.decode(&self.encode(s)).as_deref().ok() != Some(s)
                })
                .map_or(0, |(i, _)| i);
            let before = &text[..at];
            let line = before.bytes().filter(|&b| b == 10).count() + 1;
            let column = before
                .rsplit('\n')
                .next()
                .unwrap_or_default()
                .chars()
                .count()
                + 1;
            return Err(io::Error::other(format!(
                "{} · {line}:{column} · {:?} → UTF-8",
                self.label(),
                text[at..].chars().next().unwrap_or('?')
            )));
        }
        Ok(encoded)
    }
    pub(crate) fn boundary(self, b: &[u8], at: usize) -> usize {
        if at == 0 || at >= b.len() {
            return at;
        }
        if self.width() == 2 {
            return self.utf16_boundary(b, at);
        }
        if self.width() == 4 && at >= 4 && at + 4 <= b.len() {
            return if self.decode(&b[at - 4..at + 4]).as_deref().ok() == Some("\r\n") {
                at - 4
            } else {
                at
            };
        }
        if b[at - 1] == 13 && b[at] == 10 {
            return at - 1;
        }
        if matches!(
            self,
            Other("Shift_JIS" | "EUC-JP" | "GB18030" | "Big5" | "EUC-KR")
        ) {
            let start = b[..at].iter().rposition(|&x| x == 10).map_or(0, |n| n + 1);
            for n in (at.saturating_sub(3)..=at).rev() {
                if n >= start && self.decode(&b[start..n]).is_ok() {
                    return n;
                }
            }
        }
        at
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

impl crate::RustdownApp {
    pub(crate) fn encoding_picker(&mut self, ui: &mut egui::Ui) {
        let active = self.tab().encoding;
        let label = if self.tab().original_encoding.is_none() && matches!(active, Other(_)) {
            format!("{} ?", active.label())
        } else {
            active.label().to_string()
        };
        ui.menu_button(label, |ui| {
            for reopen in [true, false] {
                let title = if reopen {
                    tr!("Reopen with encoding", "Başka kodlamayla yeniden aç")
                } else {
                    tr!("Convert to encoding", "Kodlamaya dönüştür")
                };
                ui.add_enabled_ui(
                    !reopen || (!self.tab().doc.dirty && self.tab().doc.path.is_some()),
                    |ui| {
                        ui.menu_button(title, |ui| {
                            let id = ui.make_persistent_id(("encoding_filter", reopen));
                            let mut query = ui
                                .data_mut(|d| d.get_temp::<String>(id))
                                .unwrap_or_default();
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut query)
                                        .desired_width(160.0)
                                        .hint_text(tr!("Search", "Ara")),
                                );
                                if ui.small_button("×").clicked() {
                                    query.clear();
                                }
                            });
                            let filter = query.to_ascii_lowercase().replace([' ', '-'], "");
                            ui.data_mut(|d| d.insert_temp(id, query));
                            egui::ScrollArea::vertical()
                                .max_height(330.0)
                                .show(ui, |ui| {
                                    for &enc in ALL {
                                        let name = enc.menu_name();
                                        if !filter.is_empty()
                                            && !name
                                                .to_ascii_lowercase()
                                                .replace([' ', '-'], "")
                                                .contains(&filter)
                                        {
                                            continue;
                                        }
                                        let item = ui.selectable_label(active == enc, &*name);
                                        if reopen && item.hovered() {
                                            let tab = self.tab();
                                            let sample = tab
                                                .doc
                                                .base_text
                                                .chars()
                                                .take(256)
                                                .collect::<String>();
                                            if let Ok(bytes) = tab
                                                .original_encoding
                                                .unwrap_or(active)
                                                .checked(&sample)
                                                && let Ok(decoded) = enc.decode(&bytes)
                                            {
                                                item.clone().on_hover_text(decoded);
                                            }
                                        }
                                        if item.clicked() {
                                            ui.data_mut(|d| d.remove::<String>(id));
                                            let tab = self.tab_mut();
                                            if reopen {
                                                if let Some(path) = tab.doc.path.clone() {
                                                    match crate::disk::io::read_as(
                                                        &path,
                                                        tab.doc.text.len(),
                                                        Some(enc),
                                                    ) {
                                                        Ok((text, rev, _)) => {
                                                            tab.load_document(
                                                                path,
                                                                text,
                                                                Some(rev),
                                                            );
                                                            tab.encoding = enc;
                                                            tab.original_encoding = Some(enc);
                                                            tab.error = None;
                                                        }
                                                        Err(e) => tab.error = Some(e.to_string()),
                                                    }
                                                }
                                            } else if active != enc {
                                                match enc.checked(&tab.doc.text) {
                                                    Ok(_) => {
                                                        tab.original_encoding.get_or_insert(active);
                                                        tab.encoding = enc;
                                                        tab.refresh_dirty();
                                                        tab.error = None;
                                                    }
                                                    Err(e) => tab.error = Some(e.to_string()),
                                                }
                                            }
                                            ui.close();
                                        }
                                    }
                                });
                        });
                    },
                );
            }
        });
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
    fn legacy_codecs_and_bom_are_lossless() -> io::Result<()> {
        for &codec in ALL {
            assert_eq!(codec.decode(&codec.checked("abc")?)?, "abc", "{codec:?}");
        }
        let sample = "İıŞşĞğÜüÖöÇç";
        let path = Path::new("tr.php");
        assert_eq!(
            Encoding::detect(path, &[221, 253, 222, 254, 208, 240]),
            Other("Windows-1254")
        );
        for name in ["Windows-1254", "ISO-8859-9", "DOS-857"] {
            let codec = Other(name);
            assert_eq!(codec.decode(&codec.checked(sample)?)?, sample);
            assert!(codec.checked("📝").is_err());
        }
        assert_eq!(
            Other("ISO-8859-9").checked("İıŞşĞğ")?.as_ref(),
            &[221, 253, 222, 254, 208, 240]
        );
        assert!(Other("ISO-8859-1").checked("€").is_err());
        assert_eq!(Other("Windows-1252").checked("€")?.as_ref(), &[128]);
        Ok(())
    }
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
