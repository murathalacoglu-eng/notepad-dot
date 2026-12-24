//! Choose the lifetime of a folder upload separately from its overwrite policy.
use super::{Account, Mark, badge, card, dialog};
use crate::remote::links::Offer;
use eframe::egui::{self, Color32, FontId, Sense, Stroke, StrokeKind, Ui, vec2};

pub(super) fn upload_options(ui: &mut Ui, offer: &Offer, account: Option<&Account>) {
    let dark = ui.visuals().dark_mode;
    let blue = dialog::ink(dark, Mark::Server);
    let stacked = ui.available_width() < 455.;
    let width = if stacked {
        ui.available_width()
    } else {
        (ui.available_width() - ui.spacing().item_spacing.x) * 0.5
    };
    let choices = [
        (
            false,
            tr!("Upload once", "Bir kez yükle"),
            tr!("No automatic uploads", "Sonraki değişiklikleri gönderme"),
        ),
        (
            true,
            tr!("Link local folder", "Yerel klasörle eşleştir"),
            tr!("Upload automatically on save", "Her kayıtta otomatik yükle"),
        ),
    ];
    let mut font = FontId::proportional(16.);
    if crate::ui_style::has_bold_family(ui) {
        font.family = crate::ui_style::bold_family();
    }
    let mut height = 70.0_f32;
    let options = choices.map(|(linked, title, hint)| {
        let layout = |text: &str, font| {
            ui.painter().layout(
                text.into(),
                font,
                Color32::PLACEHOLDER,
                (width - 54.).max(36.),
            )
        };
        let heading = layout(title, font.clone());
        let description = layout(hint, FontId::proportional(13.));
        height = height.max(heading.size().y + description.size().y + 25.);
        (linked, heading, description)
    });
    let paint = |ui: &mut Ui| {
        for (linked, heading, description) in options {
            let (rect, mut response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
            if response.clicked() && offer.enabled() != linked {
                offer.set_enabled(linked);
                response.mark_changed();
                ui.ctx().request_repaint();
            }
            let selected = offer.enabled() == linked;
            response.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::WidgetType::RadioButton,
                    ui.is_enabled(),
                    selected,
                    heading.text(),
                )
            });
            let hover = response.hovered() || response.has_focus();
            let fill = if selected {
                Color32::from_rgb(0, 93, 174)
            } else if hover {
                ui.visuals().widgets.hovered.weak_bg_fill
            } else {
                ui.visuals().extreme_bg_color
            };
            let ink = if selected { Color32::WHITE } else { blue };
            let border = if hover || selected {
                Stroke::new(2., blue)
            } else {
                Stroke::new(1., blue.gamma_multiply(0.55))
            };
            let painter = ui.painter();
            painter.rect(rect, 10., fill, border, StrokeKind::Inside);
            if response.has_focus() && !response.hovered() {
                painter.rect_stroke(
                    rect.expand(2.),
                    12.,
                    Stroke::new(1.5, blue),
                    StrokeKind::Outside,
                );
            }
            let center = rect.left_center() + vec2(22., 0.);
            painter.circle_stroke(center, 9., Stroke::new(1.7, ink));
            if selected {
                painter.circle_filled(center, 9., ink);
                let pen = Stroke::new(2., fill);
                let mid = center + vec2(-1., 3.);
                painter.line_segment([center + vec2(-5., -1.), mid], pen);
                painter.line_segment([mid, center + vec2(5., -4.)], pen);
            }
            let top = center + vec2(18., -(heading.size().y + description.size().y + 4.) * 0.5);
            let bottom = top + vec2(0., heading.size().y + 4.);
            painter.galley(top, heading, ink);
            painter.galley(
                bottom,
                description,
                if selected {
                    ink
                } else {
                    ui.visuals().text_color()
                },
            );
            response.on_hover_cursor(egui::CursorIcon::PointingHand);
        }
    };
    if stacked {
        ui.vertical(paint);
    } else {
        ui.horizontal(paint);
    }
    offer.delete_option(ui);
    let note = tr!(
        "While Notepad. is open, linked saves overwrite server files. Remote deletions are permanent.",
        "Notepad. açıkken eşleşen dosyalar kaydedildiğinde sunucudaki kopyanın üzerine yazılır. Sunucudan silme kalıcıdır."
    );
    let color = if offer.enabled() {
        blue
    } else {
        ui.visuals().text_color()
    };
    ui.add(egui::Label::new(egui::RichText::new(note).size(13.).color(color)).wrap());
    card(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 4.;
        ui.spacing_mut().interact_size.y = 20.;
        ui.horizontal_wrapped(|ui| {
            if let Some(a) = account {
                badge(ui, a.protocol.label(), Mark::Server);
                let host = format!("{}:{}", a.host, a.port);
                if a.name != a.host && a.name != host {
                    ui.add(egui::Label::new(dialog::emphasis(ui, &a.name, 15.)).wrap());
                }
                ui.label(host);
            } else {
                ui.strong(&offer.link.name);
            }
        });
        let local = offer.link.local.display().to_string();
        for (label, path) in [
            (tr!("Local folder", "Yerel klasör"), local.as_str()),
            (
                tr!("Remote folder", "Uzak klasör"),
                offer.link.target.as_str(),
            ),
        ] {
            ui.horizontal_top(|ui| {
                ui.add_sized(
                    [ui.available_width().min(104.) * 0.95, 18.],
                    egui::Label::new(egui::RichText::new(label).size(13.).color(blue)).wrap(),
                );
                ui.add(egui::Label::new(path).wrap());
            });
        }
    });
}
