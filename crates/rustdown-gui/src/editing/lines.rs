use super::{Span, Tool};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Indent {
    pub width: usize,
    pub tabs: bool,
}

pub(crate) fn leading(s: &str) -> &str {
    &s[..s.len() - s.trim_start_matches([' ', '\t']).len()]
}
pub(super) fn start(s: &str, at: usize) -> usize {
    s[..at].rfind('\n').map_or(0, |i| i + 1)
}
pub(super) fn end(s: &str, at: usize) -> usize {
    let i = s[at..].find('\n').map_or(s.len(), |n| at + n);
    i - usize::from(s[..i].ends_with('\r'))
}
pub(super) fn block(s: &str, r: &Span) -> Span {
    let last = if !r.is_empty() && s[..r.end].ends_with('\n') {
        r.end - 1
    } else {
        r.end
    };
    start(s, r.start)..end(s, last)
}

impl Indent {
    pub(crate) fn detect(s: &str) -> Option<Self> {
        let mut tabs = 0;
        let mut spaces = 0;
        let mut width = 0;
        let mut previous = 0;
        for line in s[..s.floor_char_boundary(s.len().min(65536))]
            .lines()
            .take(500)
        {
            if line.trim().is_empty() {
                continue;
            }
            let p = leading(line);
            if p.starts_with('\t') {
                tabs += 1;
            } else if !p.is_empty() {
                spaces += 1;
                let step = p.len().saturating_sub(previous);
                if (2..=8).contains(&step) && (width == 0 || step < width) {
                    width = step;
                }
            }
            previous = p.len();
        }
        if tabs > spaces {
            Some(Self {
                tabs: true,
                width: 4,
            })
        } else if width > 0 {
            Some(Self { tabs: false, width })
        } else {
            None
        }
    }
    pub(super) fn columns(self, s: &str) -> usize {
        s.chars().fold(0, |n, c| {
            n + if c == '\t' {
                self.width - n % self.width
            } else {
                1
            }
        })
    }
    pub(super) fn fill(self, count: usize) -> String {
        if self.tabs {
            "\t".repeat(count / self.width) + &" ".repeat(count % self.width)
        } else {
            " ".repeat(count)
        }
    }
    pub(crate) fn step(self, s: &str) -> String {
        if self.tabs {
            "\t".into()
        } else {
            " ".repeat(self.width - self.columns(s) % self.width)
        }
    }
    pub(crate) fn less(self, p: &str) -> usize {
        if p.ends_with('\t') {
            return 1;
        }
        let m = self.columns(p).saturating_sub(1) % self.width + 1;
        m.min(p.len() - p.trim_end_matches(' ').len())
    }
}

pub(super) fn comment(ext: &str) -> (&'static str, &'static str) {
    match ext {
        "py" | "pyw" | "sh" | "bash" | "zsh" | "rb" | "ps1" | "pl" | "yaml" | "yml" | "toml"
        | "env" | "conf" | "properties" => ("#", ""),
        "sql" | "lua" => ("--", ""),
        "html" | "htm" | "xml" | "svg" | "md" | "markdown" => ("<!--", "-->"),
        "css" => ("/*", "*/"),
        "ini" | "reg" => (";", ""),
        "bat" | "cmd" => ("REM", ""),
        _ => ("//", ""),
    }
}

