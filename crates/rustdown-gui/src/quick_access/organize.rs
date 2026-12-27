//! Batch operations work only on launcher entries. Slots refer to the current
//! board snapshot and must be cleared on every structural change.
use super::{Action, Board, Launcher, Link, Rename, Slot};
use egui::{Context, Id, Key};
use std::{
    collections::{BTreeSet, HashMap},
    path::{Path, PathBuf},
    sync::mpsc,
};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(super) enum Kind {
    Folder,
    App,
    Web,
    Document,
    Media,
    Archive,
    Shortcut,
    Other,
}
impl Kind {
    pub(super) const ALL: [Self; 8] = [
        Self::Folder,
        Self::App,
        Self::Web,
        Self::Document,
        Self::Media,
        Self::Archive,
        Self::Shortcut,
        Self::Other,
    ];
    pub(super) fn title(self) -> &'static str {
        match self {
            Self::Folder => tr!("Folders", "Klasörler"),
            Self::App => tr!("Apps", "Programlar"),
            Self::Web => tr!("Web", "Web"),
            Self::Document => tr!("Documents", "Belgeler"),
            Self::Media => tr!("Media", "Medya"),
            Self::Archive => tr!("Archives", "Arşivler"),
            Self::Shortcut => tr!("Shortcuts", "Kısayollar"),
            Self::Other => tr!("Other", "Diğer"),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct FileType(pub Kind, pub String);
fn extension(path: &Path) -> String {
    path.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase()
}
fn describe(path: &Path, folder: bool) -> FileType {
    if folder {
        return FileType(Kind::Folder, String::new());
    }
    let ext = extension(path);
    let kind = match ext.as_str() {
        "exe" | "com" | "cmd" | "bat" | "ps1" | "msi" | "msc" | "appref-ms" | "cpl" | "scr"
        | "jar" | "appx" | "msix" => Kind::App,
        "url" | "website" | "webloc" | "htm" | "html" => Kind::Web,
        "txt" | "md" | "markdown" | "log" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx"
        | "csv" | "pdf" | "odt" | "ods" | "rtf" | "xml" | "json" | "ini" | "cfg" => Kind::Document,
        "jpg" | "jpeg" | "svg" | "png" | "ico" | "webp" | "gif" | "bmp" | "mp3" | "mp4" | "mov"
        | "m4a" | "wav" | "avi" | "mkv" | "wmv" => Kind::Media,
        "zip" | "rar" | "7z" | "tar" | "gz" | "bz2" | "iso" | "xz" => Kind::Archive,
        "lnk" => Kind::Shortcut,
        _ => Kind::Other,
    };
    FileType(kind, ext)
}
fn inspect(path: &Path) -> FileType {
    if path.is_dir() {
        return describe(path, true);
    }
    if extension(path) == "lnk"
        && let Some((target, folder)) = crate::win_ffi::shortcut_target(path)
    {
        if folder || target.parent().is_none() && target.is_absolute() {
            return describe(&target, true);
        }
        if target.extension().is_some() {
            return describe(&target, false);
        }
        // Do not follow network destinations merely to categorize a shortcut.
        if target.is_absolute() && !target.to_string_lossy().starts_with(r"\\") && target.is_dir() {
            return describe(&target, true);
        }
    }
    describe(path, false)
}

type Results = mpsc::Receiver<(PathBuf, FileType)>;
#[derive(Default)]
pub(super) struct Catalog {
    known: HashMap<PathBuf, FileType>,
    worker: Option<(mpsc::Sender<PathBuf>, Results)>,
    pending: std::collections::HashSet<PathBuf>,
    dirty: bool,
    pub(super) revision: u64,
}
impl Catalog {
    pub(super) fn sync(&mut self, ctx: &egui::Context, board: &Board) {
        if self.worker.is_none() {
            let (send, queue) = mpsc::channel::<PathBuf>();
            let (tx, results) = mpsc::channel();
            let repaint = ctx.clone();
            let job = std::thread::Builder::new()
                .name("shortcut-types".into())
                .spawn(move || {
                    crate::win_ffi::icon_worker(|| {
                        for path in queue {
                            let kind = inspect(&path);
                            if tx.send((path, kind)).is_err() {
                                break;
                            }
                            repaint.request_repaint();
                        }
                    });
                });
            if job.is_err() {
                return;
            }
            self.worker = Some((send, results));
            self.dirty = true;
        }
        if let Some((send, results)) = &self.worker {
            for (path, kind) in results.try_iter() {
                self.pending.remove(&path);
                self.known.insert(path, kind);
                self.revision = self.revision.wrapping_add(1);
            }
            if std::mem::take(&mut self.dirty) {
                for (_, item) in board.slots() {
                    if !self.known.contains_key(&item.path)
                        && self.pending.insert(item.path.clone())
                        && send.send(item.path.clone()).is_err()
                    {
                        self.pending.remove(&item.path);
                    }
                }
            }
        }
    }
    pub(super) const fn changed(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        self.dirty = true;
    }
    pub(super) fn kind(&self, link: &Link) -> Option<Kind> {
        self.known.get(&link.path).map(|t| t.0)
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Sort {
    Name,
    Descending,
    Type,
    Extension,
    Reverse,
}
impl Sort {
    pub(super) const ALL: [Self; 5] = [
        Self::Name,
        Self::Descending,
        Self::Type,
        Self::Extension,
        Self::Reverse,
    ];
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Name => tr!("Name · A → Z", "Ad · A → Z"),
            Self::Descending => tr!("Name · Z → A", "Ad · Z → A"),
            Self::Type => tr!("Type, then name", "Tür, sonra ad"),
            Self::Extension => tr!("File extension", "Dosya uzantısı"),
            Self::Reverse => tr!("Reverse order", "Sırayı ters çevir"),
        }
    }
}

impl Board {
    pub(super) fn take_links(&mut self, slots: &BTreeSet<Slot>) -> Vec<Link> {
        let mut items = Vec::with_capacity(slots.len());
        for &Slot(group, index) in slots.iter().rev() {
            if let Some(g) = self.groups.get_mut(group)
                && index < g.links.len()
            {
                items.push(g.links.remove(index));
            }
        }
        items.reverse();
        items
    }
    pub(super) fn move_links(&mut self, slots: &BTreeSet<Slot>, to: Slot) -> Option<Slot> {
        let size = self.groups.get(to.0)?.links.len();
        let next = to.1.min(size);
        let before = slots.range(Slot(to.0, 0)..Slot(to.0, next)).count();
        let items = self.take_links(slots);
        if items.is_empty() {
            return None;
        }
        let at = next - before;
        self.groups[to.0].links.splice(at..at, items);
        self.current = to.0;
        Some(Slot(to.0, at))
    }
}

impl Launcher {
    pub(super) fn clear_selection(&mut self) {
        self.selected.clear();
        self.anchor = None;
        self.selecting = false;
    }
    pub(super) fn pick(&mut self, s: Slot, visible: &[Slot], shift: bool, additive: bool) {
        self.selecting = true;
        if shift
            && let Some(anchor) = self.anchor
            && let Some(a) = visible.iter().position(|x| *x == anchor)
            && let Some(b) = visible.iter().position(|x| *x == s)
        {
            if !additive {
                self.selected.clear();
            }
            self.selected.extend(&visible[a.min(b)..=a.max(b)]);
        } else {
            if !self.selected.insert(s) {
                self.selected.remove(&s);
            }
            self.anchor = Some(s);
        }
    }
    pub(super) fn members(&self, source: Slot) -> BTreeSet<Slot> {
        if self.selected.contains(&source) {
            self.selected.clone()
        } else {
            BTreeSet::from([source])
        }
    }
    pub(super) fn remember(&mut self, before: Board) {
        if self.undo.len() >= 20 {
            self.undo.pop_front();
        }
        self.undo.push_back(before);
        self.redo.clear();
        self.after_change();
    }
    fn after_change(&mut self) {
        self.ranked = None;
        self.page = 0;
        self.catalog.changed();
        self.clear_selection();
        self.edit = None;
    }
    pub(super) fn history(&mut self, redo: bool) -> bool {
        let list = self.board.list;
        let (folded, frequent) = (self.board.folded, self.board.frequent);
        if redo {
            let Some(previous) = self.redo.pop() else {
                return false;
            };
            self.undo
                .push_back(std::mem::replace(&mut self.board, previous));
        } else {
            let Some(previous) = self.undo.pop_back() else {
                return false;
            };
            self.redo.push(std::mem::replace(&mut self.board, previous));
        }
        self.board.list = list;
        self.board.folded = folded;
        self.board.frequent = frequent;
        self.query.clear();
        self.filter = None;
        self.after_change();
        self.message = if redo {
            tr!("Redone", "Yinelendi")
        } else {
            tr!("Undone", "Geri alındı")
        }
        .into();
        true
    }
    pub(super) fn sort_links(&mut self, order: Sort) {
        let links = &mut self.board.groups[self.board.current].links;
        let types = &self.catalog.known;
        if order == Sort::Reverse {
            links.reverse();
            return;
        }
        links.sort_by(|a, b| {
            let name = || crate::explorer_fs::natural_cmp(&a.label, &b.label);
            let left = types.get(&a.path);
            let right = types.get(&b.path);
            match order {
                Sort::Name | Sort::Reverse => name(),
                Sort::Descending => name().reverse(),
                Sort::Type => left.map(|k| k.0).cmp(&right.map(|k| k.0)).then_with(name),
                Sort::Extension => left.map(|k| &k.1).cmp(&right.map(|k| &k.1)).then_with(name),
            }
        });
    }
}

impl Launcher {
    pub(super) fn keys(&mut self, ctx: &Context) -> bool {
        if ctx.input(|i| i.pointer.any_pressed()) {
            self.grid_focus = ctx
                .pointer_latest_pos()
                .is_some_and(|p| self.panel.is_some_and(|r| r.contains(p)));
        }
        if self.edit.is_some() || egui::Popup::is_any_open(ctx) {
            return false;
        }
        let focus = ctx.memory(egui::Memory::focused);
        let search = focus == Some(Id::new("access_filter"));
        if search && !self.query.is_empty() || !search && !self.grid_focus {
            return false;
        }
        let (ctrl, shift, key) = ctx.input(|i| {
            (
                i.modifiers.ctrl,
                i.modifiers.shift,
                [
                    Key::A,
                    Key::Z,
                    Key::Y,
                    Key::Delete,
                    Key::Escape,
                    Key::F2,
                    Key::F,
                ]
                .into_iter()
                .find(|&k| i.key_pressed(k)),
            )
        });
        let first = self.selected.first().copied();
        match (ctrl, key) {
            (true, Some(Key::F)) => {
                self.focus_search = true;
            }
            (true, Some(Key::A)) => {
                self.selected = self.filtered().into_iter().collect();
                self.anchor = self.selected.first().copied();
                self.selecting = true;
            }
            (true, Some(Key::Z | Key::Y)) => {
                self.history(shift || key == Some(Key::Y));
            }
            (false, Some(Key::Delete | Key::F2)) => {
                let Some(slot) = first else {
                    return false;
                };
                if key == Some(Key::Delete) {
                    self.apply(ctx, Action::Remove(slot));
                } else if self.selected.len() == 1 {
                    self.apply(ctx, Action::Rename(Rename::Item(slot)));
                }
            }
            (false, Some(Key::Escape)) if self.selecting => {
                self.clear_selection();
            }
            _ => return false,
        }
        if search && key != Some(Key::F) {
            ctx.memory_mut(|m| m.surrender_focus(Id::new("access_filter")));
        }
        self.grid_focus = true;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn launcher() -> Launcher {
        let mut q = Launcher::default();
        q.add(
            0,
            ["Doc10.pdf", "Doc2.pdf", "tools.exe", "local", "Demo.zip"]
                .map(|n| PathBuf::from(r"C:\Work").join(n))
                .into(),
        );
        for (_, link) in q.board.slots() {
            q.catalog.known.insert(
                link.path.clone(),
                describe(&link.path, link.label == "local"),
            );
        }
        q
    }
    fn labels(q: &Launcher) -> Vec<&str> {
        q.board.groups[q.board.current]
            .links
            .iter()
            .map(|l| l.label.as_str())
            .collect()
    }
    #[test]
    fn cached_shortcuts_track_edits_types_search_and_undo() {
        let mut q = launcher();
        let ctx = Context::default();
        let (_, initial) = q.visible_list();
        assert!(std::sync::Arc::ptr_eq(&initial, &q.visible_list().1));
        q.query = "doc".into();
        assert_eq!(q.visible_list().1.len(), 2);
        q.apply(&ctx, Action::Remove(Slot(0, 0)));
        assert_eq!(q.visible_list().1.as_ref(), q.filtered());
        q.apply(&ctx, Action::Undo);
        assert_eq!(q.visible_list().1.as_ref(), initial.as_ref());
        q.filter = Some(Kind::Document);
        assert_eq!(q.visible_list().1.len(), 2);
        q.apply(&ctx, Action::Select(1));
        assert!(q.visible_list().1.is_empty());
    }
    #[test]
    fn natural_order_and_type_filters_keep_folder_names_and_extensions_separate() {
        let mut q = launcher();
        let ctx = Context::default();
        q.apply(&ctx, Action::Sort(Sort::Type));
        assert_eq!(
            labels(&q),
            ["local", "tools", "Doc2.pdf", "Doc10.pdf", "Demo.zip"]
        );
        q.filter = Some(Kind::Document);
        assert_eq!(q.filtered(), vec![Slot(0, 2), Slot(0, 3)]);
        q.apply(&ctx, Action::Sort(Sort::Extension));
        assert_eq!(
            labels(&q),
            ["local", "tools", "Doc2.pdf", "Doc10.pdf", "Demo.zip"]
        );
        q.apply(&ctx, Action::Sort(Sort::Descending));
        assert_eq!(
            labels(&q),
            ["tools", "local", "Doc10.pdf", "Doc2.pdf", "Demo.zip"]
        );
    }
    #[test]
    fn filtered_batch_delete_only_removes_selected_links_and_supports_redo() {
        let mut q = launcher();
        let ctx = Context::default();
        q.filter = Some(Kind::Document);
        let visible = q.filtered();
        q.pick(visible[0], &visible, false, true);
        q.pick(visible[1], &visible, true, false);
        q.apply(&ctx, Action::Remove(visible[0]));
        assert_eq!(labels(&q), ["tools", "local", "Demo.zip"]);
        q.apply(&ctx, Action::Undo);
        assert_eq!(labels(&q).len(), 5);
        q.apply(&ctx, Action::Redo);
        assert_eq!(labels(&q), ["tools", "local", "Demo.zip"]);
        q.apply(&ctx, Action::Undo);
        q.apply(&ctx, Action::Sort(Sort::Name));
        assert!(q.redo.is_empty());
    }
    #[test]
    fn move_multiple_in_grid_then_to_a_new_group_and_back() {
        let mut q = launcher();
        let ctx = Context::default();
        let slots = q.filtered();
        for index in [1, 3] {
            q.pick(slots[index], &slots, false, true);
        }
        q.apply(&ctx, Action::Move(slots[1], Slot(0, 5)));
        assert_eq!(
            labels(&q),
            ["Doc10.pdf", "tools", "Demo.zip", "Doc2.pdf", "local"]
        );
        q.pick(slots[3], &slots, false, true);
        q.pick(slots[4], &slots, true, false);
        assert!(q.rename(Rename::Move(slots[3]), "My group"));
        assert_eq!(labels(&q), ["Doc2.pdf", "local"]);
        q.apply(&ctx, Action::ShiftGroup(2, 0));
        assert_eq!(q.board.groups[0].name, "My group");
        for _ in 0..3 {
            assert!(q.history(false));
        }
        assert_eq!(
            labels(&q),
            ["Doc10.pdf", "Doc2.pdf", "tools", "local", "Demo.zip"]
        );
        assert_eq!(q.board.groups.len(), 2);
    }
    #[test]
    fn search_across_groups_batches_preserve_order_and_nonmatching_paths() {
        let mut q = launcher();
        q.add(1, vec![r"C:\Projects\doc1.pdf".into()]);
        q.query = "doc".into();
        q.selected = q.filtered().into_iter().collect();
        let ctx = Context::default();
        q.apply(&ctx, Action::Move(Slot(1, 0), Slot(1, usize::MAX)));
        assert_eq!(labels(&q), ["Doc10.pdf", "Doc2.pdf", "doc1.pdf"]);
        assert_eq!(q.board.groups[0].links.len(), 3);
        assert!(q.query.is_empty() && q.selected.is_empty());
        q.apply(&ctx, Action::Undo);
        assert_eq!(labels(&q), ["doc1.pdf"]);
    }
}
