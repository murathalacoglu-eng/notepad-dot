use super::{Span, language};
use regex::Regex;
use std::{
    collections::BTreeSet,
    sync::{Arc, LazyLock},
    time::{Duration, Instant},
};
use tree_sitter::{InputEdit, ParseOptions, Parser, Point, Tree};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    Word,
    Key,
    Name,
    Function,
    Variable,
    Number,
    String,
    Comment,
    Tag,
    Attribute,
    Property,
    Add,
    Remove,
    Bracket(u8),
}
#[derive(Clone, Debug)]
pub(crate) struct Token {
    pub r: Span,
    pub kind: Kind,
}
#[derive(Clone, Debug)]
pub(crate) struct Symbol {
    pub name: String,
    pub detail: String,
    pub r: Span,
    pub line: usize,
    pub class: bool,
    pub scope: Option<Span>,
}
#[derive(Clone, Debug)]
pub(crate) struct Problem {
    pub r: Span,
    pub line: usize,
    pub col: usize,
    pub message: String,
    pub fix: Option<String>,
    pub severity: usize,
}
#[derive(Clone, Debug)]
pub(crate) struct Hunk {
    pub old: Span,
    pub new: Span,
    pub line: usize,
}
#[derive(Default)]
pub(crate) struct Report {
    pub source: Arc<String>,
    pub base: Arc<String>,
    pub lang: &'static str,
    pub tree: Option<Tree>,
    pub tokens: Vec<Token>,
    /// One-based header line and the byte range hidden by its gutter arrow.
    pub blocks: Vec<(usize, Span)>,
    pub colors: Vec<(Span, egui::Color32)>,
    pub symbols: Vec<Symbol>,
    pub names: BTreeSet<String>,
    pub errors: Vec<Problem>,
    pub changes: Vec<Hunk>,
    pub reduced: bool,
    pub lines: Vec<usize>,
    pub islands: Vec<(Span, &'static str)>,
}
pub(super) fn line_starts(s: &str) -> Vec<usize> {
    std::iter::once(0)
        .chain(memchr::memchr_iter(b'\n', s.as_bytes()).map(|x| x + 1))
        .collect()
}
fn position(s: &str, n: usize) -> Point {
    Point::new(
        memchr::memchr_iter(b'\n', &s.as_bytes()[..n]).count(),
        s[..n].rsplit('\n').next().map_or(0, str::len),
    )
}
fn edit(old: &str, new: &str) -> InputEdit {
    let a = old.floor_char_boundary(
        old.bytes()
            .zip(new.bytes())
            .take_while(|(x, y)| x == y)
            .count(),
    );
    let n = old[a..]
        .bytes()
        .rev()
        .zip(new[a..].bytes().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let b = old.ceil_char_boundary(old.len() - n);
    let c = new.len() - (old.len() - b);
    InputEdit {
        start_byte: a,
        old_end_byte: b,
        new_end_byte: c,
        start_position: position(old, a),
        old_end_position: position(old, b),
        new_end_position: position(new, c),
    }
}
pub(super) fn parse(lang: &str, text: &str, previous: Option<&Report>) -> Option<Tree> {
    let mut parser = Parser::new();
    parser.set_language(&language::grammar(lang)?).ok()?;
    let tree = previous.filter(|s| s.lang == lang).and_then(|s| {
        let mut tree = s.tree.clone()?;
        tree.edit(&edit(&s.source, text));
        Some(tree)
    });
    let now = Instant::now();
    let mut deadline = |_: &tree_sitter::ParseState| {
        if now.elapsed() > Duration::from_millis(400) {
            std::ops::ControlFlow::Break(())
        } else {
            std::ops::ControlFlow::Continue(())
        }
    };
    parser.parse_with_options(
        &mut |i, _| &text.as_bytes()[i..],
        tree.as_ref(),
        Some(ParseOptions::new().progress_callback(&mut deadline)),
    )
}
pub(super) fn problem(
    text: &str,
    lines: &[usize],
    r: Span,
    message: String,
    fix: Option<String>,
    severity: usize,
) -> Problem {
    let line = lines.partition_point(|p| *p <= r.start);
    let col = text[lines[line - 1]..r.start].chars().count() + 1;
    Problem {
        r,
        line,
        col,
        message,
        fix,
        severity,
    }
}
impl Report {
    fn diagnostics(&mut self, tree: &Tree, offset: usize) {
        let mut cursor = tree.walk();
        loop {
            let node = cursor.node();
            if node.is_error() || node.is_missing() {
                let start = offset + node.start_byte();
                let end = (offset + node.end_byte()).min(
                    self.source
                        .floor_char_boundary((start + 96).min(self.source.len())),
                );
                let fix = (node.is_missing()
                    && matches!(node.kind(), ";" | ")" | "}" | "]" | "," | ":" | ">" | "="))
                .then(|| node.kind().to_owned());
                let msg = if node.is_missing() {
                    format!("{}  {}", tr!("Missing", "Eksik"), node.kind())
                } else {
                    format!(
                        "{}  {}",
                        tr!("Syntax error", "Sözdizimi hatası"),
                        self.source[start..end].chars().take(40).collect::<String>()
                    )
                };
                self.errors
                    .push(problem(&self.source, &self.lines, start..end, msg, fix, 1));
                if self.errors.len() >= 128 {
                    return;
                }
            } else if node.has_error() && cursor.goto_first_child() {
                continue;
            }
            while !cursor.goto_next_sibling() {
                if !cursor.goto_parent() {
                    return;
                }
            }
        }
    }
    fn scope_at(&self, start: usize, end: usize) -> Option<Span> {
        let mut node = self
            .tree
            .as_ref()?
            .root_node()
            .named_descendant_for_byte_range(start, end)?;
        while let Some(parent) = node.parent() {
            if matches!(
                parent.kind(),
                "class_declaration"
                    | "class_definition"
                    | "function_definition"
                    | "function_declaration"
                    | "method_definition"
                    | "method_declaration"
                    | "interface_declaration"
                    | "element"
            ) {
                return Some(parent.byte_range());
            }
            node = parent;
        }
        None
    }
    pub fn at(&self, i: usize) -> Option<&Token> {
        self.tokens
            .get(self.tokens.partition_point(|t| t.r.end <= i))
            .filter(|t| t.r.contains(&i))
    }
    pub fn mode(&self, i: usize) -> &'static str {
        self.islands
            .iter()
            .find(|(r, _)| r.contains(&i))
            .map_or(self.lang, |(_, l)| *l)
    }
    // Keep syntax colors on unchanged ranges until the next parser result.
    pub(crate) fn shifted(&self, text: &str) -> Vec<Token> {
        if self.tokens.is_empty() || text.len() > 1024 * 1024 {
            return vec![];
        }
        let change = edit(&self.source, text);
        let mut result = Vec::with_capacity(self.tokens.len());
        for t in &self.tokens {
            if t.r.end <= change.start_byte {
                result.push(t.clone());
            } else if t.r.start >= change.old_end_byte {
                let shift = |i| i - change.old_end_byte + change.new_end_byte;
                result.push(Token {
                    r: shift(t.r.start)..shift(t.r.end),
                    kind: t.kind,
                });
            } else if t.r.start <= change.start_byte && t.r.end >= change.old_end_byte {
                let end = t.r.end - change.old_end_byte + change.new_end_byte;
                if end > t.r.start {
                    result.push(Token {
                        r: t.r.start..end,
                        kind: t.kind,
                    });
                }
            }
        }
        result
    }
    pub(super) fn paired_tag(&self, span: &Span) -> Option<Span> {
        if !matches!(self.lang, "HTML" | "XML") || span.is_empty() {
            return None;
        }
        let name = &self.source[span.clone()];
        let tree = self.tree.as_ref()?;
        let node = tree
            .root_node()
            .named_descendant_for_byte_range(span.start, span.end)?;
        if !matches!(node.kind(), "tag_name" | "Name") || node.byte_range() != *span {
            return None;
        }
        let element = node.parent()?.parent()?;
        if element.kind() != "element" || element.has_error() {
            return None;
        }
        let mut cursor = element.walk();
        for child in element.named_children(&mut cursor) {
            if matches!(child.kind(), "start_tag" | "end_tag" | "STag" | "ETag")
                && let Some(other) = child.named_child(0)
                && other.byte_range() != *span
                && &self.source[other.byte_range()] == name
            {
                return Some(other.byte_range());
            }
        }
        None
    }
    pub(super) fn sql_preview(text: String) -> Self {
        let mut r = Self {
            lang: "SQL",
            lines: line_starts(&text),
            ..Self::default()
        };
        r.lex(&text, 0..text.len(), "SQL");
        r.source = Arc::new(text);
        r
    }
    pub fn build(
        source: Arc<String>,
        base: Arc<String>,
        lang: &'static str,
        previous: Option<&Self>,
    ) -> Self {
        let text = source.clone();
        let mut s = Self {
            source,
            base,
            lang,
            lines: line_starts(&text),
            ..Self::default()
        };
        let source = text;
        s.reduced = source.len() > 1024 * 1024
            || source.split('\n').any(|l| l.len() > 65536)
            || s.lines.len() > 100_000;
        if s.reduced {
            return s;
        }
        let tree = parse(lang, &source, previous);
        if let Some(t) = &tree {
            s.diagnostics(t, 0);
        } else if language::grammar(lang).is_some() {
            s.reduced = true;
        }
        s.tree = tree;
        s.scan(&source);
        if !s.reduced {
            s.blocks = s.fold_blocks();
        }
        if matches!(
            lang,
            "CSS" | "Less" | "SCSS" | "HTML" | "PHP" | "Vue" | "Svelte" | "XML"
        ) {
            s.colors = super::colors::find(&source);
        }
        s.errors.sort_by_key(|p| p.r.start);
        if *s.base != *source && s.base.len() <= 1024 * 1024 {
            s.changes = diff(&s.base, &source);
        }
        s
    }
}

fn regex(pattern: &str) -> Option<Regex> {
    Regex::new(pattern).ok()
}
static TOKEN: LazyLock<Option<Regex>> = LazyLock::new(|| {
    regex(
        r#"(?s)<!--.*?(?:-->|\z)|/\*.*?(?:\*/|\z)|"(?:\\.|[^"\\])*"?|'(?:\\.|[^'\\])*'?|`(?:\\.|[^`\\])*`?|//|--|#|;|\$?[\pL_][\pL\pN_]*|(?:0[xX][\da-fA-F]+|\d+(?:\.\d+)?)|[^\s]"#,
    )
});
static SCRIPT: LazyLock<Option<Regex>> =
    LazyLock::new(|| regex(r"(?is)<(script|style)\b[^>]*>(.*?)(?:</(?:script|style)\s*>|\z)"));
static PHP: LazyLock<Option<Regex>> = LazyLock::new(|| regex(r"(?is)<\?(?:php|=)?.*?(?:\?>|\z)"));
pub(super) fn ident(c: char) -> bool {
    c == '_' || c == '$' || c.is_alphanumeric()
}
fn comment(lang: &str, t: &str) -> bool {
    match t {
        "//" => !matches!(
            lang,
            "Python" | "SQL" | "Lua" | "Bash" | "Ruby" | "HTML" | "XML" | "YAML" | "TOML"
        ),
        "#" => matches!(
            lang,
            "Python"
                | "PHP"
                | "Ruby"
                | "Perl"
                | "R"
                | "PowerShell"
                | "Bash"
                | "INI"
                | "YAML"
                | "TOML"
                | "dotenv"
                | "Nginx"
                | "Apache"
                | "Dockerfile"
                | "Makefile"
                | "GraphQL"
                | "CMake"
                | "Julia"
                | "Elixir"
        ),
        "--" => matches!(lang, "SQL" | "Lua" | "Haskell"),
        ";" => matches!(lang, "INI" | "Registry" | "Clojure"),
        _ => false,
    }
}
impl Report {
    // Run once on the analysis worker. Tokens are ordered by source offset.
    // A header with several openers gets one arrow for its outermost block.
    fn fold_blocks(&self) -> Vec<(usize, Span)> {
        let mut stack = Vec::new();
        let mut blocks = Vec::new();
        let mut skip = self
            .tokens
            .iter()
            .filter(|t| matches!(t.kind, Kind::Comment | Kind::String))
            .peekable();
        let mut line = 0;
        for (i, ch) in self.source.bytes().enumerate() {
            if ch == b'\n' {
                line += 1;
                continue;
            }
            if !b"{}[]()".contains(&ch) {
                continue;
            }
            while skip.peek().is_some_and(|t| t.r.end <= i) {
                skip.next();
            }
            if skip.peek().is_some_and(|t| t.r.start <= i) {
                continue;
            }
            match ch {
                b'{' => stack.push((b'}', line)),
                b'[' => stack.push((b']', line)),
                b'(' => stack.push((b')', line)),
                _ => {
                    let Some((expected, header)) = stack.pop() else {
                        continue;
                    };
                    if expected != ch {
                        stack.clear();
                    } else if line > header + 1 {
                        blocks.push((header + 1, self.lines[header + 1]..self.lines[line]));
                    }
                }
            }
        }
        blocks.sort_unstable_by_key(|(line, body)| (*line, std::cmp::Reverse(body.end)));
        blocks.dedup_by_key(|(line, _)| *line);
        blocks
    }
    pub(crate) fn block_on_line(&self, line: usize) -> Option<&Span> {
        let i = self
            .blocks
            .binary_search_by_key(&line, |(number, _)| *number)
            .ok()?;
        Some(&self.blocks[i].1)
    }

