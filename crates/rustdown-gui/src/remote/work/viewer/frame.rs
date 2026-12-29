//! Composite server tiles off the UI thread. Only the newest dirty region
//! is uploaded, even when thousands of rectangles arrive between two paints.
use super::{Result, egui, err};
use std::time::{Duration, Instant};
use vnc::{Rect, VncEvent};
#[derive(Default)]
pub(super) struct Frame {
    palette: Option<Box<[egui::Color32; 256]>>,
    size: [usize; 2],
    pub(super) screens: Option<Vec<vnc::ScreenLayout>>,
    pub(super) pixels: Vec<egui::Color32>,
    dirty: Option<[usize; 4]>,
    initial: Option<(Instant, usize)>,
}
#[allow(clippy::many_single_char_names)] // x, y, w and h are pixel coordinates and extents.
impl Frame {
    pub(super) fn new(low_color: bool) -> Self {
        let palette = low_color.then(|| {
            Box::new(std::array::from_fn(|i| {
                egui::Color32::from_rgb(
                    ((i & 7) * 255 / 7) as u8,
                    (((i >> 3) & 7) * 255 / 7) as u8,
                    ((i >> 6) * 85) as u8,
                )
            }))
        });
        Self {
            palette,
            ..Self::default()
        }
    }
    fn check(&self, r: Rect) -> Result<[usize; 4]> {
        let [x, y, w, h] = [r.x, r.y, r.width, r.height].map(usize::from);
        if w == 0 || h == 0 || x + w > self.size[0] || y + h > self.size[1] {
            return Err("VNC · bounds".into());
        }
        Ok([x, y, w, h])
    }
    fn mark(&mut self, [x, y, w, h]: [usize; 4]) {
        let [a, b, c, d] = self.dirty.unwrap_or([x, y, x + w, y + h]);
        self.dirty = Some([a.min(x), b.min(y), c.max(x + w), d.max(y + h)]);
        if let Some((_, remaining)) = &mut self.initial {
            *remaining = remaining.saturating_sub(w * h);
        }
    }
    fn raw(&mut self, r: Rect, data: &[u8]) -> Result<()> {
        let area = self.check(r)?;
        let [x, y, w, h] = area;
        if let Some(palette) = &self.palette {
            if data.len() != w * h {
                return Err("VNC · RGB332".into());
            }
            for (n, src) in data.chunks_exact(w).enumerate() {
                let start = (y + n) * self.size[0] + x;
                for (dst, &index) in self.pixels[start..start + w].iter_mut().zip(src) {
                    *dst = palette[usize::from(index)];
                }
            }
            self.mark(area);
            return Ok(());
        }
        if data.len() != w * h * 4 {
            return Err("VNC · pixels".into());
        }
        for (n, src) in data.chunks_exact(w * 4).enumerate() {
            let start = (y + n) * self.size[0] + x;
            for (dst, rgb) in self.pixels[start..start + w]
                .iter_mut()
                .zip(src.chunks_exact(4))
            {
                *dst = egui::Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
            }
        }
        self.mark(area);
        Ok(())
    }
    pub(super) fn apply(&mut self, event: VncEvent, limit: usize) -> Result<bool> {
        let pending = self.dirty.is_some();
        match event {
            VncEvent::DesktopUpdate(update) => {
                if let Some(layout) = update.layout {
                    self.apply(
                        VncEvent::SetResolution((layout.width, layout.height).into()),
                        limit,
                    )?;
                    self.screens = Some(layout.screens);
                    return Ok(true);
                }
                return Ok(false);
            }
            VncEvent::SetResolution(size) => {
                self.screens = Some(Vec::new());
                let [w, h] = [size.width, size.height].map(usize::from);
                if w == 0 || h == 0 || w > limit || h > limit || w * h > 16_777_216 {
                    return Err("VNC · resolution".into());
                }
                if [w, h] != self.size {
                    self.size = [w, h];
                    self.pixels = vec![egui::Color32::BLACK; w * h];
                    self.dirty = None;
                    self.initial = Some((Instant::now(), w * h));
                }
                return Ok(false);
            }
            VncEvent::RawImage(rect, data) => self.raw(rect, &data)?,
            VncEvent::JpegImage(rect, data) => {
                use image::ImageDecoder as _;
                self.check(rect)?;
                let decoder = image::codecs::jpeg::JpegDecoder::new(std::io::Cursor::new(data))
                    .map_err(err)?;
                if decoder.dimensions() != (u32::from(rect.width), u32::from(rect.height)) {
                    return Err("VNC · JPEG".into());
                }
                let image = image::DynamicImage::from_decoder(decoder)
                    .map_err(err)?
                    .into_rgba8();
                self.raw(rect, image.as_raw())?;
            }
            VncEvent::Copy(dst, src) => {
                let area = self.check(dst)?;
                let [x, y, w, h] = area;
                let [sx, sy, _, _] = self.check(Rect {
                    width: dst.width,
                    height: dst.height,
                    ..src
                })?;
                for i in 0..h {
                    let row = if y > sy { h - 1 - i } else { i };
                    let from = (sy + row) * self.size[0] + sx;
                    self.pixels
                        .copy_within(from..from + w, (y + row) * self.size[0] + x);
                }
                self.mark(area);
            }
            _ => return Ok(false),
        }
        Ok(!pending)
    }
    pub(super) fn take(
        &mut self,
        ctx: &egui::Context,
    ) -> Option<([usize; 2], egui::ColorImage, bool)> {
        let [x, y, right, bottom] = self.dirty?;
        if let Some((since, remaining)) = self.initial
            && remaining > 0
            && since.elapsed() < Duration::from_millis(550)
        {
            ctx.request_repaint_after(Duration::from_millis(16));
            return None;
        }
        let new = self.initial.take().is_some();
        self.dirty = None;
        if new || [x, y] == [0, 0] && [right, bottom] == self.size {
            return Some((
                [0, 0],
                egui::ColorImage::new(self.size, self.pixels.clone()),
                new,
            ));
        }
        let mut pixels = Vec::with_capacity((right - x) * (bottom - y));
        for row in y..bottom {
            let start = row * self.size[0];
            pixels.extend_from_slice(&self.pixels[start + x..start + right]);
        }
        Some((
            [x, y],
            egui::ColorImage::new([right - x, bottom - y], pixels),
            false,
        ))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn low_colour_palette_preserves_rgb_channels() -> Result<()> {
        let mut frame = Frame::new(true);
        frame.apply(VncEvent::SetResolution((4, 1).into()), 4096)?;
        frame.apply(
            VncEvent::RawImage(
                Rect {
                    x: 0,
                    y: 0,
                    width: 4,
                    height: 1,
                },
                vec![7, 56, 192, 255],
            ),
            4096,
        )?;
        use egui::Color32 as C;
        assert_eq!(frame.pixels, [C::RED, C::GREEN, C::BLUE, C::WHITE]);
        Ok(())
    }
    #[test]
    fn many_tiles_one_upload_and_overlapping_copy() -> Result<()> {
        let mut frame = Frame::default();
        let ctx = egui::Context::default();
        frame.apply(VncEvent::SetResolution((64, 64).into()), 4096)?;
        let mut wakes = 0;
        for y in 0..64u16 {
            for x in 0..64u16 {
                let rect = Rect {
                    x,
                    y,
                    width: 1,
                    height: 1,
                };
                wakes += usize::from(
                    frame.apply(VncEvent::RawImage(rect, vec![x as u8, y as u8, 0, 0]), 4096)?,
                );
            }
        }
        assert_eq!(wakes, 1);
        let (_, full, new) = frame.take(&ctx).ok_or("frame")?;
        assert!(new && full.size == [64, 64]);
        assert_eq!(full.pixels[4095], egui::Color32::from_rgb(63, 63, 0));
        assert!(frame.take(&ctx).is_none());
        let r = Rect {
            x: 1,
            y: 1,
            width: 20,
            height: 40,
        };
        frame.apply(VncEvent::Copy(r, Rect { x: 0, y: 0, ..r }), 4096)?;
        let (offset, patch, new) = frame.take(&ctx).ok_or("patch")?;
        assert_eq!(offset, [1, 1]);
        assert!(!new && patch.size == [20, 40]);
        assert_eq!(patch.pixels[799], egui::Color32::from_rgb(19, 39, 0));
        Ok(())
    }
}
