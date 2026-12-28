//! Local editing is enabled only between our own CMD prompt and Submit.
//! Outside that interval, forward keys unchanged to the running program.
use super::history;
#[cfg(test)]
mod tests;
use std::{
    fmt::Write as _,
    path::{Path, PathBuf},
};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

const COMMANDS: &str = "assoc attrib call cd chdir chkdsk cls cmd color copy date del dir echo exit find findstr for ftype git goto help hostname if ipconfig md mkdir more move net node npm path pause ping popd powershell pushd python rd ren rename rmdir robocopy set setx sort start systeminfo taskkill tasklist time title tree type ver where whoami xcopy cargo rustc rustup winget curl tar ssh scp";
const GIT: &str = "add branch checkout clone commit diff fetch init log merge pull push remote reset restore show stash status switch tag";

pub(super) struct Prompt {
    prefix: String,
    tail: Vec<u8>,
}

impl Prompt {
    pub fn new() -> Self {
        use chacha20poly1305::aead::{OsRng, rand_core::RngCore as _};
        Self {
            prefix: format!("133;A;np-{:016x}:", OsRng.next_u64()),
            tail: Vec::new(),
        }
    }
    pub fn variable(&self) -> String {
        format!(r"$E]{}$P$E\$P$G", self.prefix)
    }
    pub fn observe(&mut self, chunk: &[u8]) -> Option<PathBuf> {
        let mut found = None;
        for &byte in chunk {
            if matches!(byte, 7 | 27) {
                if let Some(payload) = self.tail.strip_prefix(b"\x1b]")
                    && let Some(raw) = payload.strip_prefix(self.prefix.as_bytes())
                    && let Ok(path) = std::str::from_utf8(raw)
                    && Path::new(path).is_absolute()
                    && !path.chars().any(char::is_control)
                {
                    found = Some(PathBuf::from(path));
                }
                self.tail.clear();
                if byte == 27 {
                    self.tail.push(byte);
                }
            } else if self.tail.len() == 1 && byte != b']' || self.tail.len() >= 32_768 {
                self.tail.clear();
            } else if !self.tail.is_empty() {
                self.tail.push(byte);
            }
        }
        found
    }
}

#[derive(Default)]
pub(super) struct Line {
    dir: Option<PathBuf>,
    text: String,
    cursor: usize,
    history: Vec<String>,
    browsing: Option<(usize, String)>,
    menu: Option<Choices>,
}
struct Choices {
    start: usize,
    items: Vec<String>,
    selected: usize,
}
fn choices(line: &str, dir: &Path) -> Option<Choices> {
    let mut quoted = false;
    let mut start = 0;
    for (i, c) in line.char_indices() {
        if c == '"' {
            quoted = !quoted;
        }
        if !quoted && c.is_whitespace() {
            start = i + c.len_utf8();
        }
    }
    let token = line[start..].trim_matches('"');
    let parent_end = token.rfind(['\\', '/']).map_or(0, |i| i + 1);
    let (base, name) = token.split_at(parent_end);
    let prefix = name.to_lowercase();
    let matches = |s: &str| s.to_lowercase().starts_with(&prefix);
    let command = line[..start].trim().to_ascii_lowercase();
    let mut items = Vec::new();
    if base.is_empty() && (command.is_empty() || command == "git") {
        let list = if command.is_empty() { COMMANDS } else { GIT };
        items.extend(
            list.split_whitespace()
                .filter(|s| matches(s))
                .map(str::to_owned),
        );
    }
    // In "git <verb>" a file called "Start Menu" must not shadow stash/status.
    if command != "git"
        && !base.starts_with(r"\\")
        && !base.starts_with("//")
        && let Ok(entries) = dir.join(base).read_dir()
    {
        let folders = matches!(command.as_str(), "cd" | "chdir" | "cd /d" | "pushd");
        for entry in entries.take(8192).flatten() {
            let Some(file) = entry.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            if !matches(&file) || file.chars().any(char::is_control) {
                continue;
            }
            let folder = entry.file_type().is_ok_and(|ty| ty.is_dir());
            if folders && !folder {
                continue;
            }
            let mut item = format!("{base}{file}");
            if folder {
                item.push('\\');
            }
            if item.contains([' ', '&', '(', ')', '^']) || quoted || line[start..].starts_with('"')
            {
                item = format!("\"{item}\"");
            }
            items.push(item);
            if items.len() >= 256 {
                break;
            }
        }
    }
    items.sort_by_cached_key(|s| s.to_lowercase());
    items.dedup();
    (!items.is_empty()).then_some(Choices {
        start,
        items,
        selected: 0,
    })
}

