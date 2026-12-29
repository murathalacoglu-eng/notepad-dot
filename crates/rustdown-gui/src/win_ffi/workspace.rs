//! Native child controls. `WebView2` runs on the UI apartment. Each RDP control owns a separate STA.
use crate::remote::work::{Certificate, Profile};
use eframe::egui;
use std::{cell::RefCell, rc::Rc};
use webview2_com::{
    BasicAuthenticationRequestedEventHandler, CreateCoreWebView2ControllerCompletedHandler,
    CreateCoreWebView2EnvironmentCompletedHandler,
    Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_SERVER_CERTIFICATE_ERROR_ACTION_ALWAYS_ALLOW,
        COREWEBVIEW2_SERVER_CERTIFICATE_ERROR_ACTION_CANCEL, COREWEBVIEW2_WEB_ERROR_STATUS,
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_COMMON_NAME_IS_INCORRECT,
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_EXPIRED,
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_IS_INVALID,
        CreateCoreWebView2EnvironmentWithOptions, ICoreWebView2, ICoreWebView2_10,
        ICoreWebView2_14, ICoreWebView2Controller, ICoreWebView2Settings4,
    },
    NavigationCompletedEventHandler, NavigationStartingEventHandler,
    ServerCertificateErrorDetectedEventHandler, take_pwstr,
};
use windows::{
    Win32::{
        Foundation::{E_FAIL, HWND, RECT},
        System::{
            Com::{
                DISPATCH_FLAGS, DISPATCH_METHOD, DISPATCH_PROPERTYGET, DISPATCH_PROPERTYPUT,
                DISPPARAMS, IDispatch,
            },
            LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
            Ole::{OleInitialize, OleUninitialize},
            Variant::VARIANT,
        },
        UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, SW_HIDE, SWP_NOACTIVATE, SWP_NOZORDER, SWP_SHOWWINDOW,
            SetWindowPos, ShowWindow, WS_CHILD, WS_CLIPCHILDREN, WS_CLIPSIBLINGS,
        },
    },
    core::{GUID, HSTRING, IUnknown, Interface as _, PCWSTR, PWSTR, s, w},
};
type Result<T> = windows::core::Result<T>;
fn fail() -> windows::core::Error {
    E_FAIL.into()
}
struct Apartment;
impl Apartment {
    #[allow(unsafe_code)]
    fn start() -> Result<Self> {
        // SAFETY: UI thread only. Each successful initialization has one Drop.
        unsafe {
            OleInitialize(None)?;
        }
        Ok(Self)
    }
}
impl Drop for Apartment {
    #[allow(unsafe_code)]
    fn drop(&mut self) {
        // SAFETY: last field dropped on the creating apartment.
        unsafe {
            OleUninitialize();
        }
    }
}

