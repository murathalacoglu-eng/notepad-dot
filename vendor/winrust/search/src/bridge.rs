//! Notepad. search window. Everything that can touch the disk index runs off the editor thread.
use crate::*;
use std::collections::HashSet;
use std::sync::{
    Arc, Mutex, OnceLock, RwLock,
    atomic::{AtomicU8, Ordering},
};

pub(crate) const WM_OPEN: u32 = WM_APP + 120;
pub(crate) const WM_CONFIG: u32 = WM_APP + 121;
pub(crate) const T_RETRY: usize = 102;
static HOTKEY: AtomicU8 = AtomicU8::new(0);

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    #[default]
    Auto,
    CtrlAlt,
    CtrlShift,
    Off,
}

#[derive(Default)]
pub struct Options {
    pub key: Key,
    pub entries: Vec<Entry>,
    pub only_favorites: bool,
    pub resume: bool,
    pub no_history: bool,
    pub recent_first: bool,
    pub excluded: String,
    pub folders: Vec<std::path::PathBuf>,
}

pub struct Entry {
    pub path: String,
    pub name: String,
    pub group: String,
    pub last: u64,
    pub count: u32,
}
struct Row {
    value: Entry,
    name: String,
    terms: String,
}
#[derive(Default)]
pub(crate) struct Catalog {
    rows: Vec<Row>,
    by_path: HashMap<String, usize>,
    opts: Options,
}
pub(crate) fn fold(s: &str) -> String {
    s.to_lowercase().replace("i\u{307}", "i").replace('ı', "i")
}
fn key(s: &str) -> String {
    s.replace('/', "\\").to_lowercase()
}
impl Catalog {
    fn new(mut opts: Options) -> Self {
        let mut rows = vec![];
        let mut by_path = HashMap::new();
        for entry in std::mem::take(&mut opts.entries) {
            let path = key(&entry.path);
            if path.is_empty() || path.chars().any(char::is_control) || by_path.contains_key(&path)
            {
                continue;
            }
            let name = fold(&entry.name);
            let file = path.rsplit('\\').next().unwrap_or_default();
            let terms = format!("{} {} {}", name, fold(&entry.group), fold(file));
            by_path.insert(path.clone(), rows.len());
            rows.push(Row {
                name,
                terms,
                value: entry,
            });
        }
        Self {
            rows,
            by_path,
            opts,
        }
    }
    pub(crate) fn matches(&self, q: &str) -> Vec<String> {
        use std::cmp::Reverse;
        let q = fold(q.trim());
        if q.starts_with(content::PREFIX) {
            return vec![];
        }
        let parts: Vec<_> = q.split_whitespace().collect();
        let mut scored: Vec<_> = self
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| parts.iter().all(|p| r.terms.contains(p)))
            .collect();
        scored.sort_unstable_by_key(|(index, r)| {
            (
                if q.is_empty() || r.name == q {
                    0
                } else if r.name.starts_with(&q) {
                    1
                } else if r.name.contains(&q) {
                    2
                } else {
                    3
                },
                Reverse(if self.opts.recent_first {
                    0
                } else {
                    r.value.count
                }),
                Reverse(r.value.last),
                *index,
            )
        });
        scored
            .into_iter()
            .map(|(_, r)| r.value.path.clone())
            .collect()
    }
    pub(crate) fn merge(&self, q: &str, more: Vec<String>) -> Vec<String> {
        let mut best = self.matches(q);
        if self.opts.only_favorites {
            return best;
        }
        let mut seen: HashSet<_> = best.iter().map(|p| key(p)).collect();
        let rules = winrust_common::search::parse_excludes(&self.opts.excluded);
        best.extend(more.into_iter().filter(|path| {
            if !rules.is_empty() && winrust_common::search::hidden(&rules, path) {
                return false;
            }
            seen.insert(key(path))
        }));
        best
    }
    fn label(&self, path: &str) -> Option<(String, String)> {
        let r = &self.rows[*self.by_path.get(&key(path))?];
        Some((
            r.value.name.clone(),
            format!("★  {}   ·   {}", r.value.group, path),
        ))
    }
}
fn data() -> &'static RwLock<Arc<Catalog>> {
    static DATA: OnceLock<RwLock<Arc<Catalog>>> = OnceLock::new();
    DATA.get_or_init(Default::default)
}
pub(crate) fn catalog() -> Arc<Catalog> {
    data()
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}
pub(crate) fn board_label(path: &str) -> Option<(String, String)> {
    data()
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .label(path)
}
pub(crate) fn history_enabled() -> bool {
    !catalog().opts.no_history
}
pub(crate) fn resume() -> bool {
    catalog().opts.resume
}
pub(crate) fn only_favorites() -> bool {
    catalog().opts.only_favorites
}
pub(crate) fn exclusions() -> String {
    catalog().opts.excluded.clone()
}
pub(crate) fn initial() -> Vec<String> {
    catalog().merge(
        "",
        if history_enabled() {
            recent::paths()
        } else {
            vec![]
        },
    )
}
static OPENED: Mutex<Vec<String>> = Mutex::new(Vec::new());
static ADD: Mutex<Vec<std::path::PathBuf>> = Mutex::new(Vec::new());
static WAKE: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();
pub fn on_change(wake: impl Fn() + Send + Sync + 'static) {
    let _ = WAKE.set(Box::new(wake));
}
fn notify() {
    if let Some(wake) = WAKE.get() {
        wake();
    }
}
pub(crate) fn add_link(p: String) {
    let path = std::path::PathBuf::from(p);
    if path.is_absolute() {
        ADD.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(path);
        notify();
    }
}
pub fn take_additions() -> Vec<std::path::PathBuf> {
    std::mem::take(
        &mut *ADD
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    )
}
pub(crate) fn opened(path: &str) {
    if catalog().by_path.contains_key(&key(path)) {
        let mut items = OPENED
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if items.len() < 256 {
            items.push(path.to_owned());
            drop(items);
            notify();
        }
    }
}
pub fn opened_links() -> Vec<String> {
    std::mem::take(
        &mut *OPENED
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    )
}