fn fit(text: &str, width: usize) -> &str {
    let mut used = 0;
    for (at, g) in text.grapheme_indices(true) {
        used += g.width();
        if used > width {
            return &text[..at];
        }
    }
    text
}
impl Line {
    pub fn new() -> Self {
        Self {
            history: history::load(),
            ..Self::default()
        }
    }
    pub fn ready(&mut self, dir: PathBuf) {
        self.dir = Some(dir);
        self.clear();
    }
    fn clear(&mut self) {
        self.cursor = 0;
        self.text.clear();
        self.browsing = None;
        self.menu = None;
    }
    fn hint(&self) -> &str {
        if self.cursor == self.text.len() && !self.text.is_empty() {
            for entry in &self.history {
                if let Some(suffix) = entry.strip_prefix(&self.text)
                    && !suffix.is_empty()
                {
                    return suffix;
                }
            }
        }
        ""
    }
    fn recall(&mut self, previous: bool) {
        let (mut index, draft) = self
            .browsing
            .take()
            .unwrap_or_else(|| (0, self.text.clone()));
        let mut matching = self.history.iter().filter(|s| s.starts_with(&draft));
        if previous {
            index += 1;
        } else {
            index = index.saturating_sub(1);
        }
        if index == 0 {
            self.text = draft;
        } else {
            if let Some(entry) = matching.nth(index - 1) {
                self.text.clone_from(entry);
            } else {
                index -= 1;
            }
            self.browsing = Some((index, draft));
        }
        self.cursor = self.text.len();
    }
    fn complete(&mut self, dir: &Path, reverse: bool) {
        if let Some(menu) = self.menu.as_mut() {
            let n = menu.items.len();
            menu.selected = (menu.selected + if reverse { n - 1 } else { 1 }) % n;
        } else {
            self.menu = choices(&self.text[..self.cursor], dir);
            if reverse && let Some(m) = &mut self.menu {
                m.selected = m.items.len() - 1;
            }
        }
        if let Some(menu) = &self.menu {
            let item = &menu.items[menu.selected];
            self.text.replace_range(menu.start..self.cursor, item);
            self.cursor = menu.start + item.len();
            if menu.items.len() == 1 {
                self.menu = None;
            }
        }
    }
    fn render(&self, dir: &Path, cols: usize) -> String {
        let width = cols.saturating_sub(2);
        let mut prompt = format!("{}>", dir.display());
        if prompt.width() > width / 2 {
            ">".clone_into(&mut prompt);
        }
        let room = width.saturating_sub(prompt.width());
        let left = &self.text[..self.cursor];
        let mut start = self.cursor;
        let mut used = 0;
        for (at, g) in left.grapheme_indices(true).rev() {
            if used + g.width() > room {
                break;
            }
            used += g.width();
            start = at;
        }
        let visible = fit(&self.text[start..], room);
        let remaining = room.saturating_sub(visible.width());
        let mut out = format!("\r\x1b[2K\x1b[96m{prompt}\x1b[0m");
        let (verb, args) =
            visible.split_at(visible.find(char::is_whitespace).unwrap_or(visible.len()));
        let _ = write!(out, "\x1b[92m{verb}\x1b[0m{args}");
        if let Some(menu) = &self.menu {
            let mut label = format!("  [{}/{}]", menu.selected + 1, menu.items.len());
            for item in menu
                .items
                .iter()
                .cycle()
                .skip(menu.selected + 1)
                .take(3.min(menu.items.len() - 1))
            {
                let _ = write!(label, "  {item}");
            }
            let _ = write!(out, "\x1b[93m{}", fit(&label, remaining));
        } else {
            let _ = write!(out, "\x1b[90m{}", fit(self.hint(), remaining));
        }
        let _ = write!(out, "\x1b[0m\r\x1b[{}C", prompt.width() + used);
        out
    }

