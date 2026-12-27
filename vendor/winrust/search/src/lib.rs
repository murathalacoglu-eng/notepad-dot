#![allow(unsafe_op_in_unsafe_fn)]
// Adapted from WinRust v0.9.0 under the MIT license. See ../README.md.
mod launcher_edit;
use launcher_edit as editor;
mod local;
mod quick;
mod recent;
mod run;
use editor::{chip, history_h};
use std::{
    cell::RefCell,
    collections::HashMap,
    fs,
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
    time::Instant,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{
        Dwm::DwmSetWindowAttribute,
        Gdi::*,
        GdiPlus::{
            FillModeAlternate, GdipAddPathArc, GdipClosePathFigure, GdipCreateFromHDC,
            GdipCreatePath, GdipCreateSolidFill, GdipDeleteBrush, GdipDeleteGraphics,
            GdipDeletePath, GdipFillPath, GdipSetSmoothingMode, GdiplusStartup,
            GdiplusStartupInput, GpBrush, GpGraphics, GpPath, GpSolidFill, SmoothingModeAntiAlias,
        },
    },
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Input::KeyboardAndMouse::*,
        Shell::{
            FO_DELETE, FOF_ALLOWUNDO, FOF_NOERRORUI, FOF_SILENT, SHFILEINFOW, SHFILEOPSTRUCTW,
            SHFileOperationW, SHGFI_ICON, SHGFI_LARGEICON, SHGFI_USEFILEATTRIBUTES, SHGetFileInfoW,
            ShellExecuteW,
        },
        WindowsAndMessaging::*,
    },
};
pub use winrust_common::extract::serve_filter;

use winrust_common::content;
use winrust_common::style::{pal, style, ui_face};
mod bridge;
mod clipboard;
mod format;
mod ime;
mod input;
mod launch;
mod lifecycle;
mod menu;
mod render;
mod state;
mod wndproc;
pub use bridge::*;
use clipboard::*;
use format::*;
use ime::*;
use input::*;
use launch::*;
use lifecycle::*;
use menu::*;
use render::*;
use state::*;
use wndproc::*;

fn event_loop() {
    unsafe {
        let dc = GetDC(null_mut());
        let scale = GetDeviceCaps(dc, LOGPIXELSX as i32) as f32 / 96.0;
        ReleaseDC(null_mut(), dc);

        let (mut token, mut input): (usize, GdiplusStartupInput) = (0, zeroed());
        input.GdiplusVersion = 1;
        GdiplusStartup(&mut token, &input, null_mut());

        let hi = GetModuleHandleW(null());
        let cls = wide("NotepadDot.Search");
        RegisterClassW(&WNDCLASSW {
            style: CS_DROPSHADOW | CS_DBLCLKS,
            lpfnWndProc: Some(wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hi,
            hIcon: null_mut(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: cls.as_ptr(),
        });
        let main = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            cls.as_ptr(),
            wide(launcher_title()).as_ptr(),
            WS_POPUP,
            0,
            0,
            10,
            10,
            null_mut(),
            null_mut(),
            hi,
            null(),
        );
        if main.is_null() {
            return;
        }
        st(|s| s.scale = scale);
        apply_style(main);
        bridge::ready(main);
        winrust_common::apps::refresh_if_older(std::time::Duration::ZERO);
        let mut msg: MSG = zeroed();
        while winrust_common::msg::next(&mut msg) {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
