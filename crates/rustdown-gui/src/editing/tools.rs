use super::{Arc, Indent, RustdownApp, Span, Tool, cursor, egui, input, leading, span};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use std::{
    cmp::Ordering,
    collections::HashMap,
    hash::{BuildHasher, RandomState},
    sync::mpsc,
};

fn case(s: &str, upper: bool, tr: bool) -> String {
    if upper {
        if tr {
            s.replace('i', "İ").to_uppercase()
        } else {
            s.to_uppercase()
        }
    } else if tr {
        s.replace('I', "ı").replace('İ', "i").to_lowercase()
    } else {
        s.to_lowercase()
    }
}
fn capital(s: &str, tr: bool) -> String {
    let p = s.chars().next().map_or(0, char::len_utf8);
    case(&s[..p], true, tr) + &case(&s[p..], false, tr)
}
fn natural(mut a: &str, mut b: &str) -> Ordering {
    while !a.is_empty() && !b.is_empty() {
        let na = a.bytes().take_while(u8::is_ascii_digit).count();
        let nb = b.bytes().take_while(u8::is_ascii_digit).count();
        let (left_len, right_len) = if na > 0 && nb > 0 {
            (na, nb)
        } else {
            (
                a.chars().next().map_or(0, char::len_utf8),
                b.chars().next().map_or(0, char::len_utf8),
            )
        };
        let order = if na > 0 && nb > 0 {
            let (digits_a, digits_b) = (
                a[..left_len].trim_start_matches('0'),
                b[..right_len].trim_start_matches('0'),
            );
            digits_a
                .len()
                .cmp(&digits_b.len())
                .then(digits_a.cmp(digits_b))
        } else {
            a[..left_len].cmp(&b[..right_len])
        };
        if order != Ordering::Equal {
            return order;
        }
        a = &a[left_len..];
        b = &b[right_len..];
    }
    a.len().cmp(&b.len())
}
fn unurl(s: &str) -> Option<String> {
    let mut out = Vec::new();
    let mut iter = s.as_bytes().iter().copied();
    while let Some(c) = iter.next() {
        if c == b'%' {
            let pair = [iter.next()?, iter.next()?];
            out.push(u8::from_str_radix(std::str::from_utf8(&pair).ok()?, 16).ok()?);
        } else {
            out.push(c);
        }
    }
    String::from_utf8(out).ok()
}
// Validate first, then change whitespace only. A map round-trip would
// collapse duplicate keys and can change number spelling or string escapes.
fn json(s: &str, pretty: bool) -> Option<String> {
    serde_json::from_str::<serde::de::IgnoredAny>(s).ok()?;
    let mut out = String::with_capacity(s.len());
    let mut quoted = false;
    let mut escaped = false;
    let mut depth = 0usize;
    let mut previous = None;
    for c in s.chars() {
        if quoted {
            out.push(c);
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                quoted = false;
            }
            continue;
        }
        if c.is_ascii_whitespace() {
            continue;
        }
        let closes = matches!(c, ']' | '}');
        if closes {
            depth = depth.checked_sub(1)?;
        }
        if pretty {
            if previous == Some(':') {
                out.push(' ');
            } else if matches!(previous, Some(','))
                || (matches!(previous, Some('[' | '{')) != closes)
            {
                out.push('\n');
                out.extend(std::iter::repeat_n(' ', depth * 2));
            }
        }
        if matches!(c, '[' | '{') {
            depth += 1;
            if depth > 128 {
                return None;
            }
        }
        quoted = c == '"';
        out.push(c);
        previous = Some(c);
        if out.len() > 32 * 1024 * 1024 {
            return None;
        }
    }
    Some(out)
}
fn xml(s: &str) -> Option<String> {
    use quick_xml::{Reader, Writer, events::Event as X};
    let mut read = Reader::from_str(s);
    let mut write = Writer::new_with_indent(Vec::new(), b' ', 2);
    let mut depth = 0usize;
    let mut roots = 0;
    loop {
        let event = read.read_event().ok()?;
        match event {
            X::Eof => break,
            X::Start(_) => {
                roots += usize::from(depth == 0);
                depth += 1;
                if depth > 128 {
                    return None;
                }
            }
            X::Empty(_) => roots += usize::from(depth == 0),
            X::End(_) => depth = depth.checked_sub(1)?,
            X::Text(ref t) if depth == 0 && !t.iter().all(u8::is_ascii_whitespace) => return None,
            _ => {}
        }
        write.write_event(event).ok()?;
        if write.get_ref().len() > 32 * 1024 * 1024 {
            return None;
        }
    }
    if depth != 0 || roots != 1 {
        return None;
    }
    String::from_utf8(write.into_inner()).ok()
}
pub(super) fn convert(tool: Tool, s: &str, arg: &str, indent: Indent, tr: bool) -> Option<String> {
    use Tool::{
        Align, Asc, B64, Blank, Camel, Compact, Constant, Desc, Html, Invert, Join, Kebab, Latin,
        Lower, Natural, NoBlank, Number, Numbers, Pascal, Prefix, Pretty, Repeated, Reverse,
        Shuffle, Snake, Spaces, Split, Suffix, Title, ToSpaces, ToTabs, TrimEnd, TrimStart, Unb64,
        Unhtml, Unique, Unurl, Upper, Url, Xml,
    };
    use std::fmt::Write as _;
    let value = match tool {
        Upper | Lower => case(s, tool == Upper, tr),
        Invert => s
            .chars()
            .map(|c| case(&c.to_string(), c.is_lowercase(), tr))
            .collect(),
        Title => s
            .split_inclusive(char::is_whitespace)
            .map(|v| capital(v, tr))
            .collect(),
        Camel | Pascal | Kebab | Snake | Constant => {
            let words = input::word_parts(s);
            let join = match tool {
                Kebab => "-",
                Snake | Constant => "_",
                _ => "",
            };
            words
                .iter()
                .enumerate()
                .map(|(i, w)| {
                    if tool == Pascal || tool == Camel && i != 0 {
                        capital(w, tr)
                    } else {
                        case(w, tool == Constant, tr)
                    }
                })
                .collect::<Vec<_>>()
                .join(join)
        }
        Latin => s
            .chars()
            .map(|c| match c {
                'İ' => 'I',
                'ı' => 'i',
                'Ö' => 'O',
                'ö' => 'o',
                'Ç' => 'C',
                'ç' => 'c',
                'Ü' => 'U',
                'ü' => 'u',
                'Ş' => 'S',
                'ş' => 's',
                'Ğ' => 'G',
                'ğ' => 'g',
                _ => c,
            })
            .collect(),
        B64 => STANDARD.encode(s),
        Unb64 => String::from_utf8(STANDARD.decode(s.trim()).ok()?).ok()?,
        Html => quick_xml::escape::escape(s).into_owned(),
        Unhtml => quick_xml::escape::unescape(s).ok()?.into_owned(),
        Url => {
            let mut out = String::new();
            for b in s.bytes() {
                if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
                    out.push(char::from(b));
                } else {
                    write!(out, "%{b:02X}").ok()?;
                }
            }
            out
        }
        Unurl => unurl(s)?,
        Pretty | Compact => json(s, tool == Pretty)?,
        Xml => xml(s)?,
        Split => {
            if arg.is_empty() {
                return None;
            }
            s.replace(arg, "\n")
        }
        Join => s
            .lines()
            .collect::<Vec<_>>()
            .join(if arg.is_empty() { " " } else { arg }),
        _ => {
            let mut rows: Vec<_> = s.lines().collect();
            if rows.len() > 1_000_000 {
                return None;
            }
            let mut col = 0;
            match tool {
                NoBlank => rows.retain(|x| !x.trim().is_empty()),
                Blank => rows.dedup_by(|a, b| a.trim().is_empty() && b.trim().is_empty()),
                Repeated | Unique => {
                    let mut seen = HashMap::new();
                    for &row in &rows {
                        *seen.entry(row).or_insert(0usize) += 1;
                    }
                    rows.retain(|x| seen.remove(x).is_some_and(|n| tool == Unique || n > 1));
                }
                Asc => rows.sort_unstable(),
                Desc => rows.sort_unstable_by(|a, b| b.cmp(a)),
                Natural => rows.sort_by(|a, b| natural(a, b)),
                Numbers => rows.sort_by(|a, b| {
                    let parse = |v: &str| v.trim().parse::<f64>().unwrap_or(f64::INFINITY);
                    parse(a).total_cmp(&parse(b))
                }),
                Reverse => rows.reverse(),
                Shuffle => {
                    let rng = RandomState::new();
                    for i in (1..rows.len()).rev() {
                        let j = (rng.hash_one(i) % ((i as u64) + 1)) as usize;
                        rows.swap(i, j);
                    }
                }
                Align => {
                    if arg.is_empty() {
                        return None;
                    }
                    col = rows
                        .iter()
                        .filter_map(|r| r.split_once(arg))
                        .map(|(a, _)| indent.columns(a.trim_end()))
                        .max()
                        .unwrap_or_default();
                }
                _ => {}
            }
            let mut out = String::new();
            for (i, row) in rows.iter().enumerate() {
                if i != 0 {
                    out.push('\n');
                }
                match tool {
                    TrimStart => out.push_str(row.trim_start()),
                    TrimEnd => out.push_str(row.trim_end()),
                    Spaces => {
                        let mut previous = false;
                        for c in row.chars() {
                            let space = c.is_whitespace();
                            if !space || !previous {
                                out.push(if space { ' ' } else { c });
                            }
                            previous = space;
                        }
                    }
                    Number => write!(out, "{}. {row}", i + 1).ok()?,
                    Prefix => {
                        out.push_str(arg);
                        out.push_str(row);
                    }
                    Suffix => {
                        out.push_str(row);
                        out.push_str(arg);
                    }
                    Align if row.contains(arg) => {
                        let (a, b) = row.split_once(arg)?;
                        out.push_str(a.trim_end());
                        out.push_str(&" ".repeat(col - indent.columns(a.trim_end()) + 1));
                        out.push_str(arg);
                        out.push_str(b);
                    }
                    ToSpaces | ToTabs => {
                        let pad = leading(row);
                        out.push_str(
                            &super::Indent {
                                tabs: tool == ToTabs,
                                ..indent
                            }
                            .fill(indent.columns(pad)),
                        );
                        out.push_str(&row[pad.len()..]);
                    }
                    _ => out.push_str(row),
                }
                if out.len() > 32 * 1024 * 1024 {
                    return None;
                }
            }
            if !rows.is_empty() && s.ends_with('\n') {
                out.push('\n');
            }
            out
        }
    };
    Some(value)
}
pub(super) struct Job {
    id: u64,
    old: Arc<String>,
    r: Span,
    rx: mpsc::Receiver<Option<String>>,
    reverse: bool,
}
impl RustdownApp {
    pub(super) fn transform(&mut self, ctx: &egui::Context, tool: Tool) {
        if self.desk.job.is_some() {
            return;
        }
        let tab = self.tab();
        let c = cursor(ctx, tab);
        let old = tab.doc.text.clone();
        let mut r = span(&old, c);
        let indent = tab.local.indent(self.desk.prefs);
        if r.is_empty() {
            r = 0..old.len();
        }
        let (tx, rx) = mpsc::channel();
        let rev = c.primary.index < c.secondary.index;
        let eol = tab.doc.line_ending;
        let tr = crate::i18n::current() == crate::i18n::Language::Turkish as u8;
        let arg = self.desk.argument.clone();
        self.desk.job = Some(Job {
            id: tab.id,
            old: old.clone(),
            r: r.clone(),
            rx,
            reverse: rev,
        });
        let repaint = ctx.clone();
        std::thread::spawn(move || {
            let result = convert(tool, &old[r], &arg, indent, tr)
                .map(|s| crate::line_ending::normalize(&s, eol).into_owned());
            let _ = tx.send(result);
            repaint.request_repaint();
        });
    }
    pub(super) fn finish_tool(&mut self, ctx: &egui::Context) {
        let Some(job) = self.desk.job.take() else {
            return;
        };
        match job.rx.try_recv() {
            Err(mpsc::TryRecvError::Empty) => self.desk.job = Some(job),
            Ok(Some(out))
                if self.tab().id == job.id && Arc::ptr_eq(&self.tab().doc.text, &job.old) =>
            {
                let pos = job.r.start;
                self.change(ctx, job.r, &out, pos..pos + out.len(), job.reverse);
            }
            _ => self.notify(ctx, tr!("No changes", "Değişiklik yok")),
        }
    }
}