pub(super) fn line_change(
    source: &str,
    selection: Span,
    tool: Tool,
    eol: &str,
    indent: Indent,
    ext: &str,
) -> Option<(Span, String, Span)> {
    let bounds = block(source, &selection);
    let data = &source[bounds.clone()];
    let relative_start = selection.start - bounds.start;
    let relative_end = selection.end - bounds.start;
    let next = source[bounds.end..]
        .find('\n')
        .map_or(source.len(), |n| bounds.end + n + 1);
    let prev = start(source, bounds.start.saturating_sub(1));
    let mut shift = bounds.start;
    let mut range = bounds.clone();
    let mut value = String::new();
    match tool {
        Tool::Up if bounds.start > 0 => {
            range.start = prev;
            shift = prev;
            let before = end(source, prev);
            value.push_str(data);
            value.push_str(&source[before..bounds.start]);
            value.push_str(&source[prev..before]);
        }
        Tool::Down if bounds.end < source.len() => {
            range.end = end(source, next);
            value.push_str(&source[next..range.end]);
            value.push_str(&source[bounds.end..next]);
            shift += value.len();
            value.push_str(data);
        }
        Tool::CopyUp | Tool::CopyDown => {
            value = format!("{data}{eol}{data}");
            if tool == Tool::CopyDown {
                shift += data.len() + eol.len();
            }
        }
        Tool::Remove => {
            if bounds.end == source.len() && bounds.start > 0 {
                range.start = end(source, prev);
            }
            range.end = next;
            let target = range.start;
            return Some((range, value, target..target));
        }
        Tool::Above | Tool::Below => {
            let pos = if tool == Tool::Above {
                bounds.start
            } else {
                bounds.end
            };
            let prefix = leading(if tool == Tool::Above {
                data
            } else {
                &source[start(source, bounds.end)..bounds.end]
            });
            let at = pos + prefix.len() + if tool == Tool::Above { 0 } else { eol.len() };
            let inserted = if tool == Tool::Above {
                format!("{prefix}{eol}")
            } else {
                format!("{eol}{prefix}")
            };
            return Some((pos..pos, inserted, at..at));
        }
        Tool::Comment | Tool::Indent | Tool::Outdent => {
            let (left, right) = comment(ext);
            let uncomment = tool == Tool::Comment
                && data.lines().filter(|l| !l.trim().is_empty()).all(|l| {
                    l.trim_start_matches([' ', '\t']).starts_with(left)
                        && l.trim_end().ends_with(right)
                });
            let mut offset = 0;
            let mut new_a = relative_start;
            let mut new_z = relative_end;
            for line in data.split('\n') {
                let pre = leading(line);
                let body = &line[pre.len()..];
                let mut remove = 0;
                let mut add = String::new();
                let mut suffix = "";
                let raw = body.trim_end_matches('\r');
                let mut remove_right = 0;
                match tool {
                    Tool::Indent => add = indent.step(pre),
                    Tool::Outdent => remove = indent.less(pre),
                    _ if raw.trim().is_empty() => {}
                    _ if uncomment => {
                        let rest = &raw[left.len()..];
                        remove = left.len() + usize::from(rest.starts_with(' '));
                        if !right.is_empty() {
                            let trailing = raw.trim_end().len().saturating_sub(right.len());
                            remove_right =
                                raw.len() - trailing + usize::from(raw[..trailing].ends_with(' '));
                            remove_right = remove_right.min(raw.len().saturating_sub(remove));
                        }
                    }
                    _ => {
                        add = format!("{left} ");
                        suffix = right;
                    }
                }
                let at = offset + pre.len() - if tool == Tool::Outdent { remove } else { 0 };
                let new = if suffix.is_empty() {
                    String::new()
                } else {
                    format!(" {suffix}")
                };
                for (old, target) in [(relative_start, &mut new_a), (relative_end, &mut new_z)] {
                    if old >= at {
                        *target = *target + add.len() - remove.min(old - at);
                    }
                    let tail = offset + pre.len() + raw.len();
                    if old >= tail {
                        *target = *target + new.len() - remove_right;
                    } else if old > tail - remove_right {
                        *target -= old - (tail - remove_right);
                    }
                }
                let pos = at - offset;
                value.push_str(&line[..pos]);
                value.push_str(&add);
                let tail = pre.len() + raw.len();
                value.push_str(&line[pos + remove..tail - remove_right]);
                value.push_str(&new);
                value.push_str(&line[tail..]);
                offset += line.len() + 1;
                if offset <= data.len() {
                    value.push('\n');
                }
            }
            return Some((range, value, shift + new_a..shift + new_z));
        }
        _ => return None,
    }
    Some((range, value, shift + relative_start..shift + relative_end))
}
