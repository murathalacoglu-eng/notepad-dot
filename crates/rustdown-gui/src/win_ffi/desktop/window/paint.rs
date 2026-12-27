use super::{
    ACTIVE, Active, EDGE, HISTORY, HWND, MENU, NAMES, NOTE, RECT, ROW, ROWS, TIP, TOP, VISUAL,
    active_color, area, dimensions, wide,
};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreateSolidBrush, DT_END_ELLIPSIS, DT_NOPREFIX, DT_SINGLELINE,
    DT_VCENTER, DeleteObject, DrawTextW, EndPaint, FillRect, HDC, HFONT, PAINTSTRUCT, SelectObject,
    SetBkMode, SetTextColor, TRANSPARENT,
};

const INK: u32 = 0x0039_2a1e;
const BLUE: u32 = 0x00b5_600c;
const LIGHT: u32 = 0x00ff_f5e8;
const WHITE: u32 = 0x00ff_ffff;
const MUTED: u32 = 0x0078_6352;
const fn rect(x: i32, y: i32, w: i32, h: i32) -> RECT {
    RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}
#[allow(unsafe_code)]
fn fill(dc: HDC, r: RECT, color: u32) {
    // SAFETY: FillRect uses the temporary brush synchronously.
    unsafe {
        let brush = CreateSolidBrush(color);
        FillRect(dc, &raw const r, brush);
        DeleteObject(brush);
    }
}
struct Font(HFONT);
impl Font {
    #[allow(unsafe_code)]
    fn new(bold: bool) -> Self {
        // SAFETY: the temporary name is only needed during CreateFontW.
        Self(unsafe {
            CreateFontW(
                if bold { -17 } else { -15 },
                0,
                0,
                0,
                if bold { 600 } else { 400 },
                0,
                0,
                0,
                1,
                0,
                0,
                5,
                0,
                wide("Segoe UI").as_ptr(),
            )
        })
    }
}
impl Drop for Font {
    #[allow(unsafe_code)]
    fn drop(&mut self) {
        // SAFETY: this thread owns the font and deselects it after each draw.
        unsafe {
            DeleteObject(self.0);
        }
    }
}
thread_local! {
    static FONTS:[Font;2]=[Font::new(false),Font::new(true)];
}
#[allow(unsafe_code)]
fn text(dc: HDC, mut r: RECT, s: &str, color: u32, bold: bool) {
    let buffer = wide(s);
    let font = FONTS.with(|fonts| fonts[usize::from(bold)].0);
    // SAFETY: the font, paint DC and UTF-16 buffer outlive DrawTextW.
    unsafe {
        let old = SelectObject(dc, font);
        SetTextColor(dc, color);
        SetBkMode(dc, TRANSPARENT.cast_signed());
        DrawTextW(
            dc,
            buffer.as_ptr(),
            -1,
            &raw mut r,
            DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
        SelectObject(dc, old);
    }
}
fn border(dc: HDC, r: RECT, color: u32) {
    let w = r.right - r.left;
    let h = r.bottom - r.top;
    for line in [
        rect(r.left, r.top, w, 2),
        rect(r.left, r.bottom - 2, w, 2),
        rect(r.left, r.top, 2, h),
        rect(r.right - 2, r.top, 2, h),
    ] {
        fill(dc, line, color);
    }
}
fn guide(dc: HDC, a: Active, r: RECT) {
    let label = if a.tool == 0 {
        if a.rgb == u32::MAX {
            NAMES[0].to_owned()
        } else {
            active_color(a.rgb)
        }
    } else if let Some(start) = a.anchor {
        dimensions(area(start, a.mouse))
    } else {
        NAMES[a.tool].to_owned()
    };
    fill(dc, r, WHITE);
    border(dc, r, BLUE);
    let mut left = r.left + 14;
    if a.tool == 0 {
        let swatch = rect(left, r.top + 12, 46, 46);
        fill(dc, swatch, if a.rgb == u32::MAX { LIGHT } else { a.rgb });
        border(dc, swatch, 0x00ef_e4d9);
        left += 58;
    }
    text(
        dc,
        rect(left, r.top + 6, r.right - left - 8, 30),
        &label,
        INK,
        true,
    );
    let hint = if a.tool == 0 {
        "Tıkla ve kopyala  ·  Esc iptal"
    } else if a.anchor.is_some() {
        "Bırak ve kopyala  ·  Esc iptal"
    } else {
        "Alanı sürükleyin  ·  Esc iptal"
    };
    text(
        dc,
        rect(left, r.top + 32, r.right - left - 8, 28),
        hint,
        MUTED,
        false,
    );
}
fn history(dc: HDC, r: RECT) {
    fill(dc, r, WHITE);
    border(dc, r, 0x00d6_c4ad);
    text(dc, rect(18, 4, 350, 36), "Pano geçmişi", INK, true);
    text(dc, rect(r.right - 38, 4, 32, 36), "×", MUTED, true);
    MENU.with_borrow(|m| {
        let search = if m.filter.is_empty() {
            "Aramak için yazın…"
        } else {
            &m.filter
        };
        fill(dc, rect(14, 43, r.right - 28, 34), 0x00fa_f6f1);
        text(dc, rect(24, 43, r.right - 48, 34), search, MUTED, false);
        if m.rows.is_empty() {
            text(
                dc,
                rect(24, TOP + 18, 440, 40),
                if m.filter.is_empty() {
                    "Yeni kopyaladığınız içerikler burada görünecek."
                } else {
                    "Eşleşen kayıt yok."
                },
                MUTED,
                false,
            );
        }
        for (i, (_, title)) in m.rows.iter().skip(m.start()).take(ROWS).enumerate() {
            let y = TOP + ROW * i32::try_from(i).unwrap_or_default();
            let position = m.start() + i;
            if m.selection == position {
                fill(dc, rect(12, y, r.right - 24, ROW), LIGHT);
                fill(dc, rect(12, y + 6, 3, ROW - 12), BLUE);
            }
            text(
                dc,
                rect(24, y, 34, ROW),
                &format!("{:02}", position + 1),
                MUTED,
                false,
            );
            text(dc, rect(60, y, r.right - 82, ROW), title, INK, false);
        }
        text(
            dc,
            rect(18, r.bottom - 40, r.right - 36, 36),
            &format!(
                "{} kayıt    ↑ ↓ Seç    Enter Yapıştır    Del Sil    Esc Kapat",
                m.rows.len()
            ),
            MUTED,
            false,
        );
    });
}
#[allow(unsafe_code)]
pub(super) fn render(hwnd: HWND, kind: usize) {
    let mut ps = PAINTSTRUCT::default();
    let mut r = RECT::default();
    // SAFETY: invoked only from WM_PAINT. BeginPaint and EndPaint are paired
    // on the same UI thread, with no retained device or font handles.
    unsafe {
        let dc = BeginPaint(hwnd, &raw mut ps);
        super::GetClientRect(hwnd, &raw mut r);
        if !dc.is_null() {
            match kind {
                TIP => {
                    fill(dc, r, INK);
                    NOTE.with_borrow(|(_, s)| {
                        text(dc, rect(16, 0, r.right - 32, r.bottom), s, WHITE, false);
                    });
                }
                HISTORY => history(dc, r),
                EDGE => {
                    fill(dc, r, WHITE);
                    let w = r.right - r.left;
                    let h = r.bottom - r.top;
                    fill(dc, rect(1, 1, w - 2, h - 2), 0x00ef_6600);
                }
                VISUAL => {
                    if let Some(a) = ACTIVE.get() {
                        guide(dc, a, r);
                    }
                }
                _ => fill(dc, ps.rcPaint, 0),
            }
        }
        EndPaint(hwnd, &raw const ps);
    }
}
