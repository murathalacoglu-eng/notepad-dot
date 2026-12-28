//! Shared form controls. Sizes are logical points, including on high DPI screens.
use egui::{Atom, AtomLayout, Color32, Id, Rect, Response, Stroke, Ui, Widget, vec2};

pub(crate) const COMPACT: f32 = 24.;
pub(crate) const FORM: f32 = 28.;

pub(crate) struct Choice(egui::ComboBox);

impl Choice {
    pub(crate) fn from_id_salt(id: impl std::hash::Hash) -> Self {
        Self(egui::ComboBox::from_id_salt(id))
    }
    pub(crate) fn width(self, width: f32) -> Self {
        Self(self.0.width(width))
    }
    pub(crate) fn selected_text(self, text: impl Into<egui::WidgetText>) -> Self {
        Self(self.0.selected_text(text))
    }
    pub(crate) fn truncate(self) -> Self {
        Self(self.0.truncate())
    }
    pub(crate) fn show_ui<R>(
        self,
        ui: &mut Ui,
        contents: impl FnOnce(&mut Ui) -> R,
    ) -> egui::InnerResponse<Option<R>> {
        let screen = ui.ctx().content_rect();
        let y = ui.next_widget_position().y;
        let room = (y - screen.top()).max(screen.bottom() - y - ui.spacing().interact_size.y);
        self.0
            .height((room - 32.).clamp(64., 12. * FORM))
            .popup_style(egui::style::StyleModifier::new(|s| {
                crate::menu::popup_style(s);
                s.spacing.interact_size.y = FORM;
            }))
            .show_ui(ui, |ui| {
                let limit = (screen.width() - 48.).max(64.);
                ui.set_min_width(limit.min(208.));
                ui.set_max_width(ui.available_width().max(limit.min(320.)));
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                contents(ui)
            })
    }
}

pub(crate) trait Controls {
    fn check<'a>(&mut self, value: &'a mut bool, label: impl egui::IntoAtoms<'a>) -> Response;
}

impl Controls for Ui {
    fn check<'a>(&mut self, value: &'a mut bool, label: impl egui::IntoAtoms<'a>) -> Response {
        self.add(Check::new(value, label))
    }
}

pub(crate) struct Check<'a> {
    value: &'a mut bool,
    label: egui::Atoms<'a>,
    mixed: bool,
}

impl<'a> Check<'a> {
    pub(crate) fn new(value: &'a mut bool, label: impl egui::IntoAtoms<'a>) -> Self {
        Self {
            value,
            label: label.into_atoms(),
            mixed: false,
        }
    }
    pub(crate) fn without_text(value: &'a mut bool) -> Self {
        Self::new(value, ())
    }
    pub(crate) const fn indeterminate(mut self, mixed: bool) -> Self {
        self.mixed = mixed;
        self
    }
}

impl Widget for Check<'_> {
    fn ui(mut self, ui: &mut Ui) -> Response {
        let id = Id::new("check-square");
        let side = ui.spacing().icon_width.min(16.);
        let height = ui.spacing().interact_size.y.max(side);
        self.label.push_left(Atom::custom(id, vec2(side, height)));
        let label = self.label.text().unwrap_or_default().into_owned();
        let mut layout = AtomLayout::new(self.label)
            .sense(egui::Sense::click())
            .allocate(ui);
        if layout.response.clicked() {
            *self.value = !*self.value;
            layout.response.mark_changed();
        }
        layout.response.widget_info(|| {
            if self.mixed {
                egui::WidgetInfo::labeled(egui::WidgetType::Checkbox, ui.is_enabled(), &label)
            } else {
                egui::WidgetInfo::selected(
                    egui::WidgetType::Checkbox,
                    ui.is_enabled(),
                    *self.value,
                    &label,
                )
            }
        });
        if !ui.is_rect_visible(layout.response.rect) {
            return layout.response;
        }
        layout.fallback_text_color = ui.style().interact(&layout.response).text_color();
        let result = layout.paint(ui);
        if let Some(slot) = result.rect(id) {
            paint_check(
                ui,
                &result.response,
                slot.center(),
                side,
                *self.value,
                self.mixed,
            );
        }
        result.response
    }
}

