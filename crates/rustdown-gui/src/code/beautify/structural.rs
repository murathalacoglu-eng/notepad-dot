//! Reflow only trivia between syntax tokens. Reparse before accepting a change.
use super::{Style, invalid, scan};
use tree_sitter::{Node, Tree};

// Only process complete HTML islands identified by the PHP parser. PHP strings,
// heredocs and partially open tags around a PHP insertion are not HTML inputs.
pub(super) fn mixed(
    text: &str,
    style: Style,
    cancel: &super::Arc<super::AtomicBool>,
    cached: &mut Option<super::Engine>,
) -> Result<String, String> {
    let php = tree("PHP", text)?;
    let mut cursor = php.walk();
    let mut engine = None;
    let mut result = String::new();
    let mut end = 0;
    loop {
        let node = cursor.node();
        if node.kind() == "text" {
            let raw = &text[node.byte_range()];
            let fragment = raw.trim();
            if fragment.starts_with('<')
                && fragment.ends_with('>')
                && tree("HTML", fragment).is_ok()
            {
                if engine.is_none() {
                    engine = Some(super::Engine::cached(cached, "html", cancel.clone())?);
                }
                let formatted = engine
                    .as_ref()
                    .ok_or_else(invalid)?
                    .styled(fragment, style, "")?;
                let start = node.start_byte() + raw.len() - raw.trim_start().len();
                result.push_str(&text[end..start]);
                result.push_str(formatted.trim());
                end = start + fragment.len();
            }
        } else if cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                result.push_str(&text[end..]);
                return Ok(result);
            }
        }
    }
}

pub(super) fn tree(lang: &str, text: &str) -> Result<Tree, String> {
    let tree = scan::parse(lang, text, None).ok_or_else(invalid)?;
    if tree.root_node().has_error() {
        return Err(invalid());
    }
    Ok(tree)
}
pub(super) fn check_boundaries(
    lang: &str,
    text: &str,
    ranges: &super::Selections,
) -> Result<(), String> {
    let parsed = tree(lang, text)?;
    for (range, _) in ranges {
        for at in [range.start, range.end] {
            let mut node = parsed.root_node().descendant_for_byte_range(at, at);
            while let Some(n) = node {
                if n.start_byte() < at && at < n.end_byte() && opaque(n) {
                    return Err(invalid());
                }
                node = n.parent();
            }
        }
    }
    Ok(())
}
fn opaque(n: Node<'_>) -> bool {
    let k = n.kind();
    n.child_count() == 0
        || k.contains("string")
        || k.contains("comment")
        || k.starts_with("preproc")
        || matches!(
            k,
            "token_tree"
                | "macro_definition"
                | "char_literal"
                | "character_literal"
                | "raw_string_literal"
                | "lifetime"
                | "interpolation"
                | "escape_sequence"
        )
}
struct Piece<'a> {
    value: &'a str,
    gap: &'a str,
    parent: &'static str,
    kind: &'static str,
    indent: usize,
}
fn pieces<'a>(tree: &Tree, text: &'a str, python: bool) -> Result<Vec<Piece<'a>>, String> {
    let mut out = Vec::new();
    let mut cursor = tree.walk();
    let mut end = 0;
    let mut indent = 0usize;
    loop {
        let node = cursor.node();
        let block = node.kind() == "block" && python;
        if !opaque(node) && cursor.goto_first_child() {
            indent += usize::from(block);
            continue;
        }
        if node.end_byte() > node.start_byte() {
            let gap = text.get(end..node.start_byte()).ok_or_else(invalid)?;
            if !gap.trim().is_empty() {
                return Err(invalid());
            }
            out.push(Piece {
                value: &text[node.byte_range()],
                gap,
                parent: node.parent().map_or("", |n| n.kind()),
                kind: node.kind(),
                indent,
            });
            end = node.end_byte();
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                if !text[end..].trim().is_empty() {
                    return Err(invalid());
                }
                return Ok(out);
            }
            if python && cursor.node().kind() == "block" {
                indent = indent.saturating_sub(1);
            }
        }
    }
}
fn space(a: &Piece<'_>, b: &Piece<'_>, lang: &str) -> bool {
    let python = lang == "Python";
    let (x, y) = (a.value, b.value);
    if lang == "PHP" && x == "$" {
        return false;
    }
    if matches!(y, ")" | "]" | "," | ";" | "." | "::" | "?.")
        || matches!(lang, "C" | "C++") && (x == "->" || y == "->")
        || lang == "Rust" && (x == "&" && a.parent == "reference_type" || y == "?")
        || lang == "C#" && (y == "?" && b.parent == "nullable_type" || x == "?" && y == ".")
        || python && matches!(x, "*" | "**") && a.parent.contains("splat")
        || matches!(x, "(" | "[" | "." | "::" | "?." | "@" | "#")
    {
        return false;
    }
    if y == "(" {
        return matches!(
            x,
            "if" | "while"
                | "switch"
                | "for"
                | "catch"
                | "return"
                | "foreach"
                | "using"
                | "with"
                | "lock"
                | "="
                | "=>"
                | "else"
                | "in"
        );
    }
    if y == "[" && !matches!(x, "=" | "return" | "," | ":") {
        return false;
    }
    if y == ":" && !matches!(b.parent, "conditional_expression" | "base_list") {
        return false;
    }
    if x == ":" && a.parent == "slice" {
        return false;
    }
    if x == "," || x == ";" {
        return true;
    }
    if x == "!"
        || x == "~"
        || matches!(
            a.parent,
            "unary_expression"
                | "unary_operator"
                | "prefix_unary_expression"
                | "reference_expression"
                | "pointer_expression"
        ) && matches!(x, "+" | "-" | "&" | "*")
    {
        return false;
    }
    if python
        && (x == "=" && matches!(a.parent, "keyword_argument" | "default_parameter")
            || y == "=" && matches!(b.parent, "keyword_argument" | "default_parameter"))
    {
        return false;
    }
    if matches!(x, "++" | "--")
        || matches!(y, "++" | "--")
        || y == "!" && b.parent == "macro_invocation"
    {
        return false;
    }
    if matches!(
        a.parent,
        "type_arguments" | "type_parameters" | "type_argument_list" | "template_argument_list"
    ) && x == "<"
        || matches!(
            b.parent,
            "type_arguments" | "type_parameters" | "type_argument_list" | "template_argument_list"
        ) && matches!(y, "<" | ">")
    {
        return false;
    }
    true
}

