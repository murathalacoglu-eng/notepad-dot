//! "\u{1}title\u{1}subtitle\u{1}glyph\u{1}action" so it travels in the same list as the file paths.
use winrust_common::t;

pub const TAG: char = '\u{1}';

pub fn row(title: &str, sub: &str, glyph: &str, act: &str) -> String {
    // the fields come from mods too: a TAG inside one would shift the next into the action
    let clean = |s: &str| {
        s.chars()
            .filter(|&c| !c.is_control() || matches!(c, '\t' | '\n' | '\r'))
            .collect::<String>()
    };
    let (title, sub, glyph, act) = (clean(title), clean(sub), clean(glyph), clean(act));
    format!("{TAG}{title}{TAG}{sub}{TAG}{glyph}{TAG}{act}")
}

/// (title, subtitle, glyph, action) of an instant row; None for a file path.
pub fn split(r: &str) -> Option<(&str, &str, &str, &str)> {
    let mut it = r.strip_prefix(TAG)?.splitn(4, TAG);
    Some((it.next()?, it.next()?, it.next()?, it.next()?))
}

pub fn answers(q: &str) -> Vec<String> {
    let lang = winrust_common::lang!();
    let q = q.trim();
    let ql = q.to_lowercase();
    let mut v = vec![];
    if let Some(x) = calc(q) {
        let s = if winrust_common::numbers::decimal_comma() {
            num(x).replace('.', ",")
        } else {
            num(x)
        }; // as it may be typed
        v.push(row(&format!("= {s}"), t!("Калькулятор · ↵ результат · Shift+↵ выражение", "Calculator · ↵ copy · Shift+↵ copy equation", ar: "الآلة الحاسبة · ↵ نسخ · Shift+↵ نسخ المعادلة", zh: "计算器 · ↵ 复制 · Shift+↵ 复制算式", tw: "小算盤 · ↵ 複製 · Shift+↵ 複製算式", ja: "電卓 · ↵ コピー · Shift+↵ 式をコピー", pt: "Calculadora · ↵ copiar · Shift+↵ copiar equação", cs: "Kalkulačka · ↵ kopírovat · Shift+↵ kopírovat výraz", es: "Calculadora · ↵ copiar · Shift+↵ copiar operación", de: "Rechner · ↵ kopieren · Shift+↵ Gleichung kopieren", fr: "Calculatrice · ↵ copier · Shift+↵ copier le calcul", tr: "Hesap makinesi · ↵ kopyala · Shift+↵ işlemi kopyala", ko: "계산기 · ↵ 복사 · Shift+↵ 수식 복사", uk: "Калькулятор · ↵ результат · Shift+↵ вираз"), "\u{E8EF}", &format!("copy:{s}")));
    }
    let query_len = ql.chars().count();
    // A whole tool name can be two Han characters (for example Terminal in Chinese).
    // Keep the three-character minimum for ordinary prefixes and mod commands.
    let short_ideographs = query_len == 2
        && ql.chars().all(|c| {
            matches!(c,
        '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}'
        | '\u{20000}'..='\u{2ffff}' | '\u{30000}'..='\u{323af}')
        });
    if query_len < 3 && !short_ideographs {
        return v;
    }
    // wintools has its own Start Menu entry for these: keep Windows' row only when the command itself is typed
    let ours = !cfg!(test)
        && std::env::var_os("ProgramFiles").is_some_and(|p| {
            std::path::Path::new(&p)
                .join(r"wintools\wintools.exe")
                .is_file()
        });
    let replaced = |c: &str| {
        [
            "notepad",
            "calc",
            "regedit",
            "devmgmt.msc",
            "diskmgmt.msc",
            "eventvwr.msc",
        ]
        .contains(&c)
    };
    let description = |k: &(
        &'static str,
        &'static str,
        &'static str,
        &'static str,
        &'static str,
        &'static str,
        &'static str,
    )| {
        use winrust_common::Lang;
        winrust_common::tables::text(lang, k.2).unwrap_or(match lang {
            Lang::Ru => k.1,
            Lang::Ja => k.3,
            Lang::Pt => k.4,
            Lang::Zh => k.5,
            Lang::Es => k.6,
            _ => k.2,
        })
    };
    // These destinations are suggestions for Rust Search, not Run history presets.
    const SETTINGS: &[(&str, &str, &str, &str, &str, &str, &str)] = &[
        (
            "ms-settings:regionlanguage",
            "Язык и регион",
            "Language and region",
            "言語と地域",
            "Idioma e região",
            "语言和区域",
            "Idioma y región",
        ),
        (
            "ms-settings:dateandtime",
            "Дата и время, часовой пояс",
            "Date and time, time zone",
            "日付と時刻、タイム ゾーン",
            "Data e hora, fuso horário",
            "日期和时间、时区",
            "Fecha y hora, zona horaria",
        ),
    ];
    // For a short localized Settings query, rank the Settings home above its individual pages and legacy applets.
    let settings_home = short_ideographs
        .then(|| crate::run::KNOWN.iter().find(|k| k.0 == "ms-settings:"))
        .flatten();
    let known = settings_home
        .into_iter()
        .chain(
            crate::run::KNOWN
                .iter()
                .chain(SETTINGS)
                .filter(|k| settings_home.is_none_or(|home| k.0 != home.0)),
        )
        .filter(|k| !(ours && replaced(k.0) && !k.0.starts_with(&ql)))
        .filter(|k| {
            let d = description(k).to_lowercase();
            d.contains(&ql)
                || (!short_ideographs
                    && (k.2.to_lowercase().contains(&ql) || k.0.to_lowercase().starts_with(&ql)))
        });
    for k in known.take(3) {
        v.push(row(
            description(k),
            k.0,
            "\u{E756}",
            &format!("run:{}", k.0),
        ));
    }
    v
}

