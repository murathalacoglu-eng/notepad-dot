use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub(super) const MAX_COLS: usize = 128;
pub(super) const MAX_ROWS: usize = 100_000;
pub(super) const MAX_SIZE: usize = 64 * 1024 * 1024;
pub(super) type Result<T> = std::result::Result<T, String>;
pub(super) fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Kind {
    Text,
    Number,
    Money,
    Date,
    Days,
    Ip,
    Web,
    Choice,
    Check,
    Vault,
    Connect,
    Formula,
}
impl Kind {
    pub const ALL: [Self; 12] = [
        Self::Text,
        Self::Number,
        Self::Money,
        Self::Date,
        Self::Days,
        Self::Ip,
        Self::Web,
        Self::Choice,
        Self::Check,
        Self::Vault,
        Self::Connect,
        Self::Formula,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Text => tr!("Text", "Metin"),
            Self::Number => tr!("Number", "Sayı"),
            Self::Money => tr!("Currency", "Para"),
            Self::Date => tr!("Date", "Tarih"),
            Self::Days => tr!("Days left", "Kalan gün"),
            Self::Ip => "IP",
            Self::Web => "Web",
            Self::Choice => tr!("List", "Liste"),
            Self::Check => tr!("Checkbox", "Onay"),
            Self::Vault => tr!("Vault", "Kasa"),
            Self::Connect => tr!("Connection", "Bağlantı"),
            Self::Formula => tr!("Formula", "Formül"),
        }
    }
    pub const fn linked(self) -> bool {
        matches!(self, Self::Connect | Self::Vault)
    }
    pub const fn calculated(self) -> bool {
        matches!(self, Self::Formula | Self::Days)
    }
    pub const fn numeric(self) -> bool {
        matches!(
            self,
            Self::Number | Self::Money | Self::Days | Self::Formula
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Column {
    pub name: String,
    pub kind: Kind,
    pub rule: String,
    pub width: u16,
}
impl Column {
    pub fn blank(c: usize) -> Self {
        Self::new(&letter(c), Kind::Text, "")
    }
    pub fn new(name: &str, kind: Kind, rule: &str) -> Self {
        Self {
            name: name.into(),
            kind,
            rule: rule.into(),
            width: 152,
        }
    }
    pub fn valid(&self, v: &str) -> bool {
        if v.len() > 65536 {
            return false;
        }
        if v.is_empty() {
            return true;
        }
        match self.kind {
            Kind::Number | Kind::Money => number(v).is_some(),
            Kind::Date => date(v).is_some(),
            Kind::Ip => v.parse::<std::net::IpAddr>().is_ok(),
            Kind::Web => web(v).is_some(),
            Kind::Check => matches!(v, "0" | "1"),
            Kind::Choice => self.rule.split(',').any(|opt| opt.trim() == v),
            Kind::Days | Kind::Formula => false,
            Kind::Vault | Kind::Connect => {
                v.len() <= 256 && (v.starts_with("a:") || v.starts_with("w:"))
            }
            Kind::Text => true,
        }
    }
}
pub(super) fn web(value: &str) -> Option<String> {
    let raw = if value.contains("://") {
        value.to_owned()
    } else {
        format!("https://{value}")
    };
    let url = url::Url::parse(&raw).ok()?;
    (matches!(url.scheme(), "http" | "https")
        && url.host_str().is_some()
        && url.username().is_empty()
        && url.password().is_none())
    .then(|| url.to_string())
}
#[derive(Clone, Default, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(super) struct Cell {
    pub v: String,
    pub color: u8,
    #[serde(default, skip_serializing_if = "unstyled")]
    pub style: u8,
}
#[allow(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde skip_serializing_if passes a reference"
)]
const fn unstyled(style: &u8) -> bool {
    *style == 0
}
pub(super) type Row = Arc<Vec<Cell>>;
#[derive(Clone, Default)]
pub(super) struct Data {
    pub cols: Vec<Column>,
    pub rows: Vec<Row>,
}
pub(super) fn letter(mut n: usize) -> String {
    let mut l = String::new();
    loop {
        l.insert(0, char::from(b'A' + (n % 26) as u8));
        if n < 26 {
            break;
        }
        n = n / 26 - 1;
    }
    l
}
pub(super) fn address(s: &str) -> Option<(usize, usize)> {
    let s = s.trim();
    let (col, row) = s.split_at(s.find(|c: char| c.is_ascii_digit())?);
    let c = index(col)?;
    let r = row.parse::<usize>().ok()?.checked_sub(1)?;
    (r < MAX_ROWS && c < MAX_COLS).then_some((r, c))
}
fn index(s: &str) -> Option<usize> {
    if s.is_empty() || s.len() > 2 || !s.bytes().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    Some(
        s.bytes().fold(0, |n, b| {
            n * 26 + usize::from(b.to_ascii_uppercase() - b'A' + 1)
        }) - 1,
    )
}
pub(super) fn number(v: &str) -> Option<f64> {
    let v = v.trim();
    let normalized = if v.contains(',') {
        v.replace('.', "").replace(',', ".")
    } else {
        v.to_owned()
    };
    normalized.parse::<f64>().ok().filter(|n| n.is_finite())
}
pub(super) fn today() -> i64 {
    let d = crate::edit_ops::now_local();
    serial(i64::from(d.year), i64::from(d.month), i64::from(d.day)).unwrap_or_default()
}
fn serial(y: i64, m: i64, d: i64) -> Option<i64> {
    if !(1..=9999).contains(&y) || !(1..=12).contains(&m) {
        return None;
    }
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let days = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    if !(1..=days[(m - 1) as usize]).contains(&d) {
        return None;
    }
    let prev = y - 1;
    Some(
        prev * 365 + prev / 4 - prev / 100
            + prev / 400
            + days[..(m - 1) as usize].iter().sum::<i64>()
            + d,
    )
}
pub(super) fn date(s: &str) -> Option<i64> {
    let mut parts = s.trim().split(['.', '/', '-']);
    let a = parts.next()?;
    let b = parts.next()?.parse().ok()?;
    let c = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    let (year, day) = if a.len() == 4 { (a, c) } else { (c, a) };
    if year.len() != 4 {
        return None;
    }
    serial(year.parse().ok()?, b, day.parse().ok()?)
}

