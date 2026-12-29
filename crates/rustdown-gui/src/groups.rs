//! Logical folders. The keys are note file names or account IDs, never paths to move.
use crate::{
    dialog::{self, Role},
    explorer_ui,
    menu::{self, Symbol},
};
use eframe::egui::{self, Ui};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Groups {
    folders: BTreeSet<String>,
    closed: BTreeSet<String>,
    members: BTreeMap<String, String>,
}

fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |p| p.0)
}
fn leaf(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or_default()
}
fn below(path: &str, base: &str) -> bool {
    path == base || path.strip_prefix(base).is_some_and(|s| s.starts_with('/'))
}
fn join(base: &str, name: &str) -> String {
    if base.is_empty() {
        name.into()
    } else {
        format!("{base}/{name}")
    }
}

pub(crate) enum Row {
    Folder(String, bool),
    Item(usize, usize),
}
impl Groups {
    pub(crate) fn group(&self, id: &str) -> &str {
        self.members
            .get(id)
            .filter(|g| self.folders.contains(*g))
            .map_or("", String::as_str)
    }
    fn exists(&self, path: &str) -> bool {
        path.is_empty() || self.folders.contains(path)
    }
    #[cfg(windows)]
    pub(crate) fn picker(&self, ui: &mut Ui, group: &mut String) {
        let root = tr!("Root", "Ana liste");
        crate::ui_style::controls::Choice::from_id_salt(ui.next_auto_id())
            .width(ui.available_width())
            .truncate()
            .selected_text(if group.is_empty() {
                root
            } else {
                group.as_str()
            })
            .show_ui(ui, |ui| {
                ui.selectable_value(group, String::new(), root);
                for path in &self.folders {
                    ui.selectable_value(group, path.clone(), path);
                }
            });
    }
    pub(crate) fn assign(&mut self, id: &str, to: &str) {
        if to.is_empty() {
            self.members.remove(id);
        } else if self.folders.contains(to) {
            self.members.insert(id.into(), to.into());
            self.reveal(to);
        }
    }
    fn reveal(&mut self, to: &str) {
        self.closed.retain(|p| !below(to, p));
    }
    pub(crate) fn rekey(&mut self, old: &str, new: Option<&str>) {
        let was = self.members.remove(old);
        if let Some(id) = new {
            self.members.remove(id);
            if let Some(g) = was {
                self.members.insert(id.into(), g);
            }
        }
    }
    // Restores merge notes additively. Resolve filename collisions before assigning groups.
    #[cfg(windows)]
    pub(crate) fn merge_notes(&mut self, source: &Self, added: &[(String, std::path::PathBuf)]) {
        self.folders.extend(source.folders.iter().cloned());
        for name in &source.folders {
            if source.closed.contains(name) {
                self.closed.insert(name.clone());
            } else {
                self.closed.remove(name);
            }
        }
        for (old, path) in added {
            if let Some(name) = path.file_name().and_then(|s| s.to_str()) {
                let g = source.group(old);
                if !g.is_empty() {
                    self.members.insert(name.into(), g.into());
                }
            }
        }
    }
    fn change(
        &mut self,
        old: Option<&str>,
        base: &str,
        name: &str,
    ) -> Result<String, &'static str> {
        let name = name.trim();
        let to = join(base, name);
        if !self.exists(base)
            || name.is_empty()
            || name.contains(['/', '\\'])
            || matches!(name, "." | "..")
            || name.chars().any(char::is_control)
            || name.chars().count() > 100
        {
            return Err(tr!("Invalid folder name", "Geçersiz klasör adı"));
        }
        if old == Some(to.as_str()) {
            return Ok(to);
        }
        if self
            .folders
            .iter()
            .any(|p| Some(p.as_str()) != old && crate::notes::fold(p) == crate::notes::fold(&to))
        {
            return Err(tr!("Folder already exists", "Bu klasör zaten var"));
        }
        if let Some(old) = old {
            if old.is_empty() || !self.folders.contains(old) || below(base, old) {
                return Err(tr!("Invalid destination", "Geçersiz hedef"));
            }
            let replace = |p: &String| {
                if below(p, old) {
                    format!("{to}{}", &p[old.len()..])
                } else {
                    p.clone()
                }
            };
            self.folders = self.folders.iter().map(replace).collect();
            self.closed = self.closed.iter().map(replace).collect();
            for g in self.members.values_mut() {
                *g = replace(g);
            }
        } else {
            self.folders.insert(to.clone());
        }
        self.reveal(base);
        Ok(to)
    }
    fn remove(&mut self, path: &str) {
        self.folders.retain(|p| !below(p, path));
        self.closed.retain(|p| !below(p, path));
        self.members.retain(|_, g| !below(g, path));
    }
    pub(crate) fn rows<'a, 'b>(
        &'a self,
        query: &str,
        items: impl Iterator<Item = (usize, &'b str, bool)>,
    ) -> Vec<Row> {
        let mut children = BTreeMap::<&str, Vec<usize>>::new();
        let mut visible = BTreeSet::new();
        let mut include = |mut p: &'a str| {
            while !p.is_empty() && visible.insert(p) {
                p = parent(p);
            }
        };
        for g in &self.folders {
            if query.is_empty() || crate::notes::fold(g).contains(query) {
                include(g);
            }
        }
        for (index, key, matched) in items {
            let g = self.group(key);
            if matched || (!g.is_empty() && crate::notes::fold(g).contains(query)) {
                include(g);
                children.entry(g).or_default().push(index);
            }
        }
        let mut rows = Vec::new();
        let mut hidden = BTreeSet::new();
        let mut visible: Vec<_> = visible.into_iter().collect();
        visible.sort_unstable_by(|a, b| a.split('/').cmp(b.split('/')));
        for g in std::iter::once("").chain(visible) {
            if hidden.contains(parent(g)) {
                hidden.insert(g);
                continue;
            }
            let depth = if g.is_empty() {
                0
            } else {
                let closed = query.is_empty() && self.closed.contains(g);
                rows.push(Row::Folder(g.to_owned(), closed));
                if closed {
                    hidden.insert(g);
                    continue;
                }
                g.matches('/').count() + 1
            };
            if let Some(list) = children.remove(g) {
                rows.extend(list.into_iter().map(|i| Row::Item(i, depth)));
            }
        }
        rows
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Notes,
    Ssh,
    Ftp,
}
impl Kind {
    fn title(self) -> &'static str {
        match self {
            Self::Notes => tr!("Notes", "Notlar"),
            Self::Ssh => "SSH",
            Self::Ftp => "FTP/SFTP",
        }
    }
    fn add(self) -> &'static str {
        match self {
            Self::Notes => tr!("New note", "Yeni not"),
            Self::Ssh | Self::Ftp => tr!("New connection", "Yeni bağlantı"),
        }
    }
}
struct Drag {
    kind: Kind,
    folder: bool,
    key: String,
}
enum Edit {
    New,
    Rename,
    Remove,
}
struct Prompt {
    edit: Edit,
    path: String,
    value: String,
    focus: bool,
    error: &'static str,
}
#[derive(Default)]
pub(crate) struct Panel {
    pub(crate) selected: String,
    prompt: Option<Prompt>,
    pending: Option<Groups>,
}

