//! Full-width hit areas with a fixed, left aligned tree column.
use super::{Kind, Profile};
use egui::{Align2, Color32, FontId, Rect, Response, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

#[derive(Clone, Copy)]
pub(super) enum Node {
    Folder(bool),
    Host(Kind, bool),
    History(bool),
    Root,
}
pub(super) fn label(p: &Profile) -> String {
    let address = p.address();
    let name = p.name.trim_end_matches('/');
    if name == address.trim_end_matches('/')
        || name == p.host
        || name == p.host.trim_end_matches('/')
    {
        return if p.kind != Kind::Browser && p.port == p.kind.port() {
            p.host.clone()
        } else {
            address.trim_end_matches('/').to_owned()
        };
    }
    if p.kind == Kind::Browser {
        if let Ok(url) = url::Url::parse(&address)
            && url.host_str() == Some(name)
        {
            return address.trim_end_matches('/').to_owned();
        }
        return p.name.clone();
    }
    if name.contains(&p.host) {
        p.name.clone()
    } else {
        format!(
            "{}  ·  {name}",
            if p.port == p.kind.port() {
                &p.host
            } else {
                &address
            }
        )
    }
}

pub(super) fn row(ui: &mut Ui, node: Node, depth: usize, label: &str, selected: bool) -> Response {
    let width = ui.available_width().max(36.);
    let (rect, response) = ui.allocate_exact_size(vec2(width, 23.), Sense::click_and_drag());
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let paint = ui.painter_at(rect);
    let dark = ui.visuals().dark_mode;
    let accent = if dark {
        Color32::from_rgb(119, 191, 255)
    } else {
        Color32::from_rgb(13, 104, 180)
    };
    if selected || response.hovered() {
        paint.rect_filled(
            rect,
            4.,
            accent.gamma_multiply(if selected { 0.19 } else { 0.09 }),
        );
        if selected {
            paint.rect_filled(
                Rect::from_min_size(rect.min + vec2(0., 3.), vec2(3., 17.)),
                2.,
                accent,
            );
        }
    }
    let guide = Stroke::new(1., ui.visuals().weak_text_color().gamma_multiply(0.45));
    let level = depth.min(12);
    let y = rect.center().y;
    let x = (level as f32).mul_add(16., rect.left() + 12.);
    for n in 0..level {
        let line = (n as f32).mul_add(16., rect.left() + 12.);
        paint.vline(line, rect.y_range(), guide);
    }
    if depth > 0 {
        paint.hline(x - 16.0..=x - 4., y, guide);
    }
    let mut offset = 15.;
    match node {
        Node::Folder(closed) | Node::History(closed) => {
            let center_box = pos2(x, y);
            let outline = Stroke::new(1., ui.visuals().weak_text_color());
            paint.rect_stroke(
                Rect::from_center_size(center_box, vec2(11., 11.)),
                2.,
                outline,
                StrokeKind::Inside,
            );
            paint.hline(x - 3.0..=x + 3., y, outline);
            if closed {
                paint.vline(x, y - 3.0..=y + 3., outline);
            }
            let center = pos2(x + 18., y);
            if matches!(node, Node::History(_)) {
                paint.circle_stroke(center, 6., Stroke::new(1.4, accent));
                paint.line_segment([center, center + vec2(0., -4.)], outline);
                paint.line_segment([center, center + vec2(3., 1.)], outline);
            } else {
                paint.rect_filled(
                    Rect::from_min_size(center - vec2(7., 6.), vec2(7., 5.)),
                    1.,
                    Color32::from_rgb(219, 146, 30),
                );
                paint.rect_filled(
                    Rect::from_center_size(center + vec2(0., 1.), vec2(15., 10.)),
                    2.,
                    Color32::from_rgb(239, 181, 61),
                );
            }
            offset = 31.;
        }
        Node::Host(k, running) => {
            let center = pos2(x + 2., y);
            let ink = match k {
                Kind::Rdp => accent,
                Kind::Vnc => Color32::from_rgb(134, 102, 211),
                Kind::Browser => Color32::from_rgb(15, 154, 150),
            };
            if k == Kind::Browser {
                let pen = Stroke::new(1.35, ink);
                paint.circle_stroke(center, 7., pen);
                paint.hline(x - 5.0..=x + 9., y, pen);
                paint.add(egui::Shape::ellipse_stroke(center, vec2(3., 7.), pen));
            } else {
                paint.rect_filled(
                    Rect::from_center_size(center - vec2(0., 1.5), vec2(16., 11.)),
                    2.,
                    ink,
                );
                paint.hline(x - 3.0..=x + 7., y + 6., Stroke::new(1.5, ink));
                paint.text(
                    center - vec2(0., 1.),
                    Align2::CENTER_CENTER,
                    if k == Kind::Rdp { "R" } else { "V" },
                    FontId::proportional(10.),
                    Color32::WHITE,
                );
            }
            if running {
                let dot = center + vec2(6., 4.);
                paint.circle_filled(dot, 4., ui.visuals().panel_fill);
                paint.circle_filled(dot, 3., Color32::from_rgb(17, 173, 106));
            }
        }
        Node::Root => {
            paint.text(
                pos2(x, y),
                Align2::CENTER_CENTER,
                "▦",
                FontId::proportional(16.),
                accent,
            );
        }
    }
    let start = x + offset;
    let text = paint.layout_no_wrap(
        label.into(),
        FontId::proportional(14.),
        ui.visuals().text_color(),
    );
    paint.galley(
        pos2(start, text.size().y.mul_add(-0.5, y)),
        text,
        ui.visuals().text_color(),
    );
    response
}