fn bounds(area: egui::Rect, scale: f32) -> RECT {
    RECT {
        left: (area.left() * scale).round() as i32,
        top: (area.top() * scale).round() as i32,
        right: (area.right() * scale).round() as i32,
        bottom: (area.bottom() * scale).round() as i32,
    }
}
#[allow(unsafe_code)]
fn invoke(
    object: &IDispatch,
    key: &str,
    flags: DISPATCH_FLAGS,
    mut arg: Option<VARIANT>,
) -> Result<VARIANT> {
    let name = HSTRING::from(key);
    let mut id = 0;
    let mut put = -3;
    let mut params = DISPPARAMS::default();
    if let Some(value) = arg.as_mut() {
        params.rgvarg = value;
        params.cArgs = 1;
        params.rgdispidNamedArgs = &raw mut put;
        params.cNamedArgs = 1;
    }
    let mut result = VARIANT::default();
    // SAFETY: params refer to one live VARIANT and property id for the duration of Invoke.
    unsafe {
        object.GetIDsOfNames(
            &GUID::zeroed(),
            &PCWSTR(name.as_ptr()),
            1,
            0x409,
            &raw mut id,
        )?;
        object.Invoke(
            id,
            &GUID::zeroed(),
            0x409,
            flags,
            &raw const params,
            Some(&raw mut result),
            None,
            None,
        )?;
    }
    Ok(result)
}
fn put(object: &IDispatch, key: &str, value: impl Into<VARIANT>) -> Result<()> {
    invoke(object, key, DISPATCH_PROPERTYPUT, Some(value.into())).map(drop)
}
fn get(object: &IDispatch, key: &str) -> Result<VARIANT> {
    invoke(object, key, DISPATCH_PROPERTYGET, None)
}
struct Child(HWND);
impl Drop for Child {
    #[allow(unsafe_code)]
    fn drop(&mut self) {
        // SAFETY: the UI thread owns this child (never the application's parent).
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}
struct RdpControl {
    client: IDispatch,
    child: Child,
    viewport: Child,
    shown: Option<(RECT, RECT, Option<RECT>)>,
    _ole: Apartment,
}
impl RdpControl {
    #[allow(unsafe_code)]
    fn reparent(&self, parent: isize) -> Result<()> {
        // SAFETY: the STA owns this child, and both top-level windows stay
        // alive until it has acknowledged the move.
        unsafe {
            windows::Win32::UI::WindowsAndMessaging::SetParent(
                self.viewport.0,
                Some(HWND(parent as _)),
            )?;
        }
        Ok(())
    }
    #[allow(unsafe_code)]
    pub(crate) fn new(parent: isize, p: &Profile, width: i32, height: i32) -> Result<Self> {
        let ole = Apartment::start()?;
        if parent == 0 {
            return Err(fail());
        }
        // SAFETY: load only Windows ATL. Keep its window class registered for the process.
        // AtlAxGetControl supplies an owned IUnknown. The CLSID is fixed, never user input.
        let (viewport, child, client) = unsafe {
            static ATL: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
            let handle = *ATL.get_or_init(|| {
                LoadLibraryExW(w!("atl.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)
                    .map_or(0, |m| m.0 as usize)
            });
            if handle == 0 {
                return Err(fail());
            }
            let lib = windows::Win32::Foundation::HMODULE(handle as _);
            let init: unsafe extern "system" fn() -> i32 =
                std::mem::transmute(GetProcAddress(lib, s!("AtlAxWinInit")).ok_or_else(fail)?);
            let control: unsafe extern "system" fn(
                HWND,
                *mut *mut std::ffi::c_void,
            ) -> windows::core::HRESULT =
                std::mem::transmute(GetProcAddress(lib, s!("AtlAxGetControl")).ok_or_else(fail)?);
            if init() == 0 {
                return Err(fail());
            }
            // Keep the ActiveX canvas clipped to its viewport at every zoom
            // level. Both windows belong to this STA and the child drops first.
            let viewport = Child(CreateWindowExW(
                windows::Win32::UI::WindowsAndMessaging::WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                w!(""),
                WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
                0,
                0,
                width,
                height,
                Some(HWND(parent as _)),
                None,
                None,
                None,
            )?);
            let child = Child(CreateWindowExW(
                windows::Win32::UI::WindowsAndMessaging::WINDOW_EX_STYLE::default(),
                w!("AtlAxWin"),
                w!("{A0C63C30-F08D-4AB4-907C-34905D770C7D}"),
                WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
                0,
                0,
                width,
                height,
                Some(viewport.0),
                None,
                None,
                None,
            )?);
            let mut raw = std::ptr::null_mut();
            control(child.0, &raw mut raw).ok()?;
            if raw.is_null() {
                return Err(fail());
            }
            let client = IUnknown::from_raw(raw).cast::<IDispatch>()?;
            (viewport, child, client)
        };
        put(&client, "Server", p.host.as_str())?;
        if let Some((domain, user)) = p.user.split_once('\\') {
            put(&client, "Domain", domain)?;
            put(&client, "UserName", user)?;
        } else if !p.user.is_empty() {
            put(&client, "UserName", p.user.as_str())?;
        }
        put(&client, "DesktopWidth", width.clamp(800, 8192))?;
        put(&client, "DesktopHeight", height.clamp(600, 8192))?;
        put(&client, "ColorDepth", p.color_depth as i32)?;
        let adv = IDispatch::try_from(&get(&client, "AdvancedSettings9")?)?;
        put(&adv, "RDPPort", i32::from(p.port))?;
        put(&adv, "EnableCredSspSupport", true)?;
        put(&adv, "AuthenticationLevel", 2_i32)?;
        put(&adv, "RedirectClipboard", p.clipboard)?;
        for field in [
            "RedirectDrives",
            "RedirectPrinters",
            "RedirectSmartCards",
            "RedirectPorts",
        ] {
            put(&adv, field, false)?;
        }
        put(&adv, "SmartSizing", true)?;
        let _ = put(&adv, "OverallConnectionTimeout", 30_i32);
        let _ = put(&adv, "SingleConnectionTimeout", 15_i32);
        put(&adv, "EnableAutoReconnect", true)?;
        put(&adv, "MaxReconnectAttempts", 3_i32)?;
        if !p.password.is_empty() {
            put(&adv, "ClearTextPassword", p.password.as_str())?;
        }
        Ok(Self {
            client,
            child,
            viewport,
            shown: None,
            _ole: ole,
        })
    }
    pub(crate) fn connect(&self) -> Result<()> {
        invoke(&self.client, "Connect", DISPATCH_METHOD, None).map(drop)
    }
    pub(crate) fn state(&self) -> i32 {
        get(&self.client, "Connected")
            .and_then(|v| i32::try_from(&v))
            .unwrap_or(-1)
    }
    pub(crate) fn reason(&self) -> i32 {
        get(&self.client, "ExtendedDisconnectReason")
            .and_then(|v| i32::try_from(&v))
            .unwrap_or(-1)
    }
    #[allow(unsafe_code)]
    pub(crate) fn place(
        &mut self,
        area: Option<egui::Rect>,
        scale: f32,
        canvas: Option<egui::Rect>,
        toolbar: Option<egui::Rect>,
    ) {
        let rect = area.map(|r| {
            let cutout = toolbar
                .map(|bar| bar.intersect(r))
                .filter(egui::Rect::is_positive);
            (
                bounds(r, scale),
                bounds(canvas.unwrap_or(r), scale),
                cutout.map(|bar| bounds(bar, scale)),
            )
        });
        if self.shown == rect {
            return;
        }
        let visibility_changed = self.shown.is_some() != rect.is_some();
        let had_cutout = self.shown.is_some_and(|(_, _, cutout)| cutout.is_some());
        self.shown = rect;
        // SAFETY: both HWNDs were created on this STA and remain owned by this control.
        unsafe {
            // A hidden ActiveX descendant can otherwise retain keyboard focus
            // when an egui form opens over a remote session.
            if visibility_changed {
                use windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
                let _ = EnableWindow(self.viewport.0, rect.is_some());
            }
            if let Some((clip, content, cutout)) = rect {
                if cutout.is_some() || had_cutout {
                    self.clip_toolbar(clip, cutout);
                }
                let flags = SWP_SHOWWINDOW | SWP_NOACTIVATE | SWP_NOZORDER;
                let _ = SetWindowPos(
                    self.child.0,
                    None,
                    content.left - clip.left,
                    content.top - clip.top,
                    content.right - content.left,
                    content.bottom - content.top,
                    flags,
                );
                let _ = SetWindowPos(
                    self.viewport.0,
                    None,
                    clip.left,
                    clip.top,
                    clip.right - clip.left,
                    clip.bottom - clip.top,
                    flags,
                );
            } else {
                let _ = ShowWindow(self.viewport.0, SW_HIDE);
                if had_cutout {
                    self.clip_toolbar(RECT::default(), None);
                }
            }
        }
    }
    // The native ActiveX window sits above egui. Exclude just the floating bar
    // from its hit area, keeping the remote desktop at the same size and position.
    #[allow(unsafe_code)]
    fn clip_toolbar(&self, clip: RECT, bar: Option<RECT>) {
        use windows_sys::Win32::Graphics::Gdi::{
            CombineRgn, CreateRectRgn, DeleteObject, RGN_DIFF, RGN_ERROR, SetWindowRgn,
        };
        let window = self.viewport.0.0;
        // SAFETY: this STA owns the viewport. SetWindowRgn takes ownership only
        // on success. The temporary subtraction region always belongs to us.
        unsafe {
            if let Some(bar) = bar {
                let outer = CreateRectRgn(0, 0, clip.right - clip.left, clip.bottom - clip.top);
                let hole = CreateRectRgn(
                    bar.left - clip.left,
                    bar.top - clip.top,
                    bar.right - clip.left,
                    bar.bottom - clip.top,
                );
                let applied = !outer.is_null()
                    && !hole.is_null()
                    && CombineRgn(outer, outer, hole, RGN_DIFF) != RGN_ERROR
                    && SetWindowRgn(window, outer, 1) != 0;
                if !hole.is_null() {
                    DeleteObject(hole);
                }
                if applied {
                    return;
                }
                if !outer.is_null() {
                    DeleteObject(outer);
                }
            }
            SetWindowRgn(window, std::ptr::null_mut(), 1);
        }
    }
}
impl Drop for RdpControl {
    fn drop(&mut self) {
        self.place(None, 1., None, None);
        if self.state() > 0 {
            let _ = invoke(&self.client, "Disconnect", DISPATCH_METHOD, None);
        }
    }
}
mod rdp;
pub(crate) use rdp::Rdp;

#[derive(Default)]
#[allow(clippy::struct_excessive_bools)] // Navigation, trust and viewport are independent.
pub(crate) struct WebState {
    pub url: String,
    pub title: String,
    pub error: String,
    pub ready: bool,
    pub warning: Option<Certificate>,
    pub excepted: bool,
    pub automatic: bool,
    fill_failed: bool,
    shortcut: Option<u32>,
    expanded: bool,
    control: Option<ICoreWebView2Controller>,
    view: Option<ICoreWebView2>,
}
#[derive(Clone, Copy)]
pub(crate) enum WebAction {
    Back,
    Forward,
    Reload,
    DevTools,
    Zoom(f64),
}
pub(crate) struct Web {
    parent: isize,
    state: Rc<RefCell<WebState>>,
    shown: Option<RECT>,
    _ole: Apartment,
}
fn origin(value: &str) -> Option<String> {
    url::Url::parse(value)
        .ok()
        .filter(|u| {
            matches!(u.scheme(), "https" | "http")
                && u.host().is_some()
                && u.username().is_empty()
                && u.password().is_none()
        })
        .map(|u| u.origin().ascii_serialization())
}
// Keep exceptions local to this installation. Neither a profile import nor a
// visit to a different origin in this tab should grant a new exception.
struct SiteTrust {
    site: String,
    file: std::path::PathBuf,
}
impl SiteTrust {
    fn new(base: &std::path::Path, url: &str) -> Option<Self> {
        use sha2::{Digest as _, Sha256};
        let site = origin(url).filter(|s| s.starts_with("https://"))?;
        let file = base
            .join("web-trust")
            .join(format!("{:x}.txt", Sha256::digest(site.as_bytes())));
        Some(Self { site, file })
    }
    fn enabled(&self) -> bool {
        std::fs::read_to_string(&self.file).is_ok_and(|value| value.trim() == self.site)
    }
    fn set(&self, enabled: bool) -> std::io::Result<()> {
        if enabled {
            std::fs::create_dir_all(
                self.file
                    .parent()
                    .ok_or_else(|| std::io::Error::other("TLS"))?,
            )?;
            crate::disk::io::atomic_write_utf8(&self.file, &self.site)
        } else {
            match std::fs::remove_file(&self.file) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                other => other,
            }
        }
    }
}
#[allow(unsafe_code)]
fn configure(view: &ICoreWebView2, p: &Profile, state: &Rc<RefCell<WebState>>) -> Result<()> {
    let mut token = 0;
    let automatic = state.borrow().automatic;
    // SAFETY: WebView2 invokes these handlers on the owning UI apartment. Strings
    // returned by COM are consumed exactly once, callbacks only retain weak state.
    unsafe {
        let settings = view.Settings()?;
        settings.SetIsWebMessageEnabled(false)?;
        settings.SetAreHostObjectsAllowed(false)?;
        settings
            .cast::<ICoreWebView2Settings4>()?
            .SetIsPasswordAutosaveEnabled(p.remember && !automatic)?;
        let start = NavigationStartingEventHandler::create(Box::new(move |_, args| {
            if let Some(a) = args {
                let mut ptr = PWSTR::null();
                a.Uri(&raw mut ptr)?;
                if origin(&take_pwstr(ptr)).is_none() {
                    a.SetCancel(true)?;
                }
            }
            Ok(())
        }));
        view.add_NavigationStarting(&start, &raw mut token)?;
        let weak = Rc::downgrade(state);
        let done = NavigationCompletedEventHandler::create(Box::new(move |sender, args| {
            if let (Some(s), Some(v), Some(a)) = (weak.upgrade(), sender, args) {
                let mut success = windows::core::BOOL::default();
                a.IsSuccess(&raw mut success)?;
                let mut url = PWSTR::null();
                let mut title = PWSTR::null();
                v.Source(&raw mut url)?;
                v.DocumentTitle(&raw mut title)?;
                let (url, title) = (take_pwstr(url), take_pwstr(title));
                if let Ok(mut s) = s.try_borrow_mut() {
                    s.ready = success.as_bool();
                    s.url = url;
                    s.title = title;
                }
            }
            Ok(())
        }));
        view.add_NavigationCompleted(&done, &raw mut token)?;
        let weak = Rc::downgrade(state);
        let allowed = p.certificate.clone();
        let home = origin(&p.host);
        let cert = ServerCertificateErrorDetectedEventHandler::create(Box::new(move |_, args| {
            let Some(a) = args else { return Ok(()) };
            a.SetAction(COREWEBVIEW2_SERVER_CERTIFICATE_ERROR_ACTION_CANCEL)?;
            let mut status = COREWEBVIEW2_WEB_ERROR_STATUS::default();
            a.ErrorStatus(&raw mut status)?;
            if !matches!(
                status,
                COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_COMMON_NAME_IS_INCORRECT
                    | COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_EXPIRED
                    | COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_IS_INVALID
            ) {
                return Ok(());
            }
            let mut ptr = PWSTR::null();
            a.RequestUri(&raw mut ptr)?;
            let Some(site) = origin(&take_pwstr(ptr)) else {
                return Ok(());
            };
            if Some(&site) != home.as_ref() {
                return Ok(());
            }
            if automatic {
                if let Some(s) = weak.upgrade() {
                    s.borrow_mut().excepted = true;
                    a.SetAction(COREWEBVIEW2_SERVER_CERTIFICATE_ERROR_ACTION_ALWAYS_ALLOW)?;
                }
                return Ok(());
            }
            let mut pem = PWSTR::null();
            a.ServerCertificate()?.ToPemEncoding(&raw mut pem)?;
            use sha2::{Digest as _, Sha256};
            let body = take_pwstr(pem);
            use base64::Engine as _;
            let der = base64::engine::general_purpose::STANDARD
                .decode(
                    body.lines()
                        .filter(|s| !s.starts_with('-'))
                        .map(str::trim)
                        .collect::<String>(),
                )
                .map_err(|_| fail())?;
            let current = Certificate {
                site,
                hash: format!("{:x}", Sha256::digest(der)),
                status: status.0,
            };
            if let Some(s) = weak.upgrade() {
                if allowed.as_ref() == Some(&current) {
                    s.borrow_mut().excepted = true;
                    a.SetAction(COREWEBVIEW2_SERVER_CERTIFICATE_ERROR_ACTION_ALWAYS_ALLOW)?;
                } else {
                    s.borrow_mut().warning = Some(current);
                }
            }
            Ok(())
        }));
        view.cast::<ICoreWebView2_14>()?
            .add_ServerCertificateErrorDetected(&cert, &raw mut token)?;
        if !p.user.is_empty()
            && !p.password.is_empty()
            && p.host.starts_with("https://")
            && !automatic
            && p.certificate.is_none()
        {
            let site = origin(&p.host);
            let user = p.user.clone();
            let password = zeroize::Zeroizing::new(p.password.clone());
            let mut answered = false;
            let auth =
                BasicAuthenticationRequestedEventHandler::create(Box::new(move |_, args| {
                    if let Some(a) = args {
                        let mut ptr = PWSTR::null();
                        a.Uri(&raw mut ptr)?;
                        let request_origin = origin(&take_pwstr(ptr));
                        if !answered && site == request_origin {
                            answered = true;
                            let response = a.Response()?;
                            response.SetUserName(&HSTRING::from(&user))?;
                            response.SetPassword(&HSTRING::from(password.as_str()))?;
                        }
                    }
                    Ok(())
                }));
            view.cast::<ICoreWebView2_10>()?
                .add_BasicAuthenticationRequested(&auth, &raw mut token)?;
        }
    }
    Ok(())
}
impl Web {
    pub(crate) fn site(&self) -> Option<String> {
        let s = self.state.borrow();
        if !s.ready || s.warning.is_some() {
            return None;
        }
        origin(&s.url)
    }
    pub(crate) fn can_fill(&self, site: &str) -> bool {
        let s = self.state.borrow();
        site.starts_with("https://")
            && s.ready
            && !s.automatic
            && !s.excepted
            && s.warning.is_none()
            && origin(&s.url).as_deref() == Some(site)
    }
    pub(crate) fn take_fill_failure(&self) -> bool {
        std::mem::take(&mut self.state.borrow_mut().fill_failed)
    }
    /// A single explicit fill request. Never observe a form submission or read field values.
    #[allow(unsafe_code)]
    pub(crate) fn fill_login(&self, site: &str, user: &str, password: &str) -> Result<()> {
        if !self.can_fill(site) {
            return Err(fail());
        }
        let view = self.state.borrow().view.clone().ok_or_else(fail)?;
        let state = Rc::downgrade(&self.state);
        let done =
            webview2_com::ExecuteScriptCompletedHandler::create(Box::new(move |result, reply| {
                if (result.is_err() || reply != "true")
                    && let Some(state) = state.upgrade()
                {
                    state.borrow_mut().fill_failed = true;
                }
                Ok(())
            }));
        // SAFETY: read the URL and schedule on the controller's UI thread. The
        // handler retains only a weak reference and receives a boolean result.
        unsafe {
            let mut url = PWSTR::null();
            view.Source(&raw mut url)?;
            if origin(&take_pwstr(url)).as_deref() != Some(site) {
                return Err(fail());
            }
            let args = zeroize::Zeroizing::new(
                serde_json::to_string(&(site, user, password)).map_err(|_| fail())?,
            );
            let js = zeroize::Zeroizing::new(format!(
                "{}({})",
                include_str!("fill_login.js").trim(),
                args.as_str()
            ));
            view.ExecuteScript(&HSTRING::from(js.as_str()), &done)
        }
    }
    pub(crate) fn trust_site(url: &str, enabled: bool) -> std::io::Result<()> {
        let rule = crate::app_identity::local_data_dir()
            .and_then(|base| SiteTrust::new(&base, url))
            .ok_or_else(|| std::io::Error::other("HTTPS"))?;
        rule.set(enabled)
    }
    pub(crate) fn new(parent: isize, p: &Profile) -> Result<Self> {
        let base = crate::app_identity::local_data_dir().ok_or_else(fail)?;
        Self::with_base(parent, p, &base)
    }
    #[allow(unsafe_code)]
    fn with_base(parent: isize, p: &Profile, base: &std::path::Path) -> Result<Self> {
        let ole = Apartment::start()?;
        let rule = SiteTrust::new(base, &p.host).filter(SiteTrust::enabled);
        let state = Rc::new(RefCell::new(WebState {
            automatic: rule.is_some(),
            ..WebState::default()
        }));
        let mut folder = base.join("web").join(p.browser_key());
        if let Some(rule) = rule {
            // WebView2 shares certificate decisions within a browser session.
            folder = folder
                .join("site-exception")
                .join(rule.file.file_stem().ok_or_else(fail)?);
        } else if p.certificate.is_some() {
            folder = folder
                .join(format!("exception-{}", std::process::id()))
                .join(
                    p.certificate
                        .as_ref()
                        .map_or("", |c| c.hash.as_str())
                        .chars()
                        .filter(char::is_ascii_hexdigit)
                        .collect::<String>(),
                );
        }
        let weak = Rc::downgrade(&state);
        let profile = p.clone();
        if parent == 0 {
            return Err(fail());
        }
        // SAFETY: both asynchronous stages are tied to the UI apartment. Dropping
        // a pending tab cancels setup before any navigation.
        unsafe {
            let make = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(
                move |hr, env| {
                    let Some(s) = weak.upgrade() else {
                        return Ok(());
                    };
                    let result = hr.and_then(|()| env.ok_or_else(fail)).and_then(|env| {
                        let handler = CreateCoreWebView2ControllerCompletedHandler::create(
                            Box::new(move |hr, c| {
                                let Some(s) = weak.upgrade() else {
                                    return Ok(());
                                };
                                let result = hr.and_then(|()| c.ok_or_else(fail)).and_then(|c| {
                                    c.SetIsVisible(false)?;
                                    let sink = Rc::downgrade(&s);
                                    let keys = webview2_com::AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                                        use webview2_com::Microsoft::Web::WebView2::Win32::{COREWEBVIEW2_KEY_EVENT_KIND, COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN};
                                        use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_SHIFT};
                                        let (Some(a), Some(state)) = (args, sink.upgrade()) else { return Ok(()) };
                                        let mut key = 0;
                                        let mut event = COREWEBVIEW2_KEY_EVENT_KIND::default();
                                        a.KeyEventKind(&raw mut event)?;
                                        a.VirtualKey(&raw mut key)?;
                                        if event != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN {
                                            return Ok(());
                                        }
                                        let Ok(mut state) = state.try_borrow_mut() else { return Ok(()) };
                                        if key == 122 || key == 27 && state.expanded
                                            || GetKeyState(i32::from(VK_CONTROL.0)) < 0 && matches!(key, 68 | 76 | 84 | 87)
                                        {
                                            let mut flags = 0;
                                            a.KeyEventLParam(&raw mut flags)?;
                                            if flags & (1 << 30) == 0 {
                                                if key == 84 && GetKeyState(i32::from(VK_SHIFT.0)) < 0 {
                                                    key = 340;
                                                }
                                                state.shortcut = Some(key);
                                            }
                                            drop(state);
                                            a.SetHandled(true)?;
                                        }
                                        Ok(())
                                    }));
                                    let mut token=0;
                                    c.add_AcceleratorKeyPressed(&keys,&raw mut token)?;
                                    let view = c.CoreWebView2()?;
                                    configure(&view, &profile, &s)?;
                                    view.Navigate(&HSTRING::from(&profile.host))?;
                                    let mut data = s.borrow_mut();
                                    data.view = Some(view);
                                    data.control = Some(c);
                                    Ok(())
                                });
                                if let Err(e) = result {
                                    s.borrow_mut().error = e.to_string();
                                }
                                Ok(())
                            }),
                        );
                        env.CreateCoreWebView2Controller(HWND(parent as _), &handler)
                    });
                    if let Err(e) = result {
                        s.borrow_mut().error = e.to_string();
                    }
                    Ok(())
                },
            ));
            CreateCoreWebView2EnvironmentWithOptions(
                PCWSTR::null(),
                &HSTRING::from(folder.as_os_str()),
                None,
                &make,
            )?;
        }
        Ok(Self {
            parent,
            state,
            shown: None,
            _ole: ole,
        })
    }
    /// Keep both windows alive while the asynchronous controller is starting.
    #[allow(unsafe_code)]
    pub(crate) fn reparent(&mut self, parent: isize) -> Result<bool> {
        if self.parent == parent {
            return Ok(true);
        }
        if parent == 0 {
            return Err(fail());
        }
        let Some(controller) = self.state.borrow().control.clone() else {
            return Ok(false);
        };
        self.place(None, 1.);
        // SAFETY: WebView2 and both live top-level windows belong to this UI STA.
        // Move the controller itself to keep navigation and unsaved form state.
        unsafe {
            controller.SetParentWindow(HWND(parent as _))?;
        }
        self.parent = parent;
        Ok(true)
    }
    pub(crate) fn set_expanded(&self, value: bool) {
        self.state.borrow_mut().expanded = value;
    }
    pub(crate) fn shortcut(&self) -> Option<u32> {
        self.state.borrow_mut().shortcut.take()
    }
    #[allow(unsafe_code)]
    pub(crate) fn focus_parent(parent: isize) {
        // SAFETY: the frame passes its own live HWND on the UI thread.
        if parent != 0 {
            unsafe {
                let _ =
                    windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(Some(HWND(parent as _)));
            }
        }
    }
    #[allow(unsafe_code)]
    pub(crate) fn focus_local_input(parent: isize) {
        use windows_sys::Win32::UI::{
            Input::KeyboardAndMouse::GetFocus, WindowsAndMessaging::GetForegroundWindow,
        };
        // SAFETY: only compare handles on this thread. Never activate an
        // application in the background or re-focus an already focused form.
        if parent != 0
            && unsafe { GetForegroundWindow() as isize == parent && GetFocus() as isize != parent }
        {
            Self::focus_parent(parent);
        }
    }
    pub(crate) fn data(&self) -> std::cell::Ref<'_, WebState> {
        self.state.borrow()
    }
    #[allow(unsafe_code)]
    pub(crate) fn navigate(&self, url: &str) -> Result<()> {
        if origin(url).is_none() {
            return Err(fail());
        }
        let view = self.state.borrow().view.clone().ok_or_else(fail)?;
        // SAFETY: live WebView2 on its owning thread, with a validated HTTP(S) URL.
        unsafe { view.Navigate(&HSTRING::from(url)) }
    }
    #[allow(unsafe_code)]
    pub(crate) fn action(&self, a: WebAction) {
        let Some(v) = self.state.borrow().view.clone() else {
            return;
        };
        // SAFETY: commands apply only to this tab's live UI-thread interfaces.
        unsafe {
            let _ = match a {
                WebAction::Back => v.GoBack(),
                WebAction::Forward => v.GoForward(),
                WebAction::Reload => v.Reload(),
                WebAction::DevTools => v.OpenDevToolsWindow(),
                WebAction::Zoom(z) => {
                    if let Some(c) = self.state.borrow().control.clone() {
                        c.SetZoomFactor(z)
                    } else {
                        return;
                    }
                }
            };
        }
    }
    #[allow(unsafe_code)]
    pub(crate) fn place(&mut self, area: Option<egui::Rect>, scale: f32) {
        let Some(c) = self.state.borrow().control.clone() else {
            return;
        };
        let rect = area.map(|r| bounds(r, scale));
        if self.shown == rect {
            return;
        }
        self.shown = rect;
        // SAFETY: coordinates are physical client pixels of the controller's parent.
        unsafe {
            if let Some(r) = rect {
                let _ = c.SetBounds(r);
            }
            let _ = c.SetIsVisible(rect.is_some());
        }
    }
}
impl Drop for Web {
    #[allow(unsafe_code)]
    fn drop(&mut self) {
        let c = self.state.borrow_mut().control.take();
        // SAFETY: close the owned controller before releasing the apartment.
        if let Some(c) = c {
            unsafe {
                let _ = c.Close();
            }
        }
    }
}