pub(super) fn native(lang: &str, text: &str, style: Style) -> Result<String, String> {
    let python = lang == "Python";
    let json = lang == "JSON";
    let tree1 = tree(lang, text)?;
    let items = pieces(&tree1, text, python)?;
    if items.is_empty() {
        return Ok(text.into());
    }
    let unit = style.unit();
    let mut result = String::with_capacity(text.len());
    let mut level = 0usize;
    let mut parens = 0usize;
    for (i, item) in items.iter().enumerate() {
        let x = item.value;
        let close = x == "}" || json && x == "]";
        let open = x == "{" || json && x == "[";
        if close {
            level = level.saturating_sub(1);
        }
        if let Some(last) = i.checked_sub(1).and_then(|j| items.get(j)) {
            let prev = last.value;
            let empty = matches!((prev, x), ("{", "}") | ("[", "]"));
            let existing = item.gap.contains('\n');
            let newline = if python {
                existing
            } else if json {
                !empty && (matches!(prev, "{" | "[" | ",") || close)
            } else {
                !empty
                    && (existing
                        || lang == "PHP" && prev == "<?php"
                        || prev == "{"
                        || close
                        || prev == ";" && parens == 0
                        || prev == "}"
                            && !matches!(
                                x,
                                ";" | ","
                                    | ")"
                                    | "]"
                                    | "."
                                    | "else"
                                    | "catch"
                                    | "finally"
                                    | "while"
                                    | "?"
                            )
                        || lang == "C#" && x == "{" && !item.parent.contains("initializer"))
            };
            if newline {
                result.push('\n');
                if !json && item.gap.matches('\n').count() >= 2 {
                    result.push('\n');
                }
                let depth = if python {
                    item.indent + usize::from(parens > 0 && !matches!(x, ")" | "]" | "}"))
                } else {
                    level
                };
                if depth > 160 {
                    return Err(invalid());
                }
                for _ in 0..depth {
                    result.push_str(&unit);
                }
            } else if !empty && space(last, item, lang) {
                result.push(' ');
            }
        }
        result.push_str(x);
        if result.len() > 8 * 1024 * 1024 {
            return Err(invalid());
        }
        if open {
            level += 1;
        }
        if matches!(x, "(" | "[") || python && x == "{" {
            parens += 1;
        }
        if matches!(x, ")" | "]") || python && x == "}" {
            parens = parens.saturating_sub(1);
        }
    }
    let tree2 = tree(lang, &result)?;
    let check = pieces(&tree2, &result, python)?;
    if !items.iter().zip(&check).all(|(a, b)| {
        a.value == b.value && a.kind == b.kind && a.parent == b.parent && a.indent == b.indent
    }) || items.len() != check.len()
        || tree1.root_node().to_sexp() != tree2.root_node().to_sexp()
    {
        return Err(invalid());
    }
    Ok(result)
}

