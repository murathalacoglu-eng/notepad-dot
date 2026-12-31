use super::{
    CCursorRange, Event, Key, RustdownApp, Span, Tool, block, char_to_byte, egui, leading, span,
    start,
};
use unicode_segmentation::UnicodeSegmentation as _;

pub(super) fn expand(s: &str, r: Span) -> Span {
    let mut best = 0..s.len();
    let mut candidate = |b: Span| {
        if b.start <= r.start && b.end >= r.end && b.len() > r.len() && b.len() < best.len() {
            best = b;
        }
    };
    let line = block(s, &r);
    let left = &s[line.start..r.start];
    let right = &s[r.end..line.end.max(r.end)];
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let a = left.trim_end_matches(word).len() + line.start;
    let z = r.end + right.len() - right.trim_start_matches(word).len();
    if s[a..z].chars().all(word) {
        candidate(a..z);
    }
    candidate(line);
    for (op, cl) in [
        ('(', ')'),
        ('[', ']'),
        ('{', '}'),
        ('"', '"'),
        ('\'', '\''),
        ('`', '`'),
    ] {
        if let (Some(i), Some(j)) = (s[..r.start].rfind(op), s[r.end..].find(cl)) {
            candidate(i + op.len_utf8()..r.end + j);
            candidate(i..r.end + j + cl.len_utf8());
        }
    }
    best
}
const fn closer(c: char) -> Option<char> {
    match c {
        '(' => Some(')'),
        '{' => Some('}'),
        '[' => Some(']'),
        '"' | '\'' | '`' => Some(c),
        _ => None,
    }
}
fn opening_tag(prefix: &str) -> Option<&str> {
    let (_, tag) = prefix.trim_end().strip_suffix('>')?.rsplit_once('<')?;
    let name = tag.split_ascii_whitespace().next()?;
    if tag.ends_with('/')
        || !name.starts_with(|c: char| c.is_alphabetic())
        || matches!(
            name.to_ascii_lowercase().as_str(),
            "area"
                | "base"
                | "br"
                | "col"
                | "embed"
                | "hr"
                | "img"
                | "input"
                | "link"
                | "meta"
                | "param"
                | "source"
                | "track"
                | "wbr"
        )
    {
        return None;
    }
    Some(name)
}
fn paste_lines(s: &str, base: &str, eol: &str) -> String {
    let mut lines = s.split(eol);
    let first = lines.next().unwrap_or_default();
    let old = leading(first);
    let mut result = first[old.len()..].to_owned();
    for line in lines {
        result.push_str(eol);
        if !line.is_empty() {
            result.push_str(base);
            result.push_str(line.strip_prefix(old).unwrap_or(line));
        }
    }
    result
}
impl RustdownApp {
    fn remember_clip(&mut self, value: &str) {
        if !self.desk.prefs.clipboard
            || self.tab().remote.is_some()
            || self.tab().key() == "env"
            || value.len() > 32768
            || value.is_empty()
        {
            return;
        }
        let check = value.to_lowercase();
        if [
            "password",
            "secret",
            "token",
            "private key",
            "[[accounts]]",
            "parola",
        ]
        .iter()
        .any(|key| check.contains(key))
        {
            return;
        }
        self.desk.clips.retain(|v| v != value);
        self.desk.clips.push_front(value.to_owned());
        self.desk.clips.truncate(20);
    }
    pub(crate) fn smart_input(&mut self, ctx: &egui::Context, cursor_state: CCursorRange) {
        let Some((index, event)) = ctx.input(|input| {
            input
                .events
                .iter()
                .enumerate()
                .find(|(_, e)| {
                    matches!(
                        e,
                        Event::Text(_)
                            | Event::Paste(_)
                            | Event::Copy
                            | Event::Cut
                            | Event::Key {
                                key: Key::Home | Key::Tab | Key::Backspace | Key::Enter,
                                pressed: true,
                                ..
                            }
                    )
                })
                .map(|(index, e)| (index, e.clone()))
        }) else {
            return;
        };
        if let Event::Paste(value) = &event
            && !self.desk.plain
        {
            self.detect_pasted_script(value);
        }
        let prefs = self.desk.prefs;
        let tab = self.tab();
        let text = tab.doc.text.clone();
        let s = text.as_str();
        let selected = span(s, cursor_state);
        let reverse = cursor_state.primary.index < cursor_state.secondary.index;
        let at = if reverse {
            selected.start
        } else {
            selected.end
        };
        let line = start(s, selected.start);
        let prefix = &s[line..selected.start];
        let eol = tab.doc.line_ending.as_str();
        let lang = tab
            .analysis()
            .map_or_else(|| self.language(), |r| r.mode(at));
        let indent = if self.coding()
            && tab.local.custom.is_none()
            && prefs.detect
            && tab.local.detected.is_none()
        {
            self.default_code_indent(lang)
        } else {
            tab.local.indent(prefs)
        };
        let mut value = String::new();
        let mut range = selected.clone();
        let mut target = None;
        match event {
            Event::Key {
                key: Key::Home,
                modifiers,
                ..
            } if prefs.home && !modifiers.command && !modifiers.alt => {
                let left = start(s, at);
                let first = left + leading(&s[left..]).len();
                let pos = if at == first { left } else { first };
                let fixed = if modifiers.shift {
                    char_to_byte(s, cursor_state.secondary.index)
                } else {
                    pos
                };
                self.select_span(ctx, pos.min(fixed)..pos.max(fixed), pos < fixed);
                ctx.input_mut(|input_value| {
                    input_value.events.remove(index);
                });
                return;
            }
            Event::Key {
                key: Key::Tab,
                modifiers,
                ..
            } if !modifiers.command && !modifiers.alt => {
                if !selected.is_empty() || modifiers.shift {
                    self.edit_lines(
                        ctx,
                        if modifiers.shift {
                            Tool::Outdent
                        } else {
                            Tool::Indent
                        },
                    );
                    ctx.input_mut(|input_value| {
                        input_value.events.remove(index);
                    });
                    return;
                }
                value = indent.step(prefix);
            }
            Event::Key {
                key: Key::Enter,
                modifiers,
                ..
            } if prefs.smart && modifiers.is_none() => {
                let base = leading(prefix);
                let open = prefix
                    .trim_end()
                    .chars()
                    .next_back()
                    .filter(|ch| matches!(ch, '{' | '[' | '('));
                let tag = matches!(lang, "HTML" | "Vue" | "Svelte" | "XML" | "PHP")
                    .then(|| opening_tag(prefix))
                    .flatten();
                let suite = matches!(lang, "Python" | "YAML" | "Kubernetes")
                    && prefix
                        .split('#')
                        .next()
                        .is_some_and(|p| p.trim_end().ends_with(':'))
                    || lang == "SQL"
                        && matches!(
                            prefix.trim().to_ascii_uppercase().as_str(),
                            "SELECT"
                                | "FROM"
                                | "WHERE"
                                | "SET"
                                | "ORDER BY"
                                | "GROUP BY"
                                | "HAVING"
                                | "BEGIN"
                                | "CASE"
                                | "ELSE"
                                | "WITH"
                        );
                if open.is_none() && base.is_empty() && tag.is_none() && !suite {
                    return;
                }
                value.push_str(eol);
                value.push_str(base);
                if open.is_some() || tag.is_some() || suite {
                    value.push_str(&indent.step(base));
                    if open
                        .and_then(closer)
                        .is_some_and(|close| s[selected.end..].starts_with(close))
                        || tag.is_some_and(|name| {
                            s[selected.end..].starts_with(&format!("</{name}>"))
                        })
                    {
                        let p = selected.start + value.len();
                        target = Some(p..p);
                        value.push_str(eol);
                        value.push_str(base);
                    }
                }
            }
            Event::Key {
                key: Key::Backspace,
                modifiers,
                ..
            } if selected.is_empty() && modifiers.is_none() => {
                if prefs.pairs
                    && prefix
                        .chars()
                        .next_back()
                        .and_then(closer)
                        .is_some_and(|cl| s[selected.end..].starts_with(cl))
                {
                    range = selected.start - 1..selected.end + 1;
                } else if prefs.smart && prefix.len() == leading(prefix).len() && !prefix.is_empty()
                {
                    range.start -= indent.less(prefix);
                } else {
                    return;
                }
            }
            Event::Text(input_value) if input_value.len() == 1 && input_value.is_ascii() => {
                let ch = char::from(input_value.as_bytes()[0]);
                let next = s[selected.end..].chars().next();
                if selected.is_empty()
                    && next == Some(ch)
                    && tab.local.auto_pairs.contains(&(selected.start, ch))
                {
                    self.tab_mut()
                        .local
                        .auto_pairs
                        .retain(|p| *p != (selected.start, ch));
                    self.select_span(ctx, at + 1..at + 1, false);
                    ctx.input_mut(|input_value| {
                        input_value.events.remove(index);
                    });
                    return;
                }
                if prefs.pairs
                    && let Some(close) = closer(ch)
                {
                    if selected.is_empty()
                        && (next.is_some_and(char::is_alphanumeric)
                            || prefix.ends_with('\\')
                            || (ch == close && prefix.ends_with(char::is_alphanumeric)))
                    {
                        return;
                    }
                    value = format!("{ch}{}{close}", &s[selected.clone()]);
                    target = Some(selected.start + 1..selected.end + 1);
                    let local = &mut self.tab_mut().local;
                    local.auto_pairs.retain(|(n, _)| *n <= s.len());
                    if local.auto_pairs.len() >= 128 {
                        local.auto_pairs.clear();
                    }
                    local.auto_pairs.push((selected.end + 1, close));
                } else if prefs.smart
                    && matches!(ch, '}' | ']' | ')')
                    && !prefix.is_empty()
                    && leading(prefix) == prefix
                {
                    range.start -= indent.less(prefix);
                    value.push(ch);
                } else {
                    return;
                }
            }
            Event::Copy | Event::Cut => {
                if !selected.is_empty() {
                    self.remember_clip(&s[selected]);
                    self.desk.line_clip = None;
                    return;
                }
                let b = block(s, &selected);
                let clip = format!("{}{eol}", &s[b]);
                self.remember_clip(&clip);
                use sha2::Digest;
                self.desk.line_clip = Some(sha2::Sha256::digest(clip.as_bytes()).into());
                ctx.copy_text(clip);
                if matches!(event, Event::Cut) {
                    self.edit_lines(ctx, Tool::Remove);
                }
                ctx.input_mut(|input_value| {
                    input_value.events.remove(index);
                });
                return;
            }
            Event::Paste(input_value) => {
                let raw = crate::line_ending::normalize(&input_value, tab.doc.line_ending);
                if std::mem::take(&mut self.desk.plain) {
                    return;
                }
                if selected.is_empty()
                    && self.desk.line_clip.is_some_and(|hash| {
                        use sha2::Digest;
                        hash == <[u8; 32]>::from(sha2::Sha256::digest(raw.as_bytes()))
                    })
                {
                    range = line..line;
                    value = raw.into_owned();
                } else if prefs.paste
                    && !prefix.is_empty()
                    && leading(prefix) == prefix
                    && raw.contains('\n')
                {
                    value = paste_lines(&raw, prefix, eol);
                } else {
                    return;
                }
            }
            _ => return,
        }
        let pos = range.start + value.len();
        self.change(ctx, range, &value, target.unwrap_or(pos..pos), reverse);
        ctx.input_mut(|input_value| {
            input_value.events.remove(index);
        });
    }
}
pub(super) fn word_parts(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    for word in s.unicode_words() {
        let mut current = String::new();
        let mut prev = false;
        for ch in word.chars() {
            if (!ch.is_alphanumeric() || prev && ch.is_uppercase()) && !current.is_empty() {
                out.push(std::mem::take(&mut current));
            }
            if ch.is_alphanumeric() {
                current.push(ch);
            }
            prev = ch.is_lowercase();
        }
        if !current.is_empty() {
            out.push(current);
        }
    }
    out
}
