//! The caption is laid out before the remote canvas so `ActiveX` cannot cover it.
use super::{Kind, Profile, egui, viewer};
use crate::title_bar::{CaptionButton, caption_button};

pub(super) const CAPTION_HEIGHT: f32 = 34.;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    Window,
    Cover,
    Tab,
}

#[derive(Default, PartialEq, Eq, Clone, Copy)]
pub(super) enum Action {
    #[default]
    Stay,
    Close,
    Dock,
    Toggle,
    Edit,
}

pub(super) fn show(
    ctx: &egui::Context,
    profile: &Profile,
    vnc: Option<&mut viewer::Viewer>,
    stretch: &mut bool,
    mode: Mode,
) -> Action {
    let mut action = Action::Stay;
    egui::TopBottomPanel::top(egui::Id::new(("desktop-strip", ctx.viewport_id())))
        .exact_height(CAPTION_HEIGHT)
        .frame(egui::Frame::NONE)
        .show_separator_line(false)
        .show(ctx, |ui| {
            let bar = ui.max_rect();
            let focused = ctx.input(|i| i.focused);
            let fill = crate::ui_style::title_bar_background(ui.visuals(), focused);
            ui.painter().rect_filled(bar, 0., fill);
            ui.painter().hline(
                bar.x_range(),
                bar.bottom() - 0.5,
                ui.visuals().widgets.noninteractive.bg_stroke,
            );
            let mut tools = bar;
            tools.max.x = CaptionButton::Minimize.rect(bar).left();
            tools.min.x += 10.;
            let mut row = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(tools)
                    .layout(egui::Layout::right_to_left(egui::Align::Center)),
            );
            row.spacing_mut().item_spacing.x = 4.;
            row.separator();
            if mode != Mode::Tab && row.small_button(tr!("Move to tab", "Sekmeye al")).clicked() {
                action = Action::Dock;
            }
            if profile.kind == Kind::Rdp
                && row
                    .selectable_label(*stretch, tr!("Stretch", "Yay"))
                    .clicked()
            {
                *stretch = !*stretch;
            }
            if let Some(v) = vnc {
                if row.available_width() > 230.
                    && super::sessions::action(
                        &mut row,
                        crate::menu::Symbol::Edit,
                        tr!("Edit or save connection", "Bağlantıyı düzenle veya kaydet"),
                        true,
                    )
                    .clicked()
                {
                    action = Action::Edit;
                }
                let width = (row.available_width() - 95.).min(780.);
                if width >= 235. {
                    row.allocate_ui_with_layout(
                        egui::vec2(width, 28.),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            v.controls(ui, width);
                        },
                    );
                } else {
                    v.compact(&mut row);
                }
            }
            let title = row.available_rect_before_wrap();
            if title.width() > 12. {
                let handle = row
                    .interact(title, row.id().with("move"), egui::Sense::click_and_drag())
                    .on_hover_text(profile.address());
                if handle.double_clicked() {
                    action = Action::Toggle;
                } else if mode == Mode::Window && handle.drag_started() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
                row.painter_at(title).text(
                    title.left_center(),
                    egui::Align2::LEFT_CENTER,
                    &profile.name,
                    egui::FontId::proportional(13.),
                    row.visuals().text_color(),
                );
            }
            for button in CaptionButton::RIGHT_TO_LEFT {
                if caption_button(ui, bar, button, mode != Mode::Window, focused).clicked() {
                    match button {
                        CaptionButton::Minimize => {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                        }
                        CaptionButton::Maximize => action = Action::Toggle,
                        CaptionButton::Close => action = Action::Close,
                    }
                }
            }
        });
    action
}
