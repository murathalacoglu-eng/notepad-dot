//! Small, DPI-independent glyphs shared by the sidebar, tree and session tabs.
use crate::remote::work::Kind;
use egui::{Color32, Painter, Pos2, Rect, Stroke, vec2};

impl Kind {
    pub(crate) fn paint(self, paint: &Painter, center: Pos2, dark: bool) {
        self.paint_scaled(paint, center, dark, 1.);
    }
    pub(crate) fn paint_scaled(self, paint: &Painter, center: Pos2, dark: bool, scale: f32) {
        let vec2 = |x, y| egui::vec2(x, y) * scale;
        let x = |delta: f32| delta.mul_add(scale, center.x);
        let y = |delta: f32| delta.mul_add(scale, center.y);
        let ink = match (self, dark) {
            (Self::Browser, false) => Color32::from_rgb(0, 127, 122),
            (Self::Browser, true) => Color32::from_rgb(78, 215, 199),
            (Self::Rdp, false) => Color32::from_rgb(13, 104, 180),
            (Self::Rdp, true) => Color32::from_rgb(119, 191, 255),
            (Self::Vnc, false) => Color32::from_rgb(116, 73, 197),
            (Self::Vnc, true) => Color32::from_rgb(190, 158, 255),
        };
        let pen = Stroke::new(1.4 * scale, ink);
        match self {
            Self::Browser => {
                paint.circle_stroke(center, 7. * scale, pen);
                paint.hline(x(-7.)..=x(7.), center.y, pen);
                paint.add(egui::Shape::ellipse_stroke(center, vec2(3., 7.), pen));
            }
            Self::Rdp => {
                paint.rect_stroke(
                    Rect::from_center_size(center + vec2(2., -2.), vec2(12., 9.)),
                    1.5,
                    pen,
                    egui::StrokeKind::Middle,
                );
                paint.rect_filled(
                    Rect::from_center_size(center + vec2(-2., 1.), vec2(13., 9.)),
                    1.5,
                    ink,
                );
                paint.hline(x(-6.)..=x(2.), y(7.), pen);
            }
            Self::Vnc => {
                paint.rect_filled(
                    Rect::from_center_size(center - vec2(0., 1.), vec2(17., 12.)),
                    2.,
                    ink,
                );
                paint.add(egui::Shape::line(
                    vec![
                        center + vec2(-3.5, -4.),
                        center + vec2(0., 2.5),
                        center + vec2(3.5, -4.),
                    ],
                    Stroke::new(1.7 * scale, Color32::WHITE),
                ));
                paint.hline(x(-5.)..=x(5.), y(6.5), pen);
            }
        }
    }
}

pub(crate) fn ssh(paint: &Painter, c: Pos2, dark: bool) {
    let ink = if dark {
        Color32::from_rgb(132, 209, 166)
    } else {
        Color32::from_rgb(27, 101, 76)
    };
    let pen = Stroke::new(1.4, if dark { Color32::BLACK } else { Color32::WHITE });
    paint.rect_filled(Rect::from_center_size(c, vec2(17., 14.)), 3., ink);
    paint.add(egui::Shape::line(
        vec![c + vec2(-5., -3.), c + vec2(-2., 0.), c + vec2(-5., 3.)],
        pen,
    ));
    paint.hline(c.x..=c.x + 5., c.y + 3., pen);
}