// Use the native SQL engine only when both parse trees agree. Identifiers,
// comments, placeholders and string literals are required to match byte-for-byte.
pub(super) fn sql(text: &str, style: Style, dialect: &str) -> Option<String> {
    use sqlformat::{Dialect, FormatOptions, Indent, QueryParams};
    let dialect = match dialect {
        "sql" => Dialect::Generic,
        "postgresql" => Dialect::PostgreSql,
        "transactsql" => Dialect::SQLServer,
        _ => return None,
    };
    if text.len() > 524_288 || text.contains(['$', '#', '\x60']) {
        return None;
    }
    let original = tree("SQL", text).ok()?;
    let options = FormatOptions {
        indent: if style.tabs {
            Indent::Tabs
        } else {
            Indent::Spaces(style.width)
        },
        uppercase: Some(true),
        dialect,
        joins_as_top_level: true,
        max_inline_block: usize::from(style.columns).min(80),
        ..Default::default()
    };
    let result = sqlformat::format(text, &QueryParams::None, &options);
    let parsed = tree("SQL", &result).ok()?;
    let a = pieces(&original, text, false).ok()?;
    let b = pieces(&parsed, &result, false).ok()?;
    if a.len() != b.len()
        || !a.iter().zip(&b).all(|(x, y)| {
            x.kind == y.kind
                && x.parent == y.parent
                && (x.value == y.value
                    || x.kind.starts_with("keyword_") && x.value.eq_ignore_ascii_case(y.value))
        })
    {
        return None;
    }
    Some(result)
}

// Fast path for flat statements. Deliberately narrow grammar: strings,
// comments, nested scopes, ASI, attributes and any ambiguous construct are
// delegated to Prettier. Both input and output still go through Tree-sitter.
pub(super) fn flat(lang: &str, text: &str, style: Style) -> Option<String> {
    use regex::Regex;
    use std::sync::LazyLock;
    static STATEMENT: LazyLock<Option<Regex>> = LazyLock::new(|| {
        Regex::new(
        r"^(?:(?:let|const|var)\s+)?[$A-Za-z_][\w$]*(?:\.[A-Za-z_]\w*)*\s*(?:[+*/-]?=)\s*(?:[$A-Za-z_][\w$]*(?:\([^();]*\))?|\d+(?:\.\d+)?)(?:\s*[+*/-]\s*(?:[$A-Za-z_][\w$]*|\d+(?:\.\d+)?))*;$"
    ).ok()
    });
    static CSS: LazyLock<Option<Regex>> = LazyLock::new(|| {
        Regex::new(
        r"^\s*([.#]?[a-zA-Z][\w-]*)\s*\{(\s*(?:[a-zA-Z][\w-]*\s*:\s*[-#\w.%]+\s*;\s*)*(?:[a-zA-Z][\w-]*\s*:\s*[-#\w.%]+\s*)?)\}$"
    ).ok()
    });
    if text.len() > 262_144 {
        return None;
    }
    if lang == "CSS" {
        let mut out = String::with_capacity(text.len());
        let unit = style.unit();
        for rule in text.trim().split_inclusive('}') {
            let captures = CSS.as_ref()?.captures(rule)?;
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(&captures[1]);
            out.push_str(" {\n");
            for field in captures[2].trim().trim_end_matches(';').split(';') {
                let (name, value) = field.split_once(':')?;
                if name.trim().starts_with("--")
                    || field.len() + unit.len() + 2 > usize::from(style.columns)
                {
                    return None;
                }
                out.push_str(&unit);
                out.push_str(name.trim());
                out.push_str(": ");
                out.push_str(value.trim());
                out.push_str(";\n");
            }
            out.push('}');
        }
        return Some(out);
    }
    let source = match lang {
        "PHP" => text.trim().strip_prefix("<?php")?.trim(),
        "JavaScript" | "Google Apps Script" | "TypeScript" if style.prettier.semi => text.trim(),
        _ => return None,
    };
    if source.is_empty()
        || ["//", "/*", "*/"].iter().any(|p| source.contains(p))
        || !source.bytes().all(|b| {
            b.is_ascii_alphanumeric() || b.is_ascii_whitespace() || b"_$;=.,+*/-()".contains(&b)
        })
    {
        return None;
    }
    let rx = STATEMENT.as_ref()?;
    for statement in source.split_inclusive(';') {
        if !rx.is_match(statement.trim()) || statement.trim().len() > usize::from(style.columns) {
            return None;
        }
    }
    let out = native(lang, text, style).ok()?;
    if out.lines().any(|l| l.len() > usize::from(style.columns)) {
        return None;
    }
    Some(out)
}
