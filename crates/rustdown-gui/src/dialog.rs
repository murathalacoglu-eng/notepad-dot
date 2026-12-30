//! Windows 11 style dialogs, after `WinUI`'s `ContentDialog`: a title, the
//! message with room around it, and a band along the bottom with the
//! buttons side by side, the main one in the accent colour.  The window
//! behind is dimmed and does not react until the dialog is answered.

use eframe::egui::{self, Color32, CornerRadius};

/// Keep field styling local to a form. In egui the focused `TextEdit` uses
/// selection.stroke, which is white for selected text in the document editor.
pub(crate) fn form(ui: &mut egui::Ui) {
    let v = ui.visuals_mut();
    let dark = v.dark_mode;
    let surface = if dark {
        Color32::from_rgb(29, 34, 42)
    } else {
        Color32::from_rgb(250, 252, 255)
    };
    let normal = if dark {
        Color32::from_rgb(125, 142, 164)
    } else {
        Color32::from_rgb(126, 143, 164)
    };
    let focus = field_focus(v);
    v.text_edit_bg_color = Some(surface);
    // Selected items also use this foreground. Pair it with a pale selection.
    v.selection.bg_fill = surface.lerp_to_gamma(focus.color, 0.15);
    v.selection.stroke = focus;
    let w = &mut v.widgets;
    for (state, stroke) in [
        (&mut w.inactive, egui::Stroke::new(1., normal)),
        (&mut w.hovered, egui::Stroke::new(1.25, focus.color)),
        (&mut w.active, focus),
        (&mut w.open, focus),
    ] {
        state.corner_radius = crate::ui_style::fluent::CONTROL_RADIUS.into();
        state.bg_stroke = stroke;
        state.expansion = 0.;
    }
}

pub(crate) fn field_focus(v: &egui::Visuals) -> egui::Stroke {
    let accent = crate::ui_style::accent_fill(v);
    let color = if v.dark_mode {
        if accent.intensity() < 0.62 {
            Color32::from_rgb(124, 193, 255)
        } else {
            accent
        }
    } else if accent.intensity() > 0.48 {
        crate::ui_style::fluent::BLUE
    } else {
        accent
    };
    egui::Stroke::new(1.75, color)
}

/// Common geometry for standalone fields, including those outside modal forms.
pub(crate) fn input(value: &mut String) -> egui::TextEdit<'_> {
    egui::TextEdit::singleline(value)
        .margin(egui::Margin::symmetric(9, 6))
        .min_size(egui::vec2(0., 32.))
        .desired_width(f32::INFINITY)
}

pub(crate) fn location(ui: &mut egui::Ui, path: &str) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.;
        let (rect, _) = ui.allocate_exact_size(egui::vec2(16., 18.), egui::Sense::hover());
        crate::menu::Symbol::Folder.draw(
            ui.painter(),
            rect.center(),
            ui.visuals().weak_text_color(),
        );
        ui.add(egui::Label::new(egui::RichText::new(path).size(13.).weak()).truncate())
            .on_hover_text(path);
    });
}

pub(crate) fn field_label(ui: &mut egui::Ui, label: &str) {
    let text = egui::RichText::new(label).size(13.).strong();
    if crate::ui_style::has_bold_family(ui) {
        ui.label(text.family(crate::ui_style::bold_family()));
    } else {
        ui.label(text);
    }
}

/// All application modals share input contrast, surface, and backdrop.
/// Use `show` or `show_wide` for dialogs with a standard title and action row.
pub(crate) struct FormModal {
    modal: egui::Modal,
    frame: Option<egui::Frame>,
}

pub(crate) fn modal(id: egui::Id) -> FormModal {
    FormModal {
        modal: egui::Modal::new(id),
        frame: None,
    }
}

