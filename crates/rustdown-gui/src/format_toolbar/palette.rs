use super::{ROW_CONTROL_HEIGHT, RustdownApp, button_width, md_commands, menu};
use crate::md::{Ink, Justify};
use egui::{Align2, Color32, FontId, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, vec2};

fn button(ui: &mut Ui, id: &str, label: &str) -> Response {
    let (_, rect) = ui.allocate_space(vec2(
        button_width(ui.ctx().viewport_rect().width()),
        ROW_CONTROL_HEIGHT,
    ));
    let r = ui.interact(rect, egui::Id::new(id), Sense::click());
    if matches!(id, "md_ink" | "md_fill" | "md_alignment") {
        menu::register_bar_menu(&r, ui.is_enabled());
    } else {
        menu::register_bar_button(&r);
    }
    if r.hovered() || r.has_focus() {
        ui.painter().rect_filled(
            rect,
            4.,
            crate::ui_style::subtle_fill(ui.visuals(), r.is_pointer_button_down_on()),
        );
    }
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label));
    r.on_hover_text(label)
}
fn align_icon(ui: &Ui, c: Pos2, a: Justify) {
    for (i, length) in [16., 10., 16., 10.].into_iter().enumerate() {
        let left = c.x
            - match a {
                Justify::Left => 8.,
                Justify::Center => length / 2.,
                Justify::Right => length - 8.,
            };
        ui.painter().hline(
            left..=left + length,
            (i as f32).mul_add(4., c.y - 6.),
            Stroke::new(1.6, ui.visuals().text_color()),
        );
    }
}
enum Swatch {
    Color([u8; 3]),
    Reset,
}
fn swatches(ui: &mut Ui, background: bool, initial: [u8; 3]) -> Option<Swatch> {
    let mut chosen = None;
    ui.spacing_mut().item_spacing = vec2(5., 6.);
    for row in [
        [
            0x0014_1B24,
            0x0047_5569,
            0x0094_A3B8,
            0x00CB_D5E1,
            0x00E2_E8F0,
            0x00F1_F5F9,
            0x00FF_FFFF,
        ],
        [
            0x00DC_2626,
            0x00EA_580C,
            0x00CA_8A04,
            0x0015_803D,
            0x0002_84C7,
            0x004F_46E5,
            0x00BE_185D,
        ],
        [
            0x00FE_CACA,
            0x00FE_D7AA,
            0x00FE_F08A,
            0x00BB_F7D0,
            0x00BA_E6FD,
            0x00DD_D6FE,
            0x00FB_CFE8_u32,
        ],
    ] {
        ui.horizontal(|ui| {
            for n in row {
                let [_, r, g, b] = n.to_be_bytes();
                let (rect, res) = ui.allocate_exact_size(vec2(23., 23.), Sense::click());
                ui.painter().rect(
                    rect,
                    5.,
                    Color32::from_rgb(r, g, b),
                    Stroke::new(
                        if res.hovered() { 2. } else { 0.6 },
                        ui.visuals().weak_text_color(),
                    ),
                    StrokeKind::Inside,
                );
                if res.on_hover_text(format!("#{n:06X}")).clicked() {
                    chosen = Some(Swatch::Color([r, g, b]));
                }
            }
        });
    }
    ui.horizontal(|ui| {
        let id = ui.id().with(("custom_ink", background));
        let mut custom = ui
            .data_mut(|d| d.get_temp::<[u8; 3]>(id))
            .unwrap_or(initial);
        if ui.color_edit_button_srgb(&mut custom).changed() {
            ui.data_mut(|d| d.insert_temp(id, custom));
        }
        if ui.button(tr!("Apply", "Uygula")).clicked() {
            chosen = Some(Swatch::Color(custom));
        }
        if ui.button(tr!("Reset", "Sıfırla")).clicked() {
            chosen = Some(Swatch::Reset);
        }
    });
    chosen
}
impl RustdownApp {
    pub(crate) fn set_paper(&mut self, ink: Ink) {
        self.paper = ink;
        for tab in &mut self.tabs {
            tab.doc.editor_galley_cache = None;
            tab.doc.preview_cache.clear();
            tab.preview_style_cache.style = None;
        }
    }
    fn color_menu(&mut self, ui: &mut Ui, background: bool) {
        let (id, label, base) = if background {
            (
                "md_fill",
                tr!("Background color", "Arka plan rengi"),
                [254, 240, 138],
            )
        } else {
            ("md_ink", tr!("Text color", "Yazı rengi"), [2, 132, 199])
        };
        let r = button(ui, id, label);
        let c = r.rect.center();
        let [red, green, blue] = ui.data_mut(|d| d.get_temp::<[u8; 3]>(r.id)).unwrap_or(base);
        let color = Color32::from_rgb(red, green, blue);
        let glyph = if background {
            ui.painter()
                .rect_filled(Rect::from_center_size(c, vec2(19., 18.)), 3., color);
            if color.intensity() > 0.55 {
                Color32::BLACK
            } else {
                Color32::WHITE
            }
        } else {
            ui.painter().rect_filled(
                Rect::from_center_size(c + vec2(0., 8.), vec2(17., 3.)),
                1.,
                color,
            );
            ui.visuals().text_color()
        };
        ui.painter().text(
            c - vec2(0., if background { 0. } else { 2. }),
            Align2::CENTER_CENTER,
            "A",
            FontId::proportional(16.),
            glyph,
        );
        let selected = self.format_enabled() && !self.editor_selection(ui.ctx()).is_empty();
        egui::Popup::menu(&r)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.set_min_width(194.);
                ui.strong(label);
                let id = r.id.with("paper");
                let mut paper =
                    !selected || ui.data_mut(|d| d.get_temp::<bool>(id)).unwrap_or(false);
                ui.horizontal(|ui| {
                    ui.add_enabled_ui(selected, |ui| {
                        ui.selectable_value(&mut paper, false, tr!("Selection", "Seçim"));
                    });
                    ui.selectable_value(&mut paper, true, tr!("Panel", "Panel"));
                });
                if selected {
                    ui.data_mut(|d| d.insert_temp(id, paper));
                }
                if paper {
                    ui.weak(tr!("View only", "Yalnızca görünüm"));
                }
                if let Some(choice) = swatches(ui, background, [red, green, blue]) {
                    let value = match choice {
                        Swatch::Reset => None,
                        Swatch::Color(rgb) => Some(rgb),
                    };
                    ui.data_mut(|d| d.insert_temp(r.id, value.unwrap_or(base)));
                    if paper {
                        let mut ink = self.paper;
                        if background {
                            ink.background = value;
                        } else {
                            ink.text = value;
                        }
                        self.set_paper(ink);
                        self.save_preferences();
                    } else {
                        self.apply_markdown_edit(ui.ctx(), |text, sel, _| {
                            md_commands::tint(text, sel, background, value)
                        });
                    }
                    ui.close();
                }
            });
    }
    pub(super) fn palette_buttons(&mut self, ui: &mut Ui, expanded: bool) {
        self.color_menu(ui, false);
        self.color_menu(ui, true);
        let choices = [
            (
                Justify::Left,
                "align_left",
                tr!("Align left", "Sola hizala"),
            ),
            (Justify::Center, "align_center", tr!("Center", "Ortala")),
            (
                Justify::Right,
                "align_right",
                tr!("Align right", "Sağa hizala"),
            ),
        ];
        let mut picked = None;
        ui.add_enabled_ui(self.format_enabled(), |ui| {
            if expanded {
                for (align, id, label) in choices {
                    let r = button(ui, id, label);
                    align_icon(ui, r.rect.center(), align);
                    if r.clicked() {
                        picked = Some(align);
                    }
                }
            } else {
                let r = button(ui, "md_alignment", tr!("Alignment", "Hizalama"));
                align_icon(ui, r.rect.center(), Justify::Center);
                egui::Popup::menu(&r).show(|ui| {
                    for (align, _, label) in choices {
                        if ui.button(label).clicked() {
                            picked = Some(align);
                            ui.close();
                        }
                    }
                });
            }
        });
        if let Some(a) = picked {
            self.apply_markdown_edit(ui.ctx(), |text, sel, eol| {
                md_commands::align(text, sel, eol, a)
            });
        }
    }
}