#[test]
fn automatic_trust_is_local_exact_and_revocable() -> std::io::Result<()> {
    let base = tempfile::tempdir()?;
    let rule = |url| SiteTrust::new(base.path(), url).ok_or_else(|| std::io::Error::other("site"));
    let site = rule("https://demo.example:443/ui/")?;
    assert!(!site.enabled());
    site.set(true)?;
    assert!(rule("https://DEMO.example/account")?.enabled());
    assert!(!rule("https://demo.example:8443/ui/")?.enabled());
    assert!(!rule("https://demo.example.invalid/")?.enabled());
    assert!(SiteTrust::new(base.path(), "http://demo.example").is_none());
    assert!(SiteTrust::new(base.path(), "https://user@demo.example").is_none());
    site.set(false)?;
    assert!(!site.enabled());
    Ok(())
}
#[cfg(test)]
pub(crate) fn test_parent() -> Result<(isize, impl Drop)> {
    let window = tests::parent()?;
    Ok((window.0.0 as isize, window))
}
#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, TranslateMessage, WS_OVERLAPPEDWINDOW,
    };
    #[allow(unsafe_code)]
    pub(super) fn parent() -> Result<Child> {
        // SAFETY: hidden, thread-owned window used only by the native smoke tests.
        unsafe {
            CreateWindowExW(
                windows::Win32::UI::WindowsAndMessaging::WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                w!("Notepad. QA"),
                WS_OVERLAPPEDWINDOW,
                0,
                0,
                800,
                600,
                None,
                None,
                None,
                None,
            )
            .map(Child)
        }
    }
    #[test]
    #[ignore = "requires Explorer notification area"]
    #[allow(unsafe_code)]
    fn native_desktop_tray_wakes_without_an_editor_frame() -> Result<()> {
        use windows::Win32::UI::WindowsAndMessaging::{
            GWL_STYLE, GetWindowLongW, WINDOW_EX_STYLE, WS_VISIBLE,
        };
        let host = parent()?;
        // SAFETY: the parent stays hidden. Only its thread-owned child changes
        // visibility, so this test cannot cover the user's desktop.
        let child = Child(unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                w!("Tray test"),
                WS_CHILD,
                0,
                0,
                16,
                16,
                Some(host.0),
                None,
                None,
                None,
            )?
        });
        let window = child.0.0 as isize;
        let message = crate::win_ffi::tray::WAKE;
        for _ in 0..2 {
            assert!(crate::win_ffi::tray::hide(window));
            assert!(
                std::thread::spawn(move || crate::win_ffi::wake_window(window))
                    .join()
                    .is_ok()
            );
            let mut msg = MSG::default();
            // SAFETY: dispatch just the wake message to our own live child.
            unsafe {
                assert!(
                    PeekMessageW(&raw mut msg, Some(child.0), message, message, PM_REMOVE)
                        .as_bool()
                );
                DispatchMessageW(&raw const msg);
                assert_ne!(GetWindowLongW(child.0, GWL_STYLE) as u32 & WS_VISIBLE.0, 0);
            }
            assert!(!crate::win_ffi::tray::restore(window));
        }
        Ok(())
    }
    #[test]
    #[ignore = "requires Explorer tray, simulates a busy then released hotkey"]
    #[allow(unsafe_code)]
    fn quick_access_tray_and_minimized_hotkey() -> Result<()> {
        use crate::win_ffi::tray;
        use windows::Win32::UI::WindowsAndMessaging::WINDOW_EX_STYLE;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            SIZE_MINIMIZED, SIZE_RESTORED, SendMessageW, WM_HOTKEY, WM_SIZE,
        };
        let host = parent()?;
        // SAFETY: only the test thread's hidden child receives synthetic window messages.
        let child = Child(unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                w!("Quick test"),
                WS_CHILD,
                0,
                0,
                16,
                16,
                Some(host.0),
                None,
                None,
                None,
            )?
        });
        let hwnd = child.0.0;
        let window = hwnd as isize;
        tray::install_space_handler(window);
        tray::TEST_REGISTRATION.set(Some(false));
        // SAFETY: host and child stay alive until these synchronous calls return.
        unsafe {
            SendMessageW(hwnd, WM_SIZE, SIZE_MINIMIZED as usize, 0);
            SendMessageW(hwnd, WM_HOTKEY, usize::from(tray::QUICK_ID), 0);
            assert!(!tray::quick_requested());
            tray::TEST_REGISTRATION.set(Some(true));
            SendMessageW(
                hwnd,
                windows_sys::Win32::UI::WindowsAndMessaging::WM_TIMER,
                tray::RETRY,
                0,
            );
            SendMessageW(hwnd, WM_HOTKEY, usize::from(tray::QUICK_ID), 0);
            assert!(tray::quick_requested());
            assert!(!tray::quick_requested());
            SendMessageW(hwnd, WM_SIZE, SIZE_RESTORED as usize, 0);
            SendMessageW(hwnd, WM_HOTKEY, usize::from(tray::QUICK_ID), 0);
            assert!(!tray::quick_requested());
            assert!(tray::hide(window));
            SendMessageW(hwnd, WM_HOTKEY, usize::from(tray::QUICK_ID), 0);
            assert!(tray::quick_requested());
            assert!(!tray::restore(window));
            tray::reserve_alt_space(false);
            tray::TEST_REGISTRATION.set(None);
            SendMessageW(hwnd, WM_SIZE, SIZE_MINIMIZED as usize, 0);
            SendMessageW(hwnd, WM_HOTKEY, usize::from(tray::QUICK_ID), 0);
            assert!(!tray::quick_requested());
        }
        Ok(())
    }
    #[test]
    #[ignore = "requires Explorer notification area"]
    fn native_desktop_tray_lifetime() -> Result<()> {
        let host = parent()?;
        let window = host.0.0 as isize;
        crate::win_ffi::set_window_icons_from_exe(window);
        assert!(crate::win_ffi::tray::hide(window));
        assert!(crate::win_ffi::tray::hide(window));
        drop(host);
        assert!(!crate::win_ffi::tray::restore(window));
        Ok(())
    }
    #[test]
    #[ignore = "requires installed Windows RDP ActiveX"]
    fn native_desktop_rdp_configure_without_connecting() -> Result<()> {
        let host = parent()?;
        let mut p = Profile::default();
        p.host = "example.invalid".into();
        p.user = "tester".into();
        p.password = "dummy".into();
        p.port = 3389;
        p.clipboard = true;
        for (depth, (w, h)) in crate::remote::work::RdpColorDepth::ALL.into_iter().zip([
            (1024, 768),
            (1280, 720),
            (2560, 1440),
            (1440, 2560),
            (5120, 1440),
        ]) {
            p.color_depth = depth;
            let mut c = RdpControl::new(host.0.0 as isize, &p, w, h)?;
            assert_eq!(i32::try_from(&get(&c.client, "ColorDepth")?)?, depth as i32);
            let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(320., 180.));
            for area in [Some(rect), None, Some(rect)] {
                c.place(area, 1., None, None);
                // SAFETY: the viewport belongs to this test's live RDP control.
                #[allow(unsafe_code)]
                let enabled = unsafe {
                    windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(c.viewport.0)
                };
                assert_eq!(enabled.as_bool(), area.is_some());
            }
            // Verify the physical viewport region, including a nonzero origin
            // and a scaled monitor. The remote caption at the right stays live.
            let area = rect.translate(egui::vec2(30., 50.));
            for dx in [0., -50., 50.] {
                let bar = egui::Rect::from_min_size(
                    area.min + egui::vec2(110. + dx, 0.),
                    egui::vec2(100., 24.),
                );
                c.place(Some(area), 1.5, None, Some(bar));
                use windows_sys::Win32::Graphics::Gdi::{
                    CreateRectRgn, DeleteObject, GetWindowRgn, PtInRegion, RGN_ERROR,
                };
                // SAFETY: the control owns a live HWND. We own this copy of the region.
                #[allow(unsafe_code)]
                let hit = unsafe {
                    let r = CreateRectRgn(0, 0, 0, 0);
                    assert!(!r.is_null());
                    let ok = GetWindowRgn(c.viewport.0.0, r) != RGN_ERROR;
                    let x = ((160. + dx) * 1.5) as i32;
                    let result = (
                        ok,
                        PtInRegion(r, x, 5),
                        PtInRegion(r, 475, 5),
                        PtInRegion(r, x, 40),
                    );
                    DeleteObject(r);
                    result
                };
                assert!(hit.0 && hit.1 == 0 && hit.2 != 0 && hit.3 != 0);
            }
            c.place(Some(area), 1.5, None, None);
            assert_eq!(c.state(), 0);
            assert_eq!(i32::try_from(&get(&c.client, "DesktopWidth")?)?, w);
            assert_eq!(i32::try_from(&get(&c.client, "DesktopHeight")?)?, h);
        }
        Ok(())
    }
    #[test]
    #[ignore = "requires installed WebView2 Runtime"]
    #[allow(unsafe_code)]
    fn native_desktop_browser_loopback() -> std::result::Result<(), Box<dyn std::error::Error>> {
        use std::io::{Read as _, Write as _};
        let other = parent()?;
        let parent = parent()?;
        let base = tempfile::tempdir()?;
        let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
        let host = format!("http://{}/", listener.local_addr()?);
        listener.set_nonblocking(true)?;
        let mut p = Profile::default();
        p.host = host;
        p.test_key();
        let mut control = Web::with_base(parent.0.0 as isize, &p, base.path())?;
        assert!(!control.reparent(other.0.0 as isize)?);
        // A speculative browser connection can precede the real GET. Serve
        // every request until navigation finishes, with bounded waits.
        let (stop, stopped) = std::sync::mpsc::channel::<()>();
        let worker = std::thread::spawn(move || {
            use std::time::Duration;
            while matches!(
                stopped.recv_timeout(Duration::from_millis(5)),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout)
            ) {
                if let Ok((mut stream, _)) = listener.accept() {
                    stream.set_nonblocking(false)?;
                    stream.set_read_timeout(Some(Duration::from_millis(250)))?;
                    stream.set_write_timeout(Some(Duration::from_millis(250)))?;
                    if stream.read(&mut [0u8; 2048]).is_ok_and(|n| n > 0) {
                        let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nConnection: close\r\n\r\n<title>NotepadQA</title>ok");
                    }
                }
            }
            Ok::<_, std::io::Error>(())
        });
        let navigation = wait_for_browser(&control);
        drop(stop);
        worker.join().map_err(|_| "loopback server stopped")??;
        navigation?;
        assert_eq!(control.data().title, "NotepadQA");
        let controller = control.data().control.clone().ok_or("missing controller")?;
        for target in [other.0, parent.0] {
            assert!(control.reparent(target.0 as isize)?);
            let mut actual = HWND::default();
            // SAFETY: this test owns the live controller and the output HWND slot.
            unsafe {
                controller.ParentWindow(&raw mut actual)?;
            }
            assert_eq!(target, actual);
            assert_eq!(control.data().title, "NotepadQA");
        }
        let site = control.site().ok_or("missing site")?;
        assert_eq!(site, p.host.trim_end_matches('/'));
        assert!(!control.can_fill(&site));
        assert!(control.fill_login(&site, "qa", "fixture").is_err());
        Ok(())
    }
    // Supply an ephemeral self-signed PKCS#12 fixture for a loopback-only test.
    #[test]
    #[ignore = "requires WebView2 and NOTEPAD_TEST_PFX"]
    fn browser_self_signed_local_exception() -> std::result::Result<(), Box<dyn std::error::Error>>
    {
        use std::io::{Read as _, Write as _};
        use suppaftp::native_tls::{Identity, TlsAcceptor};
        let bytes = std::fs::read(std::env::var("NOTEPAD_TEST_PFX")?)?;
        let tls = TlsAcceptor::new(Identity::from_pkcs12(&bytes, "fixture")?)?;
        let parent = parent()?;
        let base = tempfile::tempdir()?;
        let server = std::net::TcpListener::bind("127.0.0.1:0")?;
        let mut p = Profile::default();
        p.host = format!("https://{}/", server.local_addr()?);
        let rule = SiteTrust::new(base.path(), &p.host).ok_or("origin")?;
        rule.set(true)?;
        let _worker = std::thread::spawn(move || {
            for stream in server.incoming().take(12).flatten() {
                let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(2)));
                if let Ok(mut connection) = tls.accept(stream)
                    && connection.read(&mut [0u8; 2048]).is_ok_and(|n| n > 0)
                {
                    let _=connection.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nConnection: close\r\n\r\n<title>NotepadQA</title>ok");
                    break;
                }
            }
        });
        let control = Web::with_base(parent.0.0 as isize, &p, base.path())?;
        wait_for_browser(&control)?;
        let state = control.data();
        assert!(state.automatic && state.excepted && state.warning.is_none());
        Ok(())
    }
    #[allow(unsafe_code)]
    fn wait_for_browser(control: &Web) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(15);
        while std::time::Instant::now() < until {
            // SAFETY: process only this test thread's queued window messages.
            unsafe {
                let mut msg = MSG::default();
                while PeekMessageW(&raw mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&raw const msg);
                    DispatchMessageW(&raw const msg);
                }
            }
            let s = control.data();
            if !s.error.is_empty() {
                return Err(s.error.clone().into());
            }
            if s.ready {
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        Err("browser timeout".into())
    }
}
