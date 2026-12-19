//! PHP 8.4 stub data. All lookups are local, including on remote documents.
use super::{Report, scan};
use std::sync::LazyLock;
struct Entry {
    key: String,
    label: &'static str,
    kind: &'static str,
    module: &'static str,
    signature: &'static str,
    required: &'static str,
}
static API: LazyLock<Vec<Entry>> = LazyLock::new(|| {
    include_str!("../../../../assets/php/php84.tsv")
        .lines()
        .filter_map(|line| {
            let mut columns = line.split('\t');
            let full = columns.next()?;
            let label = full.rsplit("::").next()?;
            Some(Entry {
                key: full.to_ascii_lowercase(),
                label,
                kind: columns.next()?,
                module: columns.next()?,
                signature: columns.next().unwrap_or(""),
                required: columns.next().unwrap_or(""),
            })
        })
        .collect()
});
fn lower_bound(prefix: &str) -> usize {
    API.partition_point(|e| e.key.as_str() < prefix)
}
fn lookup(key: &str) -> Option<&'static Entry> {
    API.get(lower_bound(key)).filter(|e| e.key == key)
}
fn before(s: &str, at: usize) -> &str {
    let start = s.ceil_char_boundary(at.saturating_sub(8192));
    let part = &s[start..at];
    if start != 0
        && !s[..start].ends_with('\n')
        && let Some((_, lines)) = part.split_once('\n')
    {
        return lines;
    }
    part
}
pub(super) fn context(
    lang: &'static str,
    s: &str,
    at: usize,
    report: Option<&Report>,
) -> &'static str {
    let mode = report.map_or(lang, |r| r.mode(at));
    if lang != "PHP" {
        return mode;
    }
    let head = before(s, at);
    let php = head.rfind("<?");
    let html = head.rfind("?>");
    if php > html {
        return "PHP";
    }
    if head.rfind("<script") > head.rfind("</script") {
        return "JavaScript";
    }
    if head.rfind("<style") > head.rfind("</style") {
        return "CSS";
    }
    if html.is_some() {
        return "HTML";
    }
    if mode != "PHP" {
        return mode;
    }
    if let Some(r) = report
        && !r.islands.is_empty()
        && !r
            .islands
            .iter()
            .any(|(span, _)| span.contains(&at.saturating_sub(1)))
        && at < r.source.len()
    {
        return "HTML";
    }
    if s.trim_start().starts_with('<') && !s.trim_start().starts_with("<?") {
        "HTML"
    } else {
        "PHP"
    }
}
// Also works between an edit and the next background parse.
fn code_prefix(s: &str) -> Option<String> {
    let mut quote = None;
    let mut escaped = false;
    let mut block = false;
    let mut comment = false;
    let mut chars = s.chars().peekable();
    let mut code = String::with_capacity(s.len());
    while let Some(c) = chars.next() {
        if comment {
            if c == '\n' {
                comment = false;
                code.push(c);
            }
            continue;
        }
        if block {
            if c == '*' && chars.peek() == Some(&'/') {
                chars.next();
                block = false;
            }
            continue;
        }
        if let Some(q) = quote {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if q == c {
                quote = None;
            }
            continue;
        }
        match c {
            '"' | '\'' | '`' => {
                quote = Some(c);
                code.push(' ');
            }
            '#' if chars.peek() != Some(&'[') => comment = true,
            '/' if chars.peek() == Some(&'/') => comment = true,
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                block = true;
            }
            _ => code.push(c),
        }
    }
    (quote.is_none() && !block && !comment).then_some(code)
}
pub(super) fn in_literal(s: &str, at: usize) -> bool {
    let head = before(s, at);
    let part = head.rsplit_once("<?").map_or(head, |(_, p)| p);
    code_prefix(part).is_none()
}
fn owner(prefix: &str) -> Option<(String, bool)> {
    if let Some(left) = prefix.strip_suffix("::") {
        let name = left.rsplit(|c: char| !scan::ident(c)).next()?;
        return Some((name.to_ascii_lowercase(), true));
    }
    let left = prefix.strip_suffix("->")?.trim_end_matches('?').trim_end();
    let receiver = left.rsplit(|c: char| !scan::ident(c)).next()?;
    if !receiver.starts_with('$') {
        return None;
    }
    for (i, _) in left.rmatch_indices(receiver) {
        if left[..i].ends_with(scan::ident) {
            continue;
        }
        let Some(value) = left[i + receiver.len()..].trim_start().strip_prefix('=') else {
            continue;
        };
        let value = value.trim_start();
        let class = if let Some(init) = value.strip_prefix("new ") {
            init.trim_start()
                .trim_start_matches('\\')
                .split(|c: char| !scan::ident(c))
                .next()?
        } else if value.starts_with("mysqli_connect(") {
            "mysqli"
        } else {
            return None;
        };
        return Some((class.to_ascii_lowercase(), false));
    }
    None
}
fn key(prefix: &str, name: &str) -> Option<String> {
    if prefix.ends_with("->") || prefix.ends_with("::") {
        let (class, _) = owner(prefix)?;
        return Some(format!("{class}::{}", name.to_ascii_lowercase()));
    }
    Some(name.to_ascii_lowercase())
}
pub(super) fn complete(
    s: &str,
    range: &super::Span,
    query: &str,
    add: &mut impl FnMut(&str, &str, &str),
) {
    let left = before(s, range.start);
    let member = left.ends_with("->") || left.ends_with("::");
    if query.starts_with('$') || left.ends_with('.') || left.ends_with("function ") {
        return;
    }
    let Some(prefix) = key(left, query) else {
        return;
    };
    let existing = s[range.end..].trim_start().starts_with('(');
    let static_call = left.ends_with("::");
    let offer = |e: &Entry, add: &mut dyn FnMut(&str, &str, &str)| {
        let body = if e.signature.is_empty() || existing {
            e.label.to_owned()
        } else {
            let fields = e
                .required
                .split(',')
                .filter(|s| !s.is_empty())
                .map(|p| format!("«{p}»"))
                .collect::<Vec<_>>()
                .join(", ");
            if fields.is_empty() {
                format!("{}()", e.label)
            } else {
                format!("{}({fields})«»", e.label)
            }
        };
        let hint = match e.key.as_str() {
            "file_get_contents" => tr!("Read a file", "Dosya içeriğini okur"),
            "file_put_contents" => tr!("Write a file", "Dosyaya veri yazar"),
            "file_exists" => tr!(
                "Check if a file exists",
                "Dosya veya klasör varlığını denetler"
            ),
            _ => e.module,
        };
        add(
            e.label,
            &body,
            &format!("{hint} · PHP 8.4 · {}{}", e.label, e.signature),
        );
    };
    if !member && "file_".starts_with(query) && query.len() >= 2 {
        for name in ["file_get_contents", "file_put_contents", "file_exists"] {
            if let Some(e) = lookup(name) {
                offer(e, add);
            }
        }
    }
    for e in API[lower_bound(&prefix)..]
        .iter()
        .take_while(|e| e.key.starts_with(&prefix))
        .filter(|e| {
            if member {
                if static_call {
                    matches!(e.kind, "static" | "const")
                } else {
                    e.kind == "method"
                }
            } else {
                !e.key.contains("::")
            }
        })
        .take(80)
    {
        offer(e, add);
    }
}
pub(super) fn call(s: &str, at: usize) -> Option<(String, usize)> {
    let head = before(s, at);
    if !head.contains('(') {
        return None;
    }
    let code = code_prefix(head.rsplit_once("<?").map_or(head, |(_, p)| p))?;
    let mut depth = 0usize;
    let mut arg = 0;
    for (i, c) in code.char_indices().rev() {
        match c {
            ')' | ']' | '}' => depth += 1,
            '(' if depth == 0 => {
                let left = code[..i].trim_end();
                let name = left.rsplit(|c: char| !scan::ident(c)).next()?;
                let e = lookup(&key(&left[..left.len() - name.len()], name)?)?;
                return Some((format!("{}{}", e.label, e.signature), arg));
            }
            '(' | '[' | '{' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => arg += 1,
            ';' if depth == 0 => break,
            _ => {}
        }
    }
    None
}
