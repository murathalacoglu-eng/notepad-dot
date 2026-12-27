use super::{OPTIONS, PASTE, owner, window};
use crate::win_ffi::{
    OpenedClipboard, clipboard_bytes_limited, clipboard_format, clipboard_sequence as sequence,
};
use std::{
    cell::{Cell, OnceCell, RefCell},
    collections::VecDeque,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::HWND,
    System::{
        DataExchange::{EmptyClipboard, IsClipboardFormatAvailable, OpenClipboard},
        Ole::{CF_DIB, CF_UNICODETEXT},
    },
    UI::{
        Input::KeyboardAndMouse::{
            GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
            SendInput, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT, VK_V,
        },
        WindowsAndMessaging::GetForegroundWindow,
    },
};
use zeroize::Zeroizing;

const MAX: usize = 2 * 1024 * 1024;
const TOTAL: usize = 32 * 1024 * 1024;
struct Entry {
    id: u32,
    format: u32,
    bytes: Zeroizing<Vec<u8>>,
    saved: Instant,
    search: OnceCell<Zeroizing<String>>,
}
impl Entry {
    fn title(&self, filter: &str) -> Option<String> {
        if self.format != u32::from(CF_UNICODETEXT) {
            let label = format!("Resim   ·   {} KB", self.bytes.len().div_ceil(1024));
            return label.to_lowercase().contains(filter).then_some(label);
        }
        if !filter.is_empty()
            && !self
                .search
                .get_or_init(|| {
                    let content = Zeroizing::new(self.decode(8192));
                    Zeroizing::new(content.to_lowercase())
                })
                .contains(filter)
        {
            return None;
        }
        Some(self.decode(140))
    }
    fn decode(&self, limit: usize) -> String {
        let units = self
            .bytes
            .chunks_exact(2)
            .map(|x| u16::from_le_bytes([x[0], x[1]]))
            .take_while(|&u| u != 0);
        let mut preview = String::new();
        for c in char::decode_utf16(units).take(limit).flatten() {
            preview.push(if c.is_control() { ' ' } else { c });
        }
        preview
    }
}
#[derive(Default)]
struct History(VecDeque<Entry>);
impl History {
    fn prune(&mut self, limit: usize, ttl: Duration) {
        let mut size = 0;
        self.0.truncate(limit);
        self.0.retain(|e| {
            if e.saved.elapsed() >= ttl {
                return false;
            }
            size += e.bytes.len();
            size <= TOTAL
        });
    }
    fn add(&mut self, entry: Entry) {
        if entry.bytes.is_empty() || entry.bytes.len() > MAX {
            return;
        }
        self.0
            .retain(|e| e.format != entry.format || e.bytes != entry.bytes);
        self.0.push_front(entry);
    }
}

thread_local! {
    static HISTORY:RefCell<History>=RefCell::default();
    static LAST:Cell<u32>=const{Cell::new(0)};
    static RETRIES:Cell<u8>=const{Cell::new(0)};
    static TARGET:Cell<Option<(isize,u32,Instant)>>=const{Cell::new(None)};
}
pub(super) fn clear() {
    reset_sequence();
    HISTORY.set(History::default());
    TARGET.set(None);
    window::refresh();
}
pub(super) fn count() -> usize {
    HISTORY.with_borrow(|h| h.0.len())
}
pub(super) fn prune() {
    let (limit, ttl) =
        OPTIONS.with_borrow(|s| (s.limit, Duration::from_secs(60 * u64::from(s.minutes))));
    let old = count();
    HISTORY.with_borrow_mut(|h| h.prune(limit, ttl));
    if old != count() {
        window::refresh();
    }
}
pub(super) fn items(filter: &str) -> Vec<(u32, String)> {
    let query = filter.to_lowercase();
    HISTORY.with_borrow(|h| {
        h.0.iter()
            .filter_map(|e| Some((e.id, e.title(&query)?)))
            .collect()
    })
}
pub(super) fn remove(id: u32) {
    HISTORY.with_borrow_mut(|h| h.0.retain(|e| e.id != id));
}

pub(super) fn reset_sequence() {
    LAST.set(sequence());
    RETRIES.set(0);
}

#[allow(unsafe_code)]
fn read() -> Option<Entry> {
    let Some(_clipboard) = OpenedClipboard::open() else {
        // The source can still own the clipboard shortly after the notification.
        if RETRIES.get() < 3 {
            RETRIES.set(RETRIES.get() + 1);
            super::timer(super::READ, 65);
        } else {
            RETRIES.set(0);
        }
        return None;
    };
    RETRIES.set(0);
    let id = sequence();
    if id == LAST.replace(id) {
        return None;
    }
    // SAFETY: the clipboard is open. Respect the producer's privacy flags before
    // requesting any payload. The size check precedes allocating a local copy.
    let available = |f| unsafe { IsClipboardFormatAvailable(f) != 0 };
    if available(clipboard_format(
        "ExcludeClipboardContentFromMonitorProcessing",
    )) || available(clipboard_format("Clipboard Viewer Ignore"))
    {
        return None;
    }
    let history = clipboard_format("CanIncludeInClipboardHistory");
    if available(history)
        && clipboard_bytes_limited(history, 64)?.get(..4) != Some(&1_u32.to_le_bytes())
    {
        return None;
    }
    let format = [
        u32::from(CF_UNICODETEXT),
        u32::from(CF_DIB),
        clipboard_format("PNG"),
    ]
    .into_iter()
    .find(|&f| available(f))?;
    let mut bytes = Zeroizing::new(clipboard_bytes_limited(format, MAX)?);
    if format == u32::from(CF_UNICODETEXT) {
        let n = bytes.chunks_exact(2).position(|pair| pair == [0, 0])?;
        if n == 0 {
            return None;
        }
        bytes.truncate((n + 1) * 2);
    }
    Some(Entry {
        id,
        format,
        bytes,
        saved: Instant::now(),
        search: OnceCell::new(),
    })
}
pub(super) fn remember() {
    if let Some(e) = read() {
        HISTORY.with_borrow_mut(|h| h.add(e));
        let before = count();
        prune();
        if before == count() {
            window::refresh();
        }
    }
}