impl Panel {
    pub(crate) const fn modal(&self) -> bool {
        self.prompt.is_some() || self.pending.is_some()
    }
    fn ask(&mut self, edit: Edit, path: &str) {
        let value = if matches!(edit, Edit::Rename) {
            leaf(path).to_owned()
        } else {
            String::new()
        };
        self.prompt = Some(Prompt {
            edit,
            path: path.into(),
            value,
            focus: true,
            error: "",
        });
    }
    #[cfg(windows)]
    pub(crate) fn picker(
        &self,
        ui: &mut Ui,
        groups: &Groups,
        draft: &mut Option<(String, String)>,
        id: &str,
        existing: bool,
    ) {
        if draft.as_ref().is_none_or(|(account, _)| account != id) {
            let group = if existing {
                groups.group(id).to_owned()
            } else {
                self.selected.clone()
            };
            *draft = Some((id.into(), group));
        }
        if let Some((_, g)) = draft {
            groups.picker(ui, g);
        }
    }
    pub(crate) fn button(&mut self, ui: &mut Ui) {
        if explorer_ui::icon_button(
            ui,
            explorer_ui::Icon::OpenFolder,
            tr!("New folder", "Yeni klasör"),
        )
        .clicked()
        {
            self.ask(Edit::New, "");
        }
    }
    pub(crate) fn finish(
        &mut self,
        ctx: &egui::Context,
        groups: &Groups,
        kind: Kind,
    ) -> Option<Groups> {
        if let Some(mut p) = self.prompt.take() {
            let title = match p.edit {
                Edit::New => tr!("New folder", "Yeni klasör"),
                Edit::Rename => tr!("Rename folder", "Klasörü yeniden adlandır"),
                Edit::Remove => tr!("Remove folder", "Klasörü kaldır"),
            };
            let remove = matches!(p.edit, Edit::Remove);
            let mut enter = false;
            let button = if remove {
                (tr!("Remove", "Kaldır"), Role::Destructive)
            } else {
                (tr!("Save", "Kaydet"), Role::Primary)
            };
            let choice = dialog::show(
                ctx,
                match kind {
                    Kind::Notes => "note_folder",
                    Kind::Ssh => "ssh_folder",
                    Kind::Ftp => "ftp_folder",
                },
                title,
                |ui| {
                    ui.label(join(kind.title(), &p.path).trim_end_matches('/'));
                    if remove {
                        ui.label(match kind {
                            Kind::Notes => tr!(
                                "Remove this folder and subfolders? Notes will return to the root.",
                                "Klasör ve alt klasörleri kaldırılsın mı? Notlar silinmeden ana listeye taşınacak."
                            ),
                            Kind::Ssh | Kind::Ftp => tr!(
                                "Remove this folder and subfolders? Connections will return to the root.",
                                "Klasör ve alt klasörleri kaldırılsın mı? Bağlantılar silinmeden ana listeye taşınacak."
                            ),
                        });
                    } else {
                        enter = explorer_ui::label_input(
                            ui,
                            &mut p.value,
                            std::mem::take(&mut p.focus),
                        );
                    }
                    if !p.error.is_empty() {
                        ui.colored_label(ui.visuals().error_fg_color, p.error);
                    }
                },
                &[button, (tr!("Cancel", "İptal"), Role::Secondary)],
                Some(1),
            );
            if choice == Some(1) {
                return None;
            }
            if choice == Some(0) || enter {
                let mut next = groups.clone();
                let result = match p.edit {
                    Edit::New => next.change(None, &p.path, &p.value),
                    Edit::Rename => next.change(Some(&p.path), parent(&p.path), &p.value),
                    Edit::Remove => {
                        next.remove(&p.path);
                        Ok(String::new())
                    }
                };
                match result {
                    Ok(path) => {
                        self.selected = path;
                        return Some(next);
                    }
                    Err(error) => {
                        p.error = error;
                        p.focus = true;
                    }
                }
            }
            self.prompt = Some(p);
        }
        self.pending.take()
    }

