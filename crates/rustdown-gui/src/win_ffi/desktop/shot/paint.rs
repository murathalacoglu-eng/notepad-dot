use super::{
    model::{Action, Editor, Mark, P, R, Tool},
    surface::Surface,
};
use crate::win_ffi::wide;
use windows_sys::Win32::{
    Foundation::{POINT, RECT},
    Graphics::Gdi::{
        CreateFontW, CreatePen, CreateSolidBrush, DT_CENTER, DT_NOPREFIX, DT_SINGLELINE,
        DT_VCENTER, DeleteObject, DrawTextW, FillRect, HDC, IntersectClipRect, PS_SOLID, Polyline,
        RestoreDC, SaveDC, SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
    },
};
const INK: u32 = 0x0039_2818;
const BLUE: u32 = 0x00db_6910;
const WHITE: u32 = 0x00ff_ffff;
impl R {
    pub const fn native(self) -> RECT {
        RECT {
            left: self.x,
            top: self.y,
            right: self.right(),
            bottom: self.bottom(),
        }
    }
}
#[allow(unsafe_code)]
pub fn fill(dc: HDC, r: R, c: u32) {
    let rect = r.native();
    // SAFETY: FillRect borrows the brush synchronously.
    unsafe {
        let brush = CreateSolidBrush(c);
        FillRect(dc, &raw const rect, brush);
        DeleteObject(brush);
    }
}
fn frame(dc: HDC, r: R, c: u32, w: i32) {
    for side in [
        R::new(r.x, r.y, r.w, w),
        R::new(r.x, r.bottom() - w, r.w, w),
        R::new(r.x, r.y, w, r.h),
        R::new(r.right() - w, r.y, w, r.h),
    ] {
        fill(dc, side, c);
    }
}
#[allow(unsafe_code)]
pub(super) fn label(dc: HDC, r: R, s: &str, c: u32, size: i32, center: bool) {
    let mut rect = r.native();
    let mut flags = DT_SINGLELINE | DT_NOPREFIX | DT_VCENTER;
    if center {
        flags |= DT_CENTER;
    }
    let face = wide("Segoe UI");
    // SAFETY: the local font remains selected only for the duration of DrawTextW.
    unsafe {
        let font = CreateFontW(-size, 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, 4, 0, face.as_ptr());
        let old = SelectObject(dc, font);
        SetBkMode(dc, TRANSPARENT.cast_signed());
        SetTextColor(dc, c);
        DrawTextW(dc, wide(s).as_ptr(), -1, &raw mut rect, flags);
        SelectObject(dc, old);
        DeleteObject(font);
    }
}
#[allow(unsafe_code)]
fn line(dc: HDC, points: &[P], c: u32, w: i32) {
    let mut pts: Vec<_> = points.iter().map(|p| POINT { x: p.x, y: p.y }).collect();
    if pts.len() == 1 {
        pts.push(POINT {
            x: pts[0].x + 1,
            y: pts[0].y,
        });
    }
    // SAFETY: GDI reads only the local POINT array. The previous pen is restored.
    unsafe {
        let pen = CreatePen(PS_SOLID, w, c);
        let old = SelectObject(dc, pen);
        Polyline(
            dc,
            pts.as_ptr(),
            i32::try_from(pts.len()).unwrap_or_default(),
        );
        SelectObject(dc, old);
        DeleteObject(pen);
    }
}
fn arrow(dc: HDC, a: P, b: P, c: u32, w: i32) {
    let angle = f64::from(b.y - a.y).atan2(f64::from(b.x - a.x));
    let length = f64::from(6 + w * 3);
    let arm = |d: f64| {
        b.offset(
            -((angle + d).cos() * length) as i32,
            -((angle + d).sin() * length) as i32,
        )
    };
    line(dc, &[a, b], c, w);
    line(dc, &[arm(0.48), b, arm(-0.48)], c, w);
}

fn mark(dc: HDC, stroke: &Mark, area: R, editing: bool) {
    let a = stroke.points[0];
    let b = stroke.end;
    let r = R::between(area.clamp(a), area.clamp(b));
    match stroke.tool {
        Tool::Move => (),
        Tool::Pen => line(dc, &stroke.points, stroke.color, stroke.width),
        Tool::Line => line(dc, &[a, b], stroke.color, stroke.width),
        Tool::Arrow => arrow(dc, a, b, stroke.color, stroke.width),
        Tool::Box => frame(dc, R::between(a, b), stroke.color, stroke.width),
        Tool::Text => {
            let size = 16 + stroke.width * 2;
            let s = if editing {
                format!("{}|", stroke.text)
            } else {
                stroke.text.clone()
            };
            label(
                dc,
                R::new(a.x, a.y, area.w, size + 6),
                &s,
                stroke.color,
                size,
                false,
            );
        }
        Tool::Marker => {
            if r.w > 0
                && r.h > 0
                && let Some(sw) = Surface::new(1, 1)
            {
                fill(sw.dc, sw.bounds, stroke.color);
                sw.tint(dc, r, sw.bounds, 104);
            }
        }
        Tool::Mosaic => {
            if r.w > 0 && r.h > 0 {
                Surface::mosaic(dc, r);
            }
        }
    }
}

