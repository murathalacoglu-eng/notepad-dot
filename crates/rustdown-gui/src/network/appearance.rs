use crate::ui_style::fluent::{BLUE, INK, MUTED, SELECTED};
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, vec2};

pub(crate) fn wifi(ui: &Ui, center: Pos2, size: f32, color: Color32) {
    let dot = center + vec2(0., size * 0.31);
    let p = ui.painter();
    p.circle_filled(dot, 0.09 * size, color);
    for radius in [0.27, 0.48, 0.69] {
        let points = (0..=16)
            .map(|i| {
                let a = (i as f32 - 8.) * 0.105;
                dot + vec2(a.sin(), -a.cos()) * (size * radius)
            })
            .collect();
        p.add(egui::Shape::line(
            points,
            Stroke::new((size * 0.085).max(1.25), color),
        ));
    }
}

pub(super) fn footer(ui: &mut Ui, active: bool) -> bool {
    let text = super::title();
    let font = FontId::proportional(12.);
    let color = if active {
        crate::ui_style::accent_fill(ui.visuals())
    } else {
        ui.visuals().text_color()
    };
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, color);
    let (r, resp) = ui.allocate_exact_size(vec2(32. + galley.size().x, 22.), Sense::click());
    if active || resp.hovered() || resp.has_focus() {
        ui.painter()
            .rect_filled(r, 5., ui.visuals().selection.bg_fill.gamma_multiply(0.14));
    }
    wifi(ui, r.left_center() + vec2(13., 0.), 15., color);
    let pos = r.left_center() + vec2(25., -galley.size().y * 0.5);
    ui.painter().galley(pos, galley, color);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, active, text));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tr!("Network management", "Ağ yönetimi"))
        .clicked()
}

pub(super) fn heading(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(32., 32.), Sense::hover());
    ui.painter().rect_filled(rect, 8., SELECTED);
    wifi(ui, rect.center(), 21., BLUE);
    ui.label(
        egui::RichText::new(tr!("Network management", "Ağ yönetimi"))
            .size(20.)
            .strong()
            .color(INK),
    );
}

fn symbol(ui: &Ui, c: Pos2, i: usize, color: Color32) {
    let p = ui.painter();
    let stroke = Stroke::new(1.55, color);
    let line = |x, y, u, v| p.line_segment([c + vec2(x, y), c + vec2(u, v)], stroke);
    match i {
        0 => {
            p.rect_stroke(
                Rect::from_center_size(c - vec2(0., 1.), vec2(16., 11.)),
                2.,
                stroke,
                StrokeKind::Middle,
            );
            line(0., 5., 0., 7.);
            line(-4., 7., 4., 7.);
        }
        1 => {
            p.circle_stroke(c, 7.5, stroke);
            line(-4., 0., -1., 3.);
            line(-1., 3., 4., -3.);
        }
        2 => {
            p.circle_stroke(c, 7.5, stroke);
            line(-4., 0., 4., 0.);
        }
        3 => {
            p.circle_stroke(c, 7.5, stroke);
            line(0., -4., 0., 1.);
            p.circle_filled(c + vec2(0., 4.), 1., color);
        }
        4 => {
            p.circle_stroke(c, 7.5, stroke);
            line(0., -4., 0., 4.);
            line(-4., 0., 4., 0.);
        }
        _ => {
            for y in [-4., 4.] {
                p.rect_stroke(
                    Rect::from_center_size(c + vec2(0., y), vec2(16., 6.)),
                    1.5,
                    stroke,
                    StrokeKind::Middle,
                );
                p.circle_filled(c + vec2(-4., y), 1., color);
            }
        }
    }
}

pub(super) fn status(ui: &mut Ui, width: f32, d: &super::model::Device) {
    use super::model::State;
    let (rect, response) = ui.allocate_exact_size(vec2(width, 26.), Sense::hover());
    let c = rect.center();
    let p = ui.painter();
    let stroke = Stroke::new(1.5, Color32::WHITE);
    p.circle_filled(c, 6.4, super::panel::state_color(d.status()));
    match d.status() {
        State::Online => {
            p.add(egui::Shape::line(
                vec![c + vec2(-3., 0.), c + vec2(-0.8, 2.1), c + vec2(3., -2.3)],
                stroke,
            ));
        }
        State::Offline => {
            p.line_segment([c - vec2(3., 0.), c + vec2(3., 0.)], stroke);
        }
        State::Review => {
            p.line_segment([c - vec2(0., 3.4), c + vec2(0., 0.8)], stroke);
            p.circle_filled(c + vec2(0., 3.), 0.9, Color32::WHITE);
        }
    }
    let mut hint = d.status().label().to_owned();
    if d.stale {
        hint.push_str(tr!(" · No recent confirmation", " · Güncel doğrulama yok"));
    } else if let Some(latency) = &d.latency {
        hint.push_str(" · ");
        hint.push_str(latency);
    }
    if !d.checked.is_empty() {
        hint.push('\n');
        hint.push_str(&d.checked);
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, &hint));
    response.on_hover_text(hint);
}

fn category_icon(ui: &Ui, c: Pos2, kind: super::model::Kind, color: Color32) {
    use super::model::Kind;
    let p = ui.painter();
    let stroke = Stroke::new(1.35, color);
    let part = |x, y, w, h| {
        p.rect_stroke(
            Rect::from_center_size(c + vec2(x, y), vec2(w, h)),
            1.7,
            stroke,
            StrokeKind::Middle,
        )
    };
    let line = |x, y, u, v| p.line_segment([c + vec2(x, y), c + vec2(u, v)], stroke);
    match kind {
        Kind::Printer => {
            part(0., -4.5, 9., 5.);
            p.rect(
                Rect::from_center_size(c, vec2(15., 8.)),
                2.,
                Color32::WHITE,
                stroke,
                StrokeKind::Middle,
            );
            p.rect(
                Rect::from_center_size(c + vec2(0., 4.), vec2(9., 6.)),
                1.,
                Color32::WHITE,
                stroke,
                StrokeKind::Middle,
            );
            line(-2., 4., 2., 4.);
            p.circle_filled(c + vec2(4.5, -1.), 0.9, color);
        }
        Kind::Camera | Kind::Recorder => {
            part(-1., -1., 13., 9.);
            p.circle_stroke(c + vec2(-1., -1.), 2.3, stroke);
            line(-1., 4., -1., 6.);
            line(-4., 6., 2., 6.);
        }
        Kind::Switch | Kind::Firewall | Kind::Router => {
            part(0., -5., 6., 4.);
            line(0., -3., 0., 0.);
            line(-5., 0., 5., 0.);
            for x in [-5., 5.] {
                line(x, 0., x, 3.);
                part(x, 5., 5., 4.);
            }
        }
        Kind::Server => symbol(ui, c, 5, color),
        Kind::Phone => {
            part(0., 0., 9., 15.);
            line(-1., 4.8, 1., 4.8);
        }
        Kind::Other => {
            p.circle_stroke(c, 6.7, stroke);
            p.text(
                c,
                Align2::CENTER_CENTER,
                "?",
                FontId::proportional(11.5),
                color,
            );
        }
        _ => symbol(ui, c, 0, color),
    }
}

pub(super) fn device_icon(ui: &mut Ui, kind: super::model::Kind) {
    let (rect, hover) = ui.allocate_exact_size(vec2(20., 22.), Sense::hover());
    category_icon(
        ui,
        rect.center(),
        kind,
        if kind == super::model::Kind::Other {
            MUTED
        } else {
            BLUE
        },
    );
    hover.on_hover_text(kind.label());
}
