//! Folder navigation shared with the remote browser. Only the view preferences
//! belong to the profile. Directory listings, probes and history stay in memory.
use super::{
    ExplorerCommand as Cmd, ExplorerTree, display_path, folder_display_name, manager, menu,
};
use crate::menu::{Mark, Symbol, Trailing};
use crate::remote::desktop::{Places, Request as Op, delay};
use eframe::egui::{self, Id, Key, Response, RichText, Sense, Stroke, Ui, vec2};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::mpsc,
    time::{Duration, Instant},
};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Bookmark {
    pub path: PathBuf,
    pub label: String,
    pub group: String,
    pub pinned: bool,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Order {
    #[default]
    Name,
    Reverse,
    Type,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[allow(clippy::struct_excessive_bools)]
pub(crate) struct View {
    pub details: Vec<Bookmark>,
    pub hide_pins: bool,
    pub hidden: bool,
    pub hide_extensions: bool,
    pub lines: bool,
    pub shallow: bool,
    pub order: Order,
}
impl View {
    fn item(&self, path: &Path) -> Option<&Bookmark> {
        self.details.iter().find(|m| m.path == path)
    }
    fn label(&self, path: &Path) -> String {
        self.item(path)
            .filter(|m| !m.label.is_empty())
            .map_or_else(|| folder_display_name(path), |m| m.label.clone())
    }
    fn put(&mut self, mut item: Bookmark) {
        for field in [&mut item.label, &mut item.group] {
            field.truncate(field.trim_end().len());
            field.drain(..field.len() - field.trim_start().len());
        }
        self.details.retain(|m| m.path != item.path);
        self.details.push(item);
    }
}
pub(crate) fn toggle(places: &mut Places, path: PathBuf) {
    if places.favorites.contains(&path) {
        places.favorites.retain(|p| p != &path);
        places.view.details.retain(|m| m.path != path);
    } else {
        places.favorites.push(path);
    }
}

enum Destination {
    Folder(Box<ExplorerTree>),
    File(PathBuf),
    Missing,
}
struct Pending {
    result: mpsc::Receiver<Destination>,
    direction: Option<bool>,
    start: Instant,
}
type Children = Result<Vec<PathBuf>, ()>;
#[derive(Default)]
struct Listing {
    parent: PathBuf,
    rows: Option<Children>,
    rx: Option<mpsc::Receiver<Children>>,
}
impl Listing {
    fn load(&mut self, ctx: &egui::Context, parent: &Path, refresh: bool, hidden: bool) {
        if self.parent != parent || refresh {
            let (tx, rx) = mpsc::channel();
            parent.clone_into(&mut self.parent);
            self.rows = None;
            self.rx = Some(rx);
            let dir = parent.to_owned();
            let wake = ctx.clone();
            std::thread::spawn(move || {
                let result = crate::explorer_fs::list_with(&dir, hidden, Order::Name)
                    .map(|items| {
                        items
                            .into_iter()
                            .filter(|e| e.is_dir)
                            .map(|e| e.path)
                            .collect()
                    })
                    .map_err(|_| ());
                if tx.send(result).is_ok() {
                    wake.request_repaint();
                }
            });
        }
        if let Some(rows) = self.rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.rows = Some(rows);
            self.rx = None;
        }
    }
}
#[derive(Default)]
pub(crate) struct Navigator {
    pending: Option<Pending>,
    back: Vec<PathBuf>,
    forward: Vec<PathBuf>,
    positions: Vec<(PathBuf, f32, Vec<PathBuf>)>,
    address: Option<String>,
    focus: bool,
    listing: Listing,
    filter: String,
    library: Option<super::favorites::Library>,
    probes: Option<mpsc::Receiver<(PathBuf, bool)>>,
    status: HashMap<PathBuf, bool>,
    checked: Option<Instant>,
}
pub(crate) fn focused(ctx: &egui::Context) -> bool {
    ctx.memory(|m| m.has_focus(Id::new("local_address")))
}
fn remember(list: &mut Vec<PathBuf>, path: &Path) {
    list.retain(|p| p != path);
    list.insert(0, path.to_owned());
    list.truncate(12);
}
impl Navigator {
    pub(crate) const fn editing(&self) -> bool {
        self.address.is_some()
    }
    pub(crate) fn edit(&mut self, path: &Path) {
        self.address = Some(display_path(path));
        self.focus = true;
    }
    pub(crate) fn cancel(&mut self) {
        self.pending = None;
        self.address = None;
        self.listing = Listing::default();
    }
    pub(crate) fn request(&mut self, ctx: &egui::Context, path: PathBuf, direction: Option<bool>) {
        self.cancel();
        let (tx, rx) = mpsc::channel();
        self.pending = Some(Pending {
            result: rx,
            direction,
            start: Instant::now(),
        });
        let wake = ctx.clone();
        std::thread::spawn(move || {
            let path = crate::explorer_fs::normalize_root(&path);
            let dest = if path.is_file() {
                Destination::File(path)
            } else if std::fs::read_dir(&path).is_ok() {
                Destination::Folder(Box::new(ExplorerTree::new(path)))
            } else {
                Destination::Missing
            };
            if tx.send(dest).is_ok() {
                wake.request_repaint();
            }
        });
        ctx.request_repaint_after(Duration::from_secs(12));
    }
    pub(crate) fn history(&mut self, ctx: &egui::Context, back: bool) {
        if let Some(p) = if back { &self.back } else { &self.forward }
            .last()
            .cloned()
        {
            self.request(ctx, p, Some(back));
        }
    }
    pub(crate) fn poll(
        &mut self,
        current: Option<&ExplorerTree>,
        places: &mut Places,
    ) -> Option<Result<ExplorerTree, Option<PathBuf>>> {
        let pending = self.pending.as_ref()?;
        let result = match pending.result.try_recv() {
            Ok(dest) => dest,
            Err(mpsc::TryRecvError::Empty) if pending.start.elapsed() < Duration::from_secs(12) => {
                return None;
            }
            Err(_) => Destination::Missing,
        };
        let direction = pending.direction;
        self.pending = None;
        let mut tree = match result {
            Destination::Folder(t) => *t,
            Destination::File(p) => return Some(Err(Some(p))),
            Destination::Missing => return Some(Err(None)),
        };
        if let Some(old) = current
            && old.root() != tree.root()
        {
            let root = old.root();
            self.positions.retain(|v| v.0 != root);
            self.positions
                .push((root.to_owned(), old.viewport.0, old.expanded_paths()));
            if self.positions.len() > 32 {
                self.positions.remove(0);
            }
            let to = match direction {
                Some(true) => {
                    self.back.pop();
                    &mut self.forward
                }
                Some(false) => {
                    self.forward.pop();
                    &mut self.back
                }
                None => {
                    self.forward.clear();
                    &mut self.back
                }
            };
            to.push(root.to_owned());
            if to.len() > 64 {
                to.remove(0);
            }
            remember(&mut places.recent, root);
        }
        if let Some((_, offset, expanded)) = self.positions.iter().find(|v| v.0 == tree.root()) {
            for dir in expanded {
                tree.expand(dir);
            }
            tree.restore_offset = Some(*offset);
        }
        remember(&mut places.recent, tree.root());
        Some(Ok(tree))
    }
}

fn go(out: &mut Vec<Cmd>, path: &Path) {
    out.push(Cmd::Manage(Op::Navigate(path.to_owned())));
}
fn path_copy(ui: &mut Ui, path: &Path) {
    if Symbol::Path.row(ui, tr!("Copy full path", "Tam yolu kopyala")) {
        ui.ctx().copy_text(display_path(path));
    }
}
fn segment(ui: &mut Ui, text: &str, width: f32, last: bool) -> Response {
    let (rect, r) = ui.allocate_exact_size(vec2(width, 26.), Sense::click());
    if r.hovered() {
        ui.painter()
            .rect_filled(rect, 4., ui.visuals().widgets.hovered.weak_bg_fill);
    }
    let mut job = egui::text::LayoutJob::simple_singleline(
        text.to_owned(),
        egui::FontId::proportional(13.),
        if last {
            ui.visuals().strong_text_color()
        } else {
            ui.visuals().text_color()
        },
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width((width - 6.).max(1.));
    let g = ui.painter().layout_job(job);
    ui.painter().galley(
        rect.left_center() + vec2(3., -g.size().y / 2.),
        g,
        ui.visuals().text_color(),
    );
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}
/// Keep the last two components accessible, folding the middle into a menu.
pub(crate) fn crumbs(
    ui: &mut Ui,
    parts: &[String],
    id: Id,
    mut choices: impl FnMut(&mut Ui, usize, bool),
) -> (Option<usize>, Response) {
    let mut hit = None;
    let mut segments: Option<Response> = None;
    let row = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.;
        let widths: Vec<f32> = parts
            .iter()
            .map(|s| {
                ui.painter()
                    .layout_no_wrap(
                        s.clone(),
                        egui::FontId::proportional(13.),
                        ui.visuals().text_color(),
                    )
                    .size()
                    .x
                    .ceil()
                    + 8.
            })
            .collect();
        let last = parts.len().saturating_sub(1);
        let available = (ui.available_width() - 14.).max(40.);
        let mut first = 0;
        let mut total = (last as f32).mul_add(18., widths.iter().sum::<f32>());
        let mut keep_root = false;
        if total > available && last >= 2 {
            first = last - 1;
            total = widths[last] + widths[first] + 18. + 25.;
            keep_root = first > 1 && total + widths[0] + 18. <= available;
            if keep_root {
                total += widths[0] + 18.;
            }
            while first > usize::from(keep_root) + 1 && total + widths[first - 1] + 18. <= available
            {
                first -= 1;
                total += widths[first] + 18.;
            }
        }
        for (i, label) in parts.iter().enumerate() {
            if i < first && !(keep_root && i == 0) {
                continue;
            }
            if i == first && first > 0 {
                let more = segment(ui, "…", 25., false)
                    .on_hover_text(tr!("Parent folders", "Üst klasörler"));
                menu::popup_menu(&more).show(|ui| {
                    egui::ScrollArea::vertical()
                        .max_height(320.)
                        .show(ui, |ui| {
                            for (j, name) in parts
                                .iter()
                                .enumerate()
                                .take(first)
                                .skip(usize::from(keep_root))
                            {
                                if Symbol::Folder.row(ui, name) {
                                    hit = Some(j);
                                }
                            }
                        });
                });
            }
            let left = (ui.available_width() - 14.).max(1.);
            let width = if i == last {
                widths[i].min(left)
            } else {
                widths[i].min((left - 18.) * 0.48).max(10.)
            };
            let r = segment(ui, label, width, i == last).on_hover_text(label);
            if r.clicked() {
                hit = Some(i);
            }
            segments = Some(if let Some(prior) = segments.take() {
                prior.union(r)
            } else {
                r
            });
            if i != last {
                let (rect, _) = ui.allocate_exact_size(vec2(18., 26.), Sense::hover());
                let arrow = ui.interact(rect, id.with(i), Sense::click());
                if arrow.hovered() {
                    ui.painter()
                        .rect_filled(rect, 4., ui.visuals().widgets.hovered.weak_bg_fill);
                }
                super::paint_chevron(
                    ui.painter(),
                    rect.center(),
                    false,
                    ui.visuals().text_color(),
                );
                let arrow = arrow
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(format!(
                        "{} · {}",
                        label,
                        tr!("Subfolders", "Alt klasörler")
                    ));
                menu::popup_menu(&arrow).show(|ui| {
                    ui.set_min_width(175.);
                    choices(ui, i, arrow.clicked());
                });
            }
        }
        ui.allocate_exact_size(vec2(ui.available_width().max(1.), 26.), Sense::click())
            .1
    });
    let mut bar = row.inner.union(row.response);
    if let Some(parts) = segments {
        bar = bar.union(parts);
    }
    (hit, bar)
}

