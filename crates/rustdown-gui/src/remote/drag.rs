//! Feedback and dwell-open behavior shared by both sidebars.
use super::{
    RemoteItem,
    desktop::{Kind, delay},
};
use eframe::egui::{self, Color32, DragAndDrop, Id, Rect, Ui};
use std::path::PathBuf;

#[derive(Clone, Default)]
struct Dwell {
    target: String,
    start: f64,
    last: u64,
    fired: bool,
}
pub(crate) fn begin(ctx: &egui::Context, ms: u16) {
    ctx.data_mut(|d| d.insert_temp(Id::new("hover_delay"), delay(ms)));
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        DragAndDrop::clear_payload(ctx);
    }
    if !active(ctx) {
        ctx.data_mut(|d| d.remove::<Dwell>(Id::new("dwell")));
    }
}
pub(crate) fn active(ctx: &egui::Context) -> bool {
    DragAndDrop::has_payload_of_type::<PathBuf>(ctx)
        || DragAndDrop::has_payload_of_type::<RemoteItem>(ctx)
        || ctx.input(|i| !i.raw.hovered_files.is_empty())
}
pub(crate) fn scroll(ui: &Ui) {
    if !active(ui.ctx()) {
        return;
    }
    let clip = ui.clip_rect();
    if let Some(p) = pointer(ui.ctx()).filter(|p| clip.contains(*p)) {
        let dy = (24. - (p.y - clip.top())).max(0.) - (24. - (clip.bottom() - p.y)).max(0.);
        if dy.abs() > 0.5 {
            ui.scroll_with_delta(egui::vec2(0., dy * 0.52));
            ui.ctx().request_repaint();
        }
    }
}
fn pointer(ctx: &egui::Context) -> Option<egui::Pos2> {
    ctx.data(|d| d.get_temp::<egui::Pos2>(Id::new("external_pointer")))
        .or_else(|| ctx.pointer_interact_pos())
}
pub(crate) fn dwell(ui: &Ui, rect: Rect, target: &str) -> bool {
    let ctx = ui.ctx();
    if !active(ctx) || !pointer(ctx).is_some_and(|p| rect.intersect(ui.clip_rect()).contains(p)) {
        return false;
    }
    let now = ctx.input(|i| i.time);
    let frame = ctx.cumulative_frame_nr();
    ctx.request_repaint_after(std::time::Duration::from_millis(40));
    ctx.data_mut(|data| {
        let delay = f64::from(data.get_temp::<u16>(Id::new("hover_delay")).unwrap_or(700)) / 1000.;
        let d = data.get_temp_mut_or_default::<Dwell>(Id::new("dwell"));
        if d.target != target || frame.saturating_sub(d.last) > 1 {
            target.clone_into(&mut d.target);
            d.start = now;
            d.fired = false;
        }
        d.last = frame;
        if !d.fired && now - d.start >= delay {
            d.fired = true;
            true
        } else {
            false
        }
    })
}
pub(crate) fn hint(ui: &Ui, rect: Rect, kind: Kind, target: &str, count: usize) {
    let ctx = ui.ctx();
    let color = match kind {
        Kind::Move => Color32::from_rgb(211, 113, 21),
        Kind::Upload => Color32::from_rgb(17, 155, 94),
        Kind::Download => Color32::from_rgb(136, 93, 217),
        Kind::Invalid => Color32::from_rgb(210, 60, 65),
        _ => Color32::from_rgb(24, 125, 220),
    };
    ctx.set_cursor_icon(match kind {
        Kind::Invalid => egui::CursorIcon::NotAllowed,
        Kind::Move => egui::CursorIcon::Move,
        _ => egui::CursorIcon::Copy,
    });
    let r = rect.intersect(ui.clip_rect()).shrink(1.);
    ui.painter().rect_filled(r, 4., color.gamma_multiply(0.15));
    ui.painter().rect_stroke(
        r,
        4.,
        egui::Stroke::new(1.7, color),
        egui::StrokeKind::Inside,
    );
    let Some(pos) = pointer(ctx) else {
        return;
    };
    let mut origin = pos + egui::vec2(16., 22.);
    if origin.y > ctx.content_rect().bottom() - 90. {
        origin.y = pos.y - 82.;
    }
    egui::Area::new(Id::new("file_hover").with(rect.top().to_bits()))
        .order(egui::Order::Tooltip)
        .interactable(false)
        .fixed_pos(origin)
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style())
                .stroke(egui::Stroke::new(1.5, color))
                .show(ui, |ui| {
                    ui.set_max_width(410.);
                    ui.strong(format!("{}  ·  {count}", kind.label()));
                    ui.label(format!("→ {target}"));
                    if kind == Kind::Move {
                        ui.small(tr!(
                            "Hold Ctrl to copy",
                            "Kopyalamak için Ctrl tuşunu basılı tutun"
                        ));
                    }
                });
        });
}
