//! Shared Windows surfaces and interaction states. Document content and
//! user-selected alternate themes keep their own foreground and background.
use eframe::egui::{self, Color32, Stroke, Ui, vec2};

pub(crate) const CANVAS: Color32 = Color32::from_rgb(246, 248, 251);
pub(crate) const INK: Color32 = Color32::from_rgb(30, 43, 60);
pub(crate) const MUTED: Color32 = Color32::from_rgb(82, 99, 120);
pub(crate) const EDGE: Color32 = Color32::from_rgb(221, 228, 236);
pub(crate) const BORDER: Color32 = Color32::from_rgb(202, 213, 226);
pub(crate) const BLUE: Color32 = Color32::from_rgb(12, 96, 181);
pub(crate) const DANGER: Color32 = Color32::from_rgb(177, 42, 53);
pub(crate) const HOVER: Color32 = Color32::from_rgb(237, 244, 253);
pub(crate) const SELECTED: Color32 = Color32::from_rgb(222, 237, 255);
pub(crate) const CONTROL_RADIUS: u8 = 5;
pub(crate) const WINDOW_RADIUS: u8 = 10;
pub(crate) const SHADOW: egui::epaint::Shadow = egui::epaint::Shadow {
    offset: [0, 5],
    blur: 20,
    spread: 0,
    color: Color32::from_black_alpha(32),
};

pub(super) fn controls(v: &mut egui::Visuals) {
    v.window_corner_radius = WINDOW_RADIUS.into();
    v.menu_corner_radius = 8.into();
    v.window_shadow = SHADOW;
    v.popup_shadow = egui::epaint::Shadow {
        offset: [0, 3],
        blur: 14,
        ..SHADOW
    };
    let w = &mut v.widgets;
    w.noninteractive.fg_stroke.color = INK;
    w.noninteractive.bg_fill = CANVAS;
    w.noninteractive.weak_bg_fill = CANVAS;
    w.noninteractive.bg_stroke = Stroke::new(1., EDGE);
    for (state, fill, line, ink) in [
        (&mut w.inactive, Color32::WHITE, BORDER, INK),
        (
            &mut w.hovered,
            HOVER,
            Color32::from_rgb(148, 181, 220),
            BLUE,
        ),
        (&mut w.active, SELECTED, BLUE, INK),
        (&mut w.open, SELECTED, Color32::from_rgb(145, 180, 220), INK),
    ] {
        state.bg_fill = if fill == Color32::WHITE { BORDER } else { fill };
        state.weak_bg_fill = fill;
        state.bg_stroke = Stroke::new(1., line);
        state.fg_stroke = Stroke::new(1.3, ink);
        state.corner_radius = CONTROL_RADIUS.into();
        state.expansion = 0.;
    }
}

pub(crate) fn primary(ui: &mut Ui, text: &str, enabled: bool, danger: bool) -> bool {
    primary_response(ui, text, enabled, danger).clicked()
}
pub(crate) fn default_primary(ui: &mut Ui, text: &str, enabled: bool, danger: bool) -> bool {
    let response = primary_response(ui, text, enabled, danger);
    crate::dialog::activate(ui, &response, true)
}
#[cfg(windows)]
pub(crate) fn inline_remove(ui: &mut Ui, text: &str, enabled: bool) -> bool {
    let response = primary_response(ui, text, enabled, true);
    crate::dialog::inline_confirm(ui, &response)
}
fn primary_response(ui: &mut Ui, text: &str, enabled: bool, danger: bool) -> egui::Response {
    let color = if danger { DANGER } else { BLUE };
    ui.scope(|ui| {
        let w = &mut ui.visuals_mut().widgets;
        w.inactive.weak_bg_fill = color;
        w.hovered.weak_bg_fill = color.lerp_to_gamma(Color32::WHITE, 0.08);
        w.active.weak_bg_fill = color.lerp_to_gamma(Color32::BLACK, 0.12);
        ui.add_enabled(
            enabled,
            egui::Button::new(egui::RichText::new(text).strong().color(Color32::WHITE))
                .min_size(vec2(
                    66.,
                    ui.spacing().interact_size.y.max(super::controls::COMPACT),
                ))
                .stroke(Stroke::NONE)
                .corner_radius(CONTROL_RADIUS),
        )
    })
    .inner
}

pub(crate) fn row_fill(v: &egui::Visuals, selected: bool, hovered: bool, odd: bool) -> Color32 {
    if selected {
        v.extreme_bg_color
            .lerp_to_gamma(v.hyperlink_color, if v.dark_mode { 0.23 } else { 0.12 })
    } else if hovered {
        v.extreme_bg_color.lerp_to_gamma(v.hyperlink_color, 0.06)
    } else if odd {
        v.faint_bg_color
    } else {
        v.extreme_bg_color
    }
}

/// Compact first-run and empty-filter state for the side navigation.
pub(crate) fn empty_state(
    ui: &mut Ui,
    icon: crate::menu::Symbol,
    message: &str,
    action: Option<&str>,
) -> bool {
    ui.vertical_centered(|ui| {
        ui.add_space(16.);
        if ui.available_height() > 106. {
            let (r, _) = ui.allocate_exact_size(vec2(38., 38.), egui::Sense::hover());
            let ink = ui.visuals().hyperlink_color;
            ui.painter().rect_filled(r, 10., ink.gamma_multiply(0.10));
            icon.draw(ui.painter(), r.center(), ink);
            ui.add_space(6.);
        }
        ui.weak(message);
        ui.add_space(7.);
        action.is_some_and(|title| primary(ui, title, true, false))
    })
    .inner
}
