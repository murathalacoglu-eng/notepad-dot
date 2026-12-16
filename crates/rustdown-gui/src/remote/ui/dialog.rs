//! Shared visual language for the remote account and transfer dialogs.
use super::{Account, Protocol};
use eframe::egui::{
    self, Align, Button, Color32, Frame, Label, Layout, Margin, Rect, RichText, Sense, Stroke,
    StrokeKind, TextEdit, Ui, vec2,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mark {
    Server,
    Key,
    Transfer,
    Remove,
    Alert,
    File,
}

const fn shade(dark: bool, light: [u8; 3], night: [u8; 3]) -> Color32 {
    let [r, g, b] = if dark { night } else { light };
    Color32::from_rgb(r, g, b)
}
const fn edge(dark: bool) -> Color32 {
    shade(dark, [212, 222, 233], [66, 76, 91])
}
pub(super) const fn ink(dark: bool, mark: Mark) -> Color32 {
    match mark {
        Mark::Key => shade(dark, [8, 119, 102], [92, 219, 186]),
        Mark::Transfer => shade(dark, [102, 77, 185], [187, 168, 255]),
        Mark::Alert | Mark::Remove => shade(dark, [175, 41, 52], [255, 146, 147]),
        _ => shade(dark, [0, 99, 184], [122, 193, 255]),
    }
}

// Draw at display scale without relying on optional symbol or emoji fonts.
fn tile(ui: &mut Ui, mark: Mark, size: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    let painter = ui.painter();
    let color = ink(ui.visuals().dark_mode, mark);
    painter.rect_filled(rect, 10.0, color.gamma_multiply(0.12));
    let at = |x, y| rect.center() + vec2(x, y) * (size / 44.);
    let pen = Stroke::new(1.65, color);
    let line = |x, y, u, v| painter.line_segment([at(x, y), at(u, v)], pen);
    match mark {
        Mark::Server => {
            for y in [-5., 5.] {
                painter.rect_stroke(
                    Rect::from_center_size(at(0., y), vec2(20., 7.) * (size / 44.)),
                    2.0,
                    pen,
                    StrokeKind::Middle,
                );
                painter.circle_filled(at(-6., y), 1.15, color);
                line(2., y, 6., y);
            }
        }
        Mark::Transfer => {
            line(-9., -5., 9., -5.);
            line(5., -9., 9., -5.);
            line(5., -1., 9., -5.);
            line(-9., 5., 9., 5.);
            line(-5., 1., -9., 5.);
            line(-5., 9., -9., 5.);
        }
        Mark::Key => {
            painter.rect_stroke(
                Rect::from_two_pos(at(-8., -2.), at(8., 10.)),
                3.,
                pen,
                StrokeKind::Middle,
            );
            painter.rect_stroke(
                Rect::from_two_pos(at(-5., -10.), at(5., -2.)),
                4.,
                pen,
                StrokeKind::Middle,
            );
            line(0., 3., 0., 6.);
        }
        Mark::Alert => {
            painter.circle_stroke(at(0., 0.), 10., pen);
            line(0., -5., 0., 1.);
            painter.circle_filled(at(0., 5.), 1.3, color);
        }
        Mark::Remove => {
            line(-9., -6., 9., -6.);
            line(-3., -9., 3., -9.);
            line(-7., -6., -6., 9.);
            line(-6., 9., 6., 9.);
            line(6., 9., 7., -6.);
            for x in [-2., 2.] {
                line(x, -1., x, 5.);
            }
        }
        Mark::File => {
            painter.rect_stroke(
                Rect::from_two_pos(at(-8., -10.), at(8., 10.)),
                2.,
                pen,
                StrokeKind::Middle,
            );
            for y in [-4., 0., 4.] {
                line(-4., y, 3., y);
            }
        }
    }
}

/// Keep the close button and title outside the scroll area on short displays.
/// A backdrop click must never silently discard a partially entered account.
pub(super) fn sheet(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    mark: Mark,
    width: f32,
    body: impl FnOnce(&mut Ui),
) -> bool {
    let dark = ctx.style().visuals.dark_mode;
    let surface = shade(dark, [246, 248, 252], [30, 35, 44]);
    let frame = Frame::new()
        .fill(surface)
        .stroke(Stroke::new(1., edge(dark)))
        .inner_margin(Margin::symmetric(20, 18))
        .corner_radius(16.)
        .shadow(egui::epaint::Shadow {
            offset: [0, 10],
            blur: 36,
            spread: 0,
            color: Color32::from_black_alpha(56),
        });
    let result = crate::dialog::movable(ctx, egui::Id::new(id))
        .frame(frame)
        .backdrop_color(Color32::from_rgba_unmultiplied(
            9,
            18,
            34,
            if dark { 145 } else { 85 },
        ))
        .show(ctx, |ui| {
            ui.set_width(width.min((ctx.content_rect().width() - 70.).max(180.)));
            // Override the area's remembered height so opening a shorter page
            // first does not permanently clip the account editor to that page.
            ui.set_max_height((ctx.content_rect().height() - 64.).max(114.));
            let spacing = ui.spacing_mut();
            spacing.item_spacing = vec2(10., 9.);
            spacing.interact_size.y = 32.;
            spacing.button_padding = vec2(12., 6.);
            spacing.combo_height = 218.;
            let v = ui.visuals_mut();
            v.extreme_bg_color = shade(dark, [255, 255, 255], [24, 29, 37]);
            let w = &mut v.widgets;
            for state in [&mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
                state.corner_radius = 6.into();
                state.expansion = 0.;
            }
            w.inactive.bg_stroke = Stroke::new(1., edge(dark));
            w.inactive.bg_fill = shade(dark, [240, 244, 250], [59, 68, 82]);
            w.inactive.weak_bg_fill = shade(dark, [255, 255, 255], [48, 55, 68]);
            w.hovered.weak_bg_fill = shade(dark, [229, 240, 254], [58, 75, 94]);
            w.hovered.bg_stroke = Stroke::new(1., ink(dark, Mark::Server));
            let mut close = false;
            let mut title_right = ui.max_rect().right() - 44.;
            let header = ui.horizontal(|ui| {
                tile(ui, mark, 44.);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let button = ui
                        .add(
                            Button::new(RichText::new("×").size(21.))
                                .frame(false)
                                .min_size(vec2(30., 30.)),
                        )
                        .on_hover_text(tr!("Close", "Kapat"));
                    title_right = button.rect.left() - 5.;
                    close = button.clicked();
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.;
                        ui.label(
                            RichText::new(if id.starts_with("ssh_") {
                                "SSH"
                            } else {
                                "FTP / SFTP / SSH"
                            })
                            .size(11.)
                            .strong()
                            .color(ink(dark, mark)),
                        );
                        ui.label(emphasis(ui, title, 20.));
                    });
                });
            });
            let mut title_bar = header.response.rect.expand2(vec2(10., 6.));
            title_bar.max.x = title_right;
            crate::dialog::drag_title(ui, title_bar);
            ui.add_space(4.);
            let available = (ctx.content_rect().height() - 130.).max(60.);
            egui::ScrollArea::vertical()
                .id_salt(id)
                .max_height(available)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.add_space(1.);
                    body(ui);
                    ui.add_space(2.);
                });
            close
        });
    result.inner
        || (result.is_top_modal
            && !result.any_popup_open
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)))
}