impl FormModal {
    pub(crate) const fn frame(mut self, frame: egui::Frame) -> Self {
        self.frame = Some(frame);
        self
    }
    pub(crate) fn show<T>(
        self,
        ctx: &egui::Context,
        body: impl FnOnce(&mut egui::Ui) -> T,
    ) -> egui::ModalResponse<T> {
        let style = ctx.style();
        let frame = self.frame.unwrap_or_else(|| {
            egui::Frame::window(&style)
                .inner_margin(egui::Margin::same(PADDING))
                .corner_radius(CORNER)
        });
        let shade = if style.visuals.dark_mode { 144 } else { 78 };
        self.modal
            .frame(frame)
            .backdrop_color(Color32::from_rgba_unmultiplied(9, 18, 34, shade))
            .show(ctx, |ui| {
                form(ui);
                let spacing = ui.spacing_mut();
                spacing.interact_size.y = crate::ui_style::controls::FORM;
                spacing.item_spacing = egui::vec2(8., 8.);
                body(ui)
            })
    }
}

/// Keep modal input blocking, moving only the sheet, never the backdrop.
pub(crate) fn movable(ctx: &egui::Context, id: egui::Id) -> FormModal {
    let offset = ctx
        .data(|d| d.get_temp::<egui::Vec2>(id.with("sheet_offset")))
        .unwrap_or_default();
    let mut dialog = modal(id);
    dialog.modal = dialog
        .modal
        .area(egui::Modal::default_area(id).anchor(egui::Align2::CENTER_CENTER, offset));
    dialog
}

/// Register after the heading so even the text can be grabbed. The close
/// button and all controls below the heading stay outside this hit target.
pub(crate) fn drag_title(ui: &egui::Ui, rect: egui::Rect) {
    let id = ui.layer_id().id;
    let target = id.with("sheet_offset");
    let origin = id.with("sheet_origin");
    let drag = ui
        .interact(rect, id.with("drag_title"), egui::Sense::click_and_drag())
        .on_hover_cursor(egui::CursorIcon::Grab);
    if drag.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    }
    if drag.double_clicked() {
        ui.data_mut(|d| d.remove::<egui::Vec2>(target));
        ui.ctx().request_repaint();
    } else if drag.dragged_by(egui::PointerButton::Primary)
        && let Some(area) = ui.memory(|m| m.area_rect(id))
    {
        let screen = ui.ctx().content_rect();
        let limit = ((screen.size() - area.size()) * 0.5).max(egui::Vec2::ZERO);
        let delta = drag.total_drag_delta().unwrap_or_default();
        ui.data_mut(|data| {
            let start = *data.get_temp_mut_or(origin, area.center() - screen.center());
            data.insert_temp(target, (start + delta).clamp(-limit, limit));
        });
        ui.ctx().request_repaint();
    } else {
        ui.data_mut(|d| d.remove::<egui::Vec2>(origin));
    }
}

/// Only an unmodified initial press may execute a command. Key repeats must
/// not confirm the next prompt (for example when closing multiple tabs).
pub(crate) fn take_key(ctx: &egui::Context, key: egui::Key) -> bool {
    ctx.input_mut(|i| {
        let mut fresh = false;
        i.events.retain(|event| {
            if let egui::Event::Key {
                key: pressed,
                pressed: true,
                repeat,
                modifiers,
                ..
            } = event
                && *pressed == key
                && modifiers.is_none()
            {
                fresh |= !*repeat;
                false
            } else {
                true
            }
        });
        fresh
    })
}

/// A default action only owns focus when no control in the active sheet does.
/// In particular a text field, drop-down or a user-selected Cancel wins.
pub(crate) fn activate(ui: &egui::Ui, response: &egui::Response, default: bool) -> bool {
    if !response.enabled() {
        return false;
    }
    let ctx = ui.ctx();
    if response.clicked_by(egui::PointerButton::Primary) {
        return true;
    }
    let (top, focused) = ctx.memory(|m| (m.top_modal_layer(), m.focused()));
    if top.is_some_and(|layer| layer != response.layer_id) || egui::Popup::is_any_open(ctx) {
        return false;
    }
    let in_sheet = top == Some(response.layer_id);
    let eligible = default
        && in_sheet
        && focused.is_none_or(|id| {
            ctx.read_response(id)
                .is_some_and(|r| r.layer_id != response.layer_id)
        });
    let button_focused = response.has_focus();
    let active = button_focused || eligible;
    if eligible && !ctx.input(|i| i.key_pressed(egui::Key::Escape) || i.key_pressed(egui::Key::Tab))
    {
        response.request_focus();
    }
    if active {
        ui.painter().rect_stroke(
            response.rect.expand(2.),
            6.,
            (1.5, ui.visuals().hyperlink_color),
            egui::StrokeKind::Outside,
        );
    }
    // egui also synthesizes clicks for Enter/Space, including repeats.
    // Keep accessibility activation while filtering those synthesized clicks.
    let key = ctx.input(|i| {
        [egui::Key::Enter, egui::Key::Space]
            .into_iter()
            .find(|k| i.key_pressed(*k))
    });
    if let Some(key) = key {
        return active
            && !ctx.input(|i| i.key_pressed(egui::Key::Escape))
            && (button_focused || key == egui::Key::Enter)
            && take_key(ctx, key);
    }
    response.clicked()
}

