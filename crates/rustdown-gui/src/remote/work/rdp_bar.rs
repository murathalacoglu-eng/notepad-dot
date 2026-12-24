//! A floating control strip. The native RDP viewport excludes only this rectangle.
use egui::{Align2, Color32, FontId, Rect, Sense, Ui, pos2, vec2};

#[derive(Default)]
pub(super) struct Bar {
    offset: f32,
}
#[derive(Default)]
pub(super) struct Output {
    pub rect: Option<Rect>,
    pub exit: bool,
    pub disconnect: bool,
}

impl Bar {
    fn bounds(&mut self, area: Rect) -> Rect {
        // Leave room at the edges for the remote system menu and caption buttons.
        let margin = ((area.width() - 300.) * 0.5).clamp(0., 150.);
        let width = margin.mul_add(-2., area.width()).min(422.);
        let travel = (area.width() - width).mul_add(0.5, -margin).max(0.);
        self.offset = self.offset.clamp(-travel, travel);
        Rect::from_center_size(
            pos2(area.center().x + self.offset, area.top() + 16.),
            vec2(width, 32.),
        )
    }

    pub fn show(
        &mut self,
        ui: &Ui,
        pointer: Option<egui::Pos2>,
        until: &mut f64,
        stretch: &mut bool,
        title: &str,
    ) -> Output {
        let now = ui.input(|i| i.time);
        let area = ui.available_rect_before_wrap();
        let mut bar = self.bounds(area);
        let id = ui.id().with("rdp-handle");
        let hovering =
            pointer.is_some_and(|p| bar.contains(p) && (now < *until || p.y <= area.top() + 6.));
        if hovering || ui.ctx().is_being_dragged(id) {
            *until = now + 0.75;
        }
        if now >= *until {
            return Output::default();
        }
        let handle =
            |rect: Rect| Rect::from_min_max(rect.min, rect.right_bottom() - vec2(230., 0.));
        let drag = ui
            .interact(handle(bar), id, Sense::click_and_drag())
            .on_hover_cursor(egui::CursorIcon::Grab);
        if drag.double_clicked() {
            self.offset = 0.;
        } else if drag.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            self.offset += drag.drag_delta().x;
        }
        bar = self.bounds(area);
        let paint = ui.painter_at(bar);
        let y = bar.center().y;
        paint.rect_filled(bar, 0., Color32::from_rgb(30, 45, 65));
        for x in [10., 14.] {
            for dy in [-4., 0., 4.] {
                paint.circle_filled(pos2(bar.left() + x, y + dy), 1.2, Color32::LIGHT_GRAY);
            }
        }
        paint.with_clip_rect(handle(bar).intersect(bar)).text(
            pos2(bar.left() + 24., y),
            Align2::LEFT_CENTER,
            title,
            FontId::proportional(13.),
            Color32::WHITE,
        );
        let button = |offset: f32, width: f32, text: &str, hint: &str, active: bool| {
            let rect = Rect::from_min_size(
                pos2(bar.right() - offset, bar.top()),
                vec2(width, bar.height()),
            );
            let response = ui
                .interact(rect, id.with(offset as i32), Sense::click())
                .on_hover_text(hint);
            if response.hovered() || active {
                let fill = if text == "×" {
                    Color32::from_rgb(193, 48, 58)
                } else {
                    Color32::from_rgb(33, 103, 172)
                };
                paint.rect_filled(rect, 0., fill);
            }
            paint.text(
                rect.center(),
                Align2::CENTER_CENTER,
                text,
                FontId::proportional(if text == "×" { 20. } else { 12.5 }),
                Color32::WHITE,
            );
            response.clicked()
        };
        if button(
            230.,
            84.,
            tr!("Stretch", "Ekrana yay"),
            tr!("Stretch to fill", "Ekrana yay"),
            *stretch,
        ) {
            *stretch = !*stretch;
        }
        Output {
            rect: Some(bar),
            exit: button(
                146.,
                112.,
                tr!("Windowed", "Pencereye dön"),
                "Esc  ·  F11  ·  Ctrl+Alt+Enter",
                false,
            ),
            disconnect: button(34., 34., "×", tr!("Disconnect", "Bağlantıyı kes"), false),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drag_works_both_ways_and_leaves_remote_caption_buttons_clickable() -> Result<(), String> {
        let ctx = crate::test_harness::Harness::new().ctx;
        let mut bar = Bar::default();
        let mut until = 3.;
        let mut stretch = false;
        let mut stroke = |time, pos, down: Option<bool>| {
            let mut input = crate::diagnostics::diagnostics_raw_input();
            input.time = Some(time);
            input.events.push(egui::Event::PointerMoved(pos));
            if let Some(pressed) = down {
                input.events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            let mut response = Output::default();
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ctx, |ui| {
                        response = bar.show(ui, Some(pos), &mut until, &mut stretch, "office");
                    });
            });
            response
        };
        let r = stroke(0., pos2(0., 0.), None).rect.ok_or("no bar")?;
        let screen = ctx.content_rect();
        assert!((r.center().x - screen.center().x).abs() < 0.01);
        let pos = r.left_center() + vec2(42., 0.);
        stroke(0.1, pos, None);
        stroke(0.2, pos, Some(true));
        let right = pos2(screen.right() - 1., pos.y);
        let moved = stroke(0.3, right, None).rect.ok_or("drag hidden")?;
        assert!(moved.left() > r.left() && moved.right() <= screen.right() - 150.);
        let left = pos2(screen.left() + 1., pos.y);
        let moved = stroke(0.4, left, None).rect.ok_or("drag hidden")?;
        assert!(moved.left() < r.left() && moved.left() >= screen.left() + 150.);
        stroke(0.5, left, Some(false));
        assert!(stroke(4., right, None).rect.is_none());
        let hot = pos2(moved.center().x, screen.top() + 1.);
        assert!(stroke(4.1, hot, None).rect.is_some());
        let exit = moved.right_center() - vec2(65., 0.);
        stroke(4.2, exit, Some(true));
        let pressed = stroke(4.3, exit, Some(false));
        assert!(pressed.exit && !pressed.disconnect);
        Ok(())
    }
}