fn complete(text: &str, root: &Path) -> Option<(PathBuf, String)> {
    let text = text.trim().trim_matches('"');
    if text.is_empty() {
        return None;
    }
    let path = root.join(text);
    if text.ends_with(['\\', '/']) {
        Some((path, String::new()))
    } else {
        Some((
            path.parent()?.to_owned(),
            super::fold_name(&path.file_name()?.to_string_lossy()),
        ))
    }
}
impl Navigator {
    pub(super) fn address(&mut self, ui: &mut Ui, root: &Path, hidden: bool, out: &mut Vec<Cmd>) {
        if let Some(input) = &mut self.address {
            let field = Id::new("local_address");
            let mut edit = egui::TextEdit::singleline(input)
                .id(field)
                .desired_width(f32::INFINITY)
                .show(ui);
            if std::mem::take(&mut self.focus) {
                edit.response.request_focus();
                use egui::text::{CCursor, CCursorRange};
                edit.state.cursor.set_char_range(Some(CCursorRange::two(
                    CCursor::new(0),
                    CCursor::new(input.chars().count()),
                )));
                edit.state.store(ui.ctx(), field);
            }
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape)) {
                self.cancel();
                return;
            }
            if edit.response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                let text = input.trim().trim_matches('"');
                if !text.is_empty() {
                    go(out, &root.join(text));
                }
                self.address = None;
                return;
            }
            let mut chosen = None;
            if let Some((parent, needle)) = complete(input, root) {
                let id = Id::new("local_address_wait");
                if edit.response.changed() {
                    ui.data_mut(|d| d.insert_temp(id, Instant::now()));
                }
                if let Some(wait) = ui
                    .data(|d| d.get_temp::<Instant>(id))
                    .and_then(|t| Duration::from_millis(180).checked_sub(t.elapsed()))
                {
                    ui.ctx().request_repaint_after(wait);
                } else {
                    self.listing.load(ui.ctx(), &parent, false, hidden);
                    if let Some(Ok(rows)) = &self.listing.rows {
                        for path in rows
                            .iter()
                            .filter(|p| {
                                super::fold_name(&folder_display_name(p)).starts_with(&needle)
                            })
                            .take(6)
                        {
                            let r = ui
                                .add(
                                    egui::Button::new(folder_display_name(path))
                                        .frame(false)
                                        .truncate(),
                                )
                                .on_hover_text(display_path(path));
                            if r.clicked() {
                                chosen = Some(path.clone());
                            }
                        }
                    }
                }
            }
            if let Some(path) = chosen {
                go(out, &path);
                self.address = None;
            } else if !edit.response.has_focus() && !ui.input(|i| i.pointer.any_down()) {
                self.address = None;
            }
            return;
        }
        let mut paths = root.ancestors().collect::<Vec<_>>();
        paths.reverse();
        let labels: Vec<_> = paths.iter().map(|p| folder_display_name(p)).collect();
        let (click, r) = crumbs(
            ui,
            &labels,
            Id::new(("local_path", root)),
            |ui, i, refresh| {
                self.listing.load(ui.ctx(), paths[i], refresh, hidden);
                match &self.listing.rows {
                    Some(Ok(rows)) if !rows.is_empty() => {
                        egui::ScrollArea::vertical().max_height(320.).show_rows(
                            ui,
                            30.,
                            rows.len(),
                            |ui, range| {
                                for p in &rows[range] {
                                    if menu::plain_row(
                                        ui,
                                        &folder_display_name(p),
                                        Mark::Check(Some(p.as_path()) == paths.get(i + 1).copied()),
                                    ) {
                                        go(out, p);
                                    }
                                }
                            },
                        );
                    }
                    Some(Ok(_)) => {
                        ui.weak(tr!("No subfolders", "Alt klasör yok"));
                    }
                    Some(Err(())) => {
                        ui.weak(tr!("Cannot list folder", "Klasör listelenemedi"));
                    }
                    None => {
                        ui.spinner();
                    }
                }
            },
        );
        let r = r.on_hover_text(format!("{} · Alt+D", display_path(root)));
        super::folder_widget(&r, super::RefreshTarget::Local(root.to_owned()));
        manager::root_focus(&r);
        super::download_target(ui, r.rect, root, out);
        menu::context_menu(&r, |ui| {
            manager::create_menu(ui, root, out);
            menu::separator(ui);
            path_copy(ui, root);
        });
        if let Some(i) = click {
            if paths[i] != root {
                go(out, paths[i]);
            }
        } else if r.clicked() {
            self.edit(root);
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Tool {
    Action(Symbol),
    Up,
    Refresh,
    Star(bool),
    More,
}
pub(crate) fn tool(ui: &mut Ui, icon: Tool, enabled: bool, width: f32, tip: &str) -> Response {
    tool_at(
        ui,
        icon,
        enabled,
        width,
        tip,
        ui.next_auto_id().with("toolbar_button"),
    )
}
pub(crate) fn tool_at(
    ui: &mut Ui,
    icon: Tool,
    enabled: bool,
    width: f32,
    tip: &str,
    id: Id,
) -> Response {
    let r = ui
        .add_enabled_ui(enabled, |ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(width, 30.), Sense::hover());
            let r = ui.interact(rect, id, Sense::click());
            let c = rect.center();
            let painter = ui.painter();
            let color = if r.hovered() {
                crate::ui_style::accent_fill(ui.visuals())
            } else {
                ui.visuals().text_color()
            };
            if r.hovered() || r.is_pointer_button_down_on() {
                painter.rect_filled(rect, 5., ui.visuals().widgets.hovered.weak_bg_fill);
            }
            let stroke = Stroke::new(1.65, color);
            match icon {
                Tool::Action(symbol) => symbol.draw(painter, c, color),
                Tool::Refresh => super::paint_refresh(painter, c, 7., stroke),
                Tool::More => {
                    for x in [-6., 0., 6.] {
                        painter.circle_filled(c + vec2(x, 0.), 1.65, color);
                    }
                }
                Tool::Star(on) => {
                    let points: Vec<_> = (0..10)
                        .map(|i| {
                            let angle = std::f32::consts::PI * (i as f32 / 5. - 0.5);
                            c + egui::Vec2::angled(angle) * if i % 2 == 0 { 9.5 } else { 4.8 }
                        })
                        .collect();
                    if on {
                        for i in 0..10 {
                            painter.add(egui::Shape::convex_polygon(
                                vec![c, points[i], points[(i + 1) % 10]],
                                super::FOLDER_COLOR,
                                Stroke::new(0.7, super::FOLDER_COLOR),
                            ));
                        }
                    }
                    painter.add(egui::Shape::closed_line(
                        points,
                        if on {
                            Stroke::new(1., super::FOLDER_COLOR)
                        } else {
                            stroke
                        },
                    ));
                }
                Tool::Up => {
                    let v = vec2(0., -1.);
                    let end = c + v * 7.;
                    painter.line_segment([c - v * 7., end], stroke);
                    painter.add(egui::Shape::line(
                        vec![
                            c + v * 0.5 + v.rot90() * 6.5,
                            end,
                            c + v * 0.5 - v.rot90() * 6.5,
                        ],
                        stroke,
                    ));
                }
            }
            r
        })
        .inner;
    r.on_hover_text(tip)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}
