//! The main HWND owns its notification icon. No second message loop.
mod icon;
use super::wide;
use std::{cell::Cell, ptr};
use windows_sys::Win32::{
    Foundation::{HWND, POINT},
    UI::{
        Shell::{
            DefSubclassProc, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
            RemoveWindowSubclass, SetWindowSubclass, Shell_NotifyIconW,
        },
        WindowsAndMessaging::{
            AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, ICON_SMALL, IsIconic,
            MF_SEPARATOR, MF_STRING, PostMessageW, RegisterWindowMessageW, SW_HIDE, SW_RESTORE,
            SW_SHOW, SendMessageW, SetForegroundWindow, ShowWindow, TPM_RETURNCMD, TPM_RIGHTBUTTON,
            TrackPopupMenu, WM_APP, WM_CLOSE, WM_GETICON, WM_LBUTTONUP, WM_NCDESTROY, WM_NULL,
            WM_RBUTTONUP,
        },
    },
};
const EVENT: u32 = WM_APP + 0x361;
pub(super) const WAKE: u32 = WM_APP + 0x362;
const ID: usize = 0x4e50;
thread_local! {
    static HIDDEN: Cell<isize> = const { Cell::new(0) };
    static EXIT: Cell<isize> = const { Cell::new(0) };
}
fn data(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        ..Default::default()
    }
}
pub(crate) fn exiting(window: isize) -> bool {
    window != 0 && EXIT.replace(0) == window
}
#[allow(unsafe_code)]
pub(crate) fn hide(window: isize) -> bool {
    if window == 0 {
        return false;
    }
    if HIDDEN.get() == window {
        return true;
    }
    let hwnd = window as HWND;
    let mut icon = data(hwnd);
    icon.uFlags = NIF_ICON | NIF_TIP | NIF_MESSAGE;
    icon.uCallbackMessage = EVENT;
    for (dst, src) in icon.szTip.iter_mut().zip("Notepad.".encode_utf16()) {
        *dst = src;
    }
    let badge = icon::Badge::new();
    // SAFETY: this is the UI thread's own window. The dedicated icon lives
    // through NIM_ADD, which copies it. Fall back to the borrowed window icon.
    unsafe {
        icon.hIcon = badge.as_ref().map_or_else(
            || SendMessageW(hwnd, WM_GETICON, ICON_SMALL as usize, 0) as _,
            |badge| badge.0,
        );
        let created = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
        if icon.hIcon.is_null()
            || created == 0
            || SetWindowSubclass(hwnd, Some(callback), ID, created as usize) == 0
        {
            return false;
        }
        if Shell_NotifyIconW(NIM_ADD, &raw const icon) == 0 {
            RemoveWindowSubclass(hwnd, Some(callback), ID);
            return false;
        }
        HIDDEN.set(window);
        ShowWindow(hwnd, SW_HIDE);
    }
    true
}
#[allow(unsafe_code)]
fn detach(hwnd: HWND) {
    HIDDEN.set(0);
    // SAFETY: the icon and subclass are paired with this live HWND.
    unsafe {
        Shell_NotifyIconW(NIM_DELETE, &data(hwnd));
        RemoveWindowSubclass(hwnd, Some(callback), ID);
    }
}
#[allow(unsafe_code)]
pub(crate) fn restore(window: isize) -> bool {
    if window == 0 || HIDDEN.get() != window {
        return false;
    }
    let hwnd = window as HWND;
    detach(hwnd);
    // SAFETY: the owning UI thread restores its existing top-level window.
    unsafe {
        ShowWindow(
            hwnd,
            if IsIconic(hwnd) != 0 {
                SW_RESTORE
            } else {
                SW_SHOW
            },
        );
        SetForegroundWindow(hwnd);
    }
    true
}
#[allow(unsafe_code)]
fn context_menu(hwnd: HWND) -> i32 {
    // SAFETY: menu handles are local and released after synchronous tracking.
    // AppendMenu copies each NUL-terminated label before returning.
    unsafe {
        let mut pos = POINT::default();
        if GetCursorPos(&raw mut pos) == 0 {
            return 0;
        }
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return 0;
        }
        AppendMenuW(menu, MF_STRING, 1, wide(tr!("Open", "Aç")).as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
        AppendMenuW(menu, MF_STRING, 2, wide(tr!("Exit", "Çıkış")).as_ptr());
        SetForegroundWindow(hwnd);
        let picked = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            pos.x,
            pos.y,
            0,
            hwnd,
            ptr::null(),
        );
        DestroyMenu(menu);
        PostMessageW(hwnd, WM_NULL, 0, 0);
        picked
    }
}
#[allow(unsafe_code)]
unsafe extern "system" fn callback(
    hwnd: HWND,
    msg: u32,
    wp: usize,
    lp: isize,
    _id: usize,
    created: usize,
) -> isize {
    let window = hwnd as isize;
    if msg == WAKE {
        restore(window);
        return 0;
    }
    if msg == EVENT && wp == 1 {
        let action = match lp as u32 {
            WM_LBUTTONUP => 1,
            WM_RBUTTONUP => context_menu(hwnd),
            _ => 0,
        };
        if action != 0 && restore(window) && action == 2 {
            EXIT.set(window);
            // SAFETY: route through the normal close flow, including save prompts.
            unsafe {
                PostMessageW(hwnd, WM_CLOSE, 0, 0);
            }
        }
        return 0;
    }
    if msg == WM_NCDESTROY {
        detach(hwnd);
    } else if msg as usize == created {
        // Explorer restarted and discarded the icon. Avoid stranding a hidden editor.
        restore(window);
    }
    // SAFETY: forward unchanged arguments through the subclass chain.
    unsafe { DefSubclassProc(hwnd, msg, wp, lp) }
}
