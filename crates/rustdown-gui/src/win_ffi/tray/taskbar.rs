//! Per-session shell identity and monitor work area for egui-owned windows.
use super::{icon::Badge, wide};
use image::{Rgba, RgbaImage};
use std::sync::Arc;
use windows::Win32::{
    Storage::EnhancedStorage::{PKEY_AppUserModel_ID, PKEY_AppUserModel_PreventPinning},
    System::{
        Com::StructuredStorage::{PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0},
        Variant::VT_LPWSTR,
    },
    UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow},
};
use windows_sys::Win32::{
    Foundation::HWND,
    Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow},
    System::Threading::GetCurrentThreadId,
    UI::WindowsAndMessaging::{
        FindWindowW, GetWindowThreadProcessId, ICON_BIG, IsIconic, SW_RESTORE, SWP_NOACTIVATE,
        SWP_NOZORDER, SendMessageW, SetForegroundWindow, SetWindowPos, ShowWindow, WM_SETICON,
    },
};

const DIGITS: [[u8; 7]; 10] = [
    [14, 17, 17, 17, 17, 17, 14],
    [4, 12, 4, 4, 4, 4, 14],
    [14, 17, 1, 2, 4, 8, 31],
    [30, 1, 1, 14, 1, 1, 30],
    [2, 6, 10, 18, 31, 2, 2],
    [31, 16, 16, 30, 1, 1, 30],
    [14, 16, 16, 30, 17, 17, 14],
    [31, 1, 2, 4, 8, 8, 8],
    [14, 17, 17, 14, 17, 17, 14],
    [14, 17, 17, 15, 1, 1, 14],
];

pub(crate) fn icon(host: &str, vnc: bool) -> Arc<egui::IconData> {
    let site = url::Url::parse(host)
        .ok()
        .filter(|u| matches!(u.scheme(), "http" | "https"));
    let number = site
        .as_ref()
        .and_then(url::Url::host_str)
        .unwrap_or(host)
        .trim()
        .parse::<std::net::Ipv4Addr>()
        .ok()
        .map(|ip| ip.octets()[3].to_string())
        .unwrap_or_default();
    let letter = if vnc {
        [17, 17, 17, 17, 17, 10, 4]
    } else {
        [30, 17, 17, 30, 20, 18, 17]
    };
    let bg = if site.is_some() {
        [0, 125, 123, 255]
    } else if vnc {
        [117, 59, 196, 255]
    } else {
        [0, 99, 188, 255]
    };
    let count = number.len().max(1);
    let scale = [0, 7, 5, 3][count];
    let start = (64 - (6 * count - 1) * scale) / 2;
    let image = RgbaImage::from_fn(64, 64, |x, y| {
        let dx = 10u32.saturating_sub(x.min(63 - x));
        let dy = 10u32.saturating_sub(y.min(63 - y));
        if dx * dx + dy * dy > 100 {
            return Rgba([0; 4]);
        }
        if site.is_some() && number.is_empty() {
            let x = x.abs_diff(32);
            let y = y.abs_diff(32);
            let radius = x * x + y * y;
            let meridian = 4 * x * x + y * y;
            let line = radius <= 24 * 24
                && (radius >= 20 * 20 || y <= 2 || (19 * 19..=25 * 25).contains(&meridian));
            return if line { Rgba([255; 4]) } else { Rgba(bg) };
        }
        if x as usize >= start && (11..53).contains(&y) {
            let col = (x as usize - start) / scale;
            if col / 6 < count && col % 6 < 5 {
                let glyph = number
                    .as_bytes()
                    .get(col / 6)
                    .map_or(letter, |n| DIGITS[usize::from(n - b'0')]);
                if glyph[((y - 11) / 6) as usize] & (16 >> (col % 6)) != 0 {
                    return Rgba([255; 4]);
                }
            }
        }
        Rgba(bg)
    });
    Arc::new(egui::IconData {
        rgba: image.into_raw(),
        width: 64,
        height: 64,
    })
}

#[allow(unsafe_code)]
fn identify(hwnd: HWND, id: u64) -> Result<(), String> {
    let name = format!("NotepadDot.Desktop.P{}.T{id}", std::process::id());
    // SAFETY: the calling thread owns this live hidden window. Set shell
    // properties before showing it. No persistent launcher for a transient tab.
    // SHStrDupW returns a COM allocation owned by the VT_LPWSTR variant.
    unsafe {
        let store: IPropertyStore =
            SHGetPropertyStoreForWindow(windows::Win32::Foundation::HWND(hwnd))
                .map_err(|e| format!("PropertyStore · {e}"))?;
        let owned = windows::Win32::UI::Shell::SHStrDupW(&windows::core::HSTRING::from(name))
            .map_err(|e| format!("AppID · {e}"))?;
        let string = PROPVARIANT {
            Anonymous: PROPVARIANT_0 {
                Anonymous: std::mem::ManuallyDrop::new(PROPVARIANT_0_0 {
                    vt: VT_LPWSTR,
                    Anonymous: PROPVARIANT_0_0_0 { pwszVal: owned },
                    ..Default::default()
                }),
            },
        };
        let prevent = PROPVARIANT::from(true);
        store
            .SetValue(&PKEY_AppUserModel_PreventPinning, &raw const prevent)
            .map_err(|e| format!("PreventPinning · {e}"))?;
        store
            .SetValue(&PKEY_AppUserModel_ID, &raw const string)
            .map_err(|e| format!("AppID · {e}"))?;
    }
    Ok(())
}

pub(crate) struct Window(pub(crate) isize, Option<Badge>);

#[allow(unsafe_code)]
fn ours(hwnd: HWND) -> bool {
    // SAFETY: no out-pointer and no foreign window is modified.
    unsafe {
        !hwnd.is_null()
            && GetWindowThreadProcessId(hwnd, std::ptr::null_mut()) == GetCurrentThreadId()
    }
}

