//! The Win32 calls behind file association, single instance, the
//! frameless window's DWM styling and its icon.
//!
//! Every `unsafe` block of the Windows integration lives here (besides
//! `cli::attach_parent_console`); each wrapper is a thin function with
//! `SAFETY` notes and a safe signature.  Registry access goes through the
//! safe `winreg` crate instead.

use std::{
    fs::File,
    io,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    ptr,
    time::Duration,
};

#[allow(unsafe_code)]
pub(crate) fn logical_drives() -> Vec<String> {
    // SAFETY: GetLogicalDrives takes no arguments and returns a drive mask.
    let mask = unsafe { windows_sys::Win32::Storage::FileSystem::GetLogicalDrives() };
    (0u8..26)
        .filter(|n| mask & (1u32 << n) != 0)
        .map(|n| format!("{}:\\", char::from(b'A' + n)))
        .collect()
}

#[allow(unsafe_code)]
pub(crate) fn file_local_date(ms: u64) -> Option<String> {
    use windows_sys::Win32::{
        Foundation::SYSTEMTIME,
        System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime},
    };
    let t = ms
        .checked_mul(10000)?
        .checked_add(116_444_736_000_000_000)?;
    let file = FILETIME {
        dwLowDateTime: t as u32,
        dwHighDateTime: (t >> 32) as u32,
    };
    let mut utc = SYSTEMTIME::default();
    let mut local = SYSTEMTIME::default();
    // SAFETY: all buffers are distinct, live structs. Null selects the system time zone.
    unsafe {
        if FileTimeToSystemTime(&raw const file, &raw mut utc) == 0
            || SystemTimeToTzSpecificLocalTime(ptr::null(), &raw const utc, &raw mut local) == 0
        {
            return None;
        }
    }
    Some(format!(
        "{:02}.{:02}.{} {:02}:{:02}",
        local.wDay, local.wMonth, local.wYear, local.wHour, local.wMinute
    ))
}

use windows_sys::Win32::{
    Foundation::{ERROR_PIPE_CONNECTED, FILETIME, GlobalFree, HWND, INVALID_HANDLE_VALUE, POINT},
    Graphics::Dwm::{
        DWM_WINDOW_CORNER_PREFERENCE, DWMWA_USE_IMMERSIVE_DARK_MODE,
        DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmExtendFrameIntoClientArea,
        DwmSetWindowAttribute,
    },
    Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromPoint},
    Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX},
    System::{
        DataExchange::{
            CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable,
            OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
        },
        LibraryLoader::GetModuleHandleW,
        Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock},
        Ole::{CF_DIB, CF_UNICODETEXT},
        Pipes::{
            ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeServerProcessId, PIPE_READMODE_BYTE,
            PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
        },
        RemoteDesktop::ProcessIdToSessionId,
        SystemInformation::GetSystemTimePreciseAsFileTime,
        Threading::{GetCurrentProcess, GetProcessTimes},
    },
    UI::{
        Controls::MARGINS,
        Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL, VK_V},
        Shell::{
            ASSOCF_INIT_IGNOREUNKNOWN, ASSOCSTR_EXECUTABLE, ASSOCSTR_FRIENDLYAPPNAME,
            AssocQueryStringW, SHARD_PATHW, SHAddToRecentDocs, SHCNE_ASSOCCHANGED, SHCNF_IDLIST,
            SHChangeNotify, ShellExecuteW,
        },
        WindowsAndMessaging::{
            AllowSetForegroundWindow, GetSystemMetrics, ICON_BIG, ICON_SMALL, IMAGE_ICON, IsIconic,
            LR_DEFAULTCOLOR, LoadImageW, MB_ICONERROR, MB_OK, MessageBoxW, SM_CXICON, SM_CXSMICON,
            SM_CYICON, SM_CYSMICON, SPI_GETCLIENTAREAANIMATION, SW_RESTORE, SW_SHOWNORMAL,
            SendMessageW, ShowWindowAsync, SystemParametersInfoW, WM_SETICON,
        },
    },
};

/// In/out buffer size of each pipe instance; requests are usually far smaller.
const PIPE_BUFFER_SIZE: u32 = 4096;

/// Aggregate idle and total CPU time for a pair of low-frequency samples.
#[allow(unsafe_code)]
pub(crate) fn cpu_times() -> Option<(u64, u64)> {
    use windows_sys::Win32::System::Threading::GetSystemTimes;
    let mut idle = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    // SAFETY: three distinct, initialized, writable FILETIME values are valid for the call.
    if unsafe { GetSystemTimes(&raw mut idle, &raw mut kernel, &raw mut user) } == 0 {
        return None;
    }
    let ticks = |v: FILETIME| (u64::from(v.dwHighDateTime) << 32) | u64::from(v.dwLowDateTime);
    Some((ticks(idle), ticks(kernel).checked_add(ticks(user))?))
}

/// Time since the last input in this Windows session. No input content is read.
#[allow(unsafe_code)]
pub(crate) fn session_idle() -> Option<Duration> {
    use windows_sys::Win32::{
        System::SystemInformation::GetTickCount,
        UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
    };
    let mut last = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: the structure is initialized and writable. Both timestamps use 32-bit ticks.
    unsafe {
        if GetLastInputInfo(&raw mut last) == 0 {
            return None;
        }
        let elapsed = GetTickCount().wrapping_sub(last.dwTime);
        (elapsed < u32::MAX / 2).then(|| Duration::from_millis(u64::from(elapsed)))
    }
}

/// Run shell lookups on a dedicated apartment, never the paint thread.
#[allow(unsafe_code)]
pub(crate) fn icon_worker(work: impl FnOnce()) {
    use windows_sys::Win32::System::Com::{
        COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize,
    };
    // SAFETY: the worker is a fresh thread. Balance every successful COM init on it.
    unsafe {
        if CoInitializeEx(ptr::null(), COINIT_APARTMENTTHREADED as u32) >= 0 {
            work();
            CoUninitialize();
        }
    }
}
/// Read the local target registered in a shell link, without invoking it,
/// prompting the user, or asking the shell to resolve a missing target.
#[allow(unsafe_code)]
pub(crate) fn shortcut_target(path: &std::path::Path) -> Option<(std::path::PathBuf, bool)> {
    use windows::{
        Win32::{
            Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, WIN32_FIND_DATAW},
            System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile, STGM_READ},
            UI::Shell::{IShellLinkW, SLGP_RAWPATH, ShellLink},
        },
        core::{HSTRING, Interface as _},
    };
    let file = HSTRING::from(path.as_os_str());
    let mut raw = vec![0_u16; 32768];
    let mut info = WIN32_FIND_DATAW::default();
    // SAFETY: called on the COM-initialized icon worker. The input and both
    // output buffers outlive the calls and the COM objects stay on this STA.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let stored: IPersistFile = link.cast().ok()?;
        stored.Load(&file, STGM_READ).ok()?;
        link.GetPath(&mut raw, &raw mut info, SLGP_RAWPATH.0 as u32)
            .ok()?;
    }
    let n = raw.iter().position(|&c| c == 0)?;
    if n == 0 {
        return None;
    }
    Some((
        String::from_utf16_lossy(&raw[..n]).into(),
        info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0,
    ))
}

