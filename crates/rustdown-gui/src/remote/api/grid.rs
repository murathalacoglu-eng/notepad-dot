//! Visual Studio / DataGridView-inspired crisp panels, tabs, badges, and bordered tables.
use crate::ui_style::fluent;
use egui::{
    Align, Color32, CornerRadius, Frame, Layout, Margin, Rect, RichText, Sense, Stroke, Ui,
};

pub(super) struct Palette {
    pub surface: Color32,
    pub panel: Color32,
    pub header: Color32,
    pub border: Color32,
    pub grid: Color32,
    pub accent: Color32,
    pub ok: Color32,
    pub warn: Color32,
    pub err: Color32,
    pub muted: Color32,
}
impl Palette {
    pub(super) fn from_ui(ui: &Ui) -> Self {
        let v = ui.visuals();
        if v.dark_mode {
            Self {
                surface: v.extreme_bg_color,
                panel: v.panel_fill.lerp_to_gamma(Color32::WHITE, 0.03),
                header: v.faint_bg_color.lerp_to_gamma(Color32::WHITE, 0.05),
                border: v.widgets.noninteractive.bg_stroke.color,
                grid: Color32::from_rgb(56, 62, 72),
                accent: v.hyperlink_color,
                ok: Color32::from_rgb(78, 201, 130),
                warn: Color32::from_rgb(236, 184, 72),
                err: v.error_fg_color,
                muted: v.weak_text_color(),
            }
        } else {
            Self {
                surface: Color32::WHITE,
                panel: Color32::from_rgb(245, 247, 250),
                header: Color32::from_rgb(235, 239, 245),
                border: Color32::from_rgb(194, 204, 218),
                grid: Color32::from_rgb(214, 222, 232),
                accent: fluent::BLUE,
                ok: Color32::from_rgb(16, 124, 65),
                warn: Color32::from_rgb(176, 108, 12),
                err: fluent::DANGER,
                muted: fluent::MUTED,
            }
        }
    }
}

/// Crisp Visual Studio toolbar / strip container.
pub(super) fn strip<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let p = Palette::from_ui(ui);
    Frame::new()
        .fill(p.panel)
        .stroke(Stroke::new(1., p.border))
        .corner_radius(CornerRadius::same(3))
        .inner_margin(Margin::symmetric(8, 6))
        .show(ui, add)
        .inner
}

/// Crisp Visual Studio card container (for KPI metrics, forms, or bordered sections).
pub(super) fn card<R>(ui: &mut Ui, min_width: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let p = Palette::from_ui(ui);
    Frame::new()
        .fill(p.surface)
        .stroke(Stroke::new(1., p.border))
        .corner_radius(CornerRadius::same(3))
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_min_width(min_width);
            add(ui)
        })
        .inner
}

/// Visual Studio-style underlined tab strip with crisp borders.
pub(super) fn tab_strip(ui: &mut Ui, index: &mut usize, items: &[&str]) {
    let p = Palette::from_ui(ui);
    egui::ScrollArea::horizontal()
        .id_salt(ui.next_auto_id())
        .show(ui, |ui| {
            let row = ui
                .horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.;
                    for (i, &name) in items.iter().enumerate() {
                        let active = *index == i;
                        let fill = if active { p.surface } else { p.panel };
                        let text = if active {
                            RichText::new(name).strong().color(p.accent)
                        } else {
                            RichText::new(name).color(ui.visuals().text_color())
                        };
                        let resp = ui.add(
                            egui::Button::new(text)
                                .fill(fill)
                                .stroke(Stroke::new(
                                    1.,
                                    if active {
                                        p.border
                                    } else {
                                        Color32::TRANSPARENT
                                    },
                                ))
                                .corner_radius(CornerRadius {
                                    nw: 3,
                                    ne: 3,
                                    sw: 0,
                                    se: 0,
                                })
                                .min_size(egui::vec2(0., 26.)),
                        );
                        if active {
                            let r = resp.rect;
                            ui.painter().hline(
                                r.left() + 1.0..=r.right() - 1.0,
                                r.top() + 1.0,
                                Stroke::new(2., p.accent),
                            );
                        }
                        if resp.clicked() {
                            *index = i;
                        }
                    }
                })
                .response;
            let bottom = row.rect.bottom();
            ui.painter()
                .hline(ui.max_rect().x_range(), bottom, Stroke::new(1., p.border));
        });
}

/// Colored pill/badge for HTTP status, pass/fail, or performance grade.
pub(super) fn badge(ui: &mut Ui, text: &str, color: Color32) {
    let bg = color.gamma_multiply(if ui.visuals().dark_mode { 0.22 } else { 0.12 });
    Frame::new()
        .fill(bg)
        .stroke(Stroke::new(1., color.gamma_multiply(0.45)))
        .corner_radius(CornerRadius::same(3))
        .inner_margin(Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).small().strong().color(color));
        });
}

