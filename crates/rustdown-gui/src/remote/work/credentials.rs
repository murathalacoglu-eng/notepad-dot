//! Only a fixed mask is passed to egui. The clipboard receives the value
//! directly from the selected Notepad. profile on an explicit click.
use super::Profile;
use crate::menu::Symbol;
use egui::{Align, Color32, Layout, RichText, Ui, vec2};
use std::io;

const MASK: &str = "••••••••";

pub(super) fn row(
    ui: &mut Ui,
    profile: &Profile,
    mut copy: impl FnMut(&str) -> io::Result<()>,
) -> io::Result<()> {
    let mut result = Ok(());
    ui.push_id(("browser_credentials", &profile.id), |ui| {
        ui.spacing_mut().item_spacing.x = 5.;
        ui.columns(2, |cols| {
            for (col, label, value, display) in [
                (
                    0,
                    tr!("Username", "Kullanıcı adı"),
                    profile.user.as_str(),
                    profile.user.as_str(),
                ),
                (
                    1,
                    tr!("Password", "Parola"),
                    profile.password.as_str(),
                    MASK,
                ),
            ] {
                let cell = &mut cols[col];
                let hint = format!("{} · {label}", tr!("Copy", "Kopyala"));
                let enabled = !value.is_empty();
                let feedback = cell.id().with(("copied", col));
                let now = cell.input(|i| i.time);
                cell.allocate_ui_with_layout(
                    vec2(cell.available_width(), 28.),
                    Layout::right_to_left(Align::Center),
                    |ui| {
                        let response =
                            ui.add_enabled(enabled, egui::Button::new("").min_size(vec2(28., 26.)));
                        response.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, &hint)
                        });
                        if response.clicked() && enabled {
                            result = copy(value);
                            if result.is_ok() {
                                ui.data_mut(|d| d.insert_temp(feedback, now + 1.6));
                                ui.ctx()
                                    .request_repaint_after(std::time::Duration::from_millis(1650));
                            }
                        }
                        let success = enabled
                            && ui
                                .data(|d| d.get_temp::<f64>(feedback))
                                .is_some_and(|until| now < until);
                        let center = response.rect.center();
                        if success {
                            let green = if ui.visuals().dark_mode {
                                Color32::from_rgb(85, 220, 160)
                            } else {
                                Color32::from_rgb(12, 121, 78)
                            };
                            ui.painter().text(
                                center,
                                egui::Align2::CENTER_CENTER,
                                "✓",
                                egui::FontId::proportional(16.),
                                green,
                            );
                        } else {
                            let color = if enabled {
                                ui.visuals().hyperlink_color
                            } else {
                                ui.visuals().weak_text_color()
                            };
                            Symbol::Copy.draw(ui.painter(), center, color);
                        }
                        response
                            .on_hover_text(hint)
                            .on_disabled_hover_text(format!("{label} · —"));
                        let text = if !enabled {
                            RichText::new("—").weak()
                        } else if success {
                            RichText::new(tr!("Copied", "Kopyalandı"))
                        } else {
                            RichText::new(display)
                        };
                        let label_response =
                            ui.add(egui::Label::new(text.small()).truncate().selectable(false));
                        if col == 0 && enabled {
                            label_response.on_hover_text(display);
                        } else {
                            label_response.on_hover_text(label);
                        }
                    },
                );
            }
        });
    });
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_harness::{Harness, find_text};
    use egui::{Event, PointerButton, pos2};

    #[test]
    fn credential_icons_are_independent_and_only_paint_a_fixed_mask() -> Result<(), String> {
        let ctx = Harness::new().ctx;
        let mut profile = Profile::quick(super::super::Kind::Browser, "demo.invalid")?;
        profile.user = "ali".into();
        profile.password = "öç Ğ 1234!".into();
        let mut copied = Vec::new();
        for (index, x) in [103., 224., 224.].into_iter().enumerate() {
            if index == 2 {
                profile.password.clear();
            }
            let pos = pos2(x, 14.);
            for step in 0..3 {
                let mut input = crate::diagnostics::diagnostics_raw_input();
                input.screen_rect = Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    vec2(240., 320.),
                ));
                input.events.push(Event::PointerMoved(pos));
                if step != 0 {
                    input.events.push(Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed: step == 1,
                        modifiers: egui::Modifiers::NONE,
                    });
                }
                let output = ctx.run(input, |ctx| {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::NONE)
                        .show(ctx, |ui| {
                            let bounds = ui
                                .scope(|ui| {
                                    assert!(
                                        row(ui, &profile, |v| {
                                            copied.push(v.to_owned());
                                            Ok(())
                                        })
                                        .is_ok()
                                    );
                                })
                                .response
                                .rect;
                            assert!(bounds.height() < 38., "{bounds:?}");
                            assert!(bounds.width() <= 241., "{bounds:?}");
                        });
                });
                if index == 0 && step == 0 {
                    assert!(find_text(&output, "ali").is_some());
                    assert!(find_text(&output, MASK).is_some());
                }
                assert!(find_text(&output, "öç Ğ 1234!").is_none());
                assert!(output.platform_output.commands.is_empty());
            }
        }
        assert_eq!(copied, ["ali", "öç Ğ 1234!"]);
        Ok(())
    }
}
