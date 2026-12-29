//! Crop one negotiated framebuffer, without reconnecting or changing the server's display.
use egui::{Pos2, Rect, Ui, Vec2, pos2, vec2};
use vnc::ScreenLayout;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Arrangement {
    Automatic,
    Horizontal(usize),
    Vertical(usize),
}
#[derive(Default)]
pub(super) struct Screens {
    detected: Vec<ScreenLayout>,
    manual: Option<Arrangement>,
    current: Option<usize>,
}
impl Screens {
    pub(super) fn update(&mut self, mut screens: Vec<ScreenLayout>) {
        screens.sort_by_key(|s| (s.x, s.y, s.id));
        if screens == self.detected {
            return;
        }
        if self.manual.is_none() {
            self.current = self
                .current
                .and_then(|i| self.detected.get(i))
                .and_then(|old| screens.iter().position(|s| s.id == old.id));
        }
        self.detected = screens;
    }
    fn count(&self) -> usize {
        match self.manual.unwrap_or(Arrangement::Automatic) {
            Arrangement::Automatic => self.detected.len(),
            Arrangement::Horizontal(n) | Arrangement::Vertical(n) => n,
        }
    }
    fn region(&self, size: Vec2, index: usize) -> Option<Rect> {
        if index >= self.count() {
            return None;
        }
        let split = |length: f32, n: usize, i: usize| (length * i as f32 / n as f32).floor();
        let rect = match self.manual.unwrap_or(Arrangement::Automatic) {
            Arrangement::Automatic => {
                let s = self.detected.get(index)?;
                Rect::from_min_size(
                    pos2(f32::from(s.x), f32::from(s.y)),
                    vec2(f32::from(s.width), f32::from(s.height)),
                )
            }
            Arrangement::Horizontal(n) => Rect::from_min_max(
                pos2(split(size.x, n, index), 0.),
                pos2(split(size.x, n, index + 1), size.y),
            ),
            Arrangement::Vertical(n) => Rect::from_min_max(
                pos2(0., split(size.y, n, index)),
                pos2(size.x, split(size.y, n, index + 1)),
            ),
        };
        (rect.is_positive() && Rect::from_min_size(Pos2::ZERO, size).contains_rect(rect))
            .then_some(rect)
    }
    pub(super) fn crop(&self, size: Vec2) -> Rect {
        self.current
            .and_then(|i| self.region(size, i))
            .unwrap_or_else(|| Rect::from_min_size(Pos2::ZERO, size))
    }
    pub(super) fn quick(&mut self, ui: &mut Ui, size: Vec2) {
        if self.count() < 2 {
            return;
        }
        let all = tr!("All screens", "Tüm ekranlar");
        ui.selectable_value(&mut self.current, None, tr!("All", "Tümü"))
            .on_hover_text(all);
        for i in 0..self.count().min(3) {
            if let Some(area) = self.region(size, i) {
                ui.selectable_value(&mut self.current, Some(i), (i + 1).to_string())
                    .on_hover_text(format!(
                        "{} {} · {} × {}",
                        tr!("Screen", "Ekran"),
                        i + 1,
                        area.width() as u32,
                        area.height() as u32
                    ));
            }
        }
    }
    pub(super) fn controls(&mut self, ui: &mut Ui, size: Vec2) {
        let label = tr!("Screen", "Ekran");
        let title = self
            .current
            .map_or_else(|| label.to_owned(), |i| format!("{label} {}", i + 1));
        ui.menu_button(title, |ui| {
            if ui
                .selectable_value(&mut self.current, None, tr!("All screens", "Tüm ekranlar"))
                .clicked()
            {
                ui.close();
            }
            if self.count() > 1 {
                egui::ScrollArea::vertical()
                    .max_height(200.)
                    .show(ui, |ui| {
                        for i in 0..self.count() {
                            if let Some(area) = self.region(size, i) {
                                let name = format!(
                                    "{label} {}    {} × {}",
                                    i + 1,
                                    area.width() as u32,
                                    area.height() as u32
                                );
                                if ui
                                    .selectable_value(&mut self.current, Some(i), name)
                                    .clicked()
                                {
                                    ui.close();
                                }
                            }
                        }
                    });
            }
            ui.separator();
            ui.weak(tr!("Monitor layout", "Ekran düzeni"));
            let mut layout = self.manual.unwrap_or(Arrangement::Automatic);
            ui.selectable_value(
                &mut layout,
                Arrangement::Automatic,
                format!(
                    "{} ({})",
                    tr!("Automatic", "Otomatik"),
                    self.detected.len().max(1)
                ),
            );
            for vertical in [false, true] {
                ui.horizontal(|ui| {
                    ui.label(if vertical {
                        tr!("Stacked", "Alt alta")
                    } else {
                        tr!("Side by side", "Yan yana")
                    });
                    for n in 2..=4 {
                        let choice = if vertical {
                            Arrangement::Vertical(n)
                        } else {
                            Arrangement::Horizontal(n)
                        };
                        ui.selectable_value(&mut layout, choice, n.to_string());
                    }
                });
            }
            let manual = (layout != Arrangement::Automatic).then_some(layout);
            if manual != self.manual {
                self.manual = manual;
                self.current = None;
            }
        })
        .response
        .on_hover_text(tr!("Switch monitor", "Ekran değiştir"));
    }
}

pub(super) fn pointer(point: Pos2, view: Rect, source: Rect) -> (u16, u16) {
    let relative = (point - view.min) / view.size();
    let pixel = (relative * source.size()).clamp(Vec2::ZERO, source.size() - Vec2::splat(1.));
    let absolute = source.min + pixel;
    (absolute.x as u16, absolute.y as u16)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn monitor_origin_and_edges_survive_zoom_and_reordering() {
        let mut screens = Screens::default();
        let screen = |id, x, y, width, height| ScreenLayout {
            id,
            x,
            y,
            width,
            height,
            flags: 0,
        };
        let first = screen(9, 0, 0, 1920, 1080);
        let second = screen(4, 1920, 120, 1280, 720);
        let third = screen(1, 3200, 0, 1920, 1080);
        screens.update(vec![third, second, first]);
        screens.current = Some(1);
        let size = vec2(5120., 1080.);
        let src = screens.crop(size);
        let view = Rect::from_min_size(pos2(90., 20.), vec2(640., 360.));
        assert_eq!(pointer(view.min, view, src), (1920, 120));
        assert_eq!(pointer(view.center(), view, src), (2560, 480));
        assert_eq!(pointer(view.max, view, src), (3199, 839));
        screens.update(vec![second, third]);
        assert_eq!(screens.crop(size), src);
        screens.update(vec![third]);
        assert_eq!(screens.crop(size).size(), size);
    }
    #[test]
    fn manual_thirds_cover_odd_width_and_height_without_gaps() {
        let mut s = Screens::default();
        let size = vec2(5761., 1081.);
        for layout in [Arrangement::Horizontal(3), Arrangement::Vertical(3)] {
            s.manual = Some(layout);
            let mut total = 0.;
            for i in 0..3 {
                s.current = Some(i);
                total += s.crop(size).area();
            }
            assert!(size.x.mul_add(-size.y, total).abs() < f32::EPSILON);
        }
    }
}
