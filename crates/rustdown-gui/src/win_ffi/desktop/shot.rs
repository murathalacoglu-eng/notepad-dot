//! Local, user-invoked screen selection. No capture runs while idle.
mod icons;
mod model;
mod output;
mod paint;
mod surface;
#[cfg(test)]
mod tests;
use super::{OPTIONS, window};
use crate::win_ffi::wide;
use model::{Action, Editor, P, R, Tool};
pub(super) use output::finish;
use std::{
    cell::{Cell, RefCell},
    ptr,
};
use surface::Surface;
use windows_sys::Win32::{
    Foundation::{HWND, POINT},
    Graphics::Gdi::{
        BeginPaint, EndPaint, GetMonitorInfoW, InvalidateRect, MONITOR_DEFAULTTONEAREST,
        MONITORINFO, MonitorFromPoint, PAINTSTRUCT,
    },
    UI::{
        Input::KeyboardAndMouse::{
            GetCapture, GetKeyState, ReleaseCapture, SetCapture, SetFocus, VK_A, VK_C, VK_CONTROL,
            VK_ESCAPE, VK_P, VK_RETURN, VK_S, VK_SHIFT, VK_X, VK_Y, VK_Z,
        },
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, GetForegroundWindow, IDC_CROSS, IDC_HAND, IDC_SIZEALL,
            IDC_SIZENESW, IDC_SIZENS, IDC_SIZENWSE, IDC_SIZEWE, LoadCursorW, SW_SHOW,
            SW_SHOWNOACTIVATE, SetCursor, SetForegroundWindow, ShowWindow, WM_ACTIVATE, WM_CHAR,
            WM_CLOSE, WM_DISPLAYCHANGE, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDBLCLK,
            WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCDESTROY, WM_NCHITTEST,
            WM_NCLBUTTONDBLCLK, WM_NCRBUTTONUP, WM_PAINT, WM_RBUTTONUP, WM_SETCURSOR,
            WM_SYSKEYDOWN, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
        },
    },
};
const EDIT: usize = 41;
const PIN: usize = 42;
struct Session {
    hwnd: HWND,
    target: HWND,
    origin: P,
    source: Surface,
    buffer: Surface,
    editor: Editor,
    previous: Vec<R>,
}
thread_local! {
    static SESSION:RefCell<Option<Session>>=const{RefCell::new(None)};
    static LAST:Cell<Option<R>>=const{Cell::new(None)};
    static PINS:RefCell<Vec<(HWND,Surface)>>=const{RefCell::new(Vec::new())};
}
pub(super) fn active() -> bool {
    SESSION.with_borrow(Option::is_some)
}
#[allow(unsafe_code)]
fn create(r: R, kind: usize) -> HWND {
    // SAFETY: top-level STATIC window and its subclass live on the main UI thread.
    unsafe {
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            wide("STATIC").as_ptr(),
            wide("Notepad. · Ekran görüntüsü").as_ptr(),
            WS_POPUP,
            r.x,
            r.y,
            r.w,
            r.h,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null(),
        );
        if !hwnd.is_null() && SetWindowSubclass(hwnd, Some(handler), kind, 0) == 0 {
            DestroyWindow(hwnd);
            return ptr::null_mut();
        }
        hwnd
    }
}
#[allow(unsafe_code)]
fn update_view(editor: &mut Editor, p: P, origin: P) {
    #[link(name = "shcore.dll", kind = "raw-dylib", modifiers = "+verbatim")]
    unsafe extern "system" {
        fn GetDpiForMonitor(
            monitor: windows_sys::Win32::Graphics::Gdi::HMONITOR,
            kind: i32,
            x: *mut u32,
            y: *mut u32,
        ) -> i32;
    }
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let point = POINT {
        x: p.x + origin.x,
        y: p.y + origin.y,
    };
    // SAFETY: the handle comes from the nearest monitor and all outputs are local.
    unsafe {
        let monitor = MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST);
        if GetMonitorInfoW(monitor, &raw mut info) == 0 {
            return;
        }
        let (mut x, mut y) = (96, 96);
        if GetDpiForMonitor(monitor, 0, &raw mut x, &raw mut y) == 0 {
            editor.dpi = x.clamp(96, 288).cast_signed();
        }
    }
    let r = info.rcMonitor;
    editor.view = R::new(
        r.left - origin.x,
        r.top - origin.y,
        r.right - r.left,
        r.bottom - r.top,
    );
}
#[allow(unsafe_code)]
pub(super) fn start(full: bool) {
    if active() || output::busy() {
        window::notice("Önceki işlem sürüyor.");
        return;
    }
    let settings = OPTIONS.with_borrow(|s| s.capture.clone());
    let rect = window::desktop();
    let desktop = R::new(
        rect.left,
        rect.top,
        rect.right - rect.left,
        rect.bottom - rect.top,
    );
    let Some(source) = Surface::freeze(desktop, settings.cursor) else {
        window::notice("Ekran okunamadı.");
        return;
    };
    if full {
        output::send(source, Action::Quick, settings, 96);
        return;
    }
    let Some(buffer) = Surface::new(desktop.w, desktop.h) else {
        window::notice("Görüntü için bellek yetersiz.");
        return;
    };
    let origin = desktop.at();
    let p = window::cursor();
    let last = if settings.remember {
        LAST.get().unwrap_or_default().fit(source.bounds)
    } else {
        R::default()
    };
    let mut editor = Editor::new(source.bounds, source.bounds, last);
    let at = if editor.valid() {
        last.mid()
    } else {
        P::new(p.x - origin.x, p.y - origin.y)
    };
    update_view(&mut editor, at, origin);
    let hwnd = create(desktop, EDIT);
    if hwnd.is_null() {
        window::notice("Seçim penceresi açılamadı.");
        return;
    }
    // SAFETY: store session before showing, because activation can synchronously dispatch messages.
    unsafe {
        SESSION.set(Some(Session {
            hwnd,
            target: GetForegroundWindow(),
            origin,
            previous: vec![source.bounds],
            source,
            buffer,
            editor,
        }));
        ShowWindow(hwnd, SW_SHOW);
        if active() {
            SetForegroundWindow(hwnd);
            SetFocus(hwnd);
        }
        if GetForegroundWindow() != hwnd {
            close(false);
            window::notice("Seçim etkinleştirilemedi.");
        }
    }
}
#[allow(unsafe_code)]
fn close(restore: bool) {
    if let Some(s) = SESSION.take() {
        // SAFETY: take state before nested window messages can arrive.
        unsafe {
            if GetCapture() == s.hwnd {
                ReleaseCapture();
            }
            DestroyWindow(s.hwnd);
            if restore && !s.target.is_null() {
                SetForegroundWindow(s.target);
            }
        }
    }
}
#[allow(unsafe_code)]
pub(super) fn shutdown() {
    close(false);
    for (hwnd, _) in PINS.take() {
        // SAFETY: these are our own UI-thread windows.
        unsafe {
            DestroyWindow(hwnd);
        }
    }
}
#[allow(unsafe_code)]
fn pin(image: Surface, p: P) {
    let hwnd = create(R::new(p.x, p.y, image.bounds.w, image.bounds.h), PIN);
    if hwnd.is_null() {
        window::notice("Sabitleme başarısız.");
        return;
    }
    PINS.with_borrow_mut(|pins| pins.push((hwnd, image)));
    // SAFETY: keep previous app in the foreground.
    unsafe {
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
    window::notice("Sabitlendi · Sağ tıkla kapat");
}
fn perform(a: Action) {
    if a == Action::Close {
        close(true);
        return;
    }
    let result = SESSION.with_borrow(|session| {
        let s = session.as_ref()?;
        let r = s.editor.area;
        let out = paint::export(&s.source, &s.buffer, &s.editor)?;
        Some((out, r, s.origin.offset(r.x, r.y), s.editor.dpi))
    });
    if let Some((image, r, origin, dpi)) = result {
        let settings = OPTIONS.with_borrow(|s| s.capture.clone());
        LAST.set(settings.remember.then_some(r));
        close(true);
        if a == Action::Pin {
            pin(image, origin);
        } else {
            output::send(image, a, settings, dpi);
        }
    }
}

#[allow(unsafe_code)]
fn key_down(vk: u16) -> bool {
    // SAFETY: reads the modifier state of this UI thread's message queue.
    unsafe { GetKeyState(i32::from(vk)) < 0 }
}
fn key(e: &mut Editor, vk: u16) -> Option<Action> {
    if vk == VK_ESCAPE {
        return Some(Action::Close);
    }
    if vk == VK_RETURN && e.typing {
        e.commit();
        return None;
    }
    if key_down(VK_CONTROL) {
        let action = match vk {
            VK_C => Action::Copy,
            VK_X => Action::Close,
            VK_S if key_down(VK_SHIFT) => Action::Save,
            VK_S => Action::Quick,
            VK_Z => Action::Undo,
            VK_Y => Action::Redo,
            VK_P => Action::Print,
            VK_A => {
                e.area = e.bounds;
                return None;
            }
            _ => return None,
        };
        return e.choose(action);
    }
    if vk == VK_RETURN && e.valid() {
        return Some(Action::Copy);
    }
    None
}

#[allow(unsafe_code)]
fn input(hwnd: HWND, msg: u32, wp: usize, lp: isize) {
    let p = P::new(i32::from(lp as i16), i32::from((lp >> 16) as i16));
    // SAFETY: only the foreground selection window captures a left-button drag.
    unsafe {
        if msg == WM_LBUTTONDOWN {
            SetCapture(hwnd);
        }
        if msg == WM_LBUTTONUP && GetCapture() == hwnd {
            ReleaseCapture();
        }
    }
    let mut dirty = true;
    let result = SESSION.with_borrow_mut(|s| {
        let session = s.as_mut()?;
        let e = &mut session.editor;
        match msg {
            WM_LBUTTONDOWN => {
                update_view(e, p, session.origin);
                e.down(
                    p,
                    key_down(VK_CONTROL) || OPTIONS.with_borrow(|o| o.capture.auto_copy),
                );
            }
            WM_LBUTTONUP => {
                if e.selecting() {
                    update_view(e, p, session.origin);
                }
                return e.up(p);
            }
            WM_MOUSEMOVE => dirty = e.motion(p),
            WM_MOUSEWHEEL => {
                e.width =
                    (e.width + if (wp as u32).cast_signed() > 0 { 1 } else { -1 }).clamp(1, 24);
            }
            WM_KEYDOWN | WM_SYSKEYDOWN => return key(e, wp as u16),
            WM_CHAR => {
                if !key_down(VK_CONTROL)
                    && let Some(c) = char::from_u32(wp as u32)
                {
                    e.character(c);
                }
            }
            _ => (),
        }
        None
    });
    if let Some(a) = result {
        perform(a);
    } else if dirty {
        // SAFETY: invalidation combines queued input before the next paint.
        unsafe {
            InvalidateRect(hwnd, ptr::null(), 0);
        }
    }
}
fn pointer() -> *const u16 {
    SESSION.with_borrow(|s| {
        let Some(s) = s else {
            return IDC_CROSS;
        };
        let e = &s.editor;
        if e.hover.is_some() {
            return IDC_HAND;
        }
        match e.area.handle(e.mouse).filter(|_| e.valid()) {
            Some(0 | 4) => IDC_SIZENWSE,
            Some(2 | 6) => IDC_SIZENESW,
            Some(1 | 5) => IDC_SIZENS,
            Some(_) => IDC_SIZEWE,
            None if e.tool == Tool::Move && e.area.has(e.mouse) => IDC_SIZEALL,
            None => IDC_CROSS,
        }
    })
}
#[allow(unsafe_code)]
fn paint_window(hwnd: HWND, kind: usize) {
    let mut ps = PAINTSTRUCT::default();
    // SAFETY: WM_PAINT supplies a valid update region and matched Begin/EndPaint.
    unsafe {
        let dc = BeginPaint(hwnd, &raw mut ps);
        if !dc.is_null() {
            if kind == PIN {
                PINS.with_borrow(|pins| {
                    if let Some((_, image)) = pins.iter().find(|(h, _)| *h == hwnd) {
                        image.blit(dc, P::default(), image.bounds);
                    }
                });
            } else {
                SESSION.with_borrow_mut(|state| {
                    if let Some(s) = state {
                        paint::render(&s.source, &s.buffer, &s.editor, &mut s.previous);
                        s.buffer.blit(dc, P::default(), s.buffer.bounds);
                    }
                });
            }
        }
        EndPaint(hwnd, &raw const ps);
    }
}

#[allow(unsafe_code)]
unsafe extern "system" fn handler(
    hwnd: HWND,
    msg: u32,
    wp: usize,
    lp: isize,
    kind: usize,
    _data: usize,
) -> isize {
    match msg {
        WM_NCDESTROY => {
            if kind == PIN {
                PINS.with_borrow_mut(|pins| pins.retain(|(h, _)| *h != hwnd));
            }
            // SAFETY: detach on the original owning thread.
            unsafe {
                RemoveWindowSubclass(hwnd, Some(handler), kind);
            }
        }
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            paint_window(hwnd, kind);
            return 0;
        }
        WM_NCHITTEST => return if kind == PIN { 2 } else { 1 },
        WM_CLOSE | WM_NCRBUTTONUP | WM_NCLBUTTONDBLCLK if kind == PIN => {
            // SAFETY: explicitly dismiss this pinned surface.
            unsafe {
                DestroyWindow(hwnd);
            }
            return 0;
        }
        _ if kind == PIN => (),
        WM_ACTIVATE if wp.trailing_zeros() >= 16 => {
            close(false);
            return 0;
        }
        WM_DISPLAYCHANGE | WM_CLOSE | WM_RBUTTONUP => {
            close(true);
            return 0;
        }
        WM_SETCURSOR => {
            // SAFETY: load a shared built-in Windows cursor.
            unsafe {
                SetCursor(LoadCursorW(ptr::null_mut(), pointer()));
            }
            return 1;
        }
        WM_LBUTTONDBLCLK | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_MOUSEMOVE | WM_MOUSEWHEEL
        | WM_KEYDOWN | WM_SYSKEYDOWN | WM_CHAR => {
            input(
                hwnd,
                if msg == WM_LBUTTONDBLCLK {
                    WM_LBUTTONDOWN
                } else {
                    msg
                },
                wp,
                lp,
            );
            return 0;
        }
        _ => (),
    }
    // SAFETY: forward unhandled messages unchanged.
    unsafe { DefSubclassProc(hwnd, msg, wp, lp) }
}
