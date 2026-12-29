//! A full-width notebook for the notification area. Draw at the shell's
//! small-icon size so that the thin paper lines land on physical pixels.
use image::{ImageEncoder as _, Rgba, RgbaImage, codecs::png::PngEncoder};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateIconFromResourceEx, DestroyIcon, GetSystemMetrics, HICON, SM_CXSMICON,
};

fn notebook(side: u32) -> RgbaImage {
    let px = |n: u32| (n * side + 8) / 16;
    let line = px(1);
    let radius = px(2);
    let top = px(2);
    RgbaImage::from_fn(side, side, |x, y| {
        let edge = x.min(side - 1 - x);
        let binding = (px(4)..px(6)).contains(&edge);
        if binding && y < px(4) {
            return Rgba(if y < top {
                [83, 190, 255, 255]
            } else {
                [0, 72, 145, 255]
            });
        }
        if y < top {
            return Rgba([0; 4]);
        }
        let vertical = (y - top).min(side - 1 - y);
        let dx = radius.saturating_sub(edge);
        let dy = radius.saturating_sub(vertical);
        if dx * dx + dy * dy > radius * (radius + 1) {
            return Rgba([0; 4]);
        }
        for (row, end) in [(6, 13), (9, 13), (12, 10)] {
            if (px(row)..px(row) + line).contains(&y) && (px(3)..px(end)).contains(&x) {
                return Rgba([248, 253, 255, 255]);
            }
        }
        let blue = if vertical == 0 && y == top {
            [37, 165, 249, 255]
        } else if edge == 0 || y == side - 1 {
            [0, 101, 194, 255]
        } else {
            [0, 128, 222, 255]
        };
        Rgba(blue)
    })
}

pub(super) struct Badge(pub(super) HICON);
impl Badge {
    #[allow(unsafe_code)]
    pub(super) fn new() -> Option<Self> {
        // SAFETY: this metric is a scalar. Bound dimensions before allocating.
        let extent = unsafe { GetSystemMetrics(SM_CXSMICON) }.clamp(16, 64);
        Self::from_image(&notebook(extent as u32))
    }
    #[allow(unsafe_code)]
    pub(super) fn from_image(image: &RgbaImage) -> Option<Self> {
        let side = image.width();
        let extent = i32::try_from(side).ok()?;
        let mut png = Vec::new();
        PngEncoder::new(&mut png)
            .write_image(image.as_raw(), side, side, image::ExtendedColorType::Rgba8)
            .ok()?;
        let len = u32::try_from(png.len()).ok()?;
        // SAFETY: the complete, locally encoded PNG icon resource remains
        // valid through this synchronous call. No LR_SHARED: we own the result.
        let handle = unsafe {
            CreateIconFromResourceEx(png.as_ptr(), len, 1, 0x0003_0000, extent, extent, 0)
        };
        (!handle.is_null()).then(|| Self(handle))
    }
}
impl Drop for Badge {
    #[allow(unsafe_code)]
    fn drop(&mut self) {
        // SAFETY: Badge exclusively owns this non-shared HICON.
        unsafe {
            DestroyIcon(self.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn badge_fills_the_tray_slot_at_common_scales() {
        for side in [16, 20, 24, 28, 32, 40, 48, 64] {
            let img = notebook(side);
            assert!((0..side).all(|x| img.get_pixel(x, side / 2)[3] == 255));
            assert!((0..side).all(|y| (0..side).any(|x| img.get_pixel(x, y)[3] == 255)));
            assert_eq!(img.get_pixel(0, 0)[3], 0);
            let mut rows = 0;
            let mut ink = false;
            for y in 0..side {
                let line = img.get_pixel(side / 2, y)[0] > 235;
                rows += usize::from(line && !ink);
                ink = line;
            }
            assert_eq!(rows, 3);
        }
        assert!(Badge::new().is_some());
    }
}