pub(crate) mod console;
pub(crate) mod desktop;
pub(crate) mod tray;
pub(crate) mod workspace;

/// Draw a Shell-owned image into our own top-down, premultiplied BGRA surface.
#[allow(unsafe_code)]
pub(crate) fn shell_icon(
    path: &std::path::Path,
    size: u16,
    kind: Option<bool>,
) -> Option<eframe::egui::ColorImage> {
    use std::os::windows::ffi::OsStrExt as _;
    use windows_sys::Win32::{
        Graphics::Gdi::{
            BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
            DeleteDC, DeleteObject, GdiFlush, SelectObject,
        },
        UI::{
            Shell::{SHFILEINFOW, SHGFI_ICON, SHGFI_SMALLICON, SHGetFileInfoW},
            WindowsAndMessaging::{DI_NORMAL, DestroyIcon, DrawIconEx},
        },
    };
    let path: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut info = SHFILEINFOW::default();
    use windows_sys::Win32::{
        Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL},
        UI::Shell::SHGFI_USEFILEATTRIBUTES,
    };
    let flags = SHGFI_ICON
        | if size <= 16 { SHGFI_SMALLICON } else { 0 }
        | if kind.is_some() {
            SHGFI_USEFILEATTRIBUTES
        } else {
            0
        };
    let attributes = match kind {
        Some(true) => FILE_ATTRIBUTE_DIRECTORY,
        Some(false) => FILE_ATTRIBUTE_NORMAL,
        None => 0,
    };
    let extent = i32::from(size);
    let dim = usize::from(size);
    let header = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: extent,
            biHeight: -extent,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut pixels = ptr::null_mut();
    let mut image = None;
    // SAFETY: the path is terminated and the output struct has the size supplied.
    // A 32-bpp DIB has exactly four bytes per pixel, with no row padding. Copy
    // after flushing GDI, restore the selected object, then release every handle.
    unsafe {
        if SHGetFileInfoW(
            path.as_ptr(),
            attributes,
            &raw mut info,
            std::mem::size_of::<SHFILEINFOW>() as u32,
            flags,
        ) == 0
            || info.hIcon.is_null()
        {
            return None;
        }
        let dc = CreateCompatibleDC(ptr::null_mut());
        if !dc.is_null() {
            let bitmap = CreateDIBSection(
                dc,
                &raw const header,
                DIB_RGB_COLORS,
                &raw mut pixels,
                ptr::null_mut(),
                0,
            );
            if !bitmap.is_null() {
                let old = SelectObject(dc, bitmap);
                if !old.is_null() && !pixels.is_null() {
                    let len = dim * dim * 4;
                    ptr::write_bytes(pixels.cast::<u8>(), 0, len);
                    if DrawIconEx(
                        dc,
                        0,
                        0,
                        info.hIcon,
                        extent,
                        extent,
                        0,
                        ptr::null_mut(),
                        DI_NORMAL,
                    ) != 0
                        && GdiFlush() != 0
                    {
                        let data = std::slice::from_raw_parts_mut(pixels.cast::<u8>(), len);
                        for pixel in data.chunks_exact_mut(4) {
                            pixel.swap(0, 2);
                        }
                        if data.chunks_exact(4).any(|pixel| pixel[3] != 0) {
                            image = Some(eframe::egui::ColorImage::from_rgba_premultiplied(
                                [dim, dim],
                                data,
                            ));
                        }
                    }
                }
                if !old.is_null() {
                    SelectObject(dc, old);
                }
                DeleteObject(bitmap);
            }
            DeleteDC(dc);
        }
        DestroyIcon(info.hIcon);
    }
    image
}

/// Windows display language for the current user.
#[allow(unsafe_code)]
pub(crate) fn ui_language() -> u16 {
    // SAFETY: this Win32 getter takes no arguments and returns a LANGID by value.
    unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() }
}

/// `text` as a NUL-terminated UTF-16 string.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

/// Tell the shell that file associations changed (refreshes icons and
/// "Open with").
#[allow(unsafe_code)]
pub(crate) fn notify_associations_changed() {
    // SAFETY: `SHCNE_ASSOCCHANGED` takes no items, so both item pointers are
    // null as documented; the call has no other preconditions.
    unsafe {
        SHChangeNotify(
            SHCNE_ASSOCCHANGED.cast_signed(),
            SHCNF_IDLIST,
            ptr::null(),
            ptr::null(),
        );
    }
}

/// What [`file_type_handler`] asks about the default app of a file type.
#[derive(Clone, Copy, Debug)]
pub(crate) enum HandlerInfo {
    /// Its exe's path.
    Executable,
    /// Its display name.
    FriendlyName,
}

/// The default app for files ending in `ext` (e.g. `.md`), resolved as
/// Explorer resolves a double-click (the user's choice included); `None`
/// when no app is set.
#[allow(unsafe_code)]
pub(crate) fn file_type_handler(ext: &str, info: HandlerInfo) -> Option<String> {
    let what = match info {
        HandlerInfo::Executable => ASSOCSTR_EXECUTABLE,
        HandlerInfo::FriendlyName => ASSOCSTR_FRIENDLYAPPNAME,
    };
    let ext = wide(ext);
    let verb = wide("open");
    let mut buffer = [0_u16; 1024];
    let mut len = buffer.len() as u32;
    // SAFETY: `ext` and `verb` are NUL-terminated UTF-16 buffers that
    // outlive the call; `buffer` is writable for `len` UTF-16 units, and
    // `len` is a live `u32` the call updates.  With "ignore unknown" an
    // extension without an app fails instead of naming "Open with".
    let result = unsafe {
        AssocQueryStringW(
            ASSOCF_INIT_IGNOREUNKNOWN,
            what,
            ext.as_ptr(),
            verb.as_ptr(),
            buffer.as_mut_ptr(),
            &raw mut len,
        )
    };
    if result < 0 {
        return None;
    }
    let end = buffer
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(buffer.len());
    let text = String::from_utf16_lossy(&buffer[..end]);
    (!text.is_empty()).then_some(text)
}