/// Inline confirmation cards replace a list without creating a modal layer.
/// Give the action focus once, leaving subsequent Tab navigation alone.
#[cfg(windows)]
pub(crate) fn inline_confirm(ui: &egui::Ui, r: &egui::Response) -> bool {
    let frame = ui.ctx().cumulative_frame_nr();
    let id = r.id.with("confirmation-visible");
    let opened = ui.data_mut(|d| {
        let last = d.get_temp::<u64>(id);
        if r.enabled() {
            d.insert_temp(id, frame);
        }
        last.is_none_or(|last| frame.saturating_sub(last) > 1)
    });
    if opened
        && r.enabled()
        && !egui::Popup::is_any_open(ui.ctx())
        && ui.memory(|m| m.top_modal_layer().is_none())
    {
        r.request_focus();
        return r.clicked_by(egui::PointerButton::Primary);
    }
    activate(ui, r, false)
}

/// Width of a dialog.
const WIDTH: f32 = 424.0;
/// Space around the title and message, and around the buttons.
const PADDING: i8 = 16;
/// Size of the title (Windows 11's Subtitle).
const TITLE_SIZE: f32 = 18.0;
/// Space between the title and the message.
const TITLE_GAP: f32 = 8.0;
/// Height of a button.
const BUTTON_HEIGHT: f32 = 28.0;
/// Space between buttons.
const BUTTON_GAP: f32 = 8.0;
/// Corner radius of the dialog.
const CORNER: u8 = crate::ui_style::fluent::WINDOW_RADIUS;
/// Size of the close button beside the title.
const CLOSE_SIZE: f32 = 32.0;

/// What a dialog button does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Role {
    /// The main answer, in the accent colour.
    Primary,
    /// Highlighted, but requires explicit navigation (e.g. executing pasted commands).
    Explicit,
    /// Any other answer.
    Secondary,
    /// An answer that throws work away: marked with a warning icon.
    Destructive,
}

/// More buttons than this are stacked, one per row.
const MAX_BUTTONS_IN_A_ROW: usize = 3;

/// Show the dialog `id`: `title`, then `body`, then `buttons` (label and
/// role) side by side, equally wide.  Returns the index of the button
/// chosen this frame.  With `escape`, the dialog has a close button beside
/// the title: it and Escape choose `escape` (which may be past the
/// buttons, for an answer that has no button of its own).
pub(crate) fn show(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    body: impl FnOnce(&mut egui::Ui),
    buttons: &[(&str, Role)],
    escape: Option<usize>,
) -> Option<usize> {
    show_wide(ctx, id, WIDTH, title, body, buttons, escape)
}