    /// Returns a local redraw and the bytes (if any) for the real interpreter.
    pub fn input(&mut self, data: &[u8], cols: u16) -> (String, Vec<u8>) {
        let Some(dir) = self.dir.take() else {
            return (String::new(), data.to_vec());
        };
        let mut send = Vec::new();
        let mut submit = false;
        if !matches!(data, b"\t" | b"\x1b[Z" | b"\0") {
            self.menu = None;
        }
        if !matches!(data, b"\x1b[A" | b"\x1b[B" | b"\x12" | b"\x10" | b"\x0e") {
            self.browsing = None;
        }
        let left = &self.text[..self.cursor];
        let previous = left
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |(i, _)| i);
        let next = self.cursor
            + self.text[self.cursor..]
                .graphemes(true)
                .next()
                .map_or(0, str::len);
        match data {
            b"\r" | b"\n" | b"\r\n" => {
                history::remember(&mut self.history, &self.text);
                send.extend_from_slice(self.text.as_bytes());
                send.push(13);
                submit = true;
            }
            b"\x1b" => self.clear(),
            b"\x03" => {
                send.push(3);
                submit = true;
            }
            b"\x01" | b"\x1b[H" | b"\x1b[1~" => self.cursor = 0,
            b"\x05" | b"\x1b[F" | b"\x1b[4~" => self.cursor = self.text.len(),
            b"\x1b[D" | b"\x02" => self.cursor = previous,
            b"\x1b[C" | b"\x06" if self.cursor == self.text.len() => {
                let suffix = self.hint().to_owned();
                self.text.push_str(&suffix);
                self.cursor = self.text.len();
            }
            b"\x1b[C" | b"\x06" => self.cursor = next,
            b"\x08" | b"\x7f" => {
                self.text.replace_range(previous..self.cursor, "");
                self.cursor = previous;
            }
            b"\x1b[3~" => self.text.replace_range(self.cursor..next, ""),
            b"\x15" => {
                self.text.replace_range(..self.cursor, "");
                self.cursor = 0;
            }
            b"\x0b" => self.text.truncate(self.cursor),
            b"\x17" => {
                let at = left
                    .split_whitespace()
                    .next_back()
                    .map_or(0, |word| left.trim_end().len() - word.len());
                self.text.replace_range(at..self.cursor, "");
                self.cursor = at;
            }
            b"\x1b[A" | b"\x12" | b"\x10" => self.recall(true),
            b"\x1b[B" | b"\x0e" => self.recall(false),
            b"\t" | b"\0" | b"\x1b[Z" => self.complete(&dir, data == b"\x1b[Z"),
            _ => {
                if let Ok(text) = std::str::from_utf8(data)
                    && !text.chars().any(char::is_control)
                {
                    self.text.insert_str(self.cursor, text);
                    self.cursor += text.len();
                } else {
                    // Hand off unhandled command-line keys and approved multiline
                    // batches to CMD. Do not retain a copy of program input.
                    send.extend_from_slice(self.text.as_bytes());
                    send.extend_from_slice(data);
                    submit = true;
                }
            }
        }
        if submit {
            self.clear();
            return (format!("\r\x1b[2K\x1b[0m{}>", dir.display()), send);
        }
        let output = self.render(&dir, usize::from(cols));
        self.dir = Some(dir);
        (output, send)
    }
}
