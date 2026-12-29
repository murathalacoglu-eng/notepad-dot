//! One UI thread owns the hotkeys, the temporary tool windows and clipboard listener.
mod clipboard;
mod ocr;
mod shot;
mod window;
use crate::desktop_tools::{NAMES, Settings};
use std::{
    cell::{Cell, RefCell},
    sync::mpsc,
};
use windows_sys::Win32::{
    Foundation::HWND,
    System::DataExchange::{AddClipboardFormatListener, RemoveClipboardFormatListener},
    UI::{
        Input::KeyboardAndMouse::{MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey},
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::{
            KillTimer, PostMessageW, SetTimer, WM_APP, WM_CLIPBOARDUPDATE, WM_HOTKEY, WM_NCDESTROY,
            WM_TIMER,
        },
    },
};
const BASE: u16 = 0x5120;
const RETRY: usize = 0x5130;
const EXPIRE: usize = RETRY + 1;
const READ: usize = RETRY + 2;
const OCR: usize = RETRY + 3;
const PASTE: usize = RETRY + 4;
const OCR_READY: u32 = WM_APP + 0x370;
const COLOR_READY: u32 = WM_APP + 0x371;
const SHOT_READY: u32 = WM_APP + 0x372;
const SHOT_TIMER: usize = RETRY + 5;

#[allow(unsafe_code)]
fn notify(window: isize, message: u32) {
    // SAFETY: a wake-up only, no handles or pointers to worker data in the message.
    unsafe {
        PostMessageW(window as HWND, message, 0, 0);
    }
}

thread_local! {
    static MAIN:Cell<isize>=const{Cell::new(0)};
    static OPTIONS:RefCell<Settings>=RefCell::new(Settings::default());
    static ACTIVE:Cell<[bool;6]>=const{Cell::new([false;6])};
    static LISTENING:Cell<bool>=const{Cell::new(false)};
    static RESULT:RefCell<Option<mpsc::Receiver<Result<String,String>>>>=const{RefCell::new(None)};
}
pub(super) fn owner() -> HWND {
    MAIN.get() as HWND
}
pub(crate) fn registered(i: usize) -> bool {
    ACTIVE.get()[i]
}
pub(crate) fn clear() {
    clipboard::clear();
}
pub(crate) fn count() -> usize {
    clipboard::count()
}
pub(super) fn menu() -> Vec<(usize, String)> {
    if MAIN.get() == 0 {
        return Vec::new();
    }
    OPTIONS.with_borrow(|s| {
        s.bindings()
            .enumerate()
            .filter(|(i, b)| b.enabled && (*i != 3 || LISTENING.get()))
            .map(|(i, b)| {
                (
                    i + 10,
                    if registered(i) {
                        format!("{}\t{}", NAMES[i], b.label())
                    } else {
                        NAMES[i].to_owned()
                    },
                )
            })
            .collect()
    })
}

pub(super) fn start(i: usize, from_tray: bool) {
    if !OPTIONS.with_borrow(|s| s.bindings().nth(i).is_some_and(|b| b.enabled))
        || (i == 3 && !LISTENING.get())
    {
        return;
    }
    if i == 2 && RESULT.with_borrow(Option::is_some) {
        window::notice("Metin okunuyor…");
        return;
    }
    if shot::active() {
        return;
    }
    if i >= 4 {
        window::close(true);
        shot::start(i == 5);
    } else {
        window::start(i, from_tray);
    }
}

#[allow(unsafe_code)]
pub(crate) fn install(window: isize, settings: &Settings) {
    // SAFETY: called by the app creator with the live primary UI thread's HWND.
    if window != 0
        && unsafe { SetWindowSubclass(window as HWND, Some(handler), usize::from(BASE), 0) } != 0
    {
        MAIN.set(window);
        configure(settings);
    }
}
#[allow(unsafe_code)]
fn release(hwnd: HWND) {
    // SAFETY: only registrations made by this window are released.
    unsafe {
        for (id, active) in (BASE..).zip(ACTIVE.get()) {
            if active {
                UnregisterHotKey(hwnd, i32::from(id));
            }
        }
        ACTIVE.set([false; 6]);
        if LISTENING.replace(false) {
            RemoveClipboardFormatListener(hwnd);
        }
        for timer in [RETRY, EXPIRE, READ, PASTE] {
            KillTimer(hwnd, timer);
        }
    }
}
#[allow(unsafe_code)]
pub(crate) fn configure(settings: &Settings) {
    let hwnd = owner();
    if hwnd.is_null() {
        return;
    }
    release(hwnd);
    OPTIONS.set(settings.clone());
    if settings.keys[3].enabled {
        clipboard::reset_sequence();
        // SAFETY: only the opted-in primary window subscribes to clipboard changes.
        unsafe {
            LISTENING.set(AddClipboardFormatListener(hwnd) != 0);
            SetTimer(hwnd, EXPIRE, 10000, None);
        }
        clipboard::prune();
    } else {
        clear();
    }
    register(hwnd);
}
#[allow(unsafe_code)]
fn register(hwnd: HWND) {
    let mut active = ACTIVE.get();
    let mut retry = false;
    let keys = OPTIONS.with_borrow(|s| s.keys.into_iter().chain(s.capture.keys));
    // SAFETY: HWND belongs to this thread; ids are unique in the app.
    unsafe {
        for ((id, b), slot) in (BASE..).zip(keys).zip(&mut active) {
            if !*slot && b.enabled && (id != BASE + 3 || LISTENING.get()) {
                *slot = RegisterHotKey(
                    hwnd,
                    i32::from(id),
                    b.modifiers | MOD_NOREPEAT,
                    u32::from(b.key),
                ) != 0;
                retry |= !*slot;
            }
        }
        ACTIVE.set(active);
        if retry {
            SetTimer(hwnd, RETRY, 4000, None);
        } else {
            KillTimer(hwnd, RETRY);
        }
    }
}