/// Normalize calculator input without changing the original search query.
pub fn expression(s: &str) -> Option<(String, usize)> {
    let mut value = String::new();
    let mut missing = 0usize;
    for c in s.chars().filter(|c| !c.is_whitespace()) {
        let c = match c {
            '（' => '(',
            '）' => ')',
            '＋' => '+',
            '－' | '−' => '-',
            '＊' | '×' | 'x' => '*',
            '／' | '÷' => '/',
            '，' => ',',
            '。' | '．' => '.',
            '％' => '%',
            '＾' => '^',
            '０'..='９' => (b'0' + (c as u32 - '０' as u32) as u8) as char,
            c => c,
        };
        match c {
            '(' => missing += 1,
            ')' => missing = missing.checked_sub(1)?,
            '0'..='9' | '+' | '-' | '*' | '/' | '%' | '^' | '.' | ',' => {}
            _ => return None,
        }
        value.push(c);
    }
    value.extend(std::iter::repeat_n(')', missing));
    Some((
        winrust_common::numbers::points(&value, winrust_common::numbers::decimal_comma()),
        missing,
    ))
}
/// The text as arithmetic (+ - * / % ^, parentheses, decimal point or comma), when it has at least one operator. `%` is the
/// remainder in 7%3 and percent in 200+10%; "100%" alone is a search.
pub fn calc(s: &str) -> Option<f64> {
    let t: Vec<char> = expression(s)?.0.chars().collect();
    let ops = t[..t.len() - usize::from(t.last() == Some(&'%'))]
        .iter()
        .skip(1)
        .any(|c| "+-*/%^".contains(*c));
    if !ops || !t.iter().any(char::is_ascii_digit) {
        return None;
    }
    let mut p = Parser { t: &t, i: 0 };
    let v = p.sum()?;
    (p.i == t.len() && v.is_finite()).then_some(v)
}

struct Parser<'a> {
    t: &'a [char],
    i: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<char> {
        self.t.get(self.i).copied()
    }
    fn sum(&mut self) -> Option<f64> {
        let mut v = self.product()?;
        while let Some(c @ ('+' | '-')) = self.peek() {
            self.i += 1;
            if let Some((p, n)) = winrust_common::numbers::percent_term(&self.t[self.i..]) {
                self.i += n;
                v += if c == '+' { v } else { -v } * p / 100.0;
                continue;
            }
            let r = self.product()?;
            v = if c == '+' { v + r } else { v - r };
        }
        Some(v)
    }
    fn product(&mut self) -> Option<f64> {
        let mut v = self.unary()?;
        while let Some(c @ ('*' | '/' | '%')) = self.peek() {
            self.i += 1;
            let r = self.unary()?;
            v = match c {
                '*' => v * r,
                '/' => v / r,
                _ => v % r,
            };
        }
        Some(v)
    }
    /// A sign is weaker than a power: -2^2 is -4, as in the Calculator.
    fn unary(&mut self) -> Option<f64> {
        match self.peek()? {
            '-' => {
                self.i += 1;
                Some(-self.unary()?)
            }
            '+' => {
                self.i += 1;
                self.unary()
            }
            _ => self.power(),
        }
    }
    fn power(&mut self) -> Option<f64> {
        let mut b = self.atom()?;
        // a percent belongs to the number before it, not to the whole product: 10/50% is 20
        if self.peek() == Some('%')
            && matches!(
                self.t.get(self.i + 1),
                None | Some('+' | '-' | '*' | '/' | '^' | ')')
            )
        {
            self.i += 1;
            b /= 100.0;
        }
        if self.peek() == Some('^') {
            self.i += 1;
            return Some(b.powf(self.unary()?)); // right-associative
        }
        Some(b)
    }
    fn atom(&mut self) -> Option<f64> {
        match self.peek()? {
            '(' => {
                self.i += 1;
                let v = self.sum()?;
                (self.peek() == Some(')')).then(|| self.i += 1)?;
                Some(v)
            }
            _ => {
                let st = self.i;
                while self.peek().is_some_and(|c| c.is_ascii_digit() || c == '.') {
                    self.i += 1;
                }
                self.t[st..self.i].iter().collect::<String>().parse().ok()
            }
        }
    }
}

/// 4 → "4", 0.1+0.2 → "0.3": at most 10 decimals, trailing zeros dropped. A small number keeps its digits, and one past what
/// f64 holds exactly is shown rounded, not with digits that are wrong.
fn num(x: f64) -> String {
    let a = x.abs();
    if a != 0.0 && (a < 1e-4 || a > 9_007_199_254_740_991.0) {
        let s = format!("{:e}", format!("{x:.14e}").parse().unwrap_or(x));
        return s.replace('e', "*10^");
    }
    let s = format!("{x:.10}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}