/// Open `target` (e.g. an `ms-settings:` URI) with its registered handler.
#[allow(unsafe_code)]
pub(crate) fn shell_open(target: &str) -> io::Result<()> {
    let verb = wide("open");
    let file = wide(target);
    // SAFETY: `verb` and `file` are NUL-terminated UTF-16 buffers that outlive
    // the call; a null owner window, parameters and directory are allowed.
    let result = unsafe {
        ShellExecuteW(
            ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            ptr::null(),
            ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    // ShellExecuteW returns a value greater than 32 on success.
    if result.addr() > 32 {
        Ok(())
    } else {
        Err(io::Error::other(tr_format!(
            [target],
            "could not open {target} (error {})",
            "{target} açılamadı (hata {})",
            result.addr()
        )))
    }
}

/// Remote Desktop / fast-user-switching session of this process.
#[allow(unsafe_code)]
pub(crate) fn current_session_id() -> Option<u32> {
    let mut session = 0;
    // SAFETY: `session` is a live, writable `u32` for the whole call.
    let ok = unsafe { ProcessIdToSessionId(std::process::id(), &raw mut session) };
    (ok != 0).then_some(session)
}

/// Create one server instance of the named pipe `name` (`\\.\pipe\…`),
/// local clients only.  With `first`, creation fails with
/// `ERROR_ACCESS_DENIED` when the pipe already exists — an atomic
/// "am I the first instance?" test.
#[allow(unsafe_code)]
pub(crate) fn create_pipe_instance(name: &str, first: bool) -> io::Result<File> {
    let name = wide(name);
    let open_mode = if first {
        PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE
    } else {
        PIPE_ACCESS_DUPLEX
    };
    let pipe_mode = PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS;
    // SAFETY: `name` is a NUL-terminated UTF-16 buffer that outlives the
    // call; null security attributes select the default DACL (full control
    // for this user, SYSTEM and administrators; read-only for others, so
    // other users cannot send requests).
    let handle = unsafe {
        CreateNamedPipeW(
            name.as_ptr(),
            open_mode,
            pipe_mode,
            PIPE_UNLIMITED_INSTANCES,
            PIPE_BUFFER_SIZE,
            PIPE_BUFFER_SIZE,
            0,
            ptr::null(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `handle` is a valid pipe handle that nothing else owns; the
    // `File` closes it exactly once on drop.
    Ok(File::from(unsafe { OwnedHandle::from_raw_handle(handle) }))
}

/// Block until a client connects to the server instance `pipe`.
#[allow(unsafe_code)]
pub(crate) fn wait_for_client(pipe: &File) -> io::Result<()> {
    // SAFETY: `pipe` is a live server-instance handle opened for synchronous
    // I/O, for which a null OVERLAPPED pointer is the documented usage.
    let ok = unsafe { ConnectNamedPipe(pipe.as_raw_handle(), ptr::null_mut()) };
    if ok != 0 {
        return Ok(());
    }
    let err = io::Error::last_os_error();
    // A client that connected before this call is reported as an error.
    if err.raw_os_error() == Some(ERROR_PIPE_CONNECTED.cast_signed()) {
        Ok(())
    } else {
        Err(err)
    }
}

/// Process id of the server end of the client pipe `pipe`.
#[allow(unsafe_code)]
pub(crate) fn pipe_server_process_id(pipe: &File) -> io::Result<u32> {
    let mut pid = 0;
    // SAFETY: `pipe` is a live client pipe handle and `pid` a writable `u32`
    // for the whole call.
    let ok = unsafe { GetNamedPipeServerProcessId(pipe.as_raw_handle(), &raw mut pid) };
    if ok == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(pid)
    }
}

/// Let process `pid` bring its window to the front.  Only works while this
/// process may set the foreground window itself (e.g. it was just started
/// by Explorer); otherwise it is a harmless no-op.
#[allow(unsafe_code)]
pub(crate) fn allow_set_foreground_window(pid: u32) {
    // SAFETY: plain value argument, no pointers.
    let _ = unsafe { AllowSetForegroundWindow(pid) };
}

/// Wake the primary window from the pipe thread. Hidden windows may not
/// receive repaint events, so let the owning thread remove its tray icon
/// and show the window without waiting for an egui frame.
#[allow(unsafe_code)]
pub(crate) fn wake_window(hwnd: isize) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{IsWindowVisible, PostMessageW};
    let hwnd = hwnd as HWND;
    if hwnd.is_null() {
        return;
    }
    // SAFETY: the stored main window handle is used only for scalar queries
    // and nonblocking messages with no pointers to caller-owned data.
    unsafe {
        if IsWindowVisible(hwnd) == 0 {
            let _ = PostMessageW(hwnd, tray::WAKE, 0, 0);
        } else if IsIconic(hwnd) != 0 {
            let _ = ShowWindowAsync(hwnd, SW_RESTORE);
        }
    }
}

/// Ask DWM to round the corners of the window `hwnd` (an `HWND` value), as
/// Windows 11 does for windows with a standard frame.  Before Windows 11 the
/// attribute is unknown and the call fails harmlessly.
#[allow(unsafe_code)]
pub(crate) fn round_window_corners(hwnd: isize) {
    let preference: DWM_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND;
    // SAFETY: `pvattribute` points to `preference`, a live `i32` for the whole
    // call, and `cbattribute` is its size, as the attribute requires.  A stale
    // or invalid HWND only makes the call return an error.
    let _ = unsafe {
        DwmSetWindowAttribute(
            hwnd as HWND,
            DWMWA_WINDOW_CORNER_PREFERENCE.cast_unsigned(),
            (&raw const preference).cast(),
            size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
        )
    };
}

/// Give the frameless window `hwnd` (an `HWND` value) the standard DWM drop
/// shadow by extending the window frame 1 px into the client area (which
/// the app paints over, opaquely).
#[allow(unsafe_code)]
pub(crate) fn enable_frame_shadow(hwnd: isize) {
    let margins = MARGINS {
        cxLeftWidth: 1,
        cxRightWidth: 1,
        cyTopHeight: 1,
        cyBottomHeight: 1,
    };
    // SAFETY: `margins` is a live `MARGINS` for the whole call and is only
    // read.  A stale or invalid HWND only makes the call return an error.
    let _ = unsafe { DwmExtendFrameIntoClientArea(hwnd as HWND, &raw const margins) };
}

/// Tell DWM whether the window `hwnd` (an `HWND` value) is dark: the
/// backdrop, the window border and the frame use their dark variants.
/// Before Windows 10 20H1 the attribute is unknown and the call fails
/// harmlessly.
#[allow(unsafe_code)]
pub(crate) fn set_dark_frame(hwnd: isize, dark: bool) {
    let value: windows_sys::core::BOOL = dark.into();
    // SAFETY: `pvattribute` points to `value`, a live `BOOL` for the whole
    // call, and `cbattribute` is its size, as the attribute requires.  A stale
    // or invalid HWND only makes the call return an error.
    let _ = unsafe {
        DwmSetWindowAttribute(
            hwnd as HWND,
            DWMWA_USE_IMMERSIVE_DARK_MODE.cast_unsigned(),
            (&raw const value).cast(),
            size_of::<windows_sys::core::BOOL>() as u32,
        )
    };
}

/// Whether Windows' "Animation effects" setting is on (Settings,
/// Accessibility, Visual effects); `true` when Windows does not say.
#[allow(unsafe_code)]
pub(crate) fn animation_effects_enabled() -> bool {
    let mut enabled: windows_sys::core::BOOL = 1;
    // SAFETY: for SPI_GETCLIENTAREAANIMATION `pvparam` points to a `BOOL`
    // that receives the setting; `enabled` is live and writable for the
    // whole call.  Nothing is written to the user profile (flags 0).
    let ok = unsafe {
        SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut enabled).cast(), 0)
    };
    ok == 0 || enabled != 0
}

/// Whether the point (`x`, `y`) is on one of the monitors.  Called before
/// the window exists, when the process is not yet DPI aware, so Windows
/// takes logical pixels, as the settings file keeps them.
#[allow(unsafe_code)]
pub(crate) fn point_on_a_monitor(x: f32, y: f32) -> bool {
    let point = POINT {
        x: x.round() as i32,
        y: y.round() as i32,
    };
    // SAFETY: plain value arguments; the call only looks the point up.
    let monitor = unsafe { MonitorFromPoint(point, MONITOR_DEFAULTTONULL) };
    !monitor.is_null()
}

/// An image on the clipboard: a PNG file's bytes (apps that copy images
/// usually offer one), else a device-independent bitmap (`CF_DIB`).
pub(crate) enum ClipboardImage {
    Png(Vec<u8>),
    Dib(Vec<u8>),
}

/// The clipboard, open until dropped.
struct OpenedClipboard;

impl OpenedClipboard {
    #[allow(unsafe_code)]
    fn for_write() -> io::Result<Self> {
        // SAFETY: use this UI thread's active window as owner. After
        // EmptyClipboard, Windows requires a non-null owner to set data.
        let owner = unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow() };
        // A VNC download can finish after focus moved to Explorer.
        let owner = if owner.is_null() {
            desktop::owner()
        } else {
            owner
        };
        if owner.is_null() {
            return Err(io::Error::other("No active clipboard owner"));
        }
        // SAFETY: the handle belongs to this thread. Drop closes the clipboard.
        if unsafe { OpenClipboard(owner) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self)
    }
    #[allow(unsafe_code, clippy::unused_self)] // The guard must stay alive until ownership passes to Windows.
    fn publish(&self, format: u32, bytes: &[u8]) -> io::Result<()> {
        let handle = global_copy(bytes).ok_or_else(io::Error::last_os_error)?;
        // SAFETY: self keeps the clipboard open. Windows takes ownership only
        // on success. Capture the error before freeing the unclaimed handle.
        unsafe {
            if SetClipboardData(format, handle).is_null() {
                let error = io::Error::last_os_error();
                let _ = GlobalFree(handle);
                return Err(error);
            }
        }
        Ok(())
    }
    #[allow(unsafe_code)]
    fn open() -> Option<Self> {
        // SAFETY: a null owner window is allowed; it is closed on drop.
        (unsafe { OpenClipboard(ptr::null_mut()) } != 0).then_some(Self)
    }
}

