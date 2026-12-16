use super::{Color32, Span};
use std::sync::LazyLock;
static COLOR: LazyLock<Option<regex::Regex>> =
    LazyLock::new(|| regex::Regex::new(r"(?i)#[a-f0-9]{3,8}\b|(?:rgb|hsl)\([^)\r\n]{1,60}\)").ok());
pub(super) fn find(text: &str) -> Vec<(Span, Color32)> {
    COLOR
        .iter()
        .flat_map(|r| r.find_iter(text))
        .take(2000)
        .filter_map(|m| Some((m.range(), parse(m.as_str())?)))
        .collect()
}
#[allow(clippy::many_single_char_names)] // conventional RGB and HSL component names
pub(super) fn parse(value: &str) -> Option<Color32> {
    if value.starts_with('#') {
        return Color32::from_hex(value).ok();
    }
    let (name, body) = value.strip_suffix(')')?.split_once('(')?;
    let mut parts = body.split(',').map(str::trim);
    let (x, y, z) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() {
        return None;
    }
    if name.eq_ignore_ascii_case("rgb") {
        return Some(Color32::from_rgb(
            x.parse().ok()?,
            y.parse().ok()?,
            z.parse().ok()?,
        ));
    }
    if !name.eq_ignore_ascii_case("hsl") {
        return None;
    }
    let h = x.parse::<f32>().ok()?.rem_euclid(360.) / 30.;
    let s = y.strip_suffix('%')?.parse::<f32>().ok()? / 100.;
    let l = z.strip_suffix('%')?.parse::<f32>().ok()? / 100.;
    if !h.is_finite() || !(0.0..=1.).contains(&s) || !(0.0..=1.).contains(&l) {
        return None;
    }
    let channel = |n: f32| {
        let k = (n + h) % 12.;
        ((s * l.min(1. - l)).mul_add(-(k - 3.).min(9. - k).clamp(-1., 1.), l) * 255.).round() as u8
    };
    Some(Color32::from_rgb(channel(0.), channel(8.), channel(4.)))
}
#[allow(clippy::many_single_char_names)] // conventional RGB and HSL component names
pub(super) fn format(c: Color32, model: &str) -> String {
    let [r, g, b, _] = c.to_srgba_unmultiplied();
    if model.starts_with('#') {
        if matches!(model.len(), 5 | 9) {
            return c.to_hex();
        }
        return format!("#{r:02x}{g:02x}{b:02x}");
    }
    if model.to_lowercase().starts_with("rgb(") {
        return format!("rgb({r}, {g}, {b})");
    }
    let [r, g, b] = [r, g, b].map(|x| f32::from(x) / 255.);
    let top = r.max(g).max(b);
    let bottom = r.min(g).min(b);
    let l = f32::midpoint(top, bottom);
    let d = top - bottom;
    let (h, s) = if d < f32::EPSILON {
        (0., 0.)
    } else {
        let h = if r >= top {
            (g - b) / d
        } else if g >= top {
            2. + (b - r) / d
        } else {
            4. + (r - g) / d
        };
        (
            (h * 60.).rem_euclid(360.),
            d / (1. - 2.0f32.mul_add(l, -1.).abs()),
        )
    };
    format!("hsl({h:.0}, {:.1}%, {:.1}%)", s * 100., l * 100.)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn css_roundtrip() {
        for (raw, c) in [
            ("#ff0000", Color32::RED),
            ("rgb(0, 255, 0)", Color32::GREEN),
            ("hsl(240, 100%, 50%)", Color32::BLUE),
        ] {
            assert_eq!(parse(raw), Some(c));
            assert_eq!(parse(&format(c, raw)), Some(c));
        }
    }
}
