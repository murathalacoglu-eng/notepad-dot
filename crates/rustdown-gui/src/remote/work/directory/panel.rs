use super::super::tree;
use super::{
    ALL, API, DB, Directory, FTP, KINDS, Remote, SSH, fold, join, key, leaf, parent, within,
};
use crate::{
    explorer::{SidebarPage, SidebarTab},
    menu::{self, Symbol},
};
use eframe::egui::{self, Color32, Context, Id, Key, Ui};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::Arc,
};
mod actions;
mod combined;
mod drop;
use drop::Payload;
pub(in crate::remote) use drop::drag_api;
pub(crate) use drop::{drag_account, scroll_drag};
const fn scope(tab: SidebarTab) -> usize {
    match tab {
        SidebarTab::Ftp => FTP,
        SidebarTab::Page(SidebarPage::Ssh) => SSH,
        SidebarTab::Page(SidebarPage::Database) => DB,
        SidebarTab::Page(SidebarPage::Api) => API,
        SidebarTab::Page(p) => super::Kind::page(p).index(),
    }
}
fn title(i: usize) -> &'static str {
    match i {
        FTP => "FTP/SFTP",
        SSH => "SSH",
        DB => "DB",
        API => "API",
        ALL => tr!("All connections", "Tüm bağlantılar"),
        _ => KINDS[i].label(),
    }
}
#[derive(Default)]
struct Stats {
    counts: [usize; 8],
    online: [usize; 8],
}
struct Item {
    id: String,
    scope: usize,
    label: String,
}
#[derive(Default)]
struct Index {
    stats: HashMap<String, Stats>,
    items: BTreeMap<String, Vec<Item>>,
    online: HashSet<String>,
    directory: Directory,
}
impl Index {
    fn add(&mut self, i: usize, id: &str, g: &str, name: &str) {
        let live = usize::from(self.online.contains(&key(i, id)));
        self.items.entry(g.into()).or_default().push(Item {
            id: id.into(),
            scope: i,
            label: name.into(),
        });
        let mut group = g;
        while !group.is_empty() {
            let stats = self.stats.entry(group.into()).or_default();
            for col in [i, ALL] {
                stats.counts[col] += 1;
                stats.online[col] += live;
            }
            group = parent(group);
        }
    }
    fn build(r: &Remote, online: HashSet<String>) -> Self {
        let b = &r.work.book;
        let mut data = Self {
            online,
            directory: b.directory.portable(),
            ..Self::default()
        };
        for a in &r.accounts {
            if r.ftp_row(a) {
                data.add(FTP, &a.id, b.ftp_groups.group(&a.id), &a.name);
            }
            if a.visible && a.shell_enabled() {
                data.add(SSH, &a.id, b.ssh_groups.group(&a.id), &a.name);
            }
        }
        for p in &b.items {
            data.add(p.kind.index(), &p.id, &p.group, &p.name);
        }
        for p in &b.databases.entries {
            data.add(DB, &p.id, &p.group, &p.name);
        }
        for p in &b.api.entries {
            data.add(
                API,
                &p.id,
                &p.group,
                &format!("{}  {}", p.method, p.label()),
            );
        }
        for items in data.items.values_mut() {
            items.sort_by_cached_key(|a| (a.scope, fold(&a.label)));
        }
        data
    }
}
#[derive(Clone)]
struct View {
    scope: usize,
    data: Arc<Index>,
    online: bool,
    scroll: String,
}
fn view(ui: &Ui) -> Option<View> {
    ui.data(|d| d.get_temp(Id::new("connection-directory")))
}
#[derive(Clone)]
enum Action {
    New(String),
    Rename(String),
    Remove(String),
    Move(String, String),
    Color(String, u8),
    Star(String),
    Order(String, i32),
    Clip(String, bool),
    Paste(String),
    Undo,
    Expand(bool),
    Branch(String, bool),
    Toggle(usize),
    Select(String),
    Send(Vec<String>, String),
    Hover(String),
    SaveProfile(String, String, bool),
}
pub(in crate::remote) fn new_root(ui: &Ui, tab: SidebarTab) {
    send(ui.ctx(), scope(tab), Action::New(String::new()));
}
// Git projects live in the jobs store. Folder creation, rename and deletion
// still go through the same shared directory dialog as connection accounts.
const GIT: usize = 8;
pub(in crate::remote) fn git_new(ui: &Ui, parent: &str) {
    send(ui.ctx(), GIT, Action::New(parent.into()));
}
// Keep the root drop target fixed above the scrolling list, only during a drag.
pub(in crate::remote) fn git_root_target(
    ui: &mut Ui,
    directory: &Directory,
    project_drag: bool,
    width: f32,
) -> Option<egui::Response> {
    let folder_drag = matches!(
        egui::DragAndDrop::payload::<Payload>(ui.ctx()).as_deref(),
        Some(Payload::Folder(_))
    );
    if !project_drag && !folder_drag {
        return None;
    }
    let target = ui.add_sized(
        [width, 26.],
        egui::Button::new("↑ Ana listeye taşı")
            .truncate()
            .sense(egui::Sense::hover()),
    );
    if folder_drag {
        drop::target(ui, &target, GIT, "", false, directory);
    }
    Some(target)
}
pub(in crate::remote) fn git_folder(
    ui: &mut Ui,
    directory: &Directory,
    g: &str,
    closed: bool,
    selected: bool,
    count: usize,
) -> egui::Response {
    let node = directory.nodes.get(g);
    let name = if node.is_some_and(|n| n.favorite) {
        format!("★  {}", leaf(g))
    } else {
        leaf(g).to_owned()
    };
    let color = COLORS[usize::from(node.map_or(0, |n| n.color.min(5)))];
    ui.data_mut(|d| d.insert_temp(Id::new("group-ink"), color));
    let r = tree::row_detail(
        ui,
        tree::Node::Folder(closed),
        g.matches('/').count(),
        &name,
        selected,
        Some(&count.to_string()),
    );
    ui.data_mut(|d| d.remove::<Color32>(Id::new("group-ink")));
    if r.drag_started() {
        r.dnd_set_drag_payload(Payload::Folder(g.into()));
    }
    if matches!(
        r.dnd_hover_payload::<Payload>().as_deref(),
        Some(Payload::Folder(_))
    ) {
        drop::target(ui, &r, GIT, g, false, directory);
    }
    r
}
pub(in crate::remote) fn git_commands(
    ui: &Ui,
    directory: &Directory,
    g: &str,
    row: &egui::Response,
) -> bool {
    let mut add = false;
    let request = |a| send(ui.ctx(), GIT, a);
    if crate::explorer_ui::rename_key(row) {
        request(Action::Rename(g.into()));
    }
    if crate::explorer_ui::delete_key(row) {
        request(Action::Remove(g.into()));
    }
    menu::context_menu(row, |ui| {
        if Symbol::Add.row(ui, "Git projesi ekle") {
            add = true;
        }
        if Symbol::NewFolder.row(ui, "Alt klasör oluştur") {
            request(Action::New(g.into()));
        }
        menu::separator(ui);
        if Symbol::Rename.key(ui, "Adını değiştir", "F2", true) {
            request(Action::Rename(g.into()));
        }
        let starred = directory.nodes.get(g).is_some_and(|n| n.favorite);
        if Symbol::Favorite.row(
            ui,
            if starred {
                "Favorilerden kaldır"
            } else {
                "Favorilere ekle"
            },
        ) {
            request(Action::Star(g.into()));
        }
        menu::separator(ui);
        if Symbol::Delete.key(ui, "Ortak klasörü kaldır…", "Delete", true) {
            request(Action::Remove(g.into()));
        }
    });
    add
}
fn send(ctx: &Context, i: usize, a: Action) {
    ctx.data_mut(|d| d.insert_temp(Id::new("directory-action"), Some((i, a))));
}
#[derive(Default)]
pub(in crate::remote) struct Organizer {
    pub(in crate::remote) revision: u64,
    cache: Option<Arc<Index>>,
    group: String,
    last: [Option<u64>; 8],
    pub(in crate::remote) reveal: Option<SidebarTab>,
    all: Option<usize>,
    online: [bool; 8],
    search: String,
    selected: HashSet<String>,
    anchor: Option<String>,
    prompt: Option<(usize, Action, String, bool)>,
    clipboard: Option<(String, bool)>,
    undo: Vec<Directory>,
    error: String,
}
impl Organizer {
    pub(in crate::remote) fn forget_moves(&mut self) {
        self.undo.clear();
        self.clipboard = None;
        self.selected.clear();
        self.anchor = None;
    }
    pub(in crate::remote) fn invalidate(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        self.cache = None;
    }
    pub(in crate::remote) const fn modal(&self) -> bool {
        self.prompt.is_some()
    }
}
pub(crate) fn visible(ui: &Ui, id: &str) -> bool {
    view(ui).is_none_or(|v| !v.online || v.data.online.contains(&key(v.scope, id)))
}
pub(crate) fn sort_paths(ui: &Ui, paths: &mut Vec<String>) {
    let Some(v) = view(ui) else {
        return;
    };
    let d = &v.data.directory;
    if d.hide_empty[v.scope] || v.online {
        paths.retain(|g| {
            g.is_empty()
                || v.data.stats.get(g).is_some_and(|s| {
                    if v.online {
                        s.online[v.scope] > 0
                    } else {
                        s.counts[v.scope] > 0
                    }
                })
        });
    }
    sort_groups(d, paths);
}
pub(in crate::remote) fn sort_groups(d: &Directory, paths: &mut [String]) {
    paths.sort_by_cached_key(|g| {
        let mut path = String::new();
        g.split('/')
            .filter(|s| !s.is_empty())
            .map(|part| {
                path = join(&path, part);
                let n = d.nodes.get(&path);
                (
                    !(d.favorites_first && n.is_some_and(|n| n.favorite)),
                    n.map_or(0, |n| n.order),
                    fold(part),
                )
            })
            .collect::<Vec<_>>()
    });
}
const COLORS: [Color32; 6] = [
    Color32::from_rgb(239, 181, 61),
    Color32::from_rgb(55, 145, 230),
    Color32::from_rgb(30, 172, 128),
    Color32::from_rgb(171, 125, 228),
    Color32::from_rgb(234, 113, 78),
    Color32::from_rgb(133, 151, 171),
];
pub(crate) fn folder_color(ui: &Ui) -> Option<Color32> {
    ui.data(|d| d.get_temp(Id::new("group-ink")))
}
pub(crate) fn folder(ui: &mut Ui, g: &str, closed: bool, selected: bool) -> (egui::Response, bool) {
    let Some(v) = view(ui) else {
        return (
            tree::row(
                ui,
                tree::Node::Folder(closed),
                g.matches('/').count(),
                leaf(g),
                selected,
            ),
            false,
        );
    };
    let data = &v.data;
    let i = v.scope;
    let node = data.directory.nodes.get(g);
    let stats = data.stats.get(g);
    let count = stats.map_or(0, |s| s.counts[i]);
    let detail = (!data.directory.hide_counts[i]).then(|| count.to_string());
    let color = COLORS[usize::from(node.map_or(0, |n| n.color.min(5)))];
    let label = if node.is_some_and(|n| n.favorite) {
        format!("★  {}", leaf(g))
    } else {
        leaf(g).into()
    };
    ui.data_mut(|d| d.insert_temp(Id::new("group-ink"), color));
    let r = tree::row_detail(
        ui,
        tree::Node::Folder(closed),
        g.matches('/').count(),
        &label,
        selected,
        detail.as_deref(),
    );
    ui.data_mut(|d| d.remove::<Color32>(Id::new("group-ink")));
    if v.scroll == g {
        r.scroll_to_me(Some(egui::Align::Center));
    }
    if r.clicked() || r.secondary_clicked() {
        r.request_focus();
        send(ui.ctx(), i, Action::Select(g.into()));
    }
    if r.drag_started() {
        r.dnd_set_drag_payload(Payload::Folder(g.into()));
    }
    drop::target(ui, &r, i, g, closed, &data.directory);
    let mut add = false;
    let request = |a| send(&r.ctx, i, a);
    if r.has_focus()
        && !egui::Popup::is_any_open(ui.ctx())
        && ui.memory(|m| m.top_modal_layer().is_none())
    {
        if crate::explorer_ui::delete_key(&r) {
            request(Action::Remove(g.into()));
        }
        for (mods, key, cmd) in [
            (egui::Modifiers::NONE, Key::F2, Action::Rename(g.into())),
            (egui::Modifiers::CTRL, Key::Z, Action::Undo),
            (egui::Modifiers::CTRL, Key::X, Action::Clip(g.into(), true)),
            (egui::Modifiers::CTRL, Key::C, Action::Clip(g.into(), false)),
            (egui::Modifiers::CTRL, Key::V, Action::Paste(g.into())),
            (
                egui::Modifiers::CTRL | egui::Modifiers::SHIFT,
                Key::N,
                Action::New(g.into()),
            ),
        ] {
            if ui.input_mut(|input| input.consume_key(mods, key)) {
                request(cmd);
            }
        }
        if ui.input(|s| s.events.contains(&egui::Event::Copy)) {
            request(Action::Clip(g.into(), false));
        }
        if ui.input(|s| s.events.contains(&egui::Event::Cut)) {
            request(Action::Clip(g.into(), true));
        }
        if ui.input(|s| s.events.iter().any(|e| matches!(e, egui::Event::Paste(_)))) {
            request(Action::Paste(g.into()));
        }
    }
    menu::context_menu(&r, |ui| {
        if i != ALL
            && Symbol::Add.row(
                ui,
                if i == API {
                    tr!("New request", "Yeni istek")
                } else {
                    tr!("New connection", "Yeni bağlantı")
                },
            )
        {
            add = true;
        }
        if Symbol::NewFolder.key(
            ui,
            tr!("New subfolder", "Yeni alt klasör"),
            "Ctrl+Shift+N",
            true,
        ) {
            request(Action::New(g.into()));
        }
        if let Some(open) = crate::explorer_ui::branch_controls(ui) {
            request(Action::Branch(g.into(), open));
        }
        menu::separator(ui);
        if Symbol::Rename.key(ui, tr!("Rename", "Yeniden adlandır"), "F2", true) {
            request(Action::Rename(g.into()));
        }
        if Symbol::Cut.key(ui, tr!("Cut", "Kes"), "Ctrl+X", true) {
            request(Action::Clip(g.into(), true));
        }
        if Symbol::Copy.key(
            ui,
            tr!("Copy folder structure", "Klasör yapısını kopyala"),
            "Ctrl+C",
            true,
        ) {
            request(Action::Clip(g.into(), false));
        }
        if Symbol::Paste.key(ui, tr!("Paste", "Yapıştır"), "Ctrl+V", true) {
            request(Action::Paste(g.into()));
        }
        menu::submenu(ui, tr!("Move to folder", "Klasöre taşı"), |ui| {
            egui::ScrollArea::vertical()
                .max_height(240.)
                .show(ui, |ui| {
                    if Symbol::Folder.row(ui, tr!("Root", "Ana liste")) {
                        request(Action::Move(g.into(), String::new()));
                    }
                    for target in data.directory.nodes.keys().filter(|p| !within(p, g)) {
                        if Symbol::Folder.row(ui, target) {
                            request(Action::Move(g.into(), target.clone()));
                        }
                    }
                });
        });
        menu::separator(ui);
        if Symbol::Favorite.row(
            ui,
            if node.is_some_and(|n| n.favorite) {
                tr!("Remove from favorites", "Favorilerden kaldır")
            } else {
                tr!("Add to favorites", "Favorilere ekle")
            },
        ) {
            request(Action::Star(g.into()));
        }
        menu::submenu(ui, tr!("Folder color", "Klasör rengi"), |ui| {
            ui.horizontal(|ui| {
                for (n, c) in COLORS.iter().enumerate() {
                    if ui
                        .add(
                            egui::Button::new(if *c == color { "✓" } else { " " })
                                .fill(*c)
                                .min_size(egui::Vec2::splat(24.)),
                        )
                        .clicked()
                    {
                        request(Action::Color(g.into(), n as u8));
                        ui.close();
                    }
                }
            });
        });
        menu::submenu(ui, tr!("Order", "Sıralama"), |ui| {
            for (dir, t) in [
                (-1, tr!("Move up", "Yukarı taşı")),
                (1, tr!("Move down", "Aşağı taşı")),
                (0, "A → Z"),
            ] {
                if Symbol::Move.row(ui, t) {
                    request(Action::Order(g.into(), dir));
                }
            }
        });
        menu::separator(ui);
        if Symbol::Delete.key(ui, tr!("Remove folder", "Klasörü kaldır"), "Delete", true) {
            request(Action::Remove(g.into()));
        }
    });
    (
        r.on_hover_ui(|ui| {
            ui.strong(g);
            if let Some(s) = stats {
                for n in [FTP, SSH, 0, 1, 2, DB, API] {
                    if s.counts[n] > 0 {
                        ui.label(format!("{}    {}", title(n), s.counts[n]));
                    }
                }
                ui.separator();
                ui.label(format!(
                    "{}  {}   ·   {}  {}",
                    tr!("Total", "Toplam"),
                    s.counts[ALL],
                    tr!("Connected", "Bağlı"),
                    s.online[ALL]
                ));
            }
        }),
        add,
    )
}