/// [`show`], `width` wide (long texts).  Up to three buttons sit side by
/// side; more are stacked, each the full width.
pub(crate) fn show_wide(
    ctx: &egui::Context,
    id: &str,
    width: f32,
    title: &str,
    body: impl FnOnce(&mut egui::Ui),
    buttons: &[(&str, Role)],
    escape: Option<usize>,
) -> Option<usize> {
    let default = buttons
        .iter()
        .position(|b| b.1 == Role::Primary)
        .or_else(|| {
            escape.filter(|&i| {
                buttons.iter().any(|b| b.1 == Role::Destructive)
                    && buttons.get(i).is_some_and(|b| b.1 == Role::Secondary)
            })
        });
    let mut dismissed = false;
    let visuals = ctx.style().visuals.clone();
    let frame = egui::Frame::new()
        .fill(visuals.window_fill)
        .stroke(visuals.window_stroke)
        .corner_radius(CORNER)
        .shadow(visuals.popup_shadow);
    let width = width.min((ctx.content_rect().width() - 20.).max(200.));
    let content_width = 2.0f32.mul_add(-f32::from(PADDING), width);
    let mut chosen = None;
    let modal = movable(ctx, egui::Id::new(id))
        .frame(frame)
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            egui::Frame::new()
                .inner_margin(egui::Margin::same(PADDING))
                .show(ui, |ui| {
                    ui.set_width(content_width);
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = BUTTON_GAP;
                        let close = if escape.is_some() {
                            CLOSE_SIZE + BUTTON_GAP
                        } else {
                            0.0
                        };
                        let title_width = content_width - close;
                        let heading = ui.allocate_ui(egui::vec2(title_width, 0.0), |ui| {
                            ui.set_width(title_width);
                            ui.add(egui::Label::new(title_text(ui, title)).wrap());
                        });
                        drag_title(ui, heading.response.rect.expand2(egui::vec2(3., 6.)));
                        if escape.is_some() {
                            let close = close_button(ui);
                            dismissed = activate(ui, &close, false);
                        }
                    });
                    ui.add_space(TITLE_GAP);
                    ui.spacing_mut().item_spacing.y = 8.0;
                    body(ui);
                });
            if buttons.is_empty() {
                return;
            }
            // The footer uses the original button palette, not the field outlines.
            ui.set_style(ctx.style());
            ui.spacing_mut().item_spacing.y = 0.;
            let top = ui.cursor().top();
            ui.painter()
                .hline(ui.max_rect().x_range(), top, visuals.window_stroke);
            ui.add_space(1.);
            let bottom = CornerRadius {
                nw: 0,
                ne: 0,
                sw: CORNER,
                se: CORNER,
            };
            egui::Frame::new()
                .fill(visuals.panel_fill)
                .corner_radius(bottom)
                .inner_margin(egui::Margin::symmetric(PADDING, 12))
                .show(ui, |ui| {
                    ui.set_width(content_width);
                    if buttons.len() > MAX_BUTTONS_IN_A_ROW
                        || content_width < buttons.len() as f32 * 94.
                    {
                        ui.spacing_mut().item_spacing.y = BUTTON_GAP;
                        for (index, &(label, role)) in buttons.iter().enumerate() {
                            let response = button(ui, label, role, content_width);
                            if activate(ui, &response, default == Some(index)) {
                                chosen = Some(index);
                            }
                        }
                        return;
                    }
                    let count = buttons.len() as f32;
                    let available = BUTTON_GAP.mul_add(-(count - 1.0), content_width) / count;
                    let width = if buttons.len() == 2
                        && buttons.iter().all(|(s, _)| s.chars().count() <= 12)
                    {
                        available.min(124.)
                    } else {
                        available
                    };
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = BUTTON_GAP;
                        ui.add_space((available - width) * count);
                        for (index, &(label, role)) in buttons.iter().enumerate() {
                            let response = button(ui, label, role, width);
                            if activate(ui, &response, default == Some(index)) {
                                chosen = Some(index);
                            }
                        }
                    });
                });
        });
    if escape.is_some()
        && modal.is_top_modal
        && !modal.any_popup_open
        && !egui::Popup::is_any_open(ctx)
        && take_key(ctx, egui::Key::Escape)
    {
        return escape;
    }
    chosen.or_else(|| escape.filter(|_| dismissed))
}

/// The close button beside the title: the icon font's Cancel cross, else ✕.
fn close_button(ui: &mut egui::Ui) -> egui::Response {
    let size = egui::vec2(CLOSE_SIZE, CLOSE_SIZE);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let response = response.on_hover_text(tr!("Close (Esc)", "Kapat (Esc)"));
    let visuals = ui.visuals();
    if response.hovered() {
        ui.painter()
            .rect_filled(rect, 4, visuals.widgets.hovered.weak_bg_fill);
    }
    let color = visuals.text_color();
    let painter = ui.painter();
    if !crate::icons::paint(
        painter,
        crate::icons::Icon::Cancel,
        rect.center(),
        12.0,
        color,
    ) {
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "\u{2715}",
            egui::FontId::proportional(14.0),
            color,
        );
    }
    response
}