impl Drop for OpenedClipboard {
    #[allow(unsafe_code)]
    fn drop(&mut self) {
        // SAFETY: this value exists only while the clipboard is open.
        let _ = unsafe { CloseClipboard() };
    }
}

/// The id of the clipboard format named `name` (e.g. "PNG").
#[allow(unsafe_code)]
fn clipboard_format(name: &str) -> u32 {
    let name = wide(name);
    // SAFETY: `name` is a NUL-terminated UTF-16 buffer that outlives the call.
    unsafe { RegisterClipboardFormatW(name.as_ptr()) }
}

/// A copy of the clipboard data in `format`, if it has some (the clipboard
/// must be open).
#[allow(unsafe_code)]
fn clipboard_bytes(format: u32) -> Option<Vec<u8>> {
    clipboard_bytes_limited(format, usize::MAX)
}
#[allow(unsafe_code)]
fn clipboard_bytes_limited(format: u32, limit: usize) -> Option<Vec<u8>> {
    // SAFETY: plain value arguments; the clipboard is open (caller).
    let handle = unsafe { GetClipboardData(format) };
    if handle.is_null() {
        return None;
    }
    // SAFETY: `handle` is the clipboard's global memory; it is locked only
    // while copied and stays owned by the clipboard.
    unsafe {
        let size = GlobalSize(handle);
        if size == 0 || size > limit {
            return None;
        }
        let data = GlobalLock(handle).cast::<u8>();
        if data.is_null() {
            return None;
        }
        let bytes = std::slice::from_raw_parts(data, size).to_vec();
        let _ = GlobalUnlock(handle);
        Some(bytes)
    }
}

/// The image on the clipboard, if there is one (and no text: text pastes
/// as text).
#[allow(unsafe_code)]
pub(crate) fn clipboard_image() -> Option<ClipboardImage> {
    let _open = OpenedClipboard::open()?;
    let png = clipboard_format("PNG");
    // SAFETY: plain value arguments.
    let (has_png, has_dib) = unsafe {
        (
            IsClipboardFormatAvailable(png) != 0,
            IsClipboardFormatAvailable(u32::from(CF_DIB)) != 0,
        )
    };
    if has_png && let Some(bytes) = clipboard_bytes(png) {
        return Some(ClipboardImage::Png(bytes));
    }
    if has_dib {
        return clipboard_bytes(u32::from(CF_DIB)).map(ClipboardImage::Dib);
    }
    None
}

/// Copy `bytes` into new movable global memory for the clipboard.
#[allow(unsafe_code)]
fn global_copy(bytes: &[u8]) -> Option<*mut core::ffi::c_void> {
    // SAFETY: plain value arguments; the memory is freed by the caller if
    // the clipboard does not take it.
    unsafe {
        let handle = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
        if handle.is_null() {
            return None;
        }
        let data = GlobalLock(handle).cast::<u8>();
        if data.is_null() {
            let _ = GlobalFree(handle);
            return None;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), data, bytes.len());
        let _ = GlobalUnlock(handle);
        Some(handle)
    }
}

/// Put `html` (in "HTML Format", see `md::clipboard_html`) and `text` on
/// the clipboard together: apps that take formatting paste the HTML, the
/// others the text.
#[allow(unsafe_code)]
pub(crate) fn set_clipboard_html_and_text(html: &str, text: &str) -> io::Result<()> {
    let Some(_open) = OpenedClipboard::open() else {
        return Err(io::Error::last_os_error());
    };
    // SAFETY: the clipboard is open.
    if unsafe { EmptyClipboard() } == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut html_bytes = html.as_bytes().to_vec();
    html_bytes.push(0);
    let text_bytes: Vec<u8> = text
        .encode_utf16()
        .chain(Some(0))
        .flat_map(u16::to_le_bytes)
        .collect();
    for (format, bytes) in [
        (clipboard_format("HTML Format"), html_bytes),
        (u32::from(CF_UNICODETEXT), text_bytes),
    ] {
        let Some(handle) = global_copy(&bytes) else {
            return Err(io::Error::last_os_error());
        };
        // SAFETY: the clipboard is open and `handle` is movable global
        // memory; on success the clipboard owns it, else it is freed here.
        unsafe {
            if SetClipboardData(format, handle).is_null() {
                let _ = GlobalFree(handle);
                return Err(io::Error::last_os_error());
            }
        }
    }
    Ok(())
}