impl Window {
    #[allow(unsafe_code)]
    pub(crate) fn bind(title: &str, id: u64) -> Result<Self, String> {
        // SAFETY: the initial title is unique to this process and viewport.
        let hwnd = unsafe { FindWindowW(std::ptr::null(), wide(title).as_ptr()) };
        if !ours(hwnd) {
            return Err("HWND".into());
        }
        identify(hwnd, id)?;
        Ok(Self(hwnd as isize, None))
    }

    #[allow(unsafe_code)]
    pub(crate) fn set_icon(&mut self, icon: &egui::IconData) {
        // Winit supplies the title-bar icon. Explorer also requests ICON_BIG.
        if let Some(image) = RgbaImage::from_raw(icon.width, icon.height, icon.rgba.clone())
            && let Some(badge) = Badge::from_image(&image)
        {
            // SAFETY: the handle stays owned by this viewport until it is replaced or cleared.
            unsafe {
                SendMessageW(
                    self.0 as HWND,
                    WM_SETICON,
                    ICON_BIG as usize,
                    badge.0 as isize,
                );
            }
            self.1 = Some(badge);
        }
    }

    #[allow(unsafe_code)]
    pub(crate) fn fit(&self, reference: isize, fill: bool) -> bool {
        // SAFETY: the calling thread owns the viewport. rcWork uses physical
        // desktop coordinates, also on secondary monitors with a negative origin.
        unsafe {
            let monitor = MonitorFromWindow(reference as HWND, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(monitor, &raw mut info) == 0 {
                return false;
            }
            let work = info.rcWork;
            let w = work.right - work.left;
            let h = work.bottom - work.top;
            let (x, y) = if fill { (0, 0) } else { (w / 10, h / 10) };
            SetWindowPos(
                self.0 as HWND,
                std::ptr::null_mut(),
                work.left + x,
                work.top + y,
                w - x * 2,
                h - y * 2,
                SWP_NOZORDER | SWP_NOACTIVATE,
            ) != 0
        }
    }

    #[allow(unsafe_code)]
    pub(crate) fn focus(hwnd: isize) {
        let hwnd = hwnd as HWND;
        if ours(hwnd) {
            // SAFETY: only restore a live top-level window of this UI thread.
            unsafe {
                if IsIconic(hwnd) != 0 {
                    ShowWindow(hwnd, SW_RESTORE);
                }
                SetForegroundWindow(hwnd);
            }
        }
    }
}

impl Drop for Window {
    #[allow(unsafe_code)]
    fn drop(&mut self) {
        let hwnd = self.0 as HWND;
        if !ours(hwnd) {
            return;
        }
        // SAFETY: release shell properties before egui destroys its own window.
        unsafe {
            if self.1.is_some() {
                SendMessageW(hwnd, WM_SETICON, ICON_BIG as usize, 0);
            }
            if let Ok(store) = SHGetPropertyStoreForWindow::<IPropertyStore>(
                windows::Win32::Foundation::HWND(hwnd),
            ) {
                for key in [PKEY_AppUserModel_ID, PKEY_AppUserModel_PreventPinning] {
                    let _ = store.SetValue(&raw const key, &PROPVARIANT::default());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires Windows shell"]
    #[allow(unsafe_code)]
    fn native_desktop_taskbar_buttons() -> Result<(), Box<dyn std::error::Error>> {
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowRect, WM_GETICON};
        let (parent, _guard) = crate::win_ffi::workspace::test_parent()?;
        let mut host = Window::bind("Notepad. QA", 11)?;
        assert_eq!(host.0, parent);
        host.set_icon(&icon("192.168.0.114", false));
        let hwnd = parent as HWND;
        // SAFETY: this test uses a hidden, thread-owned fixture.
        unsafe {
            assert_ne!(SendMessageW(hwnd, WM_GETICON, ICON_BIG as usize, 0), 0);
            let store: IPropertyStore =
                SHGetPropertyStoreForWindow(windows::Win32::Foundation::HWND(hwnd))?;
            let key = store.GetValue(&PKEY_AppUserModel_ID)?;
            assert_eq!(
                windows::core::BSTR::try_from(&key)?.to_string(),
                format!("NotepadDot.Desktop.P{}.T11", std::process::id())
            );
            assert!(host.fit(parent, true));
            let mut rect = windows_sys::Win32::Foundation::RECT::default();
            GetWindowRect(hwnd, &raw mut rect);
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            GetMonitorInfoW(
                MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST),
                &raw mut info,
            );
            let work = info.rcWork;
            assert_eq!(
                [rect.left, rect.top, rect.right, rect.bottom],
                [work.left, work.top, work.right, work.bottom]
            );
            assert!(host.fit(parent, false));
            GetWindowRect(hwnd, &raw mut rect);
            assert!(rect.top > work.top && rect.bottom < work.bottom);
        }
        Ok(())
    }
    #[test]
    fn ip_badges_only_use_the_final_octet_and_protocol() {
        assert_eq!(
            icon("https://10.0.0.114:44390/page", false),
            icon("http://192.168.1.114", false)
        );
        assert_ne!(icon("https://10.0.0.114", false), icon("10.0.0.114", false));
        assert_ne!(
            icon("https://demo.invalid", false),
            icon("https://10.0.0.114", false)
        );
        assert_eq!(icon("10.0.0.114", true), icon("192.168.1.114", true));
        assert_ne!(icon("10.0.0.114", true), icon("10.0.0.14", true));
        assert_ne!(icon("10.0.0.14", true), icon("10.0.0.14", false));
        assert_ne!(icon("10.0.0.0", false), icon("server", false));
    }
}
