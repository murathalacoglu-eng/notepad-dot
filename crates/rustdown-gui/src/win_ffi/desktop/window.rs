mod motion;
mod paint;
use super::{NAMES, OPTIONS, clipboard, ocr};
use crate::win_ffi::wide;
pub(super) use motion::color_ready;
use std::{
    cell::{Cell, RefCell},
    ptr,
};
use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT},
    Graphics::{
        Dwm::DwmFlush,
        Gdi::{
            GetDC, GetMonitorInfoW, GetPixel, InvalidateRect, MONITOR_DEFAULTTONEAREST,
            MONITORINFO, MonitorFromPoint, ReleaseDC,
        },
    },
    UI::{
        Input::KeyboardAndMouse::{
            GetCapture, ReleaseCapture, SetCapture, SetFocus, VK_BACK, VK_DELETE, VK_DOWN,
            VK_ESCAPE, VK_RETURN, VK_UP,
        },
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, GetClientRect, GetCursorPos, GetForegroundWindow,
            GetSystemMetrics, IDC_ARROW, IDC_CROSS, LWA_ALPHA, LoadCursorW, SM_CXVIRTUALSCREEN,
            SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SW_SHOW, SW_SHOWNOACTIVATE,
            SetCursor, SetForegroundWindow, SetLayeredWindowAttributes, SetTimer, ShowWindow,
            WM_ACTIVATE, WM_CAPTURECHANGED, WM_CHAR, WM_CLOSE, WM_DISPLAYCHANGE, WM_ERASEBKGND,
            WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCDESTROY,
            WM_PAINT, WM_RBUTTONDOWN, WM_SETCURSOR, WM_SYSKEYDOWN, WM_TIMER, WS_EX_LAYERED,
            WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
        },
    },
};

const INPUT: usize = 1;
const VISUAL: usize = 2;
const TIP: usize = 3;
const HISTORY: usize = 4;
const EDGE: usize = 5;
const ROW_COUNT: i32 = 7;
const ROWS: usize = ROW_COUNT as usize;
const ROW: i32 = 42;
const TOP: i32 = 84;
const WIDTH: i32 = 500;
const HEIGHT: i32 = TOP + ROW_COUNT * ROW + 42;

#[derive(Clone, Copy)]
struct Active {
    input: HWND,
    visual: HWND,
    target: isize,
    tool: usize,
    edges: [HWND; 4],
    origin: POINT,
    pending: bool,
    anchor: Option<POINT>,
    mouse: POINT,
    rgb: u32,
}
#[derive(Default)]
struct Menu {
    filter: String,
    selection: usize,
    rows: Vec<(u32, String)>,
}
impl Menu {
    fn reload(&mut self) {
        self.rows = clipboard::items(&self.filter);
        self.selection = 0;
    }
    fn current(&self) -> Option<u32> {
        self.rows.get(self.selection).map(|r| r.0)
    }
    const fn start(&self) -> usize {
        (self.selection + 1).saturating_sub(ROWS)
    }
    fn step(&mut self, up: bool) {
        self.selection = if up {
            self.selection.saturating_sub(1)
        } else {
            (self.selection + 1).min(self.rows.len().saturating_sub(1))
        };
    }
}
thread_local! {
    static ACTIVE:Cell<Option<Active>>=const{Cell::new(None)};
    static MENU:RefCell<Menu>=RefCell::default();
    static NOTE:RefCell<(HWND,String)>=const{RefCell::new((ptr::null_mut(),String::new()))};
}

