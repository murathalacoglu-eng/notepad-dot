//! Conservative leading-whitespace only rules for block-oriented languages.
//! Never reflow a multiline literal, continuation line or unknown heredoc.
use super::{Style, invalid};
fn bounds(lang: &str, line: &str) -> (usize, usize) {
    let first = line
        .split(|c: char| !c.is_alphabetic())
        .next()
        .unwrap_or("");
    let last = line.split_ascii_whitespace().next_back().unwrap_or("");
    let (close, open) = match lang {
        "Bash" => (
            matches!(first, "fi" | "done" | "esac" | "else" | "elif"),
            matches!(last, "then" | "do" | "else") || first == "case" && last == "in",
        ),
        "Ruby" => (
            matches!(
                first,
                "end" | "else" | "elsif" | "when" | "rescue" | "ensure"
            ),
            matches!(
                first,
                "class"
                    | "module"
                    | "def"
                    | "if"
                    | "unless"
                    | "while"
                    | "until"
                    | "case"
                    | "begin"
                    | "for"
                    | "else"
                    | "elsif"
                    | "when"
                    | "rescue"
                    | "ensure"
            ) || last == "do"
                || line.contains(" do |"),
        ),
        "Lua" => (
            matches!(first, "end" | "else" | "elseif" | "until"),
            matches!(last, "then" | "do" | "else" | "repeat")
                || first == "function"
                || line.starts_with("local function "),
        ),
        "Elixir" => (
            matches!(first, "end" | "else" | "rescue" | "after"),
            matches!(last, "do" | "else" | "rescue" | "after"),
        ),
        "Julia" => (
            matches!(first, "end" | "else" | "elseif" | "catch" | "finally"),
            matches!(
                first,
                "function"
                    | "for"
                    | "if"
                    | "while"
                    | "module"
                    | "let"
                    | "struct"
                    | "begin"
                    | "try"
                    | "else"
                    | "elseif"
                    | "catch"
                    | "finally"
            ),
        ),
        "CMake" => (
            matches!(
                first,
                "endif"
                    | "endforeach"
                    | "endwhile"
                    | "endmacro"
                    | "endfunction"
                    | "else"
                    | "elseif"
            ),
            matches!(
                first,
                "if" | "foreach" | "while" | "macro" | "function" | "else" | "elseif"
            ),
        ),
        "Apache" => (
            line.starts_with("</"),
            line.starts_with('<') && !line.starts_with("</") && line.ends_with('>'),
        ),
        "LaTeX" => (line.starts_with("\\end{"), line.starts_with("\\begin{")),
        "Pascal" => (
            matches!(first, "end" | "until"),
            matches!(last, "begin" | "repeat" | "record" | "try"),
        ),
        "Visual Basic" => (
            matches!(
                first,
                "end" | "next" | "loop" | "else" | "elseif" | "catch" | "finally"
            ),
            matches!(
                first,
                "sub"
                    | "function"
                    | "class"
                    | "module"
                    | "for"
                    | "try"
                    | "do"
                    | "else"
                    | "catch"
                    | "finally"
            ) || last == "then",
        ),
        _ => (false, false),
    };
    (usize::from(close), usize::from(open))
}
pub(super) fn format(lang: &str, text: &str, style: Style) -> Result<String, String> {
    let unit = style.unit();
    let mut out = String::with_capacity(text.len());
    let mut stack = Vec::new();
    let mut blocks = 0usize;
    let mut nested = false;
    let hash = matches!(
        lang,
        "Bash"
            | "Ruby"
            | "PowerShell"
            | "Perl"
            | "Julia"
            | "CMake"
            | "R"
            | "Nginx"
            | "Apache"
            | "Elixir"
    );
    let dash = matches!(lang, "Lua" | "Haskell");
    for raw in text.lines() {
        let line = raw.trim_start_matches([' ', '\t']);
        if line.is_empty() {
            out.push('\n');
            continue;
        }
        if line.ends_with(['\\', '\x60'])
            || [
                "<<<",
                "<<-",
                "\"\"\"",
                "'''",
                "/*",
                "*/",
                "<#",
                "#>",
                "@\"",
                "@'",
                "[[",
                "%q",
                "\\begin{verbatim}",
                "\\begin{lstlisting}",
            ]
            .iter()
            .any(|s| line.contains(s))
            || hash && line.contains("<<")
            || lang == "Zig" && line.starts_with("\\\\")
            || lang == "Perl" && line.starts_with("__")
        {
            return Err(invalid());
        }
        let mut quote = None;
        let mut escape = false;
        let mut depth = stack.len();
        let mut leading = true;
        let mut code = line;
        for (i, c) in line.char_indices() {
            if escape {
                escape = false;
                continue;
            }
            if c == '\\' || lang == "PowerShell" && c == '\x60' {
                escape = true;
                continue;
            }
            if let Some(q) = quote {
                if c == q {
                    quote = None;
                }
                continue;
            }
            if hash && c == '#'
                || dash && line[i..].starts_with("--")
                || !hash && line[i..].starts_with("//")
                || matches!(
                    (lang, c),
                    ("LaTeX", '%') | ("Clojure", ';') | ("Visual Basic", '\'')
                )
            {
                code = &line[..i];
                break;
            }
            if c.is_whitespace() {
                continue;
            }
            if matches!(c, ')' | ']' | '}') {
                if stack.pop() != Some(c) {
                    return Err(invalid());
                }
                if leading {
                    depth = stack.len();
                }
            } else {
                leading = false;
                match c {
                    '{' => stack.push('}'),
                    '[' => stack.push(']'),
                    '(' => stack.push(')'),
                    '"' | '\'' | '\x60' => quote = Some(c),
                    _ => {}
                }
            }
        }
        if quote.is_some() {
            return Err(invalid());
        }
        let (close, open) = bounds(lang, &code.trim_end().to_ascii_lowercase());
        blocks = blocks.checked_sub(close).ok_or_else(invalid)?;
        if depth + blocks > 128 {
            return Err(invalid());
        }
        nested |= depth + blocks > 0;
        for _ in 0..depth + blocks {
            out.push_str(&unit);
        }
        blocks += open;
        out.push_str(line);
        out.push('\n');
        if out.len() > 8 * 1024 * 1024 {
            return Err(invalid());
        }
    }
    if blocks != 0 || !stack.is_empty() {
        return Err(invalid());
    }
    if nested { Ok(out) } else { Ok(text.to_owned()) }
}
