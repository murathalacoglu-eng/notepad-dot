//! Resolution-independent symbols for database documents and their subtabs.
use egui::{Color32, Painter, Pos2, Rect, Stroke, StrokeKind, vec2};

#[derive(Clone, Copy)]
pub(crate) enum Glyph {
    Data,
    Cards,
    Columns,
    Key,
    Index,
    Settings,
    Bolt,
    Parts,
    Sql,
    Users,
}

impl Glyph {
    pub(crate) fn draw(self, p: &Painter, center: Pos2, ink: Color32) {
        let at = |x: f32, y: f32| center + vec2(x, y);
        let stroke = Stroke::new(1.2, ink);
        let line = |x, y, u, v| {
            p.line_segment([at(x, y), at(u, v)], stroke);
        };
        let border = |x, y, w, h| {
            p.rect_stroke(
                Rect::from_min_size(at(x, y), vec2(w, h)),
                1.,
                stroke,
                StrokeKind::Inside,
            );
        };
        let fill = |x, y, w, h| {
            p.rect_filled(Rect::from_min_size(at(x, y), vec2(w, h)), 0., ink);
        };
        match self {
            Self::Cards => {
                for x in [-7., 1.] {
                    for y in [-7., 1.] {
                        border(x, y, 6., 6.);
                        fill(x + 1., y + 1., 4., 2.);
                    }
                }
            }
            Self::Columns | Self::Data => {
                border(-7., -6., 14., 13.);
                fill(-6., -5., 12., 2.);
                for x in [-2.5, 2.5] {
                    line(x, -3., x, 6.);
                }
                if matches!(self, Self::Data) {
                    for y in [0., 3.] {
                        line(-6., y, 6., y);
                    }
                } else {
                    fill(-1.5, -2., 3., 7.);
                }
            }
            Self::Key => {
                p.circle_stroke(at(-3.5, 2.5), 3.3, stroke);
                line(-1., 0., 5.8, -6.8);
                line(5., -6., 7., -4.);
                line(3., -4., 4.5, -2.5);
            }
            Self::Index => {
                border(-2.5, -7., 5., 4.);
                line(0., -3., 0., 3.);
                line(-5., 0., 5., 0.);
                for x in [-5., 0., 5.] {
                    line(x, 0., x, 3.);
                    border(x - 2., 3., 4., 4.);
                }
            }
            Self::Settings => {
                for (x, y) in [(-2., -5.), (3., 0.), (-3., 5.)] {
                    line(-7., y, x - 2., y);
                    line(x + 2., y, 7., y);
                    p.circle_stroke(at(x, y), 1.8, stroke);
                }
            }
            Self::Bolt => {
                p.add(egui::Shape::closed_line(
                    vec![
                        at(0., -7.),
                        at(5., -7.),
                        at(1., -1.),
                        at(5., -1.),
                        at(-3., 7.),
                        at(-1., 1.),
                        at(-5., 1.),
                    ],
                    stroke,
                ));
            }
            Self::Parts => {
                for y in [-2., 2.] {
                    line(-7., y, 0., y + 4.);
                    line(0., y + 4., 7., y);
                }
                p.add(egui::Shape::closed_line(
                    vec![at(-7., -4.), at(0., -7.), at(7., -4.), at(0., -0.5)],
                    stroke,
                ));
            }
            Self::Sql => {
                border(-6., -7., 12., 14.);
                line(-3., -3., 0., -1.);
                line(0., -1., -3., 1.);
                line(0., 3., 3., 3.);
            }
            Self::Users => {
                p.circle_stroke(at(0., -3.), 3., stroke);
                border(-6., 2., 12., 5.);
            }
        }
    }
}