/// The title: Windows 11's Subtitle, semibold (the bold font when the app's
/// fonts have it).
fn title_text(ui: &egui::Ui, title: &str) -> egui::RichText {
    let text = egui::RichText::new(title).size(TITLE_SIZE).strong();
    if crate::ui_style::has_bold_family(ui) {
        text.family(crate::ui_style::bold_family())
    } else {
        text
    }
}

/// A dialog button `width` wide: the primary one filled with the accent
/// colour (dark text on the dark theme's light accent), a destructive one
/// with a warning icon in the error colour, the others plain.
fn button(ui: &mut egui::Ui, label: &str, role: Role, width: f32) -> egui::Response {
    let visuals = ui.visuals();
    let button = match role {
        Role::Primary | Role::Explicit => {
            let ink = if visuals.dark_mode {
                Color32::BLACK
            } else {
                Color32::WHITE
            };
            egui::Button::new(egui::RichText::new(label).color(ink))
                .fill(crate::ui_style::accent_fill(visuals))
        }
        Role::Secondary => egui::Button::new(label),
        Role::Destructive => egui::Button::new(warning_label(ui, label)),
    };
    ui.add_sized([width, BUTTON_HEIGHT], button.corner_radius(4))
}

/// `label` after a warning icon in the error colour: the icon font's
/// Warning glyph, else the ⚠ character.
fn warning_label(ui: &egui::Ui, label: &str) -> egui::text::LayoutJob {
    let visuals = ui.visuals();
    let body = egui::TextStyle::Button.resolve(ui.style());
    let icon_font = egui::FontId::new(body.size, crate::ui_style::icon_family());
    let has_icon = ui.fonts(|fonts| fonts.definitions().families.contains_key(&icon_font.family));
    let (icon, font) = if has_icon {
        (WARNING_GLYPH, icon_font)
    } else {
        ('\u{26A0}', body.clone())
    };
    let mut job = egui::text::LayoutJob::default();
    job.append(
        &icon.to_string(),
        0.0,
        egui::TextFormat::simple(font, visuals.error_fg_color),
    );
    job.append(
        label,
        8.0,
        egui::TextFormat::simple(body, visuals.text_color()),
    );
    job
}