pub(super) fn card(ui: &mut Ui, body: impl FnOnce(&mut Ui)) {
    let dark = ui.visuals().dark_mode;
    Frame::new()
        .fill(shade(dark, [255, 255, 255], [39, 45, 56]))
        .inner_margin(13)
        .stroke(Stroke::new(1., edge(dark)))
        .corner_radius(10.)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            body(ui);
        });
}

fn emphasis(ui: &Ui, text: &str, size: f32) -> RichText {
    let label = RichText::new(text).size(size).strong();
    if crate::ui_style::has_bold_family(ui) {
        label.family(crate::ui_style::bold_family())
    } else {
        label
    }
}
pub(super) fn caption(ui: &mut Ui, label: &str) {
    ui.label(emphasis(ui, label, 13.));
}
pub(super) fn switch(ui: &mut Ui, value: &mut bool, label: &str) -> bool {
    let text = ui.visuals().text_color();
    let galley = ui.painter().layout(
        label.to_owned(),
        egui::TextStyle::Body.resolve(ui.style()),
        text,
        (ui.available_width() - 46.).max(60.),
    );
    let size = vec2(galley.size().x + 46., galley.size().y.max(28.));
    let (rect, mut response) = ui.allocate_exact_size(size, Sense::click());
    if response.clicked() {
        *value = !*value;
        response.mark_changed();
    }
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), *value, label)
    });
    let dark = ui.visuals().dark_mode;
    let on = ui.ctx().animate_bool(response.id, *value);
    let color = shade(dark, [158, 170, 186], [87, 100, 118])
        .lerp_to_gamma(Color32::from_rgb(0, 110, 195), on);
    let track = Rect::from_center_size(rect.left_center() + vec2(18., 0.), vec2(36., 20.));
    let painter = ui.painter();
    painter.rect_filled(track, 10., color);
    painter.circle_filled(
        track.left_center() + vec2(16.0f32.mul_add(on, 10.), 0.),
        7.,
        Color32::WHITE,
    );
    if response.hovered() || response.has_focus() {
        painter.rect_stroke(
            track.expand(2.),
            12.,
            Stroke::new(1., ink(dark, Mark::Server)),
            StrokeKind::Outside,
        );
    }
    painter.galley(
        rect.left_center() + vec2(46., -galley.size().y / 2.),
        galley,
        text,
    );
    response.changed()
}
pub(super) fn input(ui: &mut Ui, value: &mut String, secret: bool, hint: &str) {
    ui.add(
        TextEdit::singleline(value)
            .password(secret)
            .margin(Margin::symmetric(9, 7))
            .desired_width(f32::INFINITY)
            .hint_text(hint),
    );
}
pub(super) fn field(ui: &mut Ui, label: &str, value: &mut String, secret: bool, hint: &str) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 4.;
        caption(ui, label);
        input(ui, value, secret, hint);
    });
}
pub(super) fn actions(ui: &mut Ui, body: impl FnOnce(&mut Ui)) {
    ui.add_space(2.);
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), 34.),
        Layout::right_to_left(Align::Center).with_main_wrap(true),
        body,
    );
}
pub(super) fn primary(ui: &mut Ui, label: &str, enabled: bool, destructive: bool) -> bool {
    let color = if destructive {
        Color32::from_rgb(183, 43, 55)
    } else {
        Color32::from_rgb(0, 99, 184)
    };
    ui.scope(|ui| {
        let widgets = &mut ui.visuals_mut().widgets;
        widgets.inactive.weak_bg_fill = color;
        widgets.hovered.weak_bg_fill = color.lerp_to_gamma(Color32::WHITE, 0.10);
        widgets.active.weak_bg_fill = color.lerp_to_gamma(Color32::BLACK, 0.10);
        ui.add_enabled(
            enabled,
            Button::new(RichText::new(label).color(Color32::WHITE).strong())
                .min_size(vec2(72., 34.))
                .stroke(Stroke::NONE),
        )
        .clicked()
    })
    .inner
}

