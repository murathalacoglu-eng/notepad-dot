//! Full-width hit areas with a fixed, left aligned tree column.
use super::{Kind, Profile};
use egui::{
    Align2, Color32, FontId, Rect, Response, Sense, Stroke, StrokeKind, Ui,
    emath::GuiRounding as _, pos2, vec2,
};

#[derive(Clone, Copy)]
pub(crate) enum Node {
    Database(bool, bool),
    Server(bool, bool),
    Schema(bool),
    Table,
    Folder(bool),
    Host(Kind, bool),
    Entry(crate::groups::Kind, bool),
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

pub(crate) fn height(ui: &Ui) -> f32 {
    crate::explorer_ui::row_height(&crate::explorer_ui::tree_font(ui))
}

pub(crate) fn row(ui: &mut Ui, node: Node, depth: usize, label: &str, selected: bool) -> Response {
    row_detail(ui, node, depth, label, selected, None)
}
pub(crate) fn row_detail(
    ui: &mut Ui,
    node: Node,
    depth: usize,
    label: &str,
    selected: bool,
    detail: Option<&str>,
) -> Response {
    let width = ui.available_width().max(36.);
    let (rect, response) = ui.allocate_exact_size(vec2(width, height(ui)), Sense::click_and_drag());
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
            crate::ui_style::fluent::row_fill(ui.visuals(), selected, response.hovered(), false),
        );
        if selected {
            paint.rect_filled(
                Rect::from_min_size(rect.min + vec2(0., 3.), vec2(2., height(ui) - 6.)),
                2.,
                accent,
            );
        }
    }
    // A single physical pixel even on high-DPI displays.
    let scale = paint.pixels_per_point();
    let guide = Stroke::new(
        1. / scale,
        ui.visuals().weak_text_color().gamma_multiply(0.42),
    );
    let level = depth.min(12);
    let indent = ((width - 82.) / 6.).clamp(8., 10.);
    let y = rect.center().y;
    let column = |n: usize| (n as f32).mul_add(indent, rect.left() + 10.);
    let x = column(level);
    for n in 0..level {
        let line = column(n).round_to_pixel_center(scale);
        paint.vline(line, rect.y_range(), guide);
    }
    if level > 0 {
        let end = if matches!(node, Node::Host(..) | Node::Entry(..) | Node::Table) {
            x + 9.
        } else {
            x - 5.
        };
        let start = column(level - 1).round_to_pixel_center(scale);
        paint.hline(start..=end, y.round_to_pixel_center(scale), guide);
    }
    let leaf_center = pos2(if depth > 0 { x + 16. } else { x + 1. }, y);
    let mut offset = 12.;
    match node {
        Node::Folder(closed) | Node::History(closed) => {
            let outline = Stroke::new(1., ui.visuals().weak_text_color());
            paint.text(
                pos2(x, y),
                Align2::CENTER_CENTER,
                if closed { "▸" } else { "▾" },
                FontId::proportional(13.),
                accent,
            );
            let center = pos2(x + 16., y);
            if matches!(node, Node::History(_)) {
                paint.circle_stroke(center, 6., Stroke::new(1.4, accent));
                paint.line_segment([center, center + vec2(0., -4.)], outline);
                paint.line_segment([center, center + vec2(3., 1.)], outline);
            } else {
                paint.rect_filled(
                    Rect::from_min_size(center - vec2(8., 7.), vec2(7., 5.)),
                    1.,
                    Color32::from_rgb(219, 146, 30),
                );
                paint.rect_filled(
                    Rect::from_center_size(center + vec2(0., 1.), vec2(15., 10.)),
                    2.,
                    super::directory::folder_color(ui).unwrap_or(Color32::from_rgb(239, 181, 61)),
                );
            }
            offset = 27.;
        }
        Node::Database(closed, connected) | Node::Server(closed, connected) => {
            let center = pos2(x + 16., y);
            paint.text(
                pos2(x, y),
                Align2::CENTER_CENTER,
                if closed { "▸" } else { "▾" },
                FontId::proportional(13.),
                accent,
            );
            if matches!(node, Node::Server(..)) {
                for dy in [-3.8, 3.8] {
                    let p = center + vec2(0., dy);
                    paint.rect_stroke(
                        Rect::from_center_size(p, vec2(15., 6.)),
                        1.4,
                        Stroke::new(1.25, accent),
                        StrokeKind::Inside,
                    );
                    paint.circle_filled(p + vec2(-4., 0.), 1.15, accent);
                    paint.hline(p.x..=p.x + 4., p.y, Stroke::new(1., accent));
                }
            } else {
                crate::remote::database::icon(&paint, center, accent);
            }
            if connected {
                paint.circle_filled(center + vec2(6., 4.), 3., Color32::from_rgb(15, 178, 109));
            }
            offset = 28.;
        }
        Node::Host(_, running) | Node::Entry(_, running) => {
            let center = leaf_center;
            offset = center.x - x + 11.;
            match node {
                Node::Host(k, _) => k.paint_scaled(&paint, center, dark, 1.0),
                Node::Entry(crate::groups::Kind::Notes, _) => {
                    crate::explorer_ui::paint_note(&paint, center, accent);
                }
                Node::Entry(crate::groups::Kind::Ssh, _) => {
                    crate::connection_icon::ssh(&paint, center, dark);
                }
                _ => crate::explorer_ui::paint_ftp(&paint, center, accent),
            }
            if running {
                let dot = center + vec2(6., 4.);
                paint.circle_filled(dot, 3.5, ui.visuals().panel_fill);
                paint.circle_filled(dot, 2.5, Color32::from_rgb(17, 173, 106));
            }
        }
        Node::Schema(closed) => {
            paint.text(
                pos2(x, y),
                Align2::CENTER_CENTER,
                if closed { "▸" } else { "▾" },
                FontId::proportional(13.),
                accent,
            );
            let ink = Color32::from_rgb(144, 112, 209);
            let pen = Stroke::new(1.2, ink);
            paint.vline(x + 16., y - 3. ..=y, pen);
            paint.hline(x + 11. ..=x + 21., y, pen);
            for (dx, dy) in [(16., -5.), (11., 4.), (21., 4.)] {
                let p = pos2(x + dx, y + dy);
                paint.vline(p.x, y.min(p.y)..=p.y.max(y), pen);
                paint.rect_filled(Rect::from_center_size(p, vec2(6., 4.)), 1., ink);
            }
            offset = 28.;
        }
        Node::Table => {
            crate::menu::Symbol::Table.draw(&paint, leaf_center, Color32::from_rgb(22, 157, 141));
            offset = leaf_center.x - x + 11.;
        }
        Node::Root => {
            paint.text(
                pos2(x, y),
                Align2::CENTER_CENTER,
                "▦",
                FontId::proportional(14.),
                accent,
            );
        }
    }
    let start = x + offset;
    let paint = if let Some(value) = detail {
        let r = paint.text(
            rect.right_center() - vec2(4., 0.),
            egui::Align2::RIGHT_CENTER,
            value,
            FontId::proportional(12.5),
            ui.visuals().weak_text_color(),
        );
        let mut clip = rect;
        clip.max.x = r.left() - 4.;
        paint.with_clip_rect(clip)
    } else {
        paint
    };
    let font = crate::explorer_ui::tree_font(ui);
    let text = if matches!(node, Node::Entry(crate::groups::Kind::Notes, _))
        || matches!(node, Node::Table) && crate::notes::is_table(std::path::Path::new(label))
    {
        crate::explorer_ui::file_label(
            ui,
            label,
            &font,
            (rect.right() - start - 4.).max(1.),
            ui.visuals().text_color(),
        )
    } else {
        paint.layout_no_wrap(label.into(), font, ui.visuals().text_color())
    };
    paint.galley(
        pos2(start, text.size().y.mul_add(-0.5, y)),
        text,
        ui.visuals().text_color(),
    );
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compact_children_align_inside_their_groups() -> Result<(), String> {
        let ctx = crate::test_harness::Harness::new().ctx;
        for kind in [Kind::Rdp, Kind::Vnc, Kind::Browser] {
            let output = ctx.run(crate::diagnostics::diagnostics_raw_input(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.set_width(260.);
                    ui.spacing_mut().item_spacing.y = 0.;
                    let group = row(ui, Node::Folder(false), 0, "A group", false);
                    let child = row(ui, Node::Host(kind, true), 1, "A server", true);
                    assert!((child.rect.top() - group.rect.top() - height(ui)).abs() < 0.1);
                    assert!((child.rect.height() - height(ui)).abs() < 0.1);
                    row(ui, Node::Folder(false), 1, "A folder", false);
                    for depth in 0..=3 {
                        row(ui, Node::Table, depth, &format!("Table {depth}"), false);
                        row(
                            ui,
                            Node::Entry(crate::groups::Kind::Notes, false),
                            depth,
                            &format!("Note {depth}"),
                            false,
                        );
                    }
                    row(ui, Node::Host(kind, false), 2, "A website", false);
                });
            });
            let guides = output.shapes.iter().filter(|item| matches!(
                &item.shape, egui::Shape::LineSegment {stroke, ..} if stroke.width.mul_add(ctx.pixels_per_point(), -1.).abs() < 0.01
            )).count();
            assert!(guides >= 7);
            let find =
                |label: &str| crate::test_harness::find_text(&output, label).ok_or("text missing");
            // Compare layout origins, independent of the first glyph's side bearing.
            let origin = |label: &str| {
                output
                    .shapes
                    .iter()
                    .find_map(|item| match &item.shape {
                        egui::Shape::Text(t) if t.galley.text() == label => Some(t.pos.x),
                        _ => None,
                    })
                    .ok_or("row origin")
            };
            for depth in 0..=3 {
                assert!(
                    (origin(&format!("Table {depth}"))? - origin(&format!("Note {depth}"))?).abs()
                        < 0.1
                );
            }
            let group = find("A group")?;
            let server = find("A server")?;
            assert!((server.left() - group.left() - 10.).abs() < 1.);
            assert!((find("A folder")?.left() - server.left()).abs() < 1.);
            assert!((find("A website")?.left() - server.left() - 10.).abs() < 1.);
        }
        Ok(())
    }
}