/// Segoe Fluent Icons / MDL2 Assets "Warning".
const WARNING_GLYPH: char = '\u{E7BA}';

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_harness::{Harness, SCREEN, find_text};
    fn press(key: egui::Key, modifiers: egui::Modifiers, repeat: bool) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            modifiers,
            repeat,
        }
    }
    #[test]
    fn keyboard_default_focus_cancel_and_repeat() {
        use egui::{Key, Modifiers as M};
        let ctx = Harness::new().ctx;
        let frame = |events, modifiers| {
            let mut choice = None;
            let _ = ctx.run(
                egui::RawInput {
                    events,
                    modifiers,
                    screen_rect: Some(SCREEN),
                    ..Default::default()
                },
                |ctx| {
                    choice = show(
                        ctx,
                        "confirm",
                        "Confirm",
                        |ui| {
                            ui.label("Test");
                        },
                        &[("Save", Role::Primary), ("Cancel", Role::Secondary)],
                        Some(1),
                    );
                },
            );
            choice
        };
        let idle = || frame(vec![], M::NONE);
        idle();
        idle();
        let send = |key, mods, repeat| {
            frame(
                vec![
                    press(key, mods, repeat),
                    egui::Event::Key {
                        key,
                        physical_key: None,
                        pressed: false,
                        repeat: false,
                        modifiers: mods,
                    },
                ],
                mods,
            )
        };
        assert_eq!(
            frame(vec![press(Key::Enter, M::NONE, false)], M::NONE),
            Some(0)
        );
        assert_eq!(send(Key::Enter, M::NONE, true), None);
        assert_eq!(send(Key::Enter, M::CTRL, false), None);
        assert_eq!(send(Key::Enter, M::NONE, false), Some(0));
        send(Key::Tab, M::NONE, false);
        idle();
        assert_eq!(send(Key::Enter, M::NONE, false), Some(1));
        send(Key::Tab, M::SHIFT, false);
        idle();
        assert_eq!(send(Key::Space, M::NONE, false), Some(0));
        assert_eq!(send(Key::Escape, M::NONE, false), Some(1));
    }
    #[test]
    fn keyboard_does_not_accept_background_or_multiline() {
        use egui::{Key, Modifiers as M};
        let ctx = Harness::new().ctx;
        let mut text = String::new();
        for n in 0..4 {
            let events = if n == 3 {
                vec![press(Key::Enter, M::NONE, false)]
            } else {
                vec![]
            };
            let _ = ctx.run(
                egui::RawInput {
                    events,
                    screen_rect: Some(SCREEN),
                    ..Default::default()
                },
                |ctx| {
                    assert_eq!(
                        show(
                            ctx,
                            "bottom",
                            "Bottom",
                            |_| {},
                            &[("Remove", Role::Destructive)],
                            Some(1)
                        ),
                        None
                    );
                    let top = show(
                        ctx,
                        "top",
                        "Top",
                        |ui| {
                            let edit = ui.text_edit_multiline(&mut text);
                            if n < 3 {
                                edit.request_focus();
                            }
                        },
                        &[("Save", Role::Primary)],
                        Some(1),
                    );
                    assert_eq!(top, None);
                },
            );
        }
        assert_eq!(text, "\n");
    }
    #[test]
    fn keyboard_explicit_commands_and_disabled_buttons_do_not_run_by_default() {
        use egui::{Key, Modifiers as M};
        let ctx = Harness::new().ctx;
        for n in 0..4 {
            let events = if n == 3 {
                vec![press(Key::Enter, M::NONE, false)]
            } else {
                vec![]
            };
            let _ = ctx.run(
                egui::RawInput {
                    events,
                    screen_rect: Some(SCREEN),
                    ..Default::default()
                },
                |ctx| {
                    let action = show(
                        ctx,
                        "preview",
                        "Preview",
                        |ui| {
                            let disabled = ui.add_enabled(false, egui::Button::new("Unavailable"));
                            assert!(!activate(ui, &disabled, true));
                        },
                        &[("Run", Role::Explicit), ("Cancel", Role::Secondary)],
                        Some(1),
                    );
                    assert_eq!(action, None);
                },
            );
        }
    }

    #[test]
    fn drag_header_keeps_the_dialog_in_the_viewport() {
        let harness = Harness::new();
        let ctx = &harness.ctx;
        let frame = |events| {
            ctx.run(
                egui::RawInput {
                    events,
                    screen_rect: Some(SCREEN),
                    ..Default::default()
                },
                |ctx| {
                    show(
                        ctx,
                        "drag_demo",
                        "Move me",
                        |ui| {
                            ui.label("Body");
                        },
                        &[("OK", Role::Primary)],
                        Some(0),
                    );
                },
            )
        };
        let _ = frame(vec![]);
        let _ = frame(vec![]);
        let before = find_text(&frame(vec![]), "Move me").unwrap_or(egui::Rect::NOTHING);
        assert!(before.is_positive());
        let pos = before.center();
        let pointer = |pos, pressed| egui::Event::PointerButton {
            pos,
            pressed,
            button: egui::PointerButton::Primary,
            modifiers: egui::Modifiers::NONE,
        };
        let move_by = egui::vec2(88., 41.);
        let _ = frame(vec![egui::Event::PointerMoved(pos)]);
        let _ = frame(vec![pointer(pos, true)]);
        let _ = frame(vec![egui::Event::PointerMoved(pos + move_by)]);
        let after = find_text(&frame(vec![]), "Move me").unwrap_or(egui::Rect::NOTHING);
        assert!(
            (after.center() - pos - move_by).length() < 2.,
            "{before:?} -> {after:?}"
        );
        let far = pos + egui::vec2(1200., 900.);
        let _ = frame(vec![egui::Event::PointerMoved(far)]);
        let _ = frame(vec![pointer(far, false)]);
        let _ = frame(vec![]);
        assert!(
            ctx.memory(|m| m.area_rect(egui::Id::new("drag_demo")))
                .is_some_and(|r| SCREEN.expand(1.).contains_rect(r))
        );
    }
}
