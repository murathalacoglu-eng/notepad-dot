//! The launcher is a single non-document tab with local, per-shortcut usage.
mod organize;
mod panel;
pub(crate) mod search;
mod tools;
mod usage;
use crate::{
    RustdownApp,
    tab::{Tab, TabId},
};
use egui::{Context, Id, Key, Pos2, Rect};
use organize::{Catalog, Kind, Sort};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, VecDeque};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::mpsc,
};

pub(crate) const SHORTCUT: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::ALT, Key::Space);

pub(crate) fn title() -> &'static str {
    tr!("QUICK ACCESS", "HIZLI ERİŞİM")
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Link {
    path: PathBuf,
    label: String,
    #[serde(default)]
    usage: usage::Stats,
}
fn name(path: &Path) -> String {
    let file = path.file_name().unwrap_or(path.as_os_str());
    let shortcut = path
        .extension()
        .and_then(|s| s.to_str())
        .is_some_and(|ext| {
            ["lnk", "exe", "url", "appref-ms"]
                .iter()
                .any(|e| ext.eq_ignore_ascii_case(e))
        });
    if shortcut {
        path.file_stem().unwrap_or(file)
    } else {
        file
    }
    .to_string_lossy()
    .into_owned()
}
fn key(path: &Path) -> String {
    path.to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase()
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Group {
    #[serde(default)]
    skip_search: bool,
    name: String,
    links: Vec<Link>,
}
impl Group {
    fn title(&self, i: usize) -> &str {
        if !self.name.is_empty() {
            &self.name
        } else if i == 0 {
            tr!("PROGRAMS", "PROGRAMLAR")
        } else {
            tr!("FOLDERS", "KLASÖRLER")
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Board {
    search: search::Settings,
    list: bool,
    folded: bool,
    frequent: bool,
    groups: Vec<Group>,
    current: usize,
}
impl Default for Board {
    fn default() -> Self {
        Self {
            search: search::Settings::default(),
            list: false,
            folded: false,
            frequent: false,
            groups: vec![Group::default(), Group::default()],
            current: 0,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Slot(usize, usize);
impl Board {
    fn slots(&self) -> impl Iterator<Item = (Slot, &Link)> {
        self.groups.iter().enumerate().flat_map(|(g, group)| {
            group
                .links
                .iter()
                .enumerate()
                .map(move |(i, link)| (Slot(g, i), link))
        })
    }
    fn link(&self, s: Slot) -> Option<&Link> {
        self.groups.get(s.0)?.links.get(s.1)
    }
    fn add(&mut self, group: usize, paths: Vec<PathBuf>) -> (usize, Option<Slot>) {
        if group >= self.groups.len() {
            return (0, None);
        }
        let mut known: HashMap<_, _> = self
            .slots()
            .map(|(slot, link)| (key(&link.path), slot))
            .collect();
        let mut seen = None;
        let mut count = 0;
        let links = &mut self.groups[group].links;
        for path in paths {
            if !path.is_absolute() || path.to_str().is_none_or(|p| p.contains(['\0', '"'])) {
                continue;
            }
            let id = key(&path);
            if let Some(&slot) = known.get(&id) {
                seen.get_or_insert(slot);
                continue;
            }
            known.insert(id, Slot(group, links.len()));
            links.push(Link {
                label: name(&path),
                path,
                usage: usage::Stats::default(),
            });
            count += 1;
        }
        let target = if count > 0 {
            Some(Slot(group, links.len() - count))
        } else {
            seen
        };
        if let Some(Slot(g, _)) = target {
            self.current = g;
        }
        (count, target)
    }
}
#[derive(Clone, Copy)]
enum Rename {
    New,
    Move(Slot),
    Group(usize),
    Item(Slot),
}
#[derive(Clone, Copy)]
enum Action {
    Launch(Slot),
    Rename(Rename),
    Remove(Slot),
    Repair(Slot, bool),
    Add(bool),
    Move(Slot, Slot),
    Select(usize),
    Reveal(Slot),
    DropGroup(usize),
    Undo,
    Redo,
    Sort(Sort),
    Layout,
    ShiftGroup(usize, usize),
}
#[derive(Default)]
pub(crate) struct Launcher {
    pub(crate) search_host: search::Host,

    pub(crate) board: Board,
    tab: Option<TabId>,
    pub(crate) button: Option<Rect>,
    panel: Option<Rect>,
    targets: Vec<(Rect, usize)>,
    query: String,
    edit: Option<(Rename, String, bool)>,
    focus_search: bool,
    highlight: Option<Slot>,
    undo: VecDeque<Board>,
    redo: Vec<Board>,
    selected: BTreeSet<Slot>,
    anchor: Option<Slot>,
    selecting: bool,
    filter: Option<Kind>,
    catalog: Catalog,
    cached_list: Option<tools::VisibleList>,
    grid_focus: bool,
    icons: crate::shell_icons::Icons,
    pending: Vec<mpsc::Receiver<(PathBuf, u64, std::io::Result<()>)>>,
    serial: u64,
    ranked: Option<Vec<Slot>>,
    page: usize,
    missing: Option<PathBuf>,
    message: String,
}
impl Launcher {
    pub(crate) fn new(mut board: Board) -> Self {
        if board.groups.len() < 2 {
            board.groups.resize_with(2, Group::default);
        }
        board.current = board.current.min(board.groups.len() - 1);
        let serial = board
            .slots()
            .map(|(_, link)| link.usage.last)
            .max()
            .unwrap_or_default();
        Self {
            board,
            serial,
            ..Self::default()
        }
    }
    pub(crate) fn active(&self, id: TabId) -> bool {
        self.tab == Some(id)
    }
    fn target(&self, pos: Pos2, active: bool) -> Option<usize> {
        if self.button.is_some_and(|r| r.contains(pos)) {
            return Some(self.board.current);
        }
        if !active || !self.panel.is_some_and(|r| r.contains(pos)) {
            return None;
        }
        Some(
            self.targets
                .iter()
                .find_map(|(r, g)| r.contains(pos).then_some(*g))
                .unwrap_or(self.board.current),
        )
    }
    fn add(&mut self, g: usize, paths: Vec<PathBuf>) {
        let before = self.board.clone();
        let (count, slot) = self.board.add(g, paths);
        if count > 0 {
            self.remember(before);
        }
        self.clear_selection();
        self.filter = None;
        self.edit = None;
        self.query.clear();
        self.highlight = slot;
        self.message = if count > 0 {
            format!("{} · {count}", tr!("Added", "Eklendi"))
        } else if slot.is_some() {
            tr!("Already in Quick Access", "Hızlı Erişim’de zaten var").into()
        } else {
            tr!("No file selected", "Dosya seçilmedi").into()
        };
    }
    fn launch(&mut self, ctx: &Context, slot: Slot) {
        let Some(link) = self.board.link(slot) else {
            return;
        };
        let path = link.path.clone();
        if !path.is_absolute() || path.to_str().is_none_or(|p| p.contains(['\0', '"'])) {
            return;
        }
        let (tx, rx) = mpsc::channel();
        // Preserve click order even if an earlier shell request finishes later.
        self.serial = self.serial.saturating_add(1);
        let serial = self.serial;
        let repaint = ctx.clone();
        self.missing = None;
        self.message.clear();
        // The Windows shell handles .lnk arguments, working directory and icons.
        // Never execute an item on drop, hover, import, or startup.
        let task = std::thread::Builder::new()
            .name("open-shortcut".into())
            .spawn(move || {
                crate::win_ffi::icon_worker(|| {
                    let result =
                        crate::win_ffi::shell_open(&crate::explorer_fs::display_path(&path));
                    let _ = tx.send((path, serial, result));
                    repaint.request_repaint();
                });
            });
        match task {
            Ok(_) => self.pending.push(rx),
            Err(e) => self.message = e.to_string(),
        }
    }
    fn rename(&mut self, what: Rename, text: &str) -> bool {
        let text = text.trim();
        if text.is_empty() {
            return false;
        }
        let before = self.board.clone();
        if let Rename::Item(Slot(g, i)) = what {
            text.clone_into(&mut self.board.groups[g].links[i].label);
        } else {
            if self.board.groups.iter().enumerate().any(|(i, g)| {
                !matches!(what,Rename::Group(a) if a==i)
                    && g.title(i).to_lowercase() == text.to_lowercase()
            }) {
                self.message = tr!("Group already exists", "Bu grup zaten var").into();
                return false;
            }
            if let Rename::Group(i) = what {
                text.clone_into(&mut self.board.groups[i].name);
            } else {
                self.board.current = self.board.groups.len();
                self.board.groups.push(Group {
                    skip_search: false,
                    name: text.to_owned(),
                    links: vec![],
                });
                if let Rename::Move(source) = what {
                    let members = self.members(source);
                    self.highlight = self.board.move_links(&members, Slot(self.board.current, 0));
                }
            }
        }
        self.remember(before);
        self.filter = None;
        self.query.clear();
        self.message.clear();
        true
    }
    fn apply(&mut self, ctx: &Context, action: Action) -> bool {
        self.message.clear();
        let before = match action {
            Action::Remove(_)
            | Action::Move(..)
            | Action::DropGroup(_)
            | Action::Sort(_)
            | Action::Repair(..)
            | Action::ShiftGroup(..) => Some(self.board.clone()),
            _ => None,
        };
        match action {
            Action::Layout => {
                self.board.list = !self.board.list;
            }
            Action::Sort(order) => {
                self.sort_links(order);
                self.message = format!(
                    "{}  ·  {}",
                    order.label(),
                    self.board.groups[self.board.current].links.len()
                );
            }
            Action::ShiftGroup(from, to) => {
                if from == to || to >= self.board.groups.len() {
                    return false;
                }
                for i in 0..2 {
                    if self.board.groups[i].name.is_empty() {
                        let name = self.board.groups[i].title(i).to_owned();
                        self.board.groups[i].name = name;
                    }
                }
                let group = self.board.groups.remove(from);
                self.board.groups.insert(to, group);
                self.board.current = to;
                self.filter = None;
                self.query.clear();
            }
            Action::Select(i) | Action::Reveal(Slot(i, _)) => {
                self.board.current = i;
                if let Action::Reveal(slot) = action {
                    self.highlight = Some(slot);
                }
                self.filter = None;
                self.clear_selection();
                self.query.clear();
                self.edit = None;
            }
            Action::Launch(s) => {
                self.launch(ctx, s);
                return false;
            }
            Action::Rename(what) => {
                let text = match what {
                    Rename::New | Rename::Move(_) => String::new(),
                    Rename::Group(g) => self.board.groups[g].title(g).to_owned(),
                    Rename::Item(s) => self
                        .board
                        .link(s)
                        .map(|l| l.label.clone())
                        .unwrap_or_default(),
                };
                self.edit = Some((what, text, true));
                return false;
            }
            Action::DropGroup(i) => {
                if self.board.groups.len() <= 2 || !self.board.groups[i].links.is_empty() {
                    return false;
                }
                if i < self.board.current {
                    self.board.current -= 1;
                }
                if i < 2 && self.board.groups[1].name.is_empty() {
                    let name = self.board.groups[1].title(1).to_owned();
                    self.board.groups[1].name = name;
                }
                self.board.groups.remove(i);
                self.board.current = self.board.current.min(self.board.groups.len() - 1);
                self.edit = None;
            }
            Action::Add(folder) => {
                let paths = if folder {
                    rfd::FileDialog::new().pick_folder().map(|p| vec![p])
                } else {
                    rfd::FileDialog::new().pick_files()
                };
                if let Some(paths) = paths {
                    self.add(self.board.current, paths);
                } else {
                    return false;
                }
            }
            Action::Repair(slot, folder) => {
                let selected = if folder {
                    rfd::FileDialog::new().pick_folder()
                } else {
                    rfd::FileDialog::new().pick_file()
                };
                let Some(path) = selected else {
                    return false;
                };
                let new = key(&path);
                if let Some(existing) = self
                    .board
                    .slots()
                    .find_map(|(s, l)| (s != slot && key(&l.path) == new).then_some(s))
                {
                    self.message =
                        tr!("Already in Quick Access", "Hızlı Erişim’de zaten var").into();
                    self.highlight = Some(existing);
                    return false;
                }
                let link = &mut self.board.groups[slot.0].links[slot.1];
                if link.label == name(&link.path) {
                    link.label = name(&path);
                }
                link.path = path;
                self.icons = crate::shell_icons::Icons::default();
                self.missing = None;
            }
            Action::Move(from, to) => {
                let members = self.members(from);
                self.highlight = self.board.move_links(&members, to);
                if self.highlight.is_none() {
                    return false;
                }
                self.message = format!("{} · {}", tr!("Moved", "Taşındı"), members.len());
                self.query.clear();
                self.filter = None;
            }
            Action::Remove(s) => {
                let members = self.members(s);
                let count = self.board.take_links(&members).len();
                if count == 0 {
                    return false;
                }
                self.message = format!(
                    "{} · {count}",
                    tr!("Removed from Quick Access", "Hızlı Erişim’den kaldırıldı")
                );
            }
            Action::Undo => return self.history(false),
            Action::Redo => return self.history(true),
        }
        if let Some(before) = before {
            self.remember(before);
        }
        true
    }
}
impl RustdownApp {
    // Some workspaces consume all keys before the normal editor dispatch.
    pub(crate) fn quick_access_shortcut(&mut self, ctx: &Context) -> bool {
        self.shortcuts.sync(ctx);
        let shortcut = self.shortcuts.binding(SHORTCUT);
        let native =
            self.quick_access.search_host.primary() && self.quick_access.board.search.use_card();
        let default_key = shortcut == SHORTCUT;
        if self.quick_access.search_host.primary()
            && self.quick_access.search_host != search::Host::Active(default_key)
        {
            if self.quick_access.search_host == search::Host::Starting {
                let ctx = ctx.clone();
                notepad_search::on_change(move || ctx.request_repaint());
            }
            self.quick_access.search_host = search::Host::Active(default_key);
            self.quick_access.sync_search();
        }
        crate::win_ffi::tray::reserve_alt_space(
            !native && default_key && !self.dialog_open() && !self.remote.work.fullscreen(),
        );
        if crate::win_ffi::tray::quick_conflict() {
            self.notify(
                ctx,
                "Alt+Space kullanılamıyor. Başka bir uygulama bu kısayolu kullanıyor olabilir.",
            );
        }
        let wake = crate::win_ffi::tray::quick_requested() && shortcut == SHORTCUT;
        if wake {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        if (!wake && !ctx.input(|i| i.key_pressed(shortcut.logical_key)))
            || self.dialog_open()
            || self.rename_tab.is_some()
            || self.remote.work.fullscreen()
            || self.database_prompt_open()
        {
            return false;
        }
        let pressed = ctx.input_mut(|i| {
            let before = i.events.len();
            i.events.retain(|e| !matches!(e,
                egui::Event::Key { key, modifiers, pressed: true, .. }
                    if *key == shortcut.logical_key && modifiers.matches_exact(shortcut.modifiers)
            ));
            before != i.events.len()
        });
        if wake || pressed {
            if native
                && default_key
                && self.quick_access.board.search.automatic()
                && notepad_search::toggle(false)
            {
                return true;
            }
            self.execute(crate::AppCommand::QuickAccess, ctx);
        }
        wake || pressed
    }

    pub(crate) fn open_quick_access(&mut self) {
        if let Some(i) = self.quick_access.tab.and_then(|id| self.tab_index(id)) {
            self.activate_tab(i);
        } else {
            let tab = Tab {
                connection: Some(title().into()),
                ..Tab::default()
            };
            self.quick_access.tab = Some(tab.id);
            self.tabs.push(tab);
            self.activate_tab(self.tabs.len() - 1);
        }
        self.focus_editor = false;
        self.quick_access.focus_search = true;
    }
    pub(crate) fn quick_access_input(&mut self, ctx: &Context) -> bool {
        if self.dialog_open() || self.focus_mode || self.remote.work.fullscreen() {
            return false;
        }
        let active = self.quick_access.active(self.tab().id);
        let pos = self.remote.drag_pos.or_else(|| ctx.pointer_latest_pos());
        if let Some(group) = pos.and_then(|p| self.quick_access.target(p, active)) {
            let mut paths = ctx
                .input_mut(|i| std::mem::take(&mut i.raw.dropped_files))
                .into_iter()
                .filter_map(|f| f.path)
                .collect::<Vec<_>>();
            if ctx.input(|i| i.pointer.any_released())
                && egui::DragAndDrop::has_payload_of_type::<PathBuf>(ctx)
                && let Some(path) = egui::DragAndDrop::take_payload::<PathBuf>(ctx)
            {
                paths.extend(crate::explorer_ui::manager::paths(ctx, &path));
            }
            if !paths.is_empty() {
                self.open_quick_access();
                self.quick_access.add(group, paths);
                self.quick_access.sync_search();
                self.save_preferences();
                ctx.request_repaint();
                return true;
            }
        }
        if active && !crate::explorer_ui::row_focused(ctx) && self.quick_access.keys(ctx) {
            self.quick_access.sync_search();
            self.save_preferences();
            ctx.request_repaint();
            return true;
        }
        active
            && ctx.memory(|m| {
                m.focused().is_some_and(|id| {
                    id == Id::new("access_filter") || id == Id::new("access_name")
                })
            })
            && !ctx.input(|i| {
                i.modifiers.ctrl
                    && [Key::W, Key::T, Key::N, Key::O, Key::Tab]
                        .into_iter()
                        .any(|key| i.key_pressed(key))
            })
    }
    pub(crate) fn quick_access_frame(&mut self, ctx: &Context) {
        // A launch may complete after the user switches tabs.
        let mut recorded = self.quick_access.poll();
        if self.quick_access.search_host.primary() {
            let paths = notepad_search::take_additions();
            if !paths.is_empty() {
                let group = self.quick_access.board.current;
                self.quick_access.add(group, paths);
                recorded = true;
            }
        }
        if !self.quick_access.active(self.tab().id) {
            if recorded {
                self.quick_access.sync_search();
                self.save_preferences();
            }
            self.quick_access.panel = None;
            return;
        }
        self.quick_access
            .catalog
            .sync(ctx, &self.quick_access.board);
        let modal = self.dialog_open();
        let pointer = self.remote.drag_pos.or_else(|| ctx.pointer_latest_pos());
        let changed = egui::CentralPanel::default()
            .show(ctx, |ui| {
                if modal {
                    ui.disable();
                }
                self.quick_access.panel = Some(ui.max_rect());
                self.quick_access.draw(ui, pointer)
            })
            .inner;
        if changed || recorded {
            self.quick_access.sync_search();
            self.save_preferences();
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn footer_drop_adds_links_and_reuses_one_tab() -> Result<(), String> {
        let mut app = RustdownApp::default();
        let ctx = crate::test_harness::Harness::new().ctx;
        let mut pos = Pos2::ZERO;
        for step in 0..4 {
            let mut input = crate::diagnostics::diagnostics_raw_input();
            if step == 2 {
                input.events.push(egui::Event::PointerMoved(pos));
                input.dropped_files.push(egui::DroppedFile {
                    path: Some(r"C:\Apps\Example.lnk".into()),
                    ..Default::default()
                });
            }
            let _ = ctx.run(input, |ctx| {
                app.quick_access_input(ctx);
                app.show_status_bar(ctx);
                if app.quick_access.active(app.tab().id) {
                    app.quick_access_frame(ctx);
                }
            });
            pos = app.quick_access.button.ok_or("missing footer")?.center();
        }
        assert_eq!(app.tabs.len(), 2);
        app.open_quick_access();
        assert_eq!(app.tabs.len(), 2);
        assert_eq!(app.quick_access.board.groups[0].links[0].label, "Example");
        assert!(app.quick_access.pending.is_empty());
        Ok(())
    }

    #[test]
    fn keyboard_batch_actions_do_not_delete_real_files() -> Result<(), Box<dyn std::error::Error>> {
        let folder = tempfile::tempdir()?;
        let files = ["alpha.txt", "beta.txt", "gamma.txt"].map(|n| folder.path().join(n));
        for path in &files {
            std::fs::write(path, "kept")?;
        }
        let mut app = RustdownApp::default();
        app.open_quick_access();
        app.quick_access.add(0, files.to_vec());
        let ctx = crate::test_harness::Harness::new().ctx;
        let frame = |app: &mut RustdownApp, key: Option<(Key, bool)>| {
            let mut input = crate::diagnostics::diagnostics_raw_input();
            if let Some((key, ctrl)) = key {
                input.modifiers = egui::Modifiers {
                    ctrl,
                    ..Default::default()
                };
                input.events.push(egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: input.modifiers,
                });
            }
            let _ = ctx.run(input, |ctx| {
                app.quick_access_input(ctx);
                app.quick_access_frame(ctx);
            });
        };
        frame(&mut app, None);
        frame(&mut app, None);
        frame(&mut app, Some((Key::A, true)));
        assert_eq!(app.quick_access.selected.len(), 3);
        frame(&mut app, Some((Key::Delete, false)));
        assert_eq!(app.quick_access.board.slots().count(), 0);
        assert!(files.iter().all(|f| f.is_file()));
        frame(&mut app, Some((Key::Z, true)));
        assert_eq!(app.quick_access.board.slots().count(), 3);
        Ok(())
    }

    #[test]
    fn groups_undo_and_tray_preferences_round_trip() -> Result<(), String> {
        let mut app = RustdownApp::default();
        let ctx = Context::default();
        let q = &mut app.quick_access;
        q.add(
            0,
            vec![
                r"C:\tools\A.exe".into(),
                r"c:/TOOLS/a.exe".into(),
                "relative".into(),
                r"C:\tools\readme.txt".into(),
            ],
        );
        assert_eq!(q.board.slots().count(), 2);
        assert!(q.rename(Rename::New, "İş"));
        assert!(q.apply(&ctx, Action::Move(Slot(0, 0), Slot(2, 0))));
        assert!(q.apply(&ctx, Action::Remove(Slot(2, 0))));
        assert!(q.apply(&ctx, Action::Undo));
        assert!(app.close_to_tray);
        app.close_to_tray = false;
        let text = toml::to_string(&app.preferences()).map_err(|e| e.to_string())?;
        let loaded = crate::preferences::UserPreferences::from_toml(&text);
        assert!(!loaded.close_to_tray);
        assert_eq!(loaded.quick_access.groups[2].name, "İş");
        assert_eq!(
            loaded.quick_access.link(Slot(2, 0)).ok_or("link")?.label,
            "A"
        );
        Ok(())
    }
}