fn area(a: POINT, b: POINT) -> RECT {
    RECT {
        left: a.x.min(b.x),
        right: a.x.max(b.x),
        top: a.y.min(b.y),
        bottom: a.y.max(b.y),
    }
}
fn dimensions(rect: RECT) -> String {
    format!("{} × {} px", rect.right - rect.left, rect.bottom - rect.top)
}
fn color(rgb: u32, format: usize) -> String {
    let [r, g, b, _] = rgb.to_le_bytes();
    match format {
        1 => format!("rgb({r}, {g}, {b})"),
        2 => {
            let [r, g, b] = [r, g, b].map(|v| f64::from(v) / 255.);
            let max = r.max(g).max(b);
            let min = r.min(g).min(b);
            let delta = max - min;
            let light = (max + min) * 0.5;
            let (hue, saturation) = if delta == 0. {
                (0., 0.)
            } else {
                let hue = if r >= g && r >= b {
                    (g - b) / delta
                } else if g >= b {
                    (b - r) / delta + 2.
                } else {
                    (r - g) / delta + 4.
                };
                (
                    (hue * 60.).rem_euclid(360.),
                    delta / (1. - (light.mul_add(2., -1.)).abs()),
                )
            };
            format!(
                "hsl({hue:.0}, {:.0}%, {:.0}%)",
                100. * saturation,
                100. * light
            )
        }
        _ => format!("#{r:02X}{g:02X}{b:02X}"),
    }
}
fn active_color(rgb: u32) -> String {
    OPTIONS.with_borrow(|s| color(rgb, s.format))
}

#[allow(unsafe_code)]
pub(super) fn cursor() -> POINT {
    let mut p = POINT::default();
    // SAFETY: writable POINT for the duration of this call.
    unsafe {
        GetCursorPos(&raw mut p);
    }
    p
}
#[allow(unsafe_code)]
fn sample(p: POINT) -> u32 {
    // SAFETY: read a single screen pixel, then release the borrowed display DC.
    unsafe {
        let dc = GetDC(ptr::null_mut());
        if dc.is_null() {
            return u32::MAX;
        }
        let rgb = GetPixel(dc, p.x, p.y);
        ReleaseDC(ptr::null_mut(), dc);
        rgb
    }
}
#[allow(unsafe_code)]
pub(super) fn desktop() -> RECT {
    // SAFETY: these metrics include monitors with negative screen coordinates.
    unsafe {
        let left = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let top = GetSystemMetrics(SM_YVIRTUALSCREEN);
        RECT {
            left,
            top,
            right: left + GetSystemMetrics(SM_CXVIRTUALSCREEN),
            bottom: top + GetSystemMetrics(SM_CYVIRTUALSCREEN),
        }
    }
}
#[allow(unsafe_code)]
fn nearby(p: POINT, w: i32, h: i32) -> RECT {
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: the nearest monitor handle and sized info buffer live for this call.
    let ok =
        unsafe { GetMonitorInfoW(MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST), &raw mut info) };
    let bounds = if ok == 0 { desktop() } else { info.rcWork };
    let axis = |v: i32, size: i32, start: i32, end: i32| {
        if v + size + 23 <= end {
            v + 18
        } else {
            (v - size - 18).max(start)
        }
    };
    let left = axis(p.x, w, bounds.left, bounds.right);
    let top = axis(p.y, h, bounds.top, bounds.bottom);
    RECT {
        left,
        top,
        right: left + w,
        bottom: top + h,
    }
}

