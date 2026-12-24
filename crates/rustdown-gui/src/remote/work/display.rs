//! A common zoom policy for native RDP and the VNC texture.
//! All calculations use physical remote pixels and logical local points.
use egui::{Rect, Ui, Vec2};

#[derive(Default, Clone, Copy)]
pub(super) struct Zoom {
    percent: u16, // zero fits the viewport
}
impl Zoom {
    pub(super) fn controls(&mut self, ui: &mut Ui, size: Vec2) {
        let title = if self.percent == 0 {
            tr!("Fit", "Sığdır").to_owned()
        } else {
            format!("{}%", self.percent)
        };
        ui.menu_button(title, |ui| {
            ui.weak(format!("{} × {}", size.x as u32, size.y as u32));
            if ui
                .selectable_value(&mut self.percent, 0, tr!("Smart sizing", "Akıllı boyut"))
                .clicked()
            {
                ui.close();
            }
            if ui
                .selectable_value(
                    &mut self.percent,
                    100,
                    tr!("Actual size (1:1)", "Gerçek boyut (1:1)"),
                )
                .clicked()
            {
                ui.close();
            }
            ui.separator();
            ui.horizontal(|ui| {
                for percent in [50, 75, 125, 150, 200] {
                    if ui
                        .selectable_value(&mut self.percent, percent, format!("{percent}%"))
                        .clicked()
                    {
                        ui.close();
                    }
                }
            });
            let mut value = if self.percent == 0 { 100 } else { self.percent };
            if ui
                .add(egui::Slider::new(&mut value, 25..=250).suffix("%"))
                .changed()
            {
                self.percent = value;
            }
        })
        .response
        .on_hover_text(tr!("Display size", "Ekran boyutu"));
    }
    // Full screen temporarily overrides windowed zoom, including manual zoom.
    pub(super) fn for_screen(self, fill: Option<bool>) -> Self {
        match fill {
            None => self,
            Some(false) => Self::default(),
            Some(true) => Self { percent: u16::MAX },
        }
    }
    fn scaled(self, area: Vec2, pixels: Vec2, ppp: f32) -> Vec2 {
        if self.percent == u16::MAX {
            area
        } else if self.percent == 0 {
            pixels * (area.x / pixels.x).min(area.y / pixels.y)
        } else {
            pixels * (f32::from(self.percent) / 100. / ppp)
        }
    }
    pub(super) fn show(self, ui: &mut Ui, pixels: Vec2, draw: impl FnOnce(&mut Ui, Rect)) {
        let area = ui.available_rect_before_wrap();
        if !area.is_positive() || pixels.x <= 0. || pixels.y <= 0. {
            return;
        }
        let size = self.scaled(area.size(), pixels, ui.ctx().pixels_per_point());
        if size.x <= area.width() + 0.01 && size.y <= area.height() + 0.01 {
            draw(ui, Rect::from_center_size(area.center(), size));
            return;
        }
        // Native RDP children paint above egui. Reserve physical space so
        // the enlarged image cannot cover floating scrollbars.
        ui.style_mut().spacing.scroll = egui::style::ScrollStyle::solid();
        ui.visuals_mut().clip_rect_margin = 0.;
        egui::ScrollArea::both()
            .id_salt((
                "remote_zoom",
                self.percent,
                pixels.x as u32,
                pixels.y as u32,
            ))
            .auto_shrink([false, false])
            .scroll_source(egui::scroll_area::ScrollSource::SCROLL_BAR)
            .show_viewport(ui, |ui, view| {
                let origin = ui.min_rect().min;
                ui.set_min_size(size);
                let offset = (view.size() - size).max(Vec2::ZERO) * 0.5;
                draw(ui, Rect::from_min_size(origin + offset, size));
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn enlarged_desktop_leaves_the_scrollbars_outside_the_native_window() {
        let ctx = crate::test_harness::Harness::new().ctx;
        let mut size = Vec2::ZERO;
        let mut clip = Vec2::ZERO;
        for step in 0..6 {
            let mut input = crate::diagnostics::diagnostics_raw_input();
            input.time = Some(f64::from(step));
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    size = ui.available_size();
                    Zoom { percent: 200 }.show(ui, egui::vec2(1920., 1080.), |ui, canvas| {
                        clip = canvas.intersect(ui.clip_rect()).size();
                    });
                });
            });
        }
        assert!(
            clip.x < size.x && clip.y < size.y && clip.x > 0. && clip.y > 0.,
            "{clip:?} {size:?}"
        );
    }
    #[test]
    fn fullscreen_uses_the_whole_display_and_restores_windowed_zoom() {
        let zoom = Zoom { percent: 50 };
        let area = egui::vec2(2560., 1440.);
        let desktop = egui::vec2(1024., 768.);
        assert_eq!(zoom.for_screen(Some(true)).scaled(area, desktop, 1.5), area);
        assert_eq!(
            zoom.for_screen(Some(false)).scaled(area, desktop, 1.5),
            egui::vec2(1920., 1440.)
        );
        assert_eq!(
            zoom.for_screen(None).scaled(area, desktop, 1.),
            desktop * 0.5
        );
    }
    #[test]
    fn fit_preserves_aspect_and_native_zoom_respects_dpi() {
        let pixels = egui::vec2(1920., 1080.);
        let area = Vec2::splat(960.);
        assert_eq!(
            Zoom::default().scaled(area, pixels, 1.5),
            egui::vec2(960., 540.)
        );
        assert_eq!(
            Zoom { percent: 100 }.scaled(area, pixels, 1.5),
            egui::vec2(1280., 720.)
        );
        assert_eq!(Zoom { percent: 200 }.scaled(area, pixels, 2.), pixels);
    }
}