    pub(crate) fn item(&mut self, r: &egui::Response, groups: &Groups, kind: Kind, id: &str) {
        if r.clicked() || r.secondary_clicked() {
            groups.group(id).clone_into(&mut self.selected);
        }
        if r.drag_started() {
            r.dnd_set_drag_payload(Drag {
                kind,
                folder: false,
                key: id.into(),
            });
        }
    }
    pub(crate) fn move_menu(&mut self, ui: &mut Ui, groups: &Groups, id: &str) {
        if groups.folders.is_empty() {
            return;
        }
        menu::submenu(ui, tr!("Move to folder", "Klasöre taşı"), |ui| {
            egui::ScrollArea::vertical()
                .max_height(300.)
                .show(ui, |ui| {
                    for g in std::iter::once("").chain(groups.folders.iter().map(String::as_str)) {
                        let label = if g.is_empty() {
                            tr!("Root", "Ana liste")
                        } else {
                            g
                        };
                        if ui.selectable_label(g == groups.group(id), label).clicked() {
                            self.assign(groups, id, g);
                            ui.close();
                        }
                    }
                });
        });
    }
    fn assign(&mut self, groups: &Groups, id: &str, g: &str) {
        let mut next = groups.clone();
        next.assign(id, g);
        g.clone_into(&mut self.selected);
        self.pending = Some(next);
    }
    // Returns (create a child item, clear the selected connection).
    pub(crate) fn folder(
        &mut self,
        ui: &mut Ui,
        groups: &Groups,
        kind: Kind,
        path: &str,
        closed: bool,
        search: bool,
    ) -> (bool, bool) {
        let title = leaf(path);
        let selected = self.selected == path;
        let depth = path.matches('/').count();
        let r = ui
            .push_id(path, |ui| {
                #[cfg(windows)]
                {
                    use crate::remote::work::tree::{self, Node};
                    tree::row(ui, Node::Folder(closed), depth, title, selected)
                }
                #[cfg(not(windows))]
                {
                    ui.add(
                        egui::Button::new(format!(
                            "{}{} {title}",
                            "  ".repeat(depth),
                            if closed { "+" } else { "−" }
                        ))
                        .selected(selected)
                        .sense(egui::Sense::click_and_drag()),
                    )
                }
            })
            .inner;
        let clicked = r.clicked() || r.secondary_clicked();
        if clicked {
            path.clone_into(&mut self.selected);
            if !search && r.clicked() {
                let mut next = groups.clone();
                if !next.closed.remove(path) {
                    next.closed.insert(path.into());
                }
                self.pending = Some(next);
            }
        }
        if r.drag_started() {
            r.dnd_set_drag_payload(Drag {
                kind,
                folder: true,
                key: path.into(),
            });
        }
        if r.dnd_hover_payload::<Drag>()
            .is_some_and(|d| d.kind == kind)
        {
            ui.painter().rect_stroke(
                r.rect,
                3.,
                (1.5, ui.visuals().hyperlink_color),
                egui::StrokeKind::Inside,
            );
            if let Some(d) = r.dnd_release_payload::<Drag>() {
                if d.folder {
                    let mut next = groups.clone();
                    if let Ok(to) = next.change(Some(&d.key), path, leaf(&d.key)) {
                        self.selected = to;
                        self.pending = Some(next);
                    }
                } else {
                    self.assign(groups, &d.key, path);
                }
            }
        }
        if explorer_ui::rename_key(&r) {
            self.ask(Edit::Rename, path);
        }
        let mut add = false;
        menu::context_menu(&r, |ui| {
            if Symbol::Add.row(ui, kind.add()) {
                path.clone_into(&mut self.selected);
                add = true;
            }
            if Symbol::NewFolder.row(ui, tr!("New folder", "Yeni klasör")) {
                self.ask(Edit::New, path);
            }
            menu::separator(ui);
            if Symbol::Rename.key(ui, tr!("Rename", "Yeniden adlandır"), "F2", true) {
                self.ask(Edit::Rename, path);
            }
            if !parent(path).is_empty()
                && Symbol::Move.row(ui, tr!("Move to root", "Ana listeye taşı"))
            {
                let mut next = groups.clone();
                match next.change(Some(path), "", leaf(path)) {
                    Ok(to) => {
                        self.selected = to;
                        self.pending = Some(next);
                    }
                    Err(error) => {
                        self.ask(Edit::Rename, path);
                        if let Some(p) = &mut self.prompt {
                            p.error = error;
                        }
                    }
                }
            }
            menu::separator(ui);
            if Symbol::Delete.row(ui, tr!("Remove folder", "Klasörü kaldır")) {
                self.ask(Edit::Remove, path);
            }
        });
        r.on_hover_text(path);
        (add, clicked)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nested_moves_preserve_members_and_reject_cycles() -> Result<(), &'static str> {
        let mut g = Groups::default();
        g.change(None, "", "Firma")?;
        g.change(None, "Firma", "Ekip")?;
        g.change(None, "", "Firma 2")?;
        g.assign("account", "Firma/Ekip");
        g.assign("B", "Firma 2");
        g.closed.insert("Firma/Ekip".into());
        let before = g.clone();
        for (old, base, new) in [
            (Some("Firma"), "Firma/Ekip", "New"),
            (None, "", "firma"),
            (Some("Firma"), "", "Firma 2"),
            (None, "", "a/b"),
        ] {
            assert!(g.change(old, base, new).is_err());
            assert_eq!(g, before);
        }
        g.change(Some("Firma"), "Firma 2", "Merkez")?;
        assert_eq!(g.group("account"), "Firma 2/Merkez/Ekip");
        assert!(g.closed.contains("Firma 2/Merkez/Ekip"));
        g.remove("Firma 2/Merkez");
        assert_eq!(g.group("account"), "");
        assert_eq!(g.group("B"), "Firma 2");
        assert!(g.closed.is_empty());
        Ok(())
    }