#[allow(unsafe_code)]
fn create(rect: RECT, kind: usize) -> HWND {
    let mut flags = WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
    if matches!(kind, INPUT | VISUAL) {
        flags |= WS_EX_LAYERED;
    }
    if kind == EDGE {
        flags |= WS_EX_NOACTIVATE;
    }
    if matches!(kind, VISUAL | TIP) {
        flags |= WS_EX_NOACTIVATE | WS_EX_TRANSPARENT;
    }
    // SAFETY: windows belong to the current UI thread. No pointers to Rust
    // state are stored by the subclass, which is detached on WM_NCDESTROY.
    unsafe {
        let hwnd = CreateWindowExW(
            flags,
            wide("STATIC").as_ptr(),
            wide("Notepad.").as_ptr(),
            WS_POPUP,
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null(),
        );
        if hwnd.is_null() {
            return hwnd;
        }
        if SetWindowSubclass(hwnd, Some(handler), kind, 0) == 0
            || kind == INPUT && SetLayeredWindowAttributes(hwnd, 0, 1, LWA_ALPHA) == 0
            || kind == VISUAL && SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA) == 0
        {
            DestroyWindow(hwnd);
            return ptr::null_mut();
        }
        hwnd
    }
}
#[allow(unsafe_code)]
fn destroy(hwnd: HWND) {
    if !hwnd.is_null() {
        // SAFETY: the owner thread takes its handle out of state before destruction.
        unsafe {
            DestroyWindow(hwnd);
        }
    }
}
fn dismiss() {
    let (hwnd, _) = NOTE.take();
    destroy(hwnd);
}
#[allow(unsafe_code)]
pub(super) fn notice(text: &str) {
    dismiss();
    let hwnd = create(nearby(cursor(), 380, 56), TIP);
    if hwnd.is_null() {
        return;
    }
    NOTE.set((hwnd, text.into()));
    // SAFETY: this short-lived status message cannot take focus.
    unsafe {
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        SetTimer(hwnd, 1, 2200, None);
    }
}
#[allow(unsafe_code)]
pub(super) fn close(restore: bool) {
    if let Some(a) = ACTIVE.take() {
        // SAFETY: the active state is already cleared before capture is released.
        unsafe {
            if GetCapture() == a.input {
                ReleaseCapture();
            }
        }
        motion::stop(a);
        destroy(a.visual);
        destroy(a.input);
        MENU.set(Menu::default());
        if restore && a.target != 0 {
            // SAFETY: ask Windows to restore the previously active foreground window.
            unsafe {
                SetForegroundWindow(a.target as HWND);
            }
        }
    }
    dismiss();
}
#[allow(unsafe_code)]
fn repaint(hwnd: HWND) {
    if !hwnd.is_null() {
        // SAFETY: invalidate only an owned surface; WM_PAINT runs on this same thread.
        unsafe {
            InvalidateRect(hwnd, ptr::null(), 0);
        }
    }
}
pub(super) fn refresh() {
    if let Some(a) = ACTIVE.get()
        && a.tool == 3
    {
        MENU.with_borrow_mut(Menu::reload);
        repaint(a.input);
    }
}