impl Navigator {
    pub(super) fn toolbar(
        &mut self,
        ui: &mut Ui,
        tree: &ExplorerTree,
        places: &mut Places,
        all: bool,
        out: &mut Vec<Cmd>,
    ) {
        let root = tree.root();
        ui.horizontal(|ui| {
            let gap = if ui.available_width() > 200. { 3. } else { 0. };
            ui.spacing_mut().item_spacing.x = gap;
            let w = ((ui.available_width() - gap * 3.) / 4.).clamp(24., 32.);
            let up = tool(
                ui,
                Tool::Up,
                root.parent().is_some(),
                w,
                tr!("Parent · Alt+↑", "Üst klasör · Alt+↑"),
            );
            manager::root_focus(&up);
            if let Some(dir) = root.parent() {
                manager::target(ui, up.rect, dir, out);
                if up.clicked() {
                    go(out, dir);
                }
            }
            let refresh = tool(
                ui,
                Tool::Refresh,
                true,
                w,
                tr!("Refresh · F5", "Yenile · F5"),
            );
            manager::root_focus(&refresh);
            if refresh.clicked() {
                out.push(Cmd::Refresh);
                self.checked = None;
            }
            let star = tool(
                ui,
                Tool::Star(places.favorites.iter().any(|p| p == root)),
                true,
                w,
                tr!(
                    "Favorites · Drop a folder here",
                    "Favoriler · Klasörü buraya bırakın"
                ),
            );
            if star.dnd_hover_payload::<PathBuf>().is_some() {
                ui.painter().rect_stroke(
                    star.rect,
                    5.,
                    Stroke::new(1.5, crate::ui_style::accent_fill(ui.visuals())),
                    egui::StrokeKind::Inside,
                );
            }
            if let Some(p) = star.dnd_release_payload::<PathBuf>()
                && tree
                    .rows()
                    .iter()
                    .any(|r| r.path == *p && matches!(r.kind, super::RowKind::Folder { .. }))
                && !places.favorites.contains(&p)
            {
                out.push(Cmd::Manage(Op::Favorite((*p).clone())));
            }
            menu::popup_menu(&star)
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| {
                    self.favorites(ui, Some(tree), places, out);
                });
            ui.add_space((ui.available_width() - w - gap).max(0.));
            let more = tool(
                ui,
                Tool::More,
                true,
                w,
                tr!("More actions", "Diğer işlemler"),
            );
            menu::popup_menu(&more).show(|ui| self.more(ui, root, places, all, out));
        });
        if self.pending.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(tr!("Opening…", "Açılıyor…"));
                if ui.small_button(tr!("Cancel", "İptal")).clicked() {
                    self.cancel();
                }
            });
        }
    }
    fn more(
        &mut self,
        ui: &mut Ui,
        root: &Path,
        places: &mut Places,
        all: bool,
        out: &mut Vec<Cmd>,
    ) {
        for (icon, label, cmd) in [
            (
                Symbol::Open,
                tr!("Open folder…", "Klasör aç…"),
                Cmd::OpenFolderDialog,
            ),
            (
                Symbol::NewFile,
                tr!("New file", "Yeni dosya"),
                Cmd::Manage(Op::Create(root.to_owned(), false)),
            ),
            (
                Symbol::NewFolder,
                tr!("New folder", "Yeni klasör"),
                Cmd::Manage(Op::Create(root.to_owned(), true)),
            ),
            (
                Symbol::Terminal,
                tr!("Open terminal here", "Burada terminal aç"),
                Cmd::Manage(Op::Terminal(root.to_owned())),
            ),
        ] {
            if icon.row(ui, label) {
                out.push(cmd);
            }
        }
        if Symbol::Folder.row(ui, tr!("Open in File Explorer", "Dosya Gezgini’nde aç")) {
            #[cfg(windows)]
            if std::process::Command::new("explorer.exe")
                .arg(root)
                .spawn()
                .is_err()
            {
                out.push(Cmd::RevealInFileExplorer(root.to_owned()));
            }
        }
        path_copy(ui, root);
        menu::separator(ui);
        if Symbol::Expand.row(ui, tr!("Expand all", "Tümünü genişlet")) {
            out.push(Cmd::ExpandBranch(root.to_owned()));
        }
        if Symbol::Collapse.row(ui, tr!("Collapse all", "Tümünü daralt")) {
            out.push(Cmd::CollapseAll);
        }
        let view = &mut places.view;
        menu::submenu(ui, tr!("Sort by", "Sıralama"), |ui| {
            for (label, order) in [
                ("A → Z", Order::Name),
                ("Z → A", Order::Reverse),
                (tr!("File type", "Dosya türü"), Order::Type),
            ] {
                if menu::plain_row(ui, label, Mark::Radio(view.order == order)) {
                    view.order = order;
                    out.push(Cmd::SaveView);
                }
            }
        });
        menu::submenu(ui, tr!("Folder view", "Klasör görünümü"), |ui| {
            if menu::plain_row(
                ui,
                tr!("Show all files", "Tüm dosyaları göster"),
                Mark::Check(all),
            ) {
                out.push(Cmd::ToggleShowAllFiles);
            }
            for (label, value, invert) in [
                (
                    tr!("Hidden files", "Gizli dosyalar"),
                    &mut view.hidden,
                    false,
                ),
                (
                    tr!("File extensions", "Dosya uzantıları"),
                    &mut view.hide_extensions,
                    true,
                ),
                (
                    tr!("Tree lines", "Bağlantı çizgileri"),
                    &mut view.lines,
                    false,
                ),
                (
                    tr!("Pinned favorites", "Sabit favoriler"),
                    &mut view.hide_pins,
                    true,
                ),
                (
                    tr!("Search subfolders", "Alt klasörlerde ara"),
                    &mut view.shallow,
                    true,
                ),
            ] {
                if menu::plain_row(ui, label, Mark::Check(*value != invert)) {
                    *value = !*value;
                    out.push(Cmd::SaveView);
                }
            }
            let mut ms = delay(places.delay_ms);
            let slider = ui.add(
                egui::Slider::new(&mut ms, 250..=2000)
                    .suffix(" ms")
                    .text(tr!("Hover to expand", "Bekleyince genişlet")),
            );
            if slider.changed() {
                places.delay_ms = ms;
            }
            if slider.drag_stopped() || slider.changed() && !slider.dragged() {
                out.push(Cmd::SaveView);
            }
        });
        if Symbol::Clock.row(
            ui,
            tr!("Clear navigation history", "Gezinme geçmişini temizle"),
        ) {
            self.back.clear();
            self.forward.clear();
            self.positions.clear();
            places.recent.clear();
            out.push(Cmd::SaveView);
        }
        if Symbol::Close.row(ui, tr!("Close folder", "Klasörü kapat")) {
            out.push(Cmd::CloseFolder);
        }
    }
}