#[allow(unsafe_code)]
fn timer(id: usize, ms: u32) {
    // SAFETY: window timer callbacks are routed by the owner thread.
    unsafe {
        SetTimer(owner(), id, ms, None);
    }
}
#[allow(unsafe_code)]
fn cancel_timer(id: usize) {
    // SAFETY: only touches our own window timers.
    unsafe {
        KillTimer(owner(), id);
    }
}
pub(crate) fn languages() -> Vec<(String, String)> {
    windows::Media::Ocr::OcrEngine::AvailableRecognizerLanguages()
        .map(|langs| {
            langs
                .into_iter()
                .filter_map(|l| {
                    let tag = l.LanguageTag().ok()?.to_string();
                    let name = l.DisplayName().ok()?.to_string();
                    Some((tag.clone(), format!("{name} ({tag})")))
                })
                .collect()
        })
        .unwrap_or_default()
}
fn recognize(pixels: ocr::Pixels) {
    let language = OPTIONS.with_borrow(|s| s.language.clone());
    let window = MAIN.get();
    let (tx, rx) = mpsc::channel();
    if std::thread::Builder::new()
        .name("selected-text".into())
        .spawn(move || {
            if tx.send(ocr::read(&pixels, &language)).is_ok() {
                notify(window, OCR_READY);
            }
        })
        .is_err()
    {
        window::notice("OCR başlatılamadı.");
        return;
    }
    RESULT.set(Some(rx));
    // Fallback only, in case the worker exits or the UI message queue is full.
    timer(OCR, 1000);
}
fn finish_ocr() {
    let Some(rx) = RESULT.take() else {
        cancel_timer(OCR);
        return;
    };
    let result = match rx.try_recv() {
        Ok(result) => result,
        Err(mpsc::TryRecvError::Empty) => {
            RESULT.set(Some(rx));
            return;
        }
        Err(mpsc::TryRecvError::Disconnected) => Err("Metin okunamadı.".into()),
    };
    cancel_timer(OCR);
    match result {
        Ok(text) => clipboard::copy(&text, "Metin panoya kopyalandı"),
        Err(e) => window::notice(&e),
    }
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
    if msg == OCR_READY {
        finish_ocr();
        return 0;
    }
    if msg == SHOT_READY || msg == WM_TIMER && wp == SHOT_TIMER {
        shot::finish();
        return 0;
    }
    if msg == COLOR_READY {
        window::color_ready();
        return 0;
    }
    if msg == WM_HOTKEY && (id..id + 6).contains(&wp) {
        if registered(wp - id) {
            start(wp - id, false);
        }
        return 0;
    }
    if msg == WM_CLIPBOARDUPDATE && LISTENING.get() {
        timer(READ, 35);
    }
    if msg == WM_TIMER {
        match wp {
            RETRY => register(hwnd),
            EXPIRE => clipboard::prune(),
            READ => {
                cancel_timer(READ);
                if LISTENING.get() {
                    clipboard::remember();
                }
            }
            OCR => finish_ocr(),
            PASTE => clipboard::paste(),
            _ => {
                return unsafe {
                    // SAFETY: pass unrelated timers through unchanged.
                    DefSubclassProc(hwnd, msg, wp, lp)
                };
            }
        }
        return 0;
    }
    // SAFETY: cleanup precedes removal of the subclass on its own thread.
    unsafe {
        if msg == WM_NCDESTROY {
            shot::shutdown();
            cancel_timer(SHOT_TIMER);
            release(hwnd);
            cancel_timer(OCR);
            window::close(false);
            clear();
            MAIN.set(0);
            RemoveWindowSubclass(hwnd, Some(handler), id);
        }
        DefSubclassProc(hwnd, msg, wp, lp)
    }
}