// Expressions reference columns on the current record. Sorting cannot change their meaning.
// Structural edits preserve both legacy column references and A1-style cell references.
fn rewrite(
    s: &str,
    map: impl Fn(usize, usize) -> Option<(usize, usize)>,
    cells: bool,
) -> Result<String> {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(ch) = rest.chars().next() {
        if !ch.is_ascii_alphabetic() {
            out.push(ch);
            rest = &rest[ch.len_utf8()..];
            continue;
        }
        let n = rest.bytes().take_while(u8::is_ascii_alphabetic).count();
        let digits = rest[n..].bytes().take_while(u8::is_ascii_digit).count();
        let (token, tail) = rest.split_at(n + digits);
        rest = tail;
        if cells {
            if let Some((r, c)) = address(token) {
                if let Some((y, x)) = map(r, c).filter(|(y, x)| *y < MAX_ROWS && *x < MAX_COLS) {
                    out.push_str(&letter(x));
                    out.push_str(&(y + 1).to_string());
                } else {
                    out.push_str("#REF!");
                }
            } else {
                out.push_str(token);
            }
        } else if let Some(c) = index(token) {
            let (_, x) = map(0, c)
                .ok_or("Bu sütun bir hesaplamada kullanılıyor. Önce formülü değiştirin.")?;
            out.push_str(&letter(x));
        } else {
            out.push_str(token);
        }
    }
    Ok(out)
}