#[derive(Clone)]
struct Drag(PathBuf);
fn reorder(list: &mut Vec<PathBuf>, from: &Path, to: &Path) {
    if let (Some(a), Some(b)) = (
        list.iter().position(|p| p == from),
        list.iter().position(|p| p == to),
    ) {
        let item = list.remove(a);
        list.insert(b, item);
    }
}
impl Navigator {
    fn check(&mut self, ui: &Ui, places: &Places) {
        if let Some(rx) = &self.probes {
            while let Ok((path, ok)) = rx.try_recv() {
                self.status.insert(path, ok);
            }
        }
        if self
            .checked
            .is_some_and(|t| t.elapsed() < Duration::from_secs(60))
        {
            return;
        }
        self.checked = Some(Instant::now());
        let (tx, rx) = mpsc::channel();
        self.probes = Some(rx);
        let paths = places.favorites.clone();
        let ctx = ui.ctx().clone();
        std::thread::spawn(move || {
            for path in paths {
                let ok = std::fs::read_dir(&path).is_ok();
                if tx.send((path, ok)).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        });
    }
    fn options(&mut self, ui: &mut Ui, p: &Path, places: &mut Places, out: &mut Vec<Cmd>) {
        let mut item = places.view.item(p).cloned().unwrap_or_else(|| Bookmark {
            path: p.to_owned(),
            ..Default::default()
        });
        if Symbol::Edit.row(ui, tr!("Edit name and group", "Ad ve grubu düzenle")) {
            self.library = Some(super::favorites::Library::local(places, Some(p)));
            egui::Popup::close_all(ui.ctx());
        }
        if Symbol::Favorite.row(
            ui,
            if item.pinned {
                tr!("Unpin", "Sabitlemeyi kaldır")
            } else {
                tr!("Pin", "Sabitle")
            },
        ) {
            item.pinned = !item.pinned;
            places.view.put(item);
            places.view.hide_pins = false;
            out.push(Cmd::SaveView);
            ui.close();
        }
        path_copy(ui, p);
        if Symbol::Delete.row(ui, tr!("Remove favorite", "Favorilerden kaldır")) {
            out.push(Cmd::Manage(Op::Favorite(p.to_owned())));
            ui.close();
        }
    }
    fn favorite_row(&mut self, ui: &mut Ui, p: &Path, places: &mut Places, out: &mut Vec<Cmd>) {
        let off = self.status.get(p) == Some(&false);
        let label = places.view.label(p);
        let row = menu::menu_row(
            ui,
            &label,
            Mark::Action(if off {
                Symbol::Disconnect
            } else {
                Symbol::Folder
            }),
            &Trailing::Nothing,
            true,
        )
        .on_hover_text(if off {
            format!(
                "{} · {}",
                tr!("Unavailable", "Erişilemiyor"),
                display_path(p)
            )
        } else {
            display_path(p)
        });
        menu::context_menu(&row, |ui| self.options(ui, p, places, out));
        if row.clicked() {
            go(out, p);
            ui.close();
        }
    }
    pub(crate) const fn dialog_open(&self) -> bool {
        self.library.is_some()
    }
    pub(crate) fn remote_library(
        &mut self,
        places: &Places,
        id: String,
        name: String,
        selected: Option<&str>,
    ) {
        self.library = Some(super::favorites::Library::remote(
            places, id, name, selected,
        ));
    }
    pub(crate) fn dialog(&mut self, ctx: &egui::Context, places: &mut Places) -> bool {
        let Some(result) = self.library.as_mut().and_then(|library| library.show(ctx)) else {
            return false;
        };
        if let Some(library) = self.library.take()
            && result
        {
            library.commit(places);
            self.checked = None;
            self.filter.clear();
            return true;
        }
        false
    }
    pub(super) fn favorites(
        &mut self,
        ui: &mut Ui,
        tree: Option<&ExplorerTree>,
        places: &mut Places,
        out: &mut Vec<Cmd>,
    ) {
        ui.set_width(254.);
        self.check(ui, places);

        if let Some(tree) = tree {
            let root = tree.root();
            if Symbol::Favorite.row(
                ui,
                if places.favorites.iter().any(|p| p == root) {
                    tr!("Remove current favorite", "Bu klasörü favorilerden kaldır")
                } else {
                    tr!("Add current folder", "Bu klasörü favorilere ekle")
                },
            ) {
                out.push(Cmd::Manage(Op::Favorite(root.to_owned())));
                self.checked = None;
                ui.close();
            }
            let selected = manager::favorite_dir(tree, None);
            if selected != root
                && Symbol::Folder.row(
                    ui,
                    &format!(
                        "{} · {}",
                        if places.favorites.iter().any(|p| p == selected) {
                            tr!("Remove", "Kaldır")
                        } else {
                            tr!("Add", "Ekle")
                        },
                        folder_display_name(selected)
                    ),
                )
            {
                out.push(Cmd::Manage(Op::Favorite(selected.to_owned())));
                ui.close();
            }
        }
        if Symbol::Settings.row(ui, tr!("Manage favorites", "Favorileri yönet")) {
            self.library = Some(super::favorites::Library::local(places, None));
            egui::Popup::close_all(ui.ctx());
        }
        if !places.favorites.is_empty() {
            menu::separator(ui);
            ui.add(
                egui::TextEdit::singleline(&mut self.filter)
                    .hint_text(tr!("Find favorite…", "Favori ara…"))
                    .desired_width(f32::INFINITY),
            );
            let needle = super::fold_name(self.filter.trim());
            let mut groups = Vec::<(String, Vec<PathBuf>)>::new();
            let mut rows = Vec::new();
            for p in &places.favorites {
                let group = places.view.item(p).map_or("", |m| m.group.as_str());
                if !needle.is_empty()
                    && !super::name_matches(
                        &format!("{group} {} {}", places.view.label(p), display_path(p)),
                        &needle,
                    )
                {
                    continue;
                }
                if group.is_empty() || !needle.is_empty() {
                    rows.push(p.clone());
                } else if let Some(g) = groups.iter_mut().find(|g| g.0 == group) {
                    g.1.push(p.clone());
                } else {
                    groups.push((group.to_owned(), vec![p.clone()]));
                }
            }
            egui::ScrollArea::vertical()
                .max_height(270.)
                .show(ui, |ui| {
                    for (name, items) in groups {
                        menu::submenu(ui, &name, |ui| {
                            egui::ScrollArea::vertical()
                                .max_height(300.)
                                .show(ui, |ui| {
                                    for p in items {
                                        self.favorite_row(ui, &p, places, out);
                                    }
                                });
                        });
                    }
                    for p in rows {
                        self.favorite_row(ui, &p, places, out);
                    }
                });
        }
        menu::separator(ui);
        if !places.recent.is_empty() {
            menu::submenu(
                ui,
                tr!("Recent folders", "Son kullanılan klasörler"),
                |ui| {
                    for p in &places.recent {
                        if Symbol::Folder.row(ui, &display_path(p)) {
                            go(out, p);
                            ui.close();
                        }
                    }
                },
            );
        }
    }
    pub(super) fn pins(&mut self, ui: &mut Ui, places: &mut Places, out: &mut Vec<Cmd>) {
        if places.view.hide_pins {
            return;
        }
        let pins: Vec<_> = places
            .favorites
            .iter()
            .filter(|p| places.view.item(p).is_some_and(|m| m.pinned))
            .cloned()
            .collect();
        if pins.is_empty() {
            return;
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.;
            let count = ((ui.available_width() - 34.) / 67.).floor().max(1.) as usize;
            let n = count.min(pins.len());
            let width = ((ui.available_width() - if n < pins.len() { 34. } else { 0. }) / n as f32
                - 3.)
                .min(112.);
            for p in &pins[..n] {
                let r = ui
                    .add_sized(
                        [width, 24.],
                        egui::Button::new(RichText::new(places.view.label(p)).small())
                            .truncate()
                            .sense(Sense::click_and_drag()),
                    )
                    .on_hover_text(display_path(p));
                if r.clicked() {
                    go(out, p);
                }
                r.dnd_set_drag_payload(Drag(p.clone()));
                if let Some(src) = r.dnd_release_payload::<Drag>() {
                    reorder(&mut places.favorites, &src.0, p);
                    out.push(Cmd::SaveView);
                }
                menu::context_menu(&r, |ui| self.options(ui, p, places, out));
            }
            if n < pins.len() {
                let r = tool(
                    ui,
                    Tool::More,
                    true,
                    30.,
                    tr!("Pinned favorites", "Sabit favoriler"),
                );
                menu::popup_menu(&r).show(|ui| {
                    for p in &pins[n..] {
                        self.favorite_row(ui, p, places, out);
                    }
                });
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_harness::{Harness, find_text};
    type Test = Result<(), Box<dyn std::error::Error>>;
    #[test]
    fn local_sibling_opens_directly_and_restores_history() -> Test {
        let tmp = tempfile::tempdir()?;
        let parent = tmp.path().join("siteler");
        let a = parent.join("sekeris.org.tr");
        let b = parent.join("ornek.com");
        std::fs::create_dir_all(&a)?;
        std::fs::create_dir_all(&b)?;
        let mut app = crate::RustdownApp::default();
        let mut h = Harness::with_sidebars();
        app.open_folder(&a);
        app.explorer.pinned = true;
        h.settle(&mut app);
        let n = a.ancestors().count() - 2;
        let arrow = h
            .ctx
            .read_response(Id::new(("local_path", &a)).with(n))
            .ok_or("no parent arrow")?;
        h.click(&mut app, arrow.rect.center());
        let mut found = None;
        for _ in 0..60 {
            let out = h.settle(&mut app);
            found = find_text(&out, "ornek.com");
            if found.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(app.explorer.tree.as_ref().ok_or("tree")?.root(), a);
        found.ok_or("missing sibling")?;
        let out = h.settle(&mut app);
        h.click(
            &mut app,
            find_text(&out, "ornek.com").ok_or("closed popup")?.center(),
        );
        for (step, expected) in [&b, &a, &b].into_iter().enumerate() {
            for _ in 0..80 {
                h.settle(&mut app);
                if app.explorer.nav.pending.is_none() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            assert_eq!(
                app.explorer.tree.as_ref().ok_or("no tree")?.root(),
                expected
            );
            if step < 2 {
                app.explorer.nav.history(&h.ctx, step == 0);
            }
        }
        Ok(())
    }
    #[test]
    fn favorites_and_legacy_settings() -> Test {
        let mut places: Places = toml::from_str("favorites = ['D:\\Web', 'D:\\SQL']")?;
        let path = places.favorites[0].clone();
        places.view.put(Bookmark {
            path: path.clone(),
            label: "  Örnek  ".into(),
            group: " Siteler ".into(),
            pinned: true,
        });
        reorder(&mut places.favorites, &path, Path::new(r"D:\SQL"));
        assert_eq!(places.favorites[1], path);
        let mut loaded: Places = toml::from_str(&toml::to_string(&places)?)?;
        assert_eq!(loaded.view.label(&path), "Örnek");
        assert_eq!(loaded, places);
        toggle(&mut loaded, path);
        assert!(loaded.view.details.is_empty());
        assert_eq!(loaded.favorites.len(), 1);
        Ok(())
    }
    #[test]
    fn path_completion_filter_and_sort() -> Test {
        let dir = tempfile::tempdir()?;
        let base = dir.path();
        for name in ["app10", "app2", ".gizli"] {
            std::fs::create_dir(base.join(name))?;
        }
        let list = crate::explorer_fs::list_with(base, false, Order::Reverse)?;
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].name, "app10");
        assert_eq!(
            crate::explorer_fs::list_with(base, true, Order::Name)?.len(),
            3
        );
        assert_eq!(complete("APP", base), Some((base.to_owned(), "app".into())));
        let t = "ŞİRKET-Iğdır.txt";
        assert_eq!(
            &t[super::super::match_range(t, "ığdır").ok_or("range")?],
            "Iğdır"
        );
        Ok(())
    }
}