/// Mark credentials before publishing the text, so the clipboard monitor
/// cannot put them in Windows history or sync them to another device.
#[allow(unsafe_code)]
pub(crate) fn copy_connection_value(text: &str) -> io::Result<()> {
    if text.is_empty() || text.contains('\0') {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let exclude = clipboard_format("ExcludeClipboardContentFromMonitorProcessing");
    if exclude == 0 {
        return Err(io::Error::last_os_error());
    }
    let bytes = zeroize::Zeroizing::new(
        text.encode_utf16()
            .chain(Some(0))
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>(),
    );
    let clipboard = OpenedClipboard::for_write()?;
    // SAFETY: the clipboard is open and owned by the active UI window.
    if unsafe { EmptyClipboard() } == 0 {
        return Err(io::Error::last_os_error());
    }
    clipboard.publish(exclude, &1u32.to_le_bytes())?;
    clipboard.publish(u32::from(CF_UNICODETEXT), &bytes)
}

#[allow(unsafe_code)]
pub(crate) fn clipboard_sequence() -> u32 {
    // SAFETY: reads a system counter with no arguments or borrowed memory.
    unsafe { windows_sys::Win32::System::DataExchange::GetClipboardSequenceNumber() }
}

/// The shell exposes only the exact `CF_HDROP` selection published after a download.
#[allow(unsafe_code)]
pub(crate) fn drag_staged_files(sequence: u32) -> io::Result<()> {
    use windows::Win32::{
        System::Ole::{DROPEFFECT_COPY, OleGetClipboard, OleInitialize, OleUninitialize},
        UI::Shell::SHDoDragDrop,
    };
    // SAFETY: all OLE calls stay on this GUI thread. The data object is released
    // before balancing OleInitialize, including when the operation is cancelled.
    unsafe {
        OleInitialize(None).map_err(io::Error::other)?;
        let result = OleGetClipboard().and_then(|data| {
            if sequence == clipboard_sequence() {
                SHDoDragDrop(None, &data, None, DROPEFFECT_COPY)?;
            }
            Ok(())
        });
        OleUninitialize();
        result.map_err(io::Error::other)
    }
}

fn decode_file_list(data: &[u8]) -> Option<Vec<std::path::PathBuf>> {
    use std::os::windows::ffi::OsStringExt as _;
    let offset = u32::from_le_bytes(data.get(..4)?.try_into().ok()?) as usize;
    if offset < 20 || data.get(16..20)? == [0; 4] {
        return None;
    }
    let units: Vec<_> = data
        .get(offset..)?
        .chunks_exact(2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .collect();
    let paths: Vec<_> = units
        .split(|u| *u == 0)
        .take_while(|s| !s.is_empty())
        .map(|s| std::path::PathBuf::from(std::ffi::OsString::from_wide(s)))
        .filter(|p| p.is_absolute())
        .collect();
    (!paths.is_empty()).then_some(paths)
}
/// Only called on a user paste action. Bound the temporary UTF-16 allocation.
pub(crate) fn clipboard_text() -> Option<String> {
    let _open = OpenedClipboard::open()?;
    let bytes = clipboard_bytes_limited(u32::from(CF_UNICODETEXT), 2 * 1024 * 1024 + 2)?;
    let words = bytes
        .chunks_exact(2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .take_while(|w| *w != 0);
    char::decode_utf16(words)
        .collect::<Result<String, _>>()
        .ok()
}
pub(crate) fn clipboard_paths() -> Option<(Vec<std::path::PathBuf>, bool)> {
    let _open = OpenedClipboard::open()?;
    let paths = decode_file_list(&clipboard_bytes(15)?)?;
    let cut = clipboard_bytes(clipboard_format("Preferred DropEffect"))
        .is_some_and(|b| b.starts_with(&2u32.to_le_bytes()));
    Some((paths, cut))
}

fn encode_file_list(paths: &[std::path::PathBuf]) -> Vec<u8> {
    use std::os::windows::ffi::OsStrExt as _;
    let mut data = vec![0; 20];
    data[0] = 20;
    data[16] = 1;
    for p in paths {
        data.extend(
            p.as_os_str()
                .encode_wide()
                .chain(Some(0))
                .flat_map(u16::to_le_bytes),
        );
    }
    data.extend([0, 0]);
    data
}
#[test]
fn windows_file_list_roundtrips_multiple_unicode_paths() {
    let paths = [
        std::path::PathBuf::from(r"C:\Deneme\örn. iş.txt"),
        std::path::PathBuf::from(r"\\server\Paylaşım\Klasör"),
    ];
    let encoded = encode_file_list(&paths);
    assert_eq!(
        decode_file_list(&encoded).as_deref(),
        Some(paths.as_slice())
    );
    assert!(decode_file_list(&encoded[..17]).is_none());
}

pub(crate) fn set_clipboard_paths(paths: &[std::path::PathBuf], cut: bool) -> io::Result<()> {
    publish_paths(paths, cut, None)
}
#[allow(unsafe_code)]
pub(crate) fn publish_paths(
    paths: &[std::path::PathBuf],
    cut: bool,
    sequence: Option<u32>,
) -> io::Result<()> {
    if paths.is_empty() || paths.iter().any(|p| !p.is_absolute()) {
        return Err(io::Error::other("Invalid file selection"));
    }
    let data = encode_file_list(paths);
    let effect = clipboard_format("Preferred DropEffect");
    let clipboard = OpenedClipboard::for_write()?;
    if sequence.is_some_and(|s| s != clipboard_sequence()) {
        return Err(io::Error::other("Clipboard changed"));
    }
    // SAFETY: we hold the clipboard open until both data blocks are published.
    if effect == 0 || unsafe { EmptyClipboard() } == 0 {
        return Err(io::Error::last_os_error());
    }
    for (format, bytes) in [
        (15, data),
        (effect, if cut { 2u32 } else { 1 }.to_le_bytes().to_vec()),
    ] {
        clipboard.publish(format, &bytes)?;
    }
    Ok(())
}

/// Whether Ctrl and V are held down right now.
#[allow(unsafe_code)]
pub(crate) fn ctrl_v_down() -> bool {
    // SAFETY: plain value arguments.  The top bit is set while a key is
    // down, which makes the `i16` negative.
    unsafe { GetAsyncKeyState(i32::from(VK_CONTROL)) < 0 && GetAsyncKeyState(i32::from(VK_V)) < 0 }
}

/// Add `path` to Windows' recent documents (the taskbar icon's Jump List).
#[allow(unsafe_code)]
pub(crate) fn add_to_recent_documents(path: &std::path::Path) {
    let path = wide(&path.to_string_lossy());
    // SAFETY: `path` is a NUL-terminated UTF-16 buffer that outlives the
    // call, as SHARD_PATHW requires.
    unsafe { SHAddToRecentDocs(SHARD_PATHW.cast_unsigned(), path.as_ptr().cast()) };
}

/// How long ago this process was created, by the system clock: it includes
/// the time Windows took to load the exe before `main` ran.
#[allow(unsafe_code)]
pub(crate) fn process_age() -> Option<Duration> {
    let mut created = FILETIME::default();
    let (mut exited, mut kernel, mut user, mut now) = (created, created, created, created);
    // SAFETY: the pseudo handle of the current process needs no release, and
    // every out pointer is a live, writable `FILETIME` for the whole call.
    let ok = unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &raw mut created,
            &raw mut exited,
            &raw mut kernel,
            &raw mut user,
        )
    };
    if ok == 0 {
        return None;
    }
    // SAFETY: `now` is a live, writable `FILETIME`.
    unsafe { GetSystemTimePreciseAsFileTime(&raw mut now) };
    let ticks = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
    // FILETIME counts 100 ns ticks.
    let age = ticks(now).checked_sub(ticks(created))?;
    Some(Duration::from_nanos(age.saturating_mul(100)))
}

/// Give the window `hwnd` (an `HWND` value) the exe's icon (resource 1,
/// `windows/notepaddot.ico`) for the taskbar / Alt+Tab (`ICON_BIG`) and the
/// small icon (`ICON_SMALL`), each loaded at the size Windows uses for it,
/// so the .ico's hand-made 16-64 px images are picked, not a downscale.
/// Without the resource (a build without a resource compiler) nothing
/// changes.
#[allow(unsafe_code)]
pub(crate) fn set_window_icons_from_exe(hwnd: isize) {
    /// The icon's resource id in `windows/notepaddot.rc`.
    const APP_ICON_ID: usize = 1;
    // SAFETY: a null name asks for this exe's own module handle, which
    // needs no release.
    let module = unsafe { GetModuleHandleW(ptr::null()) };
    for (kind, width, height) in [
        (ICON_BIG, SM_CXICON, SM_CYICON),
        (ICON_SMALL, SM_CXSMICON, SM_CYSMICON),
    ] {
        // SAFETY: plain value arguments.
        let (cx, cy) = unsafe { (GetSystemMetrics(width), GetSystemMetrics(height)) };
        // SAFETY: `module` is this exe and the name is an integer resource
        // id (MAKEINTRESOURCE), which LoadImageW accepts in place of a
        // string; a missing resource returns null.  The icon stays loaded
        // for the life of the window, which owns no copy of it.
        let icon = unsafe {
            LoadImageW(
                module,
                ptr::without_provenance(APP_ICON_ID),
                IMAGE_ICON,
                cx,
                cy,
                LR_DEFAULTCOLOR,
            )
        };
        if !icon.is_null() {
            // SAFETY: WM_SETICON takes the icon handle by value; a stale or
            // invalid HWND only makes the call fail.
            let _ = unsafe { SendMessageW(hwnd as HWND, WM_SETICON, kind as usize, icon as isize) };
        }
    }
}

/// Show a modal error message box with no owner window (crash reports).
#[allow(unsafe_code)]
pub(crate) fn error_box(title: &str, text: &str) {
    let title = wide(title);
    let text = wide(text);
    // SAFETY: both buffers are NUL-terminated UTF-16 that outlive the call;
    // a null owner window is allowed.
    let _ = unsafe {
        MessageBoxW(
            ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONERROR,
        )
    };
}

/// Foreground-only shortcuts for the editor and the embedded RDP control.
/// Each scope handles its own commands, never both at once.
/// Use a dedicated message pump so rendering and modal UI cannot time out the hook.
mod local_key {
    use super::{GetAsyncKeyState, GetModuleHandleW, HWND, ptr};
    use std::{
        cell::Cell,
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
            mpsc,
        },
    };
    use windows_sys::Win32::{
        System::Threading::GetCurrentThreadId,
        UI::{
            Input::KeyboardAndMouse::{
                VK_B, VK_CONTROL, VK_ESCAPE, VK_F11, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN,
                VK_MENU, VK_RCONTROL, VK_RETURN, VK_RMENU, VK_RSHIFT, VK_RWIN,
            },
            WindowsAndMessaging::{
                CallNextHookEx, GetForegroundWindow, GetMessageW, KBDLLHOOKSTRUCT, MSG,
                PM_NOREMOVE, PeekMessageW, PostThreadMessageW, SetWindowsHookExW,
                UnhookWindowsHookEx, WH_KEYBOARD_LL, WM_APP, WM_KEYDOWN, WM_KEYUP, WM_QUIT,
                WM_SYSKEYUP,
            },
        },
    };

    // Left and right Ctrl occupy the first two bits. Track only modifiers
    // and the B latch, including when an entire chord arrives in one batch.
    const MODIFIERS: [u16; 8] = [
        VK_LCONTROL,
        VK_RCONTROL,
        VK_LMENU,
        VK_RMENU,
        VK_LSHIFT,
        VK_RSHIFT,
        VK_LWIN,
        VK_RWIN,
    ];

    #[derive(Default, Copy, Clone)]
    struct Chord {
        modifiers: u8,
        held: bool,
    }

    impl Chord {
        fn event(&mut self, key: u32, message: usize) -> bool {
            let key = if key == u32::from(VK_CONTROL) {
                u32::from(VK_LCONTROL)
            } else {
                key
            };
            let released = message == WM_KEYUP as usize || message == WM_SYSKEYUP as usize;
            if let Some(index) = MODIFIERS.iter().position(|&vk| u32::from(vk) == key) {
                if released {
                    self.modifiers &= !(1 << index);
                } else {
                    self.modifiers |= 1 << index;
                }
                return false;
            }
            if key != u32::from(VK_B) {
                return false;
            }
            if released {
                return std::mem::take(&mut self.held);
            }
            if message == WM_KEYDOWN as usize && matches!(self.modifiers, 1..=3) {
                self.held = true;
            }
            self.held
        }
    }

    // The RDP control can process keys before they reach its host's message
    // queue. Keep only these three button latches, including across an exit.
    #[derive(Clone, Copy, Default)]
    struct DesktopKeys {
        held: u8,
        expanded: bool,
    }

    impl DesktopKeys {
        fn event(&mut self, key: u32, released: bool, ctrl_alt: bool) -> (bool, bool) {
            let (bit, enabled) = if key == u32::from(VK_F11) {
                (1, true)
            } else if key == u32::from(VK_ESCAPE) {
                (2, self.expanded)
            } else if key == u32::from(VK_RETURN) {
                (4, ctrl_alt)
            } else {
                return (false, false);
            };
            let held = self.held & bit != 0;
            if released {
                self.held &= !bit;
                (held, false)
            } else {
                if enabled {
                    self.held |= bit;
                }
                (enabled || held, enabled && !held)
            }
        }
    }
    const SET_EXPANDED: u32 = WM_APP + 1;
    thread_local! {
        static DESKTOP: Cell<Option<DesktopKeys>> = const { Cell::new(None) };
        static TARGET: Cell<HWND> = const { Cell::new(ptr::null_mut()) };
        static CHORD: Cell<Chord> = const { Cell::new(Chord { modifiers: 0, held: false }) };
    }

    pub(crate) struct LocalKey {
        thread_id: u32,
        pending: Arc<AtomicBool>,
        expanded: Option<bool>,
    }

    impl LocalKey {
        pub(crate) fn for_editor(window: isize, ctx: &eframe::egui::Context) -> Self {
            Self::start(window, ctx, None)
        }

        pub(crate) fn for_rdp(window: isize, ctx: &eframe::egui::Context, expanded: bool) -> Self {
            Self::start(window, ctx, Some(expanded))
        }

        #[allow(unsafe_code)]
        pub(crate) fn set_expanded(&mut self, expanded: bool) {
            if self.expanded != Some(expanded) && self.thread_id != 0 {
                // SAFETY: this queue is created by our worker before startup returns.
                if unsafe {
                    PostThreadMessageW(self.thread_id, SET_EXPANDED, usize::from(expanded), 0)
                } != 0
                {
                    self.expanded = Some(expanded);
                }
            }
        }

        fn start(window: isize, ctx: &eframe::egui::Context, expanded: Option<bool>) -> Self {
            let (ready, started) = mpsc::channel();
            let pending = Arc::new(AtomicBool::new(false));
            let signal = pending.clone();
            let ui = ctx.clone();
            let _ = std::thread::Builder::new()
                .name("local-shortcut".into())
                .spawn(move || pump(window, &ready, &signal, &ui, expanded));
            Self {
                thread_id: started.recv().unwrap_or_default(),
                pending,
                expanded,
            }
        }

        pub(crate) fn take_press(&self) -> bool {
            self.pending.swap(false, Ordering::Relaxed)
        }
    }

    impl Drop for LocalKey {
        #[allow(unsafe_code)]
        fn drop(&mut self) {
            if self.thread_id != 0 {
                // SAFETY: the worker reports its id only after creating its queue.
                unsafe {
                    PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0);
                }
            }
        }
    }

    #[allow(unsafe_code)]
    fn pump(
        window: isize,
        ready: &mpsc::Sender<u32>,
        pending: &AtomicBool,
        ctx: &eframe::egui::Context,
        expanded: Option<bool>,
    ) {
        let mut msg = MSG::default();
        // SAFETY: this thread owns the queue and hook. The module and callback
        // live for the process lifetime. No UI thread handles are dereferenced.
        unsafe {
            PeekMessageW(&raw mut msg, ptr::null_mut(), 0, 0, PM_NOREMOVE);
            let hook = SetWindowsHookExW(
                WH_KEYBOARD_LL,
                Some(key_event),
                GetModuleHandleW(ptr::null()),
                0,
            );
            if hook.is_null() {
                return;
            }
            let mut chord = Chord::default();
            for vk in MODIFIERS {
                if GetAsyncKeyState(i32::from(vk)) < 0 {
                    chord.event(u32::from(vk), WM_KEYDOWN as usize);
                }
            }
            CHORD.set(chord);
            DESKTOP.set(expanded.map(|expanded| DesktopKeys { held: 0, expanded }));
            TARGET.set(window as HWND);
            if ready.send(GetCurrentThreadId()).is_ok() {
                while GetMessageW(&raw mut msg, ptr::null_mut(), 0, 0) > 0 {
                    if msg.message == SET_EXPANDED {
                        if let Some(mut keys) = DESKTOP.get() {
                            keys.expanded = msg.wParam != 0;
                            DESKTOP.set(Some(keys));
                        }
                    } else if msg.message == WM_APP {
                        pending.store(true, Ordering::Relaxed);
                        ctx.request_repaint();
                    }
                }
            }
            TARGET.set(ptr::null_mut());
            UnhookWindowsHookEx(hook);
        }
    }

    #[allow(unsafe_code)]
    unsafe extern "system" fn key_event(code: i32, message: usize, data: isize) -> isize {
        let hwnd = TARGET.get();
        // SAFETY: check foreground identity before inspecting any key.
        if code == 0 && !hwnd.is_null() && data != 0 && unsafe { GetForegroundWindow() == hwnd } {
            // SAFETY: at HC_ACTION (0) Windows supplies a KBDLLHOOKSTRUCT for this call.
            let key = unsafe { (*(data as *const KBDLLHOOKSTRUCT)).vkCode };
            let (consumed, trigger) = if let Some(mut keys) = DESKTOP.get() {
                let released = message == WM_KEYUP as usize || message == WM_SYSKEYUP as usize;
                // SAFETY: only query the chord modifiers for Enter, never other input.
                let ctrl_alt = key == u32::from(VK_RETURN)
                    && unsafe {
                        GetAsyncKeyState(i32::from(VK_CONTROL)) < 0
                            && GetAsyncKeyState(i32::from(VK_MENU)) < 0
                    };
                let result = keys.event(key, released, ctrl_alt);
                DESKTOP.set(Some(keys));
                result
            } else {
                let mut chord = CHORD.get();
                let was_held = chord.held;
                let consumed = chord.event(key, message);
                CHORD.set(chord);
                (consumed, !was_held && chord.held)
            };
            if consumed {
                if trigger {
                    // SAFETY: post only a command to this worker's own queue.
                    // Defer repaint until after returning from the callback.
                    unsafe {
                        PostThreadMessageW(GetCurrentThreadId(), WM_APP, 0, 0);
                    }
                }
                return 1;
            }
        }
        // SAFETY: unchanged callback arguments, first parameter is ignored.
        unsafe { CallNextHookEx(ptr::null_mut(), code, message, data) }
    }

    #[test]
    fn desktop_shortcuts_latch_once_and_release_after_switching_modes() {
        let mut keys = DesktopKeys::default();
        let esc = u32::from(VK_ESCAPE);
        let enter = u32::from(VK_RETURN);
        assert_eq!(keys.event(esc, false, false), (false, false));
        assert_eq!(keys.event(enter, false, false), (false, false));
        assert_eq!(keys.event(u32::from(VK_B), false, false), (false, false));
        for key in [enter, u32::from(VK_F11), esc] {
            keys.expanded = key == esc;
            assert_eq!(keys.event(key, false, key == enter), (true, true));
            keys.expanded = !keys.expanded;
            assert_eq!(keys.event(key, false, false), (true, false));
            assert_eq!(keys.event(key, true, false), (true, false));
        }
    }

    #[test]
    fn only_plain_ctrl_b_is_consumed_until_release() {
        let mut chord = Chord::default();
        let press = WM_KEYDOWN as usize;
        let release = WM_KEYUP as usize;
        let b = u32::from(VK_B);
        assert!(!chord.event(b, press));
        for ctrl in [VK_LCONTROL, VK_RCONTROL, VK_CONTROL] {
            assert!(!chord.event(u32::from(ctrl), press));
            for other in &MODIFIERS[2..] {
                assert!(!chord.event(u32::from(*other), press));
                assert!(!chord.event(b, press));
                assert!(!chord.event(b, release));
                assert!(!chord.event(u32::from(*other), release));
            }
            assert!(chord.event(b, press));
            assert!(chord.held);
            assert!(chord.event(b, press));
            assert!(!chord.event(u32::from(ctrl), release));
            assert!(chord.event(b, release));
            assert!(!chord.held);
        }
    }
}