pub(super) fn badge(ui: &mut Ui, text: &str, mark: Mark) {
    let color = ink(ui.visuals().dark_mode, mark);
    Frame::new()
        .inner_margin(Margin::symmetric(7, 3))
        .corner_radius(5.)
        .fill(color.gamma_multiply(0.11))
        .show(ui, |ui| {
            ui.label(RichText::new(text).color(color).size(12.).strong());
        });
}
pub(super) fn identity(ui: &mut Ui, a: &Account) {
    ui.vertical(|ui| {
        ui.spacing_mut().interact_size.y = 20.;
        ui.spacing_mut().item_spacing.y = 3.;
        ui.horizontal_wrapped(|ui| {
            badge(
                ui,
                a.protocol.label(),
                match a.protocol {
                    Protocol::Sftp | Protocol::Ssh => Mark::Key,
                    Protocol::Ftps => Mark::Transfer,
                    Protocol::Ftp => Mark::Server,
                },
            );
            if a.readonly {
                badge(ui, tr!("Read only", "Salt okunur"), Mark::File);
            }
        });
        ui.add(Label::new(emphasis(ui, &a.name, 16.)).truncate())
            .on_hover_text(&a.name);
        let host = format!("{}:{}", a.host, a.port);
        ui.add(Label::new(RichText::new(&host).weak()).truncate())
            .on_hover_text(host);
    });
}
pub(super) fn detail(ui: &mut Ui, text: &str) {
    ui.add(Label::new(RichText::new(text).monospace()).wrap());
}
pub(super) fn diff(ui: &mut Ui, old: Option<&str>, new: Option<&str>) {
    for (value, symbol, kind) in [(old, "−", Mark::Remove), (new, "+", Mark::Key)] {
        if let Some(line) = value {
            let color = ink(ui.visuals().dark_mode, kind);
            Frame::new()
                .inner_margin(Margin::symmetric(9, 4))
                .fill(color.gamma_multiply(0.09))
                .corner_radius(4.)
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.add(
                        Label::new(
                            RichText::new(format!(
                                "{symbol} {}",
                                line.chars().take(160).collect::<String>()
                            ))
                            .monospace()
                            .color(color),
                        )
                        .truncate(),
                    );
                });
        }
    }
}

pub(super) fn illustration(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(178., 62.), Sense::hover());
    let painter = ui.painter();
    let center = rect.center();
    let dark = ui.visuals().dark_mode;
    for x in [-40., 40.] {
        for step in -2_i16..=2 {
            painter.circle_filled(
                center + vec2(7.0f32.mul_add(f32::from(step), x), 0.),
                1.8,
                ink(dark, Mark::Server).gamma_multiply(0.45),
            );
        }
    }
    for (x, mark) in [(-72., Mark::Server), (0., Mark::Key), (72., Mark::Transfer)] {
        let size = if mark == Mark::Key { 46. } else { 34. };
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(Rect::from_center_size(
                    center + vec2(x, 0.),
                    vec2(size, size),
                ))
                .layout(Layout::top_down(Align::Min)),
            |ui| tile(ui, mark, size),
        );
    }
}
