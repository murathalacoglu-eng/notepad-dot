//! A common zoom policy for native RDP and the VNC texture.
//! All calculations use physical remote pixels and logical local points.
use egui::{Rect, Ui, Vec2};

// egui-winit reports the current monitor in logical points (including app
// zoom). Pick physical desktop pixels once at connect, never on a resize.
pub(super) fn rdp_resolution(
    fixed: Option<[u16; 2]>,
    monitor: Option<Vec2>,
    pane: Vec2,
    pixels_per_point: f32,
) -> [u16; 2] {
    if let Some(size) = fixed {
        return size;
    }
    let pixels = monitor
        .filter(|s| s.is_finite() && s.x > 0. && s.y > 0.)
        .unwrap_or(pane)
        * pixels_per_point;
    // Scale both axes together on exceptionally wide virtual displays.
    let scale = (8192. / pixels.max_elem()).min(1.);
    [
        ((pixels.x * scale).round() as u16).clamp(800, 8192),
        ((pixels.y * scale).round() as u16).clamp(600, 8192),
    ]
}

#[derive(Default, Clone, Copy)]
pub(super) struct Zoom {
    percent: u16, // zero fits the viewport
}
impl Zoom {
    pub(super) const fn at(percent: u16) -> Self {
        Self { percent }
    }
    pub(super) fn auto_button(&mut self, ui: &mut Ui) {
        if ui
            .selectable_label(self.percent == 0, egui::RichText::new("A").strong())
            .on_hover_text(tr!(
                "Auto fit to window",
                "Otomatik olarak pencereye sığdır"
            ))
            .clicked()
        {
            self.percent = 0;
        }
    }
    pub(super) fn step(&mut self, up: bool, available: Vec2, pixels: Vec2, ppp: f32) {
        let percent = if matches!(self.percent, 0 | u16::MAX) {
            let ratio = available / pixels;
            (100. * ppp * ratio.min_elem()).round() as u16
        } else {
            self.percent
        };
        const STEPS: [u16; 10] = [25, 50, 75, 90, 100, 110, 125, 150, 200, 250];
        self.percent = if up {
            STEPS.into_iter().find(|v| *v > percent).unwrap_or(250)
        } else {
            STEPS.into_iter().rev().find(|v| *v < percent).unwrap_or(25)
        };
    }
    pub(super) const fn actual_or_fit(&mut self) {
        self.percent = if self.percent == 100 { 0 } else { 100 };
    }
    pub(super) fn controls(&mut self, ui: &mut Ui, size: Vec2) {
        let title = if self.percent == u16::MAX {
            tr!("Fill", "Doldur").to_owned()
        } else if self.percent == 0 {
            tr!("Fit", "Sığdır").to_owned()
        } else {
            format!("{}%", self.percent)
        };
        ui.menu_button(format!("{title}  ▾"), |ui| {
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
                    u16::MAX,
                    tr!("Stretch to fill", "Ekrana yay"),
                )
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
            let mut value = if matches!(self.percent, 0 | u16::MAX) {
                100
            } else {
                self.percent
            };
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
        self.canvas(ui, pixels, false, draw);
    }
    pub(super) fn canvas(
        self,
        ui: &mut Ui,
        pixels: Vec2,
        wheel: bool,
        draw: impl FnOnce(&mut Ui, Rect),
    ) {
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
        let mut scroll = egui::style::ScrollStyle::solid();
        scroll.bar_width = 14.;
        ui.style_mut().spacing.scroll = scroll;
        ui.visuals_mut().clip_rect_margin = 0.;
        egui::ScrollArea::both()
            .id_salt((
                "remote_zoom",
                self.percent,
                pixels.x as u32,
                pixels.y as u32,
            ))
            .auto_shrink([false, false])
            .scroll_source(egui::scroll_area::ScrollSource {
                mouse_wheel: wheel,
                ..egui::scroll_area::ScrollSource::SCROLL_BAR
            })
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
    fn enlarged_desktop_scrolls_locally_then_auto_fits_again() -> Result<(), String> {
        use crate::test_harness::{Harness, find_text};
        let ctx = Harness::new().ctx;
        let mut zoom = Zoom::at(150);
        let mut draw = |events| {
            let mut input = crate::diagnostics::diagnostics_raw_input();
            input.screen_rect = Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(640., 400.),
            ));
            input.events = events;
            let mut view = Rect::NOTHING;
            let out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    zoom.auto_button(ui);
                    zoom.canvas(ui, egui::vec2(1920., 1080.), true, |ui, rect| {
                        view = rect;
                        ui.allocate_rect(rect, egui::Sense::click_and_drag());
                    });
                });
            });
            (out, view)
        };
        draw(vec![]);
        let (out, first) = draw(vec![]);
        let button = find_text(&out, "A").ok_or("auto button")?.center();
        let pointer = egui::pos2(100., 100.);
        draw(vec![
            egui::Event::PointerMoved(pointer),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0., -100.),
                modifiers: egui::Modifiers::NONE,
            },
        ]);
        let (_, scrolled) = draw(vec![]);
        assert!(scrolled.top() < first.top());
        for pressed in [true, false] {
            draw(vec![
                egui::Event::PointerMoved(button),
                egui::Event::PointerButton {
                    pos: button,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ]);
        }
        let (_, fit) = draw(vec![]);
        assert!(fit.left() >= 0. && fit.top() >= 0. && fit.right() <= 640. && fit.bottom() <= 400.);
        Ok(())
    }
    #[test]
    fn automatic_desktop_uses_physical_monitor_pixels_even_in_a_small_split_pane() {
        let pane = egui::vec2(600., 400.);
        for screen in [
            egui::vec2(2560., 1440.),
            egui::vec2(2160., 3840.),
            egui::vec2(5120., 1440.),
        ] {
            for dpi in [1., 1.25, 1.5, 1.75, 2.] {
                let monitor = screen / dpi;
                let [w, h] = rdp_resolution(None, Some(monitor), pane, dpi);
                let desktop = egui::vec2(f32::from(w), f32::from(h));
                assert_eq!(desktop, screen);
                let fitted = Zoom::default().scaled(pane, desktop, dpi);
                assert!(fitted.x <= pane.x + 0.01 && fitted.y <= pane.y + 0.01);
                let full = Zoom::default()
                    .for_screen(Some(false))
                    .scaled(monitor, desktop, dpi);
                assert!((full * dpi - screen).length() < 0.01);
            }
        }
    }
    #[test]
    fn fixed_resolution_and_missing_display_have_predictable_fallbacks() {
        let pane = egui::vec2(960., 540.);
        assert_eq!(
            rdp_resolution(Some([1280, 720]), Some(pane), pane, 2.),
            [1280, 720]
        );
        assert_eq!(rdp_resolution(None, None, pane, 1.5), [1440, 810]);
        assert_eq!(rdp_resolution(None, Some(Vec2::ZERO), pane, 1.), [960, 600]);
        assert_eq!(
            rdp_resolution(None, Some(egui::vec2(10240., 4320.)), pane, 1.),
            [8192, 3456]
        );
    }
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
    fn zoom_steps_use_the_actual_fit_ratio_and_reset_at_native_size() {
        let mut zoom = Zoom::default();
        let size = egui::vec2(1920., 1080.);
        let area = size / 2.;
        zoom.step(true, area, size, 1.);
        assert_eq!(zoom.percent, 75);
        zoom.step(false, area, size, 1.);
        assert_eq!(zoom.percent, 50);
        zoom.actual_or_fit();
        assert_eq!(zoom.percent, 100);
        zoom.actual_or_fit();
        assert_eq!(zoom.percent, 0);
        zoom.step(true, area, size, 2.);
        assert_eq!(zoom.percent, 110);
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