#[allow(unsafe_code)]
pub(super) fn start(tool: usize, from_tray: bool) {
    if let Some(a) = ACTIVE.get() {
        close(true);
        if a.tool == tool {
            return;
        }
    }
    dismiss();
    if tool == 3 {
        clipboard::prune();
    }
    let p = cursor();
    let rect = if tool == 3 {
        nearby(p, WIDTH, HEIGHT)
    } else {
        desktop()
    };
    let input = create(rect, if tool == 3 { HISTORY } else { INPUT });
    let visual = if tool == 3 {
        ptr::null_mut()
    } else {
        create(motion::guide_rect(p), VISUAL)
    };
    if input.is_null() || tool != 3 && visual.is_null() {
        destroy(input);
        destroy(visual);
        notice("Araç penceresi açılamadı.");
        return;
    }
    // SAFETY: both surfaces are thread-owned, with the non-interactive visual above
    // the cursor input layer. Neither surface copies the desktop into a bitmap.
    unsafe {
        let a = Active {
            input,
            visual,
            tool,
            // The tray menu temporarily owns the foreground. It is never a paste target.
            target: if from_tray {
                0
            } else {
                GetForegroundWindow() as isize
            },
            edges: [ptr::null_mut(); 4],
            origin: POINT {
                x: rect.left,
                y: rect.top,
            },
            pending: false,
            anchor: None,
            mouse: p,
            rgb: u32::MAX,
        };
        ACTIVE.set(Some(a));
        refresh();
        if matches!(tool, 1 | 2) {
            SetLayeredWindowAttributes(input, 0, 88, LWA_ALPHA);
        }
        ShowWindow(input, SW_SHOW);
        if ACTIVE.get().is_none() {
            return;
        }
        SetForegroundWindow(input);
        SetFocus(input);
        if !visual.is_null() {
            ShowWindow(visual, SW_SHOWNOACTIVATE);
        }
        if GetForegroundWindow() != input {
            close(false);
            notice("Araç etkinleştirilemedi. Yeniden deneyin.");
            return;
        }
        SetTimer(input, 2, 90000, None);
        if tool == 0 {
            motion::start_picker();
        }
    }
}
fn apply(a: Active) {
    let id = MENU.with_borrow(Menu::current);
    if let Some(id) = id {
        clipboard::choose(id, a.target);
    }
}
fn menu_input(a: Active, msg: u32, wp: usize, lp: isize) {
    if msg == WM_LBUTTONUP {
        let y = i32::from((lp >> 16) as i16);
        if (TOP..HEIGHT - 42).contains(&y) {
            let chosen = MENU.with_borrow(|m| {
                m.rows
                    .get(m.start() + ((y - TOP) / ROW) as usize)
                    .map(|row| row.0)
            });
            if let Some(id) = chosen {
                clipboard::choose(id, a.target);
            }
        } else if y < 40 && i32::from(lp as i16) > WIDTH - 55 {
            close(true);
        }
        return;
    }
    if msg == WM_KEYDOWN && wp == usize::from(VK_RETURN) {
        apply(a);
        return;
    }
    MENU.with_borrow_mut(|m| {
        if msg == WM_MOUSEWHEEL {
            m.step((wp as u32).cast_signed() > 0);
        }
        if msg == WM_KEYDOWN {
            match wp as u16 {
                VK_DOWN => m.step(false),
                VK_UP => m.step(true),
                VK_BACK => {
                    m.filter.pop();
                    m.reload();
                }
                VK_DELETE => {
                    if let Some(id) = m.current() {
                        clipboard::remove(id);
                        m.reload();
                    }
                }
                _ => (),
            }
        }
        if msg == WM_CHAR
            && let Some(ch) = char::from_u32(wp as u32)
            && !ch.is_control()
            && m.filter.len() < 120
        {
            m.filter.push(ch);
            m.reload();
        }
    });
    repaint(a.input);
}

#[allow(unsafe_code)]
fn finish(a: Active, p: POINT) {
    close(true);
    // SAFETY: wait for the temporary overlay to leave the desktop composition.
    if a.tool != 1 {
        unsafe {
            let _ = DwmFlush();
        }
    }
    if a.tool == 0 {
        let rgb = sample(p);
        if rgb == u32::MAX {
            notice("Renk okunamadı.");
            return;
        }
        let text = active_color(rgb);
        clipboard::copy(&text, &format!("{text}  ·  Kopyalandı"));
    } else if let Some(from) = a.anchor {
        let rect = area(from, p);
        if a.tool == 1 {
            let text = dimensions(rect);
            clipboard::copy(&text, &format!("{text}  ·  Kopyalandı"));
        } else {
            match ocr::selected(rect) {
                Ok(data) => {
                    notice("Metin okunuyor…");
                    super::recognize(data);
                }
                Err(msg) => notice(msg),
            }
        }
    }
}
// Use the coordinates from the click even if the cursor has moved since that
// event was queued. The input surface starts at the virtual desktop's origin.
fn click_point(origin: POINT, lp: isize) -> POINT {
    POINT {
        x: origin.x + i32::from(lp as i16),
        y: origin.y + i32::from((lp >> 16) as i16),
    }
}