pub(crate) use local_key::LocalKey;

/// Protect a per-user account vault with Windows DPAPI.
#[allow(unsafe_code)]
pub(crate) fn protect_profile(input: &[u8], protect: bool) -> io::Result<Vec<u8>> {
    use windows_sys::Win32::{
        Foundation::LocalFree,
        Security::Cryptography::{
            CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
        },
    };
    let blob = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(input.len()).map_err(io::Error::other)?,
        pbData: input.as_ptr().cast_mut(),
    };
    let mut out = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: ptr::null_mut(),
    };
    // SAFETY: DPAPI reads the live input slice and initializes out on success.
    let ok = unsafe {
        if protect {
            CryptProtectData(
                &raw const blob,
                ptr::null(),
                ptr::null(),
                ptr::null(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &raw mut out,
            )
        } else {
            CryptUnprotectData(
                &raw const blob,
                ptr::null_mut(),
                ptr::null(),
                ptr::null(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &raw mut out,
            )
        }
    };
    if ok == 0 || out.pbData.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: The returned DPAPI allocation contains cbData bytes and must be freed once.
    unsafe {
        let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(out.pbData.cast());
        Ok(bytes)
    }
}

/// Windows file dragging sends OLE events instead of normal pointer moves.
#[allow(unsafe_code)]
pub(crate) fn drop_position(hwnd: isize) -> Option<(i32, i32)> {
    use windows_sys::Win32::{
        Graphics::Gdi::ScreenToClient, UI::WindowsAndMessaging::GetCursorPos,
    };
    let mut point = POINT { x: 0, y: 0 };
    // SAFETY: both calls write only the supplied live POINT. An invalid
    // window handle or inaccessible cursor is reported as failure.
    let ok = unsafe {
        GetCursorPos(&raw mut point) != 0 && ScreenToClient(hwnd as HWND, &raw mut point) != 0
    };
    ok.then_some((point.x, point.y))
}

/// `MoveFileW` never overwrites an existing destination. For deletion, let
/// Explorer handle recycling, including its warning for permanent deletion.
#[allow(unsafe_code)]
pub(crate) fn explorer_operation(
    path: &std::path::Path,
    to: Option<&std::path::Path>,
) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt as _;
    use windows_sys::Win32::{
        Storage::FileSystem::MoveFileW,
        UI::Shell::{
            FO_DELETE, FOF_ALLOWUNDO, FOF_WANTNUKEWARNING, SHFILEOPSTRUCTW, SHFileOperationW,
        },
    };
    if !path.is_absolute()
        || path.file_name().is_none()
        || path.to_string_lossy().contains(['*', '?', '\0'])
    {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    let source: Vec<_> = path.as_os_str().encode_wide().chain([0, 0]).collect();
    if let Some(target) = to {
        let dest: Vec<_> = target.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: the two zero-terminated buffers live through the synchronous call.
        if unsafe { MoveFileW(source.as_ptr(), dest.as_ptr()) } == 0 {
            return Err(std::io::Error::last_os_error());
        }
    } else {
        let mut op = SHFILEOPSTRUCTW {
            wFunc: FO_DELETE,
            pFrom: source.as_ptr(),
            fFlags: (FOF_ALLOWUNDO | FOF_WANTNUKEWARNING) as u16,
            ..Default::default()
        };
        // SAFETY: source is a double-NUL terminated single path and op remains valid.
        let result = unsafe { SHFileOperationW(&raw mut op) };
        if op.fAnyOperationsAborted != 0 {
            return Err(std::io::ErrorKind::Interrupted.into());
        }
        if result != 0 {
            return Err(std::io::Error::from_raw_os_error(result));
        }
    }
    Ok(())
}

/// Interrupt synchronous I/O only on the dedicated transfer thread.
/// The cancellation flag also covers cancellation between system calls.
#[allow(unsafe_code)]
pub(crate) fn interrupt_transfer(worker: &std::thread::JoinHandle<()>) {
    use windows_sys::Win32::System::IO::CancelSynchronousIo;
    // SAFETY: the borrowed join handle keeps this worker's thread handle
    // valid for the call. No pending I/O is a normal, harmless outcome.
    unsafe {
        let _ = CancelSynchronousIo(worker.as_raw_handle());
    }
}

/// Run a native copy/move from the VNC local pane on its worker thread.
/// Windows owns the conflict dialog and the local undo history.
#[allow(unsafe_code)]
pub(crate) fn shell_paste(
    paths: &[std::path::PathBuf],
    dest: &std::path::Path,
    cut: bool,
) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt as _;
    use windows_sys::Win32::UI::Shell::{
        FO_COPY, FO_MOVE, FOF_ALLOWUNDO, FOF_RENAMEONCOLLISION, SHFILEOPSTRUCTW, SHFileOperationW,
    };
    let valid =
        |p: &std::path::Path| p.is_absolute() && !p.to_string_lossy().contains(['*', '?', '\0']);
    if paths.is_empty()
        || !valid(dest)
        || !dest.is_dir()
        || paths.iter().any(|p| !valid(p) || p.file_name().is_none())
    {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let same = |p: &std::path::PathBuf| {
        p.parent()
            .is_some_and(|d| d.as_os_str().eq_ignore_ascii_case(dest.as_os_str()))
    };
    let mut source = Vec::new();
    for path in paths {
        if cut && same(path) {
            continue;
        }
        source.extend(path.as_os_str().encode_wide().chain([0]));
    }
    if source.is_empty() {
        return Ok(());
    }
    source.push(0);
    let target: Vec<u16> = dest.as_os_str().encode_wide().chain([0, 0]).collect();
    let mut op = SHFILEOPSTRUCTW {
        wFunc: if cut { FO_MOVE } else { FO_COPY },
        pFrom: source.as_ptr(),
        pTo: target.as_ptr(),
        fFlags: (FOF_ALLOWUNDO
            | if !cut && paths.iter().all(same) {
                FOF_RENAMEONCOLLISION
            } else {
                0
            }) as u16,
        ..Default::default()
    };
    // SAFETY: both double-NUL terminated UTF-16 lists remain alive for the shell call.
    let code = unsafe { SHFileOperationW(&raw mut op) };
    if op.fAnyOperationsAborted != 0 {
        return Err(io::ErrorKind::Interrupted.into());
    }
    if code != 0 {
        return Err(io::Error::from_raw_os_error(code));
    }
    Ok(())
}

/// Only retire the exact cut that the user just pasted.
#[allow(unsafe_code)]
pub(crate) fn finish_file_cut(seq: u32) {
    let Some(_guard) = OpenedClipboard::open() else {
        return;
    };
    if seq == clipboard_sequence() {
        // SAFETY: we hold the clipboard open and verified its sequence.
        unsafe {
            EmptyClipboard();
        }
    }
}
/// A remote cut is session-scoped. Do not expose stale `CF_HDROP` paths while it is pending.
#[allow(unsafe_code)]
pub(crate) fn mark_remote_cut() -> io::Result<()> {
    let format = clipboard_format("NotepadDot.VNC.Cut");
    let clipboard = OpenedClipboard::for_write()?;
    // SAFETY: clipboard ownership is held through publication of the marker.
    if format == 0 || unsafe { EmptyClipboard() } == 0 {
        return Err(io::Error::last_os_error());
    }
    clipboard.publish(format, &[1])
}
