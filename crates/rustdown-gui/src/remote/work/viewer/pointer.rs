//! Each button transition carries its original coordinates. Only motion is
//! replaceable, so a slow decoder never forces us to replay obsolete positions.
use super::super::vnc_options::{Options, Shape};
use super::{X11Event, egui, screens};
use egui::{Event, PointerButton, Rect};
use tokio::sync::{mpsc::Sender, watch};

type Position = (u16, u16, u8);
pub(super) struct Pointer {
    swap: bool,
    shape: Shape,
    icon: Option<(egui::TextureHandle, egui::Vec2)>,
    last: (u16, u16),
    buttons: u8,
    motion: watch::Sender<Option<Position>>,
}
impl Default for Pointer {
    fn default() -> Self {
        Self {
            swap: false,
            shape: Shape::Arrow,
            icon: None,
            last: (0, 0),
            buttons: 0,
            motion: watch::channel(None).0,
        }
    }
}
impl Pointer {
    pub(super) fn new(options: Options) -> Self {
        Self {
            swap: options.swap,
            shape: options.shape,
            ..Self::default()
        }
    }
    pub(super) fn update_icon(&mut self, ctx: &egui::Context, rect: vnc::Rect, pixels: &[u8]) {
        self.icon = None;
        if rect.width > 128 || rect.height > 128 || rect.x >= rect.width || rect.y >= rect.height {
            return;
        }
        let size = [usize::from(rect.width), usize::from(rect.height)];
        if pixels.len() != size[0] * size[1] * 4 {
            return;
        }
        let image = egui::ColorImage::from_rgba_unmultiplied(size, pixels);
        let texture = ctx.load_texture("vnc-cursor", image, egui::TextureOptions::LINEAR);
        self.icon = Some((texture, egui::vec2(f32::from(rect.x), f32::from(rect.y))));
    }
    pub(super) fn paint(&self, ui: &egui::Ui, rect: Rect, crop: Rect) {
        let Some(pos) = ui.input(|i| i.pointer.latest_pos()) else {
            return;
        };
        let painter = ui.painter().with_clip_rect(ui.clip_rect().intersect(rect));
        if let Some((image, hotspot)) = &self.icon {
            let scale = rect.size() / crop.size();
            let area = Rect::from_min_size(pos - *hotspot * scale, image.size_vec2() * scale);
            painter.image(
                image.id(),
                area,
                Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
                egui::Color32::WHITE,
            );
        } else if self.shape == Shape::Arrow {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Default);
            return;
        }
        if matches!(self.shape, Shape::Dot | Shape::SmallDot) {
            let radius = if self.shape == Shape::Dot { 3.5 } else { 1.5 };
            painter.circle(
                pos,
                radius,
                egui::Color32::WHITE,
                egui::Stroke::new(1., egui::Color32::BLACK),
            );
        }
        ui.ctx().set_cursor_icon(egui::CursorIcon::None);
    }
    pub(super) fn subscribe(&self) -> watch::Receiver<Option<Position>> {
        self.motion.subscribe()
    }

    fn edge(&mut self, tx: &Sender<X11Event>, at: (u16, u16), mask: u8) {
        self.motion.send_replace(None);
        let event = X11Event::PointerEvent((at.0, at.1, mask).into());
        if tx.try_send(event).is_ok() {
            self.last = at;
            self.buttons = mask;
        }
    }
    pub(super) fn release(&mut self, tx: &Sender<X11Event>) {
        if self.buttons != 0 {
            self.edge(tx, self.last, 0);
        }
    }
    pub(super) fn handle(
        &mut self,
        tx: &Sender<X11Event>,
        input: &egui::InputState,
        visible: Rect,
        rect: Rect,
        crop: Rect,
    ) -> bool {
        let mut movement = None;
        let mut released = false;
        for event in &input.events {
            match *event {
                Event::PointerMoved(p) if self.buttons != 0 || visible.contains(p) => {
                    movement = Some(screens::pointer(p, rect, crop));
                }
                Event::PointerButton {
                    pos,
                    button,
                    pressed,
                    ..
                } => {
                    let bit = match button {
                        PointerButton::Primary => 1,
                        PointerButton::Middle if self.swap => 4,
                        PointerButton::Secondary if self.swap => 2,
                        PointerButton::Middle => 2,
                        PointerButton::Secondary => 4,
                        _ => continue,
                    };
                    if pressed && !visible.contains(pos) || (self.buttons & bit != 0) == pressed {
                        continue;
                    }
                    let at = screens::pointer(pos, rect, crop);
                    // A short drag may start and end in one render pass.
                    if !pressed && (at != self.last || movement.is_some()) {
                        let mask = self.buttons;
                        self.edge(tx, movement.unwrap_or(at), mask);
                    }
                    movement = None;
                    self.edge(tx, at, self.buttons ^ bit);
                    released |= self.buttons == 0;
                }
                Event::PointerGone => {
                    movement = None;
                    self.release(tx);
                }
                _ => {}
            }
        }
        let delta = input.raw_scroll_delta.y;
        if delta != 0.
            && rect.height() <= visible.height() + 1.
            && let Some(p) = input.pointer.latest_pos().filter(|p| visible.contains(*p))
        {
            let at = screens::pointer(p, rect, crop);
            let held = self.buttons;
            self.edge(tx, at, held | if delta > 0. { 8 } else { 16 });
            self.edge(tx, at, held);
        } else if let Some(at) = movement {
            self.last = at;
            self.motion.send_replace(Some((at.0, at.1, self.buttons)));
        }
        released
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{pos2, vec2};
    fn click(x: f32, pressed: bool) -> Event {
        Event::PointerButton {
            pos: pos2(x, 22.),
            button: PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }
    fn frame(pointer: &mut Pointer, tx: &Sender<X11Event>, events: Vec<Event>) {
        let rect = Rect::from_min_size(pos2(10., 12.), vec2(100., 100.));
        let crop = Rect::from_min_size(pos2(100., 0.), vec2(100., 100.));
        let mut input = egui::InputState::default();
        input.events = events;
        pointer.handle(tx, &input, rect, rect, crop);
    }
    #[test]
    fn swapped_buttons_keep_their_release_order() {
        let mut pointer = Pointer::new(Options {
            swap: true,
            ..Options::default()
        });
        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        for button in [PointerButton::Secondary, PointerButton::Middle] {
            frame(
                &mut pointer,
                &tx,
                [true, false]
                    .map(|pressed| Event::PointerButton {
                        pos: pos2(50., 22.),
                        button,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    })
                    .to_vec(),
            );
        }
        for mask in [2, 0, 4, 0] {
            assert!(matches!(rx.try_recv(),Ok(X11Event::PointerEvent(p)) if p.bottons==mask));
        }
    }
    #[test]
    fn rapid_clicks_survive_one_frame_and_toolbar_clicks_stay_local() {
        let mut pointer = Pointer::default();
        let (tx, mut rx) = tokio::sync::mpsc::channel(512);
        let mut events = vec![click(4., true), click(4., false)];
        for _ in 0..100 {
            events.extend([click(50., true), click(50., false)]);
        }
        frame(&mut pointer, &tx, events);
        for _ in 0..100 {
            for mask in [1, 0] {
                assert!(
                    matches!(rx.try_recv(),Ok(X11Event::PointerEvent(p)) if (p.position_x,p.position_y,p.bottons)==(140,10,mask))
                );
            }
        }
        assert!(rx.is_empty());
    }
    #[test]
    fn stale_motion_is_replaced_and_short_drags_release_at_the_edge() {
        let mut pointer = Pointer::default();
        let motion = pointer.subscribe();
        let (tx, mut rx) = tokio::sync::mpsc::channel(10);
        for x in 0..100 {
            frame(
                &mut pointer,
                &tx,
                vec![Event::PointerMoved(pos2(10. + x as f32, 22.))],
            );
        }
        assert_eq!(*motion.borrow(), Some((199, 10, 0)));
        assert!(rx.is_empty());
        frame(
            &mut pointer,
            &tx,
            vec![
                click(40., true),
                Event::PointerMoved(pos2(80., 22.)),
                click(130., false),
            ],
        );
        assert_eq!(*motion.borrow(), None);
        for expected in [(130, 1), (170, 1), (199, 0)] {
            assert!(
                matches!(rx.try_recv(),Ok(X11Event::PointerEvent(p)) if (p.position_x,p.bottons)==expected)
            );
        }
    }
}