pub(crate) fn paint_check(
    ui: &Ui,
    response: &Response,
    c: egui::Pos2,
    side: f32,
    checked: bool,
    mixed: bool,
) {
    let rect = Rect::from_center_size(c, egui::Vec2::splat(side));
    let active = checked || mixed;
    let hot = response.hovered() || response.has_focus();
    let v = ui.visuals();
    let accent = if v.dark_mode {
        Color32::from_rgb(35, 112, 195)
    } else {
        super::fluent::BLUE
    };
    let edge = if hot {
        v.hyperlink_color
    } else {
        v.weak_text_color()
    };
    let fill = if active {
        accent
    } else if hot {
        v.widgets.hovered.weak_bg_fill
    } else {
        v.extreme_bg_color
    };
    let painter = ui.painter();
    painter.rect(
        rect,
        4,
        fill,
        Stroke::new(1., if active && !v.dark_mode { accent } else { edge }),
        egui::StrokeKind::Inside,
    );
    if response.has_focus() {
        painter.rect_stroke(
            rect.expand(2.),
            5,
            Stroke::new(1., v.hyperlink_color),
            egui::StrokeKind::Inside,
        );
    }
    let tick = Stroke::new(1.9, Color32::WHITE);
    if mixed {
        painter.line_segment([c - vec2(4., 0.), c + vec2(4., 0.)], tick);
    } else if active {
        painter.add(egui::Shape::line(
            vec![c + vec2(-4.5, 0.), c + vec2(-1., 3.5), c + vec2(4.5, -3.5)],
            tick,
        ));
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_list_over_a_narrow_field_can_reach_last_option() {
        for theme in [egui::Theme::Light, egui::Theme::Dark] {
            let ctx = egui::Context::default();
            ctx.set_theme(theme);
            let screen = Rect::from_min_size(egui::Pos2::ZERO, vec2(480., 320.));
            let mut visible = false;
            for step in 0..6 {
                let input = egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(f64::from(step)),
                    ..Default::default()
                };
                let _ = ctx.run(input, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        ui.add_space(235.);
                        let r = Choice::from_id_salt("long")
                            .width(66.)
                            .selected_text("a")
                            .show_ui(ui, |ui| {
                                assert!(!ui.spacing().scroll.floating);
                                assert!(ui.min_rect().width() >= 208.);
                                for i in 0..60 {
                                    let item = ui.selectable_label(false, i.to_string());
                                    if i == 59 {
                                        item.scroll_to_me(Some(egui::Align::Max));
                                        visible = ui.clip_rect().contains(item.rect.center())
                                            && screen.contains(item.rect.center());
                                    }
                                }
                            });
                        if step == 0 {
                            egui::Popup::open_id(ctx, r.response.id.with("popup"));
                        }
                    });
                });
            }
            assert!(visible);
        }
    }

    #[test]
    fn check_label_toggles_but_disabled_control_does_not() {
        let ctx = egui::Context::default();
        let mut value = false;
        let mut point = egui::Pos2::ZERO;
        for enabled in [true, false] {
            for down in [None, Some(true), Some(false)] {
                let mut input = egui::RawInput::default();
                if let Some(pressed) = down {
                    input.events.push(egui::Event::PointerMoved(point));
                    input.events.push(egui::Event::PointerButton {
                        pos: point,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    });
                }
                let _ = ctx.run(input, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let response =
                            ui.add_enabled(enabled, Check::new(&mut value, "Test option"));
                        point = response.rect.right_center() - vec2(5., 0.);
                    });
                });
            }
            assert!(value);
        }
    }
}