    #[test]
    fn search_reveals_matching_descendants_without_opening_saved_folders()
    -> Result<(), &'static str> {
        let mut g = Groups::default();
        g.change(None, "", "Ankara")?;
        g.change(None, "Ankara", "İş")?;
        g.change(None, "", "Ankara 1")?;
        g.assign("1", "Ankara/İş");
        g.closed.insert("Ankara".into());
        let rows = g.rows("", [(0, "1", true), (1, "old", true)].into_iter());
        assert!(matches!(
            rows.as_slice(),
            [
                Row::Item(1, 0),
                Row::Folder(a, true),
                Row::Folder(b, false)
            ] if a=="Ankara" && b=="Ankara 1"
        ));
        for (query, matched) in [("iş", false), ("sunucu", true)] {
            let rows = g.rows(query, [(0, "1", matched), (1, "old", false)].into_iter());
            assert!(matches!(
                rows.as_slice(),
                [
                    Row::Folder(a, false),
                    Row::Folder(b, false),
                    Row::Item(0, 2)
                ] if a=="Ankara" && b=="Ankara/İş"
            ));
        }
        assert!(g.closed.contains("Ankara"));
        g.assign("old", "Ankara/İş");
        assert!(g.closed.is_empty());
        g.rekey("old", Some("Yeni.md"));
        assert_eq!(g.group("Yeni.md"), "Ankara/İş");
        g.rekey("Yeni.md", None);
        assert_eq!(g.group("Yeni.md"), "");
        Ok(())
    }
}