    fn scan(&mut self, text: &str) {
        let markup = matches!(self.lang, "PHP" | "HTML" | "Vue" | "Svelte");
        if markup {
            if self.lang == "PHP"
                && let Some(re) = PHP.as_ref()
            {
                for m in re.find_iter(text).take(3000) {
                    self.islands.push((m.range(), "PHP"));
                }
            }
            if let Some(re) = SCRIPT.as_ref() {
                for m in re.captures_iter(text).take(500) {
                    if let Some(body) = m.get(2) {
                        let lang = if m[1].eq_ignore_ascii_case("style") {
                            "CSS"
                        } else {
                            "JavaScript"
                        };
                        if !self
                            .islands
                            .iter()
                            .any(|(r, _)| r.start < body.end() && body.start() < r.end)
                        {
                            if self.islands.len() < 32
                                && let Some(t) = parse(lang, body.as_str(), None)
                            {
                                self.diagnostics(&t, body.start());
                            }
                            self.islands.push((body.range(), lang));
                        }
                    }
                }
            }
            self.islands.sort_by_key(|(r, _)| r.start);
        }
        let mut last = 0;
        let outer = if markup { "HTML" } else { self.lang };
        for index in 0..self.islands.len() {
            let (range, lang) = self.islands[index].clone();
            if range.start >= last {
                self.lex(text, last..range.start, outer);
                self.lex(text, range.clone(), lang);
                last = range.end;
            }
        }
        self.lex(text, last..text.len(), outer);
    }
    fn lex(&mut self, text: &str, range: Span, lang: &str) {
        let Some(re) = TOKEN.as_ref() else {
            return;
        };
        let markup = matches!(lang, "HTML" | "XML");
        let mut in_tag = false;
        let mut prev = "";
        let mut nesting = Vec::new();
        let mut offset = range.start;
        let mut iter = re.find_iter(&text[range.clone()]);
        while let Some(m) = iter.next() {
            let a = offset + m.start();
            if self.tokens.len() >= 65_536 {
                self.reduced = true;
                return;
            }
            let mut b = offset + m.end();
            let word = m.as_str();
            let first = word.as_bytes()[0];
            let symbol = word.starts_with(ident);
            let mut kind = Kind::Word;
            if comment(lang, word) || lang == "Diff" && matches!(word, "+" | "-") {
                b = text[a..range.end].find('\n').map_or(range.end, |n| a + n);
                offset = b;
                kind = if lang == "Diff" {
                    if word == "+" { Kind::Add } else { Kind::Remove }
                } else {
                    Kind::Comment
                };
                // Restart at the next line, even when the comment contains an unmatched quote.
                iter = re.find_iter(&text[b..range.end]);
            } else if word.starts_with("/*") || word.starts_with("<!--") {
                kind = Kind::Comment;
            } else if matches!(first, b'"' | b'\'' | b'`') {
                kind = Kind::String;
            } else if !markup && b"{[(".contains(&first) {
                kind = Kind::Bracket((nesting.len() % 3) as u8);
                nesting.push(first);
            } else if !markup && b"}])".contains(&first) {
                kind = if matches!(
                    (nesting.last(), first),
                    (Some(b'{'), b'}') | (Some(b'['), b']') | (Some(b'('), b')')
                ) {
                    nesting.pop();
                    Kind::Bracket((nesting.len() % 3) as u8)
                } else {
                    Kind::Bracket(3)
                };
            } else if first.is_ascii_digit() {
                kind = Kind::Number;
            } else if markup && word == "<" {
                in_tag = true;
                kind = Kind::Tag;
            } else if markup && word == ">" {
                in_tag = false;
                kind = Kind::Tag;
            } else if symbol {
                let next = text[b..range.end].trim_start();
                let class = matches!(
                    prev,
                    "class"
                        | "struct"
                        | "interface"
                        | "enum"
                        | "trait"
                        | "type"
                        | "module"
                        | "namespace"
                );
                let declaration = class
                    || matches!(
                        prev,
                        "fn" | "function"
                            | "func"
                            | "def"
                            | "fun"
                            | "const"
                            | "let"
                            | "var"
                            | "val"
                            | "sub"
                    )
                    || lang == "SQL"
                        && matches!(
                            prev,
                            "table" | "view" | "procedure" | "function" | "trigger"
                        )
                    || word.starts_with('$') && next.starts_with('=') && !next.starts_with("==")
                    || markup && in_tag && prev == "<"
                    || lang == "Python" && next.starts_with('=') && !next.starts_with("==");
                kind = if markup {
                    if in_tag {
                        if matches!(prev, "<" | "/") {
                            Kind::Tag
                        } else {
                            Kind::Attribute
                        }
                    } else {
                        Kind::Word
                    }
                } else if first == b'$' {
                    Kind::Variable
                } else if class {
                    Kind::Name
                } else if language::keyword(lang, word) {
                    Kind::Key
                } else if next.starts_with('(')
                    || matches!(prev, "fn" | "def" | "func" | "function" | "fun")
                {
                    Kind::Function
                } else if matches!(lang, "CSS" | "SCSS" | "Less")
                    || next.starts_with(':')
                    || matches!(prev, "." | "->")
                {
                    Kind::Property
                } else if word.starts_with(char::is_uppercase) {
                    Kind::Name
                } else {
                    Kind::Variable
                };
                let typed_function = kind == Kind::Function
                    && matches!(
                        prev,
                        "void"
                            | "int"
                            | "bool"
                            | "string"
                            | "char"
                            | "long"
                            | "double"
                            | "float"
                            | "auto"
                            | "String"
                            | "public"
                            | "static"
                            | "private"
                    );
                if (declaration || typed_function) && self.symbols.len() < 2500 && word.len() < 160
                {
                    let line = self.lines.partition_point(|n| *n <= a);
                    let start = self.lines[line - 1];
                    let end = text[start..].find('\n').map_or(text.len(), |i| start + i);
                    self.symbols.push(Symbol {
                        scope: if class || kind == Kind::Function || kind == Kind::Tag {
                            self.scope_at(a, b)
                        } else {
                            None
                        },
                        name: word.into(),
                        line,
                        detail: text[start..end].trim().chars().take(120).collect(),
                        r: a..b,
                        class,
                    });
                }
                if !markup && kind != Kind::Key && word.len() < 80 && self.names.len() < 4096 {
                    self.names.insert(word.into());
                }
            }
            if kind != Kind::Word {
                self.tokens.push(Token { r: a..b, kind });
            }
            prev = if lang == "SQL" {
                match word.to_ascii_lowercase().as_str() {
                    "table" => "table",
                    "view" => "view",
                    "procedure" => "procedure",
                    "function" => "function",
                    "trigger" => "trigger",
                    _ => word,
                }
            } else {
                word
            };
        }
    }
}
pub(super) fn diff(base: &str, now: &str) -> Vec<Hunk> {
    use imara_diff::{Algorithm, Diff, InternedInput};
    let input = InternedInput::new(base, now);
    let diff = Diff::compute(Algorithm::Histogram, &input);
    let a = line_starts(base);
    let b = line_starts(now);
    let span = |rows: &[usize], max, r: std::ops::Range<u32>| {
        rows.get(r.start as usize).copied().unwrap_or(max)
            ..rows.get(r.end as usize).copied().unwrap_or(max)
    };
    diff.hunks()
        .take(500)
        .map(|h| Hunk {
            old: span(&a, base.len(), h.before),
            line: h.after.start as usize + 1,
            new: span(&b, now.len(), h.after),
        })
        .collect()
}