pub(super) fn publish(format: u32, bytes: &[u8]) -> bool {
    publish_formats(&[(format, bytes)])
}

#[allow(unsafe_code)]
pub(super) fn publish_formats(formats: &[(u32, &[u8])]) -> bool {
    let hwnd = owner();
    // SAFETY: the live primary HWND owns the clipboard, even when minimized.
    // The guard closes it after the format is published.
    unsafe {
        if hwnd.is_null() || OpenClipboard(hwnd) == 0 {
            return false;
        }
        let open = OpenedClipboard;
        if EmptyClipboard() == 0 {
            return false;
        }
        let mut published = false;
        for &(format, bytes) in formats {
            published |= format != 0 && open.publish(format, bytes).is_ok();
        }
        published
    }
}
pub(super) fn copy(text: &str, message: &str) {
    let data = Zeroizing::new(
        text.encode_utf16()
            .chain(Some(0))
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>(),
    );
    if publish(u32::from(CF_UNICODETEXT), &data) {
        window::notice(message);
    } else {
        window::notice("Pano meşgul. Tekrar deneyin.");
    }
}
pub(super) fn choose(id: u32, target: isize) {
    prune();
    let entry = HISTORY.with_borrow(|h| {
        h.0.iter()
            .find(|e| e.id == id)
            .map(|e| (e.format, e.bytes.clone()))
    });
    window::close(true);
    if let Some((fmt, bytes)) = entry
        && publish(fmt, &bytes)
    {
        let seq = sequence();
        LAST.set(seq);
        TARGET.set(Some((target, seq, Instant::now())));
        super::timer(PASTE, 45);
    } else {
        window::notice("Kayıt artık kullanılamıyor.");
    }
}
#[allow(unsafe_code)]
pub(super) fn paste() {
    let Some((target, seq, when)) = TARGET.get() else {
        super::cancel_timer(PASTE);
        return;
    };
    // SAFETY: paste is triggered only by an explicit selection. Wait for the
    // shortcut's modifiers to be released. Never send keys to another window.
    unsafe {
        if when.elapsed() < Duration::from_secs(1)
            && [VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN]
                .iter()
                .any(|&vk| GetAsyncKeyState(i32::from(vk)) < 0)
        {
            return;
        }
        super::cancel_timer(PASTE);
        TARGET.set(None);
        if seq != sequence() {
            return;
        }
        if target != 0
            && when.elapsed() < Duration::from_secs(1)
            && GetForegroundWindow() == target as HWND
        {
            let key = |vk, flags| INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: vk,
                        dwFlags: flags,
                        ..Default::default()
                    },
                },
            };
            let keys = [
                key(VK_CONTROL, 0),
                key(VK_V, 0),
                key(VK_V, KEYEVENTF_KEYUP),
                key(VK_CONTROL, KEYEVENTF_KEYUP),
            ];
            if SendInput(
                4,
                keys.as_ptr(),
                i32::try_from(std::mem::size_of::<INPUT>()).unwrap_or_default(),
            ) == 4
            {
                return;
            }
        }
    }
    window::notice("Panoya alındı. Ctrl+V ile yapıştırın.");
}

#[test]
fn search_cache_is_lazy_and_keeps_original_case() {
    let text = format!("Başlık {}Deneme", "a".repeat(1000));
    let entry = Entry {
        id: 1,
        bytes: Zeroizing::new(text.encode_utf16().flat_map(u16::to_le_bytes).collect()),
        format: u32::from(CF_UNICODETEXT),
        saved: Instant::now(),
        search: OnceCell::new(),
    };
    let title = entry.title("");
    assert!(entry.search.get().is_none());
    assert!(title.as_deref().is_some_and(|s| s.starts_with("Başlık")));
    assert_eq!(entry.title("deneme"), title);
    assert!(entry.search.get().is_some());
    assert!(entry.title("absent").is_none());
}

#[test]
fn history_limit_expiry_and_duplicates() {
    let mut h = History::default();
    let entry = |id, n| Entry {
        id,
        format: u32::from(CF_DIB),
        bytes: Zeroizing::new(vec![id as u8; n]),
        saved: Instant::now(),
        search: OnceCell::new(),
    };
    h.add(entry(99, MAX + 1));
    assert!(h.0.is_empty());
    h.add(entry(1, MAX));
    h.add(entry(1, MAX));
    assert_eq!(h.0.len(), 1);
    for i in 2..=13 {
        h.add(entry(i, 4));
    }
    h.prune(10, Duration::from_secs(60));
    assert_eq!(h.0.len(), 10);
    assert_eq!(h.0[0].id, 13);
    h.prune(20, Duration::ZERO);
    assert!(h.0.is_empty());
}
