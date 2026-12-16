//! Fixed cell positions keep colours, selection and the PTY cursor aligned.
use super::{Color32, egui};
use vt100::Color;
const BASE: Color32 = Color32::from_rgb(18, 21, 27);
const TEXT: Color32 = Color32::from_rgb(217, 224, 235);
const PALETTE: [[u8; 3]; 16] = [
    [37, 41, 50],
    [229, 101, 109],
    [104, 198, 142],
    [219, 185, 100],
    [114, 161, 241],
    [186, 136, 241],
    [84, 196, 201],
    [216, 222, 233],
    [116, 129, 147],
    [255, 137, 145],
    [148, 226, 162],
    [249, 219, 138],
    [152, 195, 255],
    [214, 175, 255],
    [138, 227, 236],
    [250, 251, 253],
];

fn color(value: Color, fallback: Color32, bold: bool) -> Color32 {
    match value {
        Color::Default => fallback,
        Color::Rgb(r, g, b) => Color32::from_rgb(r, g, b),
        Color::Idx(i @ 0..=15) => {
            let [r, g, b] = PALETTE[usize::from(if bold && i < 8 { i + 8 } else { i })];
            Color32::from_rgb(r, g, b)
        }
        Color::Idx(i @ 16..=231) => {
            let levels = [0, 95, 135, 175, 215, 255];
            let k = usize::from(i - 16);
            Color32::from_rgb(levels[k / 36], levels[(k / 6) % 6], levels[k % 6])
        }
        Color::Idx(i) => Color32::from_gray((i - 232) * 10 + 8),
    }
}

pub(super) fn paint(
    ui: &egui::Ui,
    rect: egui::Rect,
    font: &egui::FontId,
    cell: egui::Vec2,
    screen: &vt100::Screen,
    selection: Option<[(u16, u16); 2]>,
) {
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 0., BASE);
    let (rows, cols) = screen.size();
    let bounds = selection.map(|[a, b]| (a.min(b), a.max(b)));
    let mut run = String::with_capacity(128);
    for row in 0..rows.get() {
        let mut start = 0;
        let mut style = (TEXT, BASE, false);
        let flush = |start: u16, end: u16, style: (Color32, Color32, bool), run: &mut String| {
            if start == end {
                return;
            }
            let origin = rect.min + egui::vec2(f32::from(start) * cell.x, f32::from(row) * cell.y);
            let area = egui::Rect::from_min_size(
                origin,
                egui::vec2(f32::from(end - start) * cell.x, cell.y),
            );
            if style.1 != BASE {
                p.rect_filled(area, 0., style.1);
            }
            if !run.trim().is_empty() {
                p.text(
                    origin,
                    egui::Align2::LEFT_TOP,
                    run.trim_end(),
                    font.clone(),
                    style.0,
                );
            }
            if style.2 {
                p.hline(
                    area.x_range(),
                    area.bottom() - 1.,
                    egui::Stroke::new(1., style.0),
                );
            }
            run.clear();
        };
        for col in 0..cols.get() {
            let Some(c) = screen.cell(row, col) else {
                continue;
            };
            if c.is_wide_continuation() {
                continue;
            }
            let mut fg = color(c.fgcolor(), TEXT, c.bold());
            let mut bg = color(c.bgcolor(), BASE, false);
            if c.inverse() {
                std::mem::swap(&mut fg, &mut bg);
            }
            if bounds.is_some_and(|(a, b)| a <= (row, col) && (row, col) < b) {
                bg = Color32::from_rgb(40, 88, 145);
                fg = Color32::WHITE;
            }
            let next = (fg, bg, c.underline());
            if style != next {
                flush(start, col, style, &mut run);
                start = col;
                style = next;
            }
            if c.has_contents() {
                run.push_str(c.contents());
            } else {
                run.push(' ');
            }
            if c.is_wide() {
                let end = (col + 2).min(cols.get());
                flush(start, end, style, &mut run);
                start = end;
            }
        }
        flush(start, cols.get(), style, &mut run);
    }
}
