//! Preparation on the OCR worker, never on the pointer/input thread.
use super::Pixels;
use image::{
    GrayImage,
    imageops::{FilterType, resize},
};
use zeroize::{Zeroize, Zeroizing};

const PAD: u32 = 12;
const MAX_PIXELS: u32 = 5_000_000;

fn scale_for(w: u32, h: u32, max: u32) -> Option<u32> {
    (1..=3).rev().find(|&factor| {
        let width = w * factor + PAD * 2;
        let height = h * factor + PAD * 2;
        width.max(height) <= max && width * height <= MAX_PIXELS
    })
}

fn levels(hist: &[usize; 256], count: usize) -> [u8; 256] {
    let quantile = |rank: usize| {
        let mut sum = 0;
        for (i, &n) in hist.iter().enumerate() {
            sum += n;
            if sum > rank {
                return i;
            }
        }
        255
    };
    let low = quantile(count / 200);
    let high = quantile(count - 1 - count / 200);
    let dark = quantile(count / 2) < 128;
    std::array::from_fn(|i| {
        let value = if high - low >= 24 {
            (i.clamp(low, high) - low) * 255 / (high - low)
        } else {
            i
        };
        if dark { 255 - value as u8 } else { value as u8 }
    })
}

pub(super) fn prepare(source: &Pixels, max: u32) -> Option<Pixels> {
    let (w, h) = (source.width as u32, source.height as u32);
    let scale = scale_for(w, h, max)?;
    let mut hist = [0_usize; 256];
    let mut gray = GrayImage::new(w, h);
    for (out, bgra) in gray.iter_mut().zip(source.data.chunks_exact(4)) {
        let intensity =
            (29 * u32::from(bgra[0]) + 150 * u32::from(bgra[1]) + 77 * u32::from(bgra[2])) / 256;
        *out = intensity as u8;
        hist[intensity as usize] += 1;
    }
    let lut = levels(&hist, (w * h) as usize);
    for b in gray.iter_mut() {
        *b = lut[usize::from(*b)];
    }
    if scale > 1 {
        let scaled = resize(&gray, w * scale, h * scale, FilterType::CatmullRom);
        gray.into_raw().zeroize();
        gray = scaled;
    }
    let width = gray.width() + PAD * 2;
    let height = gray.height() + PAD * 2;
    let mut data = Zeroizing::new(vec![255; (width * height) as usize]);
    let start = PAD as usize;
    for (row, src) in data
        .chunks_exact_mut(width as usize)
        .skip(start)
        .zip(gray.as_raw().chunks_exact(gray.width() as usize))
    {
        row[start..start + src.len()].copy_from_slice(src);
    }
    gray.into_raw().zeroize();
    Some(Pixels {
        width: i32::try_from(width).ok()?,
        height: i32::try_from(height).ok()?,
        data,
    })
}

#[test]
fn inverted_text_is_normalized_and_bounded() {
    let mut hist = [0; 256];
    hist[29] = 90;
    hist[136] = 10;
    let lut = levels(&hist, 100);
    assert_eq!((lut[29], lut[136]), (255, 0));
    assert_eq!(scale_for(200, 40, 4096), Some(3));
    assert_eq!(scale_for(1700, 400, 4096), Some(2));
    assert_eq!(scale_for(3840, 2160, 4096), None);
}
