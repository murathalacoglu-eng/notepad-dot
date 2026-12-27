//! Rasterize the tool strips at monitor resolution, independent of installed icon fonts.
use super::{
    model::{Action, Editor, R, Tool},
    surface::Surface,
};
use hayro::vello_cpu::{
    Pixmap, RenderContext, Resources,
    color::{AlphaColor, Srgb},
    kurbo::{Affine, BezPath, Cap, Join, RoundedRect, Shape, Stroke},
};
use std::cell::RefCell;
use windows_sys::Win32::Graphics::Gdi::HDC;

type Color = AlphaColor<Srgb>;
const INK: Color = Color::from_rgba8(22, 40, 66, 255);
const BLUE: Color = Color::from_rgba8(8, 96, 220, 255);
const PAPER: Color = Color::from_rgba8(255, 255, 255, 255);

// Each path uses the same 24-unit grid, rounded caps and joins.
const fn path(action: Action) -> &'static str {
    match action {
        Action::Tool(t) => match t {
            Tool::Move => {
                "M12 2V22 M2 12H22 M9 5L12 2L15 5 M9 19L12 22L15 19 M5 9L2 12L5 15 M19 9L22 12L19 15"
            }
            Tool::Pen => {
                "M3 21L4.5 15L16 3.5Q18 1.5 20 3.5L20.5 4Q22.5 6 20.5 8L9 19.5Z M13.5 6L18 10.5 M5 15L9 19"
            }
            Tool::Line => {
                "M5 19L19 5 M3 19A2 2 0 1 0 7 19A2 2 0 1 0 3 19 M17 5A2 2 0 1 0 21 5A2 2 0 1 0 17 5"
            }
            Tool::Arrow => "M4 20L20 4 M8 4H20V16",
            Tool::Box => "M5 5H19Q21 5 21 7V17Q21 19 19 19H5Q3 19 3 17V7Q3 5 5 5Z",
            Tool::Marker => "M15 2L5 12L12 19L22 9 M6 13L3 16L8 21L11 18 M2 22H11",
            Tool::Text => "M4 7V4H20V7 M12 4V20 M8 20H16",
            Tool::Mosaic => {
                "M3 3H8V8H3Z M10 3H15V8H10Z M17 3H21V7H17Z M3 10H8V15H3Z M10 10H15V15H10Z M17 10H21V14H17Z M3 17H7V21H3Z M10 17H14V21H10Z M17 17H20V20H17Z"
            }
        },
        Action::Undo => "M9 4L3 10L9 16 M4 10H14Q21 10 21 17V19",
        Action::Redo => "M15 4L21 10L15 16 M20 10H10Q3 10 3 17V19",
        Action::Copy => {
            "M6 16H5Q3 16 3 14V5Q3 3 5 3H14Q16 3 16 5V6 M10 8H19Q21 8 21 10V19Q21 21 19 21H10Q8 21 8 19V10Q8 8 10 8Z"
        }
        Action::Save | Action::Quick => {
            "M5 3H16L21 8V19Q21 21 19 21H5Q3 21 3 19V5Q3 3 5 3Z M8 3V9H15V3 M7 21V14H17V21"
        }
        Action::Print => {
            "M6 8V3H18V8 M6 17H4Q2 17 2 15V10Q2 8 4 8H20Q22 8 22 10V15Q22 17 20 17H18 M6 14H18V21H6Z M17 11H18"
        }
        Action::Ocr => {
            "M3 8V5Q3 3 5 3H8 M16 3H19Q21 3 21 5V8 M21 16V19Q21 21 19 21H16 M8 21H5Q3 21 3 19V16 M8 8H16 M12 8V16 M10 16H14"
        }
        Action::Qr => {
            "M3 3H10V10H3Z M14 3H21V10H14Z M3 14H10V21H3Z M14 14H16V17H20 M20 14H21 M14 20H15 M20 20H21"
        }
        Action::Pin => "M14 2L22 10L19 11L15 15L14 20L4 10L9 9L13 5Z M9 15L3 21",
        Action::Close => "M5 5L19 19 M19 5L5 19",
        Action::Color | Action::Swatch(_) => "",
    }
}
fn panel(ctx: &mut RenderContext, rect: [f64; 4], radius: f64, color: Color) {
    let [left, top, right, bottom] = rect;
    ctx.set_paint(color);
    ctx.fill_path(&RoundedRect::new(left, top, right, bottom, radius).to_path(0.05));
}
#[derive(PartialEq, Eq, Copy, Clone)]
struct Style {
    cell: i32,
    active: Option<Action>,
    hover: Option<Action>,
    color: u32,
}
fn button(ctx: &mut RenderContext, action: Action, style: Style) {
    let active = style.active == Some(action);
    let hover = style.hover == Some(action);
    let primary = action == Action::Copy;
    if active || hover || primary {
        let bg = if active {
            BLUE
        } else if action == Action::Close {
            Color::from_rgba8(255, 225, 225, 255)
        } else if hover {
            Color::from_rgba8(207, 229, 255, 255)
        } else {
            Color::from_rgba8(229, 241, 255, 255)
        };
        panel(ctx, [-5., -5., 29., 29.], 8., bg);
    }
    if matches!(action, Action::Color | Action::Swatch(_)) {
        let col = if let Action::Swatch(c) = action {
            c
        } else {
            style.color
        };
        let [r, g, b, _] = col.to_le_bytes();
        let ring = if active
            || col == style.color && style.active.is_none() && matches!(action, Action::Swatch(_))
        {
            BLUE
        } else {
            Color::from_rgba8(159, 177, 199, 255)
        };
        panel(ctx, [0., 0., 24., 24.], 12., ring);
        panel(ctx, [1., 1., 23., 23.], 11., PAPER);
        panel(ctx, [3., 3., 21., 21.], 9., Color::from_rgba8(r, g, b, 255));
        return;
    }
    ctx.set_paint(if active {
        PAPER
    } else if primary {
        BLUE
    } else if action == Action::Close {
        Color::from_rgba8(205, 37, 56, 255)
    } else {
        INK
    });
    if let Ok(shape) = BezPath::from_svg(path(action)) {
        if action == Action::Tool(Tool::Mosaic) {
            ctx.fill_path(&shape);
        } else {
            ctx.stroke_path(&shape);
        }
    }
}
fn raster(group: &[(R, Action)], bounds: R, style: Style) -> Option<Surface> {
    let (w, h) = (u16::try_from(bounds.w).ok()?, u16::try_from(bounds.h).ok()?);
    let mut ctx = RenderContext::new(w, h);
    let (right, bottom) = (f64::from(w) - 10., f64::from(h) - 10.);
    for d in 1..=7 {
        let v = f64::from(d);
        panel(
            &mut ctx,
            [10. - v, 12. - v, right + v, bottom + 2. + v],
            12. + v,
            Color::from_rgba8(8, 23, 46, 9),
        );
    }
    panel(
        &mut ctx,
        [9., 9., right + 1., bottom + 1.],
        13.,
        Color::from_rgba8(178, 194, 214, 255),
    );
    panel(&mut ctx, [10., 10., right, bottom], 12., PAPER);
    ctx.set_stroke(
        Stroke::new(2.15)
            .with_caps(Cap::Round)
            .with_join(Join::Round),
    );
    let scale = f64::from(style.cell) / 40.;
    for &(r, a) in group {
        let x = 8.0_f64.mul_add(scale, f64::from(r.x - bounds.x));
        let y = 8.0_f64.mul_add(scale, f64::from(r.y - bounds.y));
        ctx.set_transform(Affine::translate((x, y)) * Affine::scale(scale));
        button(&mut ctx, a, style);
    }
    let mut map = Pixmap::new(w, h);
    ctx.flush();
    ctx.render(&mut map, &mut Resources::new());
    Surface::toolbar(&map)
}
type Cache = [Option<(Style, Surface)>; 3];
thread_local! {
    static BARS:RefCell<Cache>=const{RefCell::new([None,None,None])};
}
pub fn draw(dc: HDC, e: &Editor, previous: &mut Vec<R>) {
    let buttons = e.buttons();
    if buttons.is_empty() {
        return;
    }
    let (tools, rest) = buttons.split_at(11);
    let (commands, palette) = rest.split_at(7);
    BARS.with_borrow_mut(|bars| {
        for (slot, group) in bars.iter_mut().zip([tools, commands, palette]) {
            let (Some((first, _)), Some((last, _))) = (group.first(), group.last()) else {
                continue;
            };
            let bounds = R::new(
                first.x,
                first.y,
                last.right() - first.x,
                last.bottom() - first.y,
            )
            .pad(14);
            let style = Style {
                cell: first.w,
                active: group.iter().map(|x| x.1).find(|a| {
                    *a == Action::Tool(e.tool)
                        || *a == Action::Color && e.palette
                        || *a == Action::Swatch(e.color)
                }),
                color: e.color,
                hover: e.hover.filter(|h| group.iter().any(|(_, a)| a == h)),
            };
            if slot.as_ref().is_none_or(|(s, _)| *s != style) {
                *slot = raster(group, bounds, style).map(|bar| (style, bar));
            }
            if let Some((_, surface)) = slot {
                previous.push(bounds);
                surface.overlay(dc, bounds);
            }
        }
    });
}
#[cfg(test)]
#[test]
fn tool_paths_are_valid() {
    let b = R::new(0, 0, 1280, 800);
    for (_, a) in Editor::new(b, b, b).buttons() {
        if a != Action::Color {
            assert!(BezPath::from_svg(path(a)).is_ok(), "{a:?}");
        }
    }
}