fn process(mut a: Active, msg: u32, wp: usize, lp: isize) -> bool {
    if msg == WM_CLOSE
        || msg == WM_DISPLAYCHANGE
        || msg == WM_RBUTTONDOWN
        || msg == WM_TIMER && wp == 2
        || matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN) && wp == usize::from(VK_ESCAPE)
    {
        close(true);
        return true;
    }
    if msg == WM_ACTIVATE && wp.trailing_zeros() >= 16
        || msg == WM_CAPTURECHANGED && a.anchor.is_some()
    {
        close(false);
        return true;
    }
    if a.tool == 3 {
        if matches!(msg, WM_KEYDOWN | WM_CHAR | WM_MOUSEWHEEL | WM_LBUTTONUP) {
            menu_input(a, msg, wp, lp);
            return true;
        }
    } else if msg == WM_TIMER && wp == motion::FRAME && a.pending {
        motion::draw(a);
        return true;
    } else if msg == WM_MOUSEMOVE {
        motion::schedule(a);
        return true;
    } else if msg == WM_LBUTTONDOWN {
        // SAFETY: retain the drag over the transparent selection and across monitors.
        #[allow(unsafe_code)]
        unsafe {
            SetCapture(a.input);
        }
        a.anchor = Some(click_point(a.origin, lp));
        ACTIVE.set(Some(a));
        motion::draw(a);
        return true;
    } else if msg == WM_LBUTTONUP && a.anchor.is_some() {
        finish(a, click_point(a.origin, lp));
        return true;
    }
    false
}
#[allow(unsafe_code)]
unsafe extern "system" fn handler(
    hwnd: HWND,
    msg: u32,
    wp: usize,
    lp: isize,
    id: usize,
    _data: usize,
) -> isize {
    match msg {
        windows_sys::Win32::UI::WindowsAndMessaging::WM_NCHITTEST
            if id == INPUT || id == HISTORY =>
        {
            return 1;
        }
        windows_sys::Win32::UI::WindowsAndMessaging::WM_NCHITTEST if id == EDGE => return -1,
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            paint::render(hwnd, id);
            return 0;
        }
        WM_TIMER if id == TIP && wp == 1 => {
            dismiss();
            return 0;
        }
        WM_SETCURSOR => {
            // SAFETY: these are shared standard Windows cursors.
            unsafe {
                SetCursor(LoadCursorW(
                    ptr::null_mut(),
                    if id == INPUT { IDC_CROSS } else { IDC_ARROW },
                ));
            }
            return 1;
        }
        WM_NCDESTROY => {
            // SAFETY: detached on the owning thread during final cleanup.
            unsafe {
                RemoveWindowSubclass(hwnd, Some(handler), id);
            }
        }
        _ => {
            if let Some(a) = ACTIVE.get()
                && a.input == hwnd
                && process(a, msg, wp, lp)
            {
                return 0;
            }
        }
    }
    // SAFETY: forward untouched messages back to the original procedure.
    unsafe { DefSubclassProc(hwnd, msg, wp, lp) }
}

#[test]
#[ignore = "requires a Windows desktop"]
fn hidden_tool_surfaces() {
    for kind in [INPUT, VISUAL, HISTORY, TIP, EDGE] {
        let surface = create(
            RECT {
                left: 0,
                top: 0,
                right: WIDTH,
                bottom: HEIGHT,
            },
            kind,
        );
        assert!(!surface.is_null(), "surface {kind}");
        destroy(surface);
    }
}

#[test]
fn quick_drag_uses_button_coordinates_on_offset_monitors() {
    let origin = POINT { x: -1920, y: -300 };
    let packed = |x: isize, y: isize| (y << 16) | x;
    let down = click_point(origin, packed(2100, 220));
    let up = click_point(origin, packed(1800, 330));
    assert_eq!((up.x, up.y), (-120, 30));
    assert_eq!(dimensions(area(down, up)), "300 × 110 px");
}

#[test]
fn formats_and_reverse_drag() {
    assert_eq!(color(0x00ff_9000, 0), "#0090FF");
    assert_eq!(color(0xff, 1), "rgb(255, 0, 0)");
    assert_eq!(color(0xff, 2), "hsl(0, 100%, 50%)");
    assert_eq!(color(0x00ff_ffff, 2), "hsl(0, 0%, 100%)");
    assert_eq!(
        dimensions(area(POINT { x: 240, y: 300 }, POINT { x: -120, y: 90 })),
        "360 × 210 px"
    );
}