struct Expression<'a> {
    data: Option<&'a Data>,
    budget: &'a mut usize,
    rest: &'a str,
    cols: &'a [Column],
    row: &'a [Cell],
    validate: bool,
}
impl Expression<'_> {
    fn token(&mut self, t: char) -> bool {
        self.rest = self.rest.trim_start();
        if let Some(s) = self.rest.strip_prefix(t) {
            self.rest = s;
            true
        } else {
            false
        }
    }
    fn reference(&mut self) -> Option<(usize, usize)> {
        self.rest = self.rest.trim_start();
        let n = self
            .rest
            .bytes()
            .take_while(u8::is_ascii_alphanumeric)
            .count();
        let (token, rest) = self.rest.split_at(n);
        self.rest = rest;
        address(token)
    }
    fn read(&mut self, r: usize, c: usize, depth: u8) -> Option<f64> {
        *self.budget = self.budget.checked_sub(1)?;
        let data = self.data?;
        let raw = data.raw(r, c);
        if raw.starts_with('=') {
            return Expression {
                rest: raw.get(1..)?,
                data: self.data,
                cols: &[],
                row: &[],
                budget: self.budget,
                validate: false,
            }
            .evaluate(depth + 1);
        }
        if data.kind(c) == Kind::Formula
            && let Some(row) = data.rows.get(r)
        {
            return formula(&data.cols[c].rule, &data.cols, row, false);
        }
        if raw.is_empty() {
            Some(0.)
        } else {
            number(raw)
        }
    }
    fn aggregate(&mut self, name: &str, depth: u8) -> Option<f64> {
        let (a, b) = self.reference()?;
        let (y, x) = if self.token(':') {
            self.reference()?
        } else {
            (a, b)
        };
        if !self.token(')') {
            return None;
        }
        let mut sum = 0.;
        let mut min = f64::INFINITY;
        let mut max = f64::NEG_INFINITY;
        let mut count = 0_u32;
        for i in a.min(y)..=a.max(y) {
            for j in b.min(x)..=b.max(x) {
                let raw = self.data?.raw(i, j);
                if !raw.starts_with('=')
                    && number(raw).is_none()
                    && self.data?.kind(j) != Kind::Formula
                {
                    *self.budget = self.budget.checked_sub(1)?;
                    continue;
                }
                let value = self.read(i, j, depth)?;
                sum += value;
                count += 1;
                min = min.min(value);
                max = max.max(value);
            }
        }
        match name.to_ascii_uppercase().as_str() {
            "SUM" | "TOPLA" => Some(sum),
            "AVERAGE" | "ORTALAMA" => Some(sum / f64::from(count)),
            "MIN" | "MİN" => Some(min),
            "MAX" | "MAK" => Some(max),
            "COUNT" | "SAY" => Some(f64::from(count)),
            _ => None,
        }
    }
    fn evaluate(&mut self, depth: u8) -> Option<f64> {
        let n = self.parse(0, depth)?;
        self.rest.trim().is_empty().then_some(n)
    }
    fn parse(&mut self, min: u8, depth: u8) -> Option<f64> {
        if depth > 24 {
            return None;
        }
        let mut value = if self.token('(') {
            let n = self.parse(0, depth + 1)?;
            if !self.token(')') {
                return None;
            }
            n
        } else if self.token('-') {
            -self.parse(3, depth + 1)?
        } else {
            let len = self
                .rest
                .bytes()
                .take_while(u8::is_ascii_alphabetic)
                .count();
            if len > 0 {
                let (name, tail) = self.rest.split_at(len);
                self.rest = tail;
                if self.data.is_some() {
                    if self.token('(') {
                        self.aggregate(name, depth)?
                    } else {
                        let digits = self.rest.bytes().take_while(u8::is_ascii_digit).count();
                        let (row, rest) = self.rest.split_at(digits);
                        self.rest = rest;
                        let r = row.parse::<usize>().ok()?.checked_sub(1)?;
                        let c = index(name)?;
                        if c >= MAX_COLS || r >= MAX_ROWS {
                            return None;
                        }
                        self.read(r, c, depth)?
                    }
                } else {
                    let c = index(name)?;
                    if !matches!(self.cols.get(c)?.kind, Kind::Number | Kind::Money) {
                        return None;
                    }
                    if self.validate {
                        1.
                    } else {
                        let v = &self.row.get(c)?.v;
                        if v.is_empty() { 0. } else { number(v)? }
                    }
                }
            } else {
                let len = self
                    .rest
                    .bytes()
                    .take_while(|b| b.is_ascii_digit() || matches!(b, b'.' | b','))
                    .count();
                let (val, tail) = self.rest.split_at(len);
                self.rest = tail;
                number(val)?
            }
        };
        loop {
            self.rest = self.rest.trim_start();
            let op = self.rest.as_bytes().first().copied().unwrap_or_default();
            let p = match op {
                b'+' | b'-' => 1,
                b'*' | b'/' => 2,
                _ => break,
            };
            if p < min {
                break;
            }
            self.rest = &self.rest[1..];
            let right = self.parse(p + 1, depth + 1)?;
            value = match op {
                b'+' => value + right,
                b'-' => value - right,
                b'*' => value * right,
                _ if self.validate => 1.,
                _ => value / right,
            };
        }
        value.is_finite().then_some(value)
    }
}
fn formula(rule: &str, cols: &[Column], row: &[Cell], validate: bool) -> Option<f64> {
    let mut expr = Expression {
        data: None,
        budget: &mut 0,
        rest: rule.trim().trim_start_matches('='),
        cols,
        row,
        validate,
    };
    let n = expr.parse(0, 0)?;
    expr.rest.is_empty().then_some(n)
}
impl Data {
    pub fn calculate(&self, formula: &str) -> Option<f64> {
        Expression {
            rest: formula.strip_prefix('=')?,
            data: Some(self),
            row: &[],
            cols: &[],
            validate: false,
            budget: &mut 100_000,
        }
        .evaluate(0)
    }
    pub fn blank() -> Self {
        Self {
            cols: ["Ad", "Değer", "Açıklama"]
                .into_iter()
                .map(|name| Column::new(name, Kind::Text, ""))
                .collect(),
            rows: Vec::new(),
        }
    }
    pub fn column(&self, c: usize) -> Column {
        self.cols
            .get(c)
            .cloned()
            .unwrap_or_else(|| Column::blank(c))
    }
    pub fn kind(&self, c: usize) -> Kind {
        self.cols.get(c).map_or(Kind::Text, |col| col.kind)
    }
    pub fn cell(&self, r: usize, c: usize) -> Option<&Cell> {
        self.rows.get(r)?.get(c)
    }
    pub fn raw(&self, r: usize, c: usize) -> &str {
        self.cell(r, c).map_or("", |v| v.v.as_str())
    }
    pub fn extend_cols(&mut self, c: usize) -> Result<()> {
        if c >= MAX_COLS {
            return Err("128 sütun sınırına ulaşıldı.".into());
        }
        if c >= self.cols.len() {
            self.cols.extend((self.cols.len()..=c).map(Column::blank));
            for row in &mut self.rows {
                Arc::make_mut(row).resize(c + 1, Cell::default());
            }
        }
        Ok(())
    }
    pub fn ensure(&mut self, r: usize, c: usize) -> Result<()> {
        if r >= MAX_ROWS {
            return Err("100.000 satır sınırına ulaşıldı.".into());
        }
        self.extend_cols(c)?;
        if r >= self.rows.len() {
            let empty = Arc::new(vec![Cell::default(); self.cols.len()]);
            self.rows.resize(r + 1, empty);
        }
        Ok(())
    }
    fn remap(&mut self, map: impl Fn(usize) -> Option<usize> + Copy) -> Result<()> {
        for (i, col) in self.cols.iter_mut().enumerate() {
            if col.name == letter(i)
                && let Some(to) = map(i)
            {
                col.name = letter(to);
            }
            if col.kind.calculated() && map(i).is_some() {
                col.rule = rewrite(&col.rule, |_, n| map(n).map(|c| (0, c)), false)?;
            }
        }
        self.remap_cells(|r, c| map(c).map(|n| (r, n)));
        Ok(())
    }
    fn remap_cells(&mut self, map: impl Fn(usize, usize) -> Option<(usize, usize)> + Copy) {
        for row in &mut self.rows {
            for c in 0..row.len() {
                if row[c].v.starts_with('=')
                    && let Ok(rule) = rewrite(&row[c].v, map, true)
                    && row[c].v != rule
                {
                    Arc::make_mut(row)[c].v = rule;
                }
            }
        }
    }
    pub fn fill(&mut self, source: (usize, usize), dest: (usize, usize)) -> Result<()> {
        let (r, c) = source;
        let (y, x) = dest;
        if self.kind(c).linked() || self.kind(x).linked() || self.kind(x).calculated() {
            return Err("Kasa, bağlantı ve hesaplanan sütunlar doldurulamaz.".into());
        }
        let mut cell = self.cell(r, c).cloned().unwrap_or_default();
        if cell.v.starts_with('=') {
            cell.v = rewrite(
                &cell.v,
                |i, j| Some(((i + y).checked_sub(r)?, (j + x).checked_sub(c)?)),
                true,
            )?;
        }
        Arc::make_mut(&mut self.rows[y])[x] = cell;
        Ok(())
    }
    pub fn swap_columns(&mut self, from: usize, to: usize) -> Result<()> {
        self.extend_cols(from.max(to))?;
        self.remap(|n| {
            Some(if n == from {
                to
            } else if n == to {
                from
            } else {
                n
            })
        })?;
        self.cols.swap(from, to);
        for row in &mut self.rows {
            Arc::make_mut(row).swap(from, to);
        }
        Ok(())
    }
    pub fn change_column(&mut self, c: usize, insert: bool) -> Result<()> {
        if insert {
            if self.cols.len() >= MAX_COLS || c >= MAX_COLS {
                return Err("128 sütun sınırına ulaşıldı.".into());
            }
            if c > 0 {
                self.extend_cols(c - 1)?;
            }
            self.remap(|n| Some(n + usize::from(n >= c)))?;
            self.cols.insert(c, Column::blank(c));
            for row in &mut self.rows {
                Arc::make_mut(row).insert(c, Cell::default());
            }
        } else if c < self.cols.len() {
            self.remap(|n| (n != c).then(|| n - usize::from(n > c)))?;
            self.cols.remove(c);
            for row in &mut self.rows {
                Arc::make_mut(row).remove(c);
            }
            self.extend_cols(0)?;
        }
        Ok(())
    }
    pub fn change_row(&mut self, r: usize, insert: bool) -> Result<()> {
        if insert {
            if self.rows.len() >= MAX_ROWS {
                return Err("100.000 satır sınırına ulaşıldı.".into());
            }
            if r > 0 {
                self.ensure(r - 1, 0)?;
            }
            self.remap_cells(|y, c| Some((y + usize::from(y >= r), c)));
            self.rows
                .insert(r, Arc::new(vec![Cell::default(); self.cols.len()]));
        } else if r < self.rows.len() {
            self.remap_cells(|y, c| (y != r).then(|| (y - usize::from(y > r), c)));
            self.rows.remove(r);
        }
        Ok(())
    }
    pub fn swap_rows(&mut self, from: usize, to: usize) {
        self.remap_cells(|y, c| {
            Some((
                if y == from {
                    to
                } else if y == to {
                    from
                } else {
                    y
                },
                c,
            ))
        });
        self.rows.swap(from, to);
    }
    pub fn validate(&self) -> Result<()> {
        if self.cols.is_empty() || self.cols.len() > MAX_COLS || self.rows.len() > MAX_ROWS {
            return Err("1–128 sütun · 100.000 satır".into());
        }
        for c in &self.cols {
            if c.name.trim().is_empty()
                || c.name.len() > 256
                || c.rule.len() > 1024
                || !(24..=900).contains(&c.width)
            {
                return Err("Geçersiz sütun adı veya genişliği".into());
            }
            match c.kind {
                Kind::Days
                    if !index(c.rule.trim())
                        .and_then(|i| self.cols.get(i))
                        .is_some_and(|s| s.kind == Kind::Date) =>
                {
                    return Err("Kalan gün için tarih sütununun harfini girin.".into());
                }
                Kind::Formula if formula(&c.rule, &self.cols, &[], true).is_none() => {
                    return Err("Formülde sayı veya para sütunu kullanın. Örnek =B*C".into());
                }
                Kind::Choice if c.rule.trim().is_empty() => {
                    return Err("Liste seçeneklerini virgülle ayırın.".into());
                }
                _ => {}
            }
        }
        for (i, row) in self.rows.iter().enumerate() {
            self.validate_row(i, row)?;
        }
        Ok(())
    }
    pub fn validate_row(&self, i: usize, row: &[Cell]) -> Result<()> {
        if row.len() != self.cols.len() {
            return Err("Satır uzunluğu geçersiz".into());
        }
        for (j, (c, v)) in self.cols.iter().zip(row).enumerate() {
            if !c.valid(&v.v) || v.color > 5 {
                return Err(format!(
                    "{}{} · {} alanına uygun bir değer girin.",
                    letter(j),
                    i + 1,
                    c.kind.label()
                ));
            }
        }
        Ok(())
    }
    pub fn display(&self, r: usize, c: usize, now: i64) -> String {
        let Some(row) = self.rows.get(r) else {
            return String::new();
        };
        let Some(col) = self.cols.get(c) else {
            return String::new();
        };
        let raw = &row[c].v;
        match col.kind {
            Kind::Formula => formula(&col.rule, &self.cols, row, false).map_or_else(
                || "#HATA".into(),
                |v| {
                    format!("{v:.6}")
                        .trim_end_matches('0')
                        .trim_end_matches('.')
                        .replace('.', ",")
                },
            ),
            Kind::Days => index(col.rule.trim())
                .and_then(|i| row.get(i))
                .and_then(|v| date(&v.v))
                .map(|d| (d - now).to_string())
                .unwrap_or_default(),
            Kind::Check => {
                if raw == "1" {
                    "✓".into()
                } else {
                    String::new()
                }
            }
            Kind::Vault | Kind::Connect => String::new(),
            Kind::Text if raw.starts_with('=') => self.calculate(raw).map_or_else(
                || "#HATA".into(),
                |n| {
                    format!("{n:.8}")
                        .trim_end_matches('0')
                        .trim_end_matches('.')
                        .replace('.', ",")
                },
            ),
            Kind::Text if raw.starts_with('\'') => raw[1..].to_owned(),
            Kind::Money => number(raw)
                .map(|v| format!("{v:.2} ₺").replace('.', ","))
                .unwrap_or_default(),
            _ => raw.clone(),
        }
    }
    pub fn plain(&self, r: usize, c: usize, now: i64) -> String {
        match self.kind(c) {
            Kind::Vault | Kind::Connect => String::new(),
            Kind::Days | Kind::Formula | Kind::Text => self.display(r, c, now),
            _ => self.raw(r, c).to_owned(),
        }
    }
    pub fn add_row(&mut self) {
        self.rows
            .push(Arc::new(vec![Cell::default(); self.cols.len()]));
    }
    pub fn paste(
        &mut self,
        view: &[usize],
        start: (usize, usize),
        values: &[Vec<String>],
    ) -> Result<()> {
        let (y, x) = start;
        let width = values.iter().map(Vec::len).max().unwrap_or(0);
        let added = values.len().saturating_sub(view.len().saturating_sub(y));
        let gap = y.saturating_sub(view.len());
        if width == 0 || width + x > MAX_COLS || self.rows.len() + gap + added > MAX_ROWS {
            return Err("Tablo sınırı aşıldı.".into());
        }
        self.extend_cols(width + x - 1)?;
        if gap > 0 {
            self.ensure(self.rows.len() + gap - 1, x)?;
        }
        for (n, fields) in values.iter().enumerate() {
            let r = if let Some(&i) = view.get(y + n) {
                i
            } else {
                self.add_row();
                self.rows.len() - 1
            };
            let row = Arc::make_mut(&mut self.rows[r]);
            for (c, v) in fields.iter().enumerate() {
                let col = &self.cols[c + x];
                if col.kind.linked() || col.kind.calculated() {
                    if !v.is_empty() {
                        return Err(
                            "Kasa, bağlantı ve hesaplanan sütunlara veri yapıştırılamaz.".into(),
                        );
                    }
                    continue;
                }
                row[c + x].v.clone_from(v);
            }
            self.validate_row(r, &self.rows[r])?;
        }
        Ok(())
    }
}
