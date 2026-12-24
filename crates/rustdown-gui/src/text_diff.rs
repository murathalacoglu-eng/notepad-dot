//! Shared change boundaries for typing, syntax trees, formatting and spelling.
//! Compare long unchanged runs in blocks and inspect only the first differing
//! block byte by byte. Short edits require no allocation or extra index.

const BLOCK: usize = 256;

pub(crate) fn prefix(a: &[u8], b: &[u8]) -> usize {
    let mut n = 0;
    while a.len().min(b.len()) - n >= BLOCK && a[n..n + BLOCK] == b[n..n + BLOCK] {
        n += BLOCK;
    }
    n + a[n..]
        .iter()
        .zip(&b[n..])
        .take_while(|(x, y)| x == y)
        .count()
}

pub(crate) fn suffix(mut a: &[u8], mut b: &[u8]) -> usize {
    let mut n = 0;
    while a.len().min(b.len()) >= BLOCK && a[a.len() - BLOCK..] == b[b.len() - BLOCK..] {
        a = &a[..a.len() - BLOCK];
        b = &b[..b.len() - BLOCK];
        n += BLOCK;
    }
    n + a
        .iter()
        .rev()
        .zip(b.iter().rev())
        .take_while(|(x, y)| x == y)
        .count()
}

/// Non-overlapping lengths in bytes, aligned to Unicode scalar boundaries.
pub(crate) fn unchanged(old: &str, new: &str) -> (usize, usize) {
    let start = old.floor_char_boundary(prefix(old.as_bytes(), new.as_bytes()));
    let tail = suffix(&old.as_bytes()[start..], &new.as_bytes()[start..]);
    (start, old.len() - old.ceil_char_boundary(old.len() - tail))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reference(a: &str, b: &str) -> (usize, usize) {
        let start = a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count();
        let start = a.floor_char_boundary(start);
        let n = a[start..]
            .bytes()
            .rev()
            .zip(b[start..].bytes().rev())
            .take_while(|(x, y)| x == y)
            .count();
        (start, a.len() - a.ceil_char_boundary(a.len() - n))
    }

    #[test]
    fn edit_boundaries_preserve_unicode_and_avoid_overlap() {
        for n in [0, 1, 254, 255, 256, 257, 511, 512, 1025] {
            let pad = "a".repeat(n);
            for (old, new) in [
                ("", ""),
                ("a", ""),
                ("", "a"),
                ("ğ", "Ğ"),
                ("è", "Ĩ"),
                ("🎈\n", "🎉\r\n"),
                ("aa", "aaa"),
            ] {
                let a = format!("{pad}{old}{pad}");
                let b = format!("{pad}{new}{pad}");
                let (head, tail) = unchanged(&a, &b);
                assert_eq!((head, tail), reference(&a, &b));
                assert_eq!(&a[..head], &b[..head]);
                assert_eq!(&a[a.len() - tail..], &b[b.len() - tail..]);
            }
        }
    }

    #[test]
    #[ignore = "manual comparison, run in the ci profile"]
    fn perf_edit_boundaries() {
        use std::{hint::black_box, time::Instant};
        let side = "let başlık = 'deneme';\r\n".repeat(20000);
        let a = format!("{side}İ{side}");
        let b = format!("{side}Ş{side}");
        assert_eq!(unchanged(&a, &b), reference(&a, &b));
        for (label, measure) in [
            ("scalar", reference as fn(&str, &str) -> (usize, usize)),
            ("blocks", unchanged),
        ] {
            let now = Instant::now();
            for _ in 0..200 {
                black_box(measure(black_box(&a), black_box(&b)));
            }
            eprintln!("{label} {} bytes x 200 {:?}", a.len(), now.elapsed());
        }
    }
}