/// Compact square action button (e.g. row delete `×`).
pub(super) fn square_button(ui: &mut Ui, label: &str, hover: &str, danger: bool) -> bool {
    let p = Palette::from_ui(ui);
    let color = if danger {
        p.err
    } else {
        ui.visuals().text_color()
    };
    ui.add(
        egui::Button::new(RichText::new(label).color(color))
            .min_size(egui::vec2(24., 22.))
            .corner_radius(CornerRadius::same(2)),
    )
    .on_hover_text(hover)
    .clicked()
}

/// Column definition for a Visual Studio DataGridView-style table.
pub(super) struct Col {
    pub title: &'static str,
    pub width: f32,
    pub right: bool,
}

/// Draw a bordered `DataGridView` header row and return resolved column X ranges.
pub(super) fn header_row(ui: &mut Ui, cols: &[Col]) -> Vec<(f32, f32)> {
    let p = Palette::from_ui(ui);
    let total = ui.available_width().max(200.);
    let fixed: f32 = cols
        .iter()
        .take(cols.len().saturating_sub(1))
        .map(|c| c.width)
        .sum();
    let last_w = (total - fixed).max(cols.last().map_or(80., |c| c.width));
    let (rect, _) = ui.allocate_exact_size(egui::vec2(total, 26.), Sense::hover());
    let painter = ui.painter().clone();
    painter.rect_filled(rect, 0., p.header);
    painter.rect_stroke(
        rect,
        0.,
        Stroke::new(1., p.border),
        egui::StrokeKind::Inside,
    );
    let mut ranges = Vec::with_capacity(cols.len());
    let mut x = rect.left();
    for (i, col) in cols.iter().enumerate() {
        let w = if i + 1 == cols.len() {
            last_w
        } else {
            col.width
        };
        let cell = Rect::from_min_size(egui::pos2(x, rect.top()), egui::vec2(w, rect.height()));
        if i > 0 {
            painter.vline(x, rect.y_range(), Stroke::new(1., p.border));
        }
        let inner = cell.shrink2(egui::vec2(6., 2.));
        let layout = if col.right {
            Layout::right_to_left(Align::Center)
        } else {
            Layout::left_to_right(Align::Center)
        };
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(inner).layout(layout),
            |ui| {
                ui.add(egui::Label::new(RichText::new(col.title).small().strong()).truncate());
            },
        );
        ranges.push((x, x + w));
        x += w;
    }
    ranges
}

/// Draw one bordered `DataGridView` data row with alternating fill, hover highlight,
/// vertical cell dividers, and click response.
pub(super) fn data_row(
    ui: &mut Ui,
    ranges: &[(f32, f32)],
    odd: bool,
    height: f32,
    cells: &[(&str, Option<Color32>, bool, bool)],
) -> egui::Response {
    let p = Palette::from_ui(ui);
    let left = ranges.first().map_or(0., |r| r.0);
    let right = ranges.last().map_or_else(|| ui.available_width(), |r| r.1);
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2((right - left).max(100.), height), Sense::click());
    let fill = fluent::row_fill(ui.visuals(), false, resp.hovered(), odd);
    let painter = ui.painter().clone();
    painter.rect_filled(rect, 0., fill);
    // Crisp DataGridView outer left/right/bottom border.
    painter.hline(rect.x_range(), rect.bottom(), Stroke::new(1., p.grid));
    painter.vline(rect.left(), rect.y_range(), Stroke::new(1., p.border));
    painter.vline(rect.right(), rect.y_range(), Stroke::new(1., p.border));
    for (i, (&(x0, x1), &(text, color, right_align, mono))) in
        ranges.iter().zip(cells.iter()).enumerate()
    {
        if i > 0 {
            painter.vline(x0, rect.y_range(), Stroke::new(1., p.grid));
        }
        let cell = Rect::from_min_max(
            egui::pos2(x0 + 6., rect.top() + 2.),
            egui::pos2((x1 - 6.).max(x0 + 6.), rect.bottom() - 2.),
        );
        let layout = if right_align {
            Layout::right_to_left(Align::Center)
        } else {
            Layout::left_to_right(Align::Center)
        };
        ui.scope_builder(egui::UiBuilder::new().max_rect(cell).layout(layout), |ui| {
            let mut rt = RichText::new(text).small();
            if mono {
                rt = rt.monospace();
            }
            if let Some(c) = color {
                rt = rt.color(c);
            }
            ui.add(egui::Label::new(rt).truncate());
        });
    }
    resp
}

pub(super) fn format_bytes(bytes: usize) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.2} MB", bytes as f64 / (1024. * 1024.))
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.)
    } else {
        format!("{bytes} B")
    }
}