#[derive(Default)]
struct Window {
    hwnd: isize,
    pending: Option<bool>,
    started: bool,
}
static WINDOW: Mutex<Window> = Mutex::new(Window {
    hwnd: 0,
    pending: None,
    started: false,
});
pub fn configure(opts: Options) {
    let next = Arc::new(Catalog::new(opts));
    let mut current = data()
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let rebind = current.opts.key != next.opts.key;
    let folders_changed = current.opts.folders != next.opts.folders;
    *current = next.clone();
    drop(current);
    if folders_changed {
        crate::local::refresh(next.opts.folders.clone());
    }
    let mut w = WINDOW
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if w.started {
        if rebind && w.hwnd != 0 {
            unsafe {
                PostMessageW(w.hwnd as HWND, WM_CONFIG, 0, 0);
            }
        }
        return;
    }
    w.started = std::thread::Builder::new()
        .name("Notepad.Search".into())
        .spawn(|| {
            event_loop();
            *WINDOW
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = Window::default();
            HOTKEY.store(0, Ordering::Release);
        })
        .is_ok();
}
pub fn toggle(run: bool) -> bool {
    let mut w = WINDOW
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if w.hwnd == 0 {
        if w.started {
            w.pending = Some(run);
        }
        return w.started;
    }
    unsafe { PostMessageW(w.hwnd as HWND, WM_OPEN, if run { 2 } else { 1 }, 0) != 0 }
}
pub fn refresh_folders() {
    crate::local::refresh(catalog().opts.folders.clone());
}
pub(crate) fn refresh_if_needed() {
    crate::local::refresh_if_needed(catalog().opts.folders.clone());
}
pub fn shortcut() -> Option<&'static str> {
    match HOTKEY.load(Ordering::Acquire) {
        1 => Some("Alt+Space"),
        2 => Some("Ctrl+Alt+Space"),
        3 => Some("Ctrl+Shift+Space"),
        _ => None,
    }
}
pub(crate) unsafe fn bind(h: HWND) {
    let binding = catalog().opts.key;
    KillTimer(h, T_RETRY);
    UnregisterHotKey(h, 1);
    let mut active = 0;
    let try_bind = |mods| RegisterHotKey(h, 1, mods | MOD_NOREPEAT, VK_SPACE as u32) != 0;
    if binding == Key::Auto && try_bind(MOD_ALT) {
        active = 1;
    } else if matches!(binding, Key::Auto | Key::CtrlAlt) && try_bind(MOD_CONTROL | MOD_ALT) {
        active = 2;
    } else if binding == Key::CtrlShift && try_bind(MOD_CONTROL | MOD_SHIFT) {
        active = 3;
    }
    if binding != Key::Off && (active == 0 || binding == Key::Auto && active != 1) {
        SetTimer(h, T_RETRY, 15000, None);
    }
    if HOTKEY.swap(active, Ordering::AcqRel) != active {
        notify();
    }
}
pub(crate) fn ready(h: HWND) {
    unsafe {
        bind(h);
    }
    let mut w = WINDOW
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    w.hwnd = h as isize;
    if let Some(run) = w.pending.take() {
        unsafe {
            PostMessageW(h, WM_OPEN, if run { 2 } else { 1 }, 0);
        }
    }
}

#[cfg(test)]
mod tests;
