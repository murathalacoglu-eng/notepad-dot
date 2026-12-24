use super::*;
use std::fmt::Write as _;
pub(super) fn literal(e: Engine, s: &str) -> String {
    if e.mysql() {
        let mut hex = String::new();
        for b in s.bytes() {
            let _ = write!(hex, "{b:02x}");
        }
        format!("CONVERT(X'{hex}' USING utf8mb4)")
    } else if e == Engine::PostgreSQL {
        format!("E'{}'", s.replace('\\', "\\\\").replace('\'', "''"))
    } else {
        format!("'{}'", s.replace('\'', "''"))
    }
}
fn syntax() -> String {
    tr!(
        "Unclosed SQL quote, comment or delimiter",
        "Kapanmamış SQL tırnağı, yorumu veya ayırıcı"
    )
    .into()
}
pub(super) fn split(e: Engine, text: &str, at: Option<usize>) -> Result<Vec<String>> {
    let b = text.as_bytes();
    let mut out = vec![];
    let mut delimiter = ";";
    let mut i = 0;
    let mut start = 0;
    let mut trigger = false;
    let mut blocks = 0;
    let mut meaningful = false;
    while i < b.len() {
        let rest = &b[i..];
        if rest.starts_with(b"--") || e.mysql() && b[i] == b'#' {
            i += rest.iter().position(|&c| c == b'\n').unwrap_or(rest.len());
            continue;
        }
        if rest.starts_with(b"/*") {
            let mut depth = 1;
            i += 2;
            while i < b.len() && depth > 0 {
                if b[i..].starts_with(b"*/") {
                    depth -= 1;
                    i += 2;
                } else if e == Engine::PostgreSQL && b[i..].starts_with(b"/*") {
                    depth += 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
            if depth != 0 {
                return Err(syntax());
            }
            continue;
        }
        if b[i].is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if e.mysql()
            && !meaningful
            && rest.len() > 9
            && rest[..9].eq_ignore_ascii_case(b"delimiter")
            && rest[9].is_ascii_whitespace()
        {
            let end = i + rest.iter().position(|&v| v == b'\n').unwrap_or(rest.len());
            delimiter = text[i + 9..end].trim();
            if delimiter.is_empty() {
                return Err(syntax());
            }
            i = end;
            start = i;
            continue;
        }
        if blocks == 0 && rest.starts_with(delimiter.as_bytes()) {
            if meaningful {
                out.push((i + delimiter.len(), text[start..i].trim().to_string()));
            }
            i += delimiter.len();
            start = i;
            trigger = false;
            meaningful = false;
            continue;
        }
        meaningful = true;
        if matches!(b[i], b'\'' | b'"' | 96) || (b[i] == b'[' && e == Engine::SQLite) {
            let quote = if b[i] == b'[' { b']' } else { b[i] };
            let escape =
                e.mysql() || e == Engine::PostgreSQL && i > 0 && matches!(b[i - 1], b'e' | b'E');
            i += 1;
            loop {
                if i >= b.len() {
                    return Err(syntax());
                }
                if b[i] == quote {
                    i += 1;
                    if b.get(i) == Some(&quote) {
                        i += 1;
                    } else {
                        break;
                    }
                } else if escape && b[i] == b'\\' {
                    i += 2;
                } else {
                    i += 1;
                }
            }
            continue;
        }
        if e == Engine::PostgreSQL
            && b[i] == b'$'
            && let Some(n) = rest[1..].iter().position(|&c| c == b'$')
            && rest[1..=n]
                .iter()
                .all(|v| v.is_ascii_alphanumeric() || *v == b'_')
        {
            let tag = &text[i..i + n + 2];
            i += tag.len();
            i += text[i..].find(tag).ok_or_else(syntax)? + tag.len();
            continue;
        }
        if e == Engine::SQLite && b[i].is_ascii_alphabetic() {
            let j = i;
            i += 1;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
            let token = &text[j..i];
            if token.eq_ignore_ascii_case("trigger") {
                trigger = true;
            }
            if trigger {
                if token.eq_ignore_ascii_case("begin") || token.eq_ignore_ascii_case("case") {
                    blocks += 1;
                } else if token.eq_ignore_ascii_case("end") && blocks > 0 {
                    blocks -= 1;
                }
            }
            continue;
        }
        i += 1;
    }
    if blocks != 0 {
        return Err(syntax());
    }
    if meaningful {
        out.push((text.len(), text[start..].trim().into()));
    }
    if let Some(at) = at {
        let index = out
            .iter()
            .position(|(end, _)| *end > at)
            .unwrap_or_else(|| out.len().saturating_sub(1));
        return Ok(out
            .into_iter()
            .skip(index)
            .take(1)
            .map(|(_, s)| s)
            .collect());
    }
    Ok(out.into_iter().map(|(_, s)| s).collect())
}
pub(super) fn first(s: &str) -> String {
    s.split_whitespace()
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase()
}
pub(super) fn safe_read(s: &str) -> bool {
    matches!(first(s).as_str(), "SELECT" | "SHOW" | "DESCRIBE" | "VALUES")
        && !s.to_ascii_uppercase().contains(" INTO ")
}
pub(super) fn sensitive(s: &str) -> bool {
    let s = s.to_ascii_uppercase();
    [
        "PASSWORD",
        "IDENTIFIED",
        "SECRET",
        "TOKEN",
        "CREDENTIAL",
        "PRIVATE KEY",
        "USER MAPPING",
    ]
    .iter()
    .any(|k| s.contains(k))
}
pub(super) fn critical(s: &str) -> bool {
    let norm = s
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_uppercase();
    [
        "DROP ",
        "TRUNCATE ",
        "GRANT ",
        "REVOKE ",
        "ALTER USER ",
        "ALTER ROLE ",
    ]
    .iter()
    .any(|s| norm.contains(s))
        || (norm.contains("DELETE ") || norm.contains("UPDATE ")) && !norm.contains(" WHERE ")
}
pub(super) fn substitutions(e: Engine, o: &Object, t: &Table) -> Vec<(&'static str, String)> {
    let path = o.path(e);
    let names = t
        .columns
        .iter()
        .filter(|c| !c.generated)
        .map(|c| e.ident(&c.name))
        .collect::<Vec<_>>();
    let cols = names.join(", ");
    let key = t
        .columns
        .iter()
        .filter(|c| c.key)
        .map(|c| format!("{} = NULL", e.ident(&c.name)))
        .collect::<Vec<_>>()
        .join(" AND ");
    let mut result = vec![("SELECT", format!("SELECT * FROM {path} LIMIT 200;"))];
    if o.kind == Kind::Table && !names.is_empty() {
        result.push((
            "INSERT",
            format!(
                "INSERT INTO {path} ({cols}) VALUES ({});",
                vec!["NULL"; names.len()].join(", ")
            ),
        ));
        if !key.is_empty()
            && let Some(col) = t.columns.iter().find(|c| !c.key && !c.generated)
        {
            result.push((
                "UPDATE",
                format!(
                    "UPDATE {path} SET {} = NULL WHERE {key};",
                    e.ident(&col.name)
                ),
            ));
        }
    }
    for (a, s, b, k) in &t.links {
        result.push((
            "JOIN",
            format!(
                "SELECT a.*, b.* FROM {path} a\nLEFT JOIN {} b ON a.{} = b.{}\nLIMIT 200;",
                e.table(s, b),
                e.ident(a),
                e.ident(k)
            ),
        ));
    }
    result
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn separate_dialects() -> Result<()> {
        assert_eq!(split(Engine::SQLite,"create trigger a after insert on t begin update t set x=';'; select 2; end; select 1;",None)?.len(),2);
        assert_eq!(
            split(
                Engine::PostgreSQL,
                "DO $body$ BEGIN PERFORM 1; END $body$;SELECT 2",
                None
            )?
            .len(),
            2
        );
        assert_eq!(
            split(
                Engine::MariaDB,
                "DELIMITER //\nCREATE PROCEDURE p() BEGIN SELECT 1; END//\nDELIMITER ;\nSELECT 1;",
                None
            )?
            .len(),
            2
        );
        assert_eq!(
            split(Engine::MySQL, "SELECT 'a;';SELECT 2", Some(16))?,
            ["SELECT 2"]
        );
        assert!(split(Engine::SQLite, "SELECT '", None).is_err());
        Ok(())
    }
}