#[allow(unsafe_code)]
fn selection(screen: &Surface, buffer: &Surface, e: &Editor, editing: bool) -> bool {
    let r = e.area;
    if !screen.blit(buffer.dc, r.at(), r) {
        return false;
    }
    // SAFETY: restore the clip and other drawing attributes before drawing chrome.
    unsafe {
        let old = SaveDC(buffer.dc);
        IntersectClipRect(buffer.dc, r.x, r.y, r.right(), r.bottom());
        for (i, m) in e.marks.iter().enumerate() {
            mark(
                buffer.dc,
                m,
                r,
                editing && e.typing && i + 1 == e.marks.len(),
            );
        }
        RestoreDC(buffer.dc, old);
    }
    true
}
pub fn export(screen: &Surface, buffer: &Surface, e: &Editor) -> Option<Surface> {
    if !e.valid() || !selection(screen, buffer, e, false) {
        return None;
    }
    let out = Surface::new(e.area.w, e.area.h)?;
    buffer.blit(out.dc, P::default(), e.area).then_some(out)
}

fn badge(dc: HDC, r: R, s: &str) {
    fill(dc, r, INK);
    label(dc, r, s, WHITE, (r.h * 5 / 9).min(24), true);
}
// Keep the dimmed desktop in the back buffer. During a drag only restore
// exposed strips and the previous handles, badges and toolbars.
fn restore(screen: &Surface, dc: HDC, r: R, clear: R) {
    let a = screen.bounds.clamp(r.at());
    let b = screen.bounds.clamp(P::new(r.right(), r.bottom()));
    let clipped = R::between(a, b);
    let left = clear.x.clamp(a.x, b.x);
    let right = clear.right().clamp(a.x, b.x);
    let top = clear.y.clamp(a.y, b.y);
    let bottom = clear.bottom().clamp(a.y, b.y);
    for part in [
        R::new(a.x, a.y, clipped.w, top - a.y),
        R::new(a.x, bottom, clipped.w, b.y - bottom),
        R::new(a.x, top, left - a.x, bottom - top),
        R::new(right, top, b.x - right, bottom - top),
    ] {
        if part.w > 0 && part.h > 0 {
            fill(dc, part, 0x0018_100a);
            screen.tint(dc, part, part, 132);
        }
    }
}
pub fn render(screen: &Surface, buffer: &Surface, e: &Editor, previous: &mut Vec<R>) {
    let dc = buffer.dc;
    let clear = if e.valid() { e.area } else { R::default() };
    for r in previous.drain(..) {
        restore(screen, dc, r, clear);
    }
    if !e.valid() {
        let panel = R::new(e.view.mid().x - 193, e.view.y + 32, 386, 42).fit(e.view);
        previous.push(panel);
        badge(dc, panel, "Alan seçmek için sürükleyin    ·    Esc  İptal");
        return;
    }
    selection(screen, buffer, e, true);
    let r = e.area;
    previous.push(r.pad(5));
    frame(dc, r.pad(1), WHITE, 1);
    frame(dc, r.pad(3), BLUE, 2);
    for p in r.handles() {
        let knob = R::new(p.x - 4, p.y - 4, 9, 9);
        fill(dc, knob, WHITE);
        frame(dc, knob, BLUE, 2);
    }
    let cell = e.cell();
    let badge_y = if r.y >= e.view.y + cell {
        r.y - cell
    } else {
        r.y + 8
    };
    let info = R::new(r.x, badge_y, cell * 4, cell * 7 / 10).fit(e.view);
    previous.push(info);
    badge(dc, info, &format!("{} × {} px", r.w, r.h));
    super::icons::draw(dc, e, previous);
    if let Some(action) = e.hover
        && let Some((button, _)) = e.buttons().into_iter().find(|x| x.1 == action)
    {
        let width = (i32::try_from(action.hint().chars().count()).unwrap_or(20) + 4) * cell / 5;
        let height = cell * 7 / 10;
        let hint = if matches!(
            action,
            Action::Tool(_) | Action::Color | Action::Undo | Action::Redo | Action::Swatch(_)
        ) {
            let x = if button.right() + width + 16 <= e.view.right() {
                button.right() + 14
            } else {
                button.x - width - 14
            };
            R::new(x, button.mid().y - height / 2, width, height)
        } else {
            let y = if button.bottom() + height + 16 <= e.view.bottom() {
                button.bottom() + 14
            } else {
                button.y - height - 14
            };
            R::new(button.mid().x - width / 2, y, width, height)
        }
        .fit(e.view);
        previous.push(hint);
        badge(dc, hint, action.hint());
    } else if e.tool != Tool::Move && !e.selecting() {
        let tip = if e.typing {
            "Metin yazın  ·  Enter ile bitirin".into()
        } else {
            format!("Tekerlek  ·  Kalınlık {} px", e.width)
        };
        let hint = R::new(e.view.mid().x - 113, e.view.bottom() - 44, 226, 28);
        previous.push(hint);
        badge(dc, hint, &tip);
    }
}
