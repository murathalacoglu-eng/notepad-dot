use super::{ExplorerCommand as Cmd, ExplorerTree, Row, RowKind};
use crate::remote::{
    RemoteItem,
    desktop::{Kind, Places, Request as Op, Task},
    drag,
};
use eframe::egui::{self, Context, DragAndDrop, Id, Key, Rect, Response, Ui};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};
#[derive(Clone, Default)]
struct Selection {
    links: Vec<crate::remote::links::Link>,
    root: PathBuf,
    favorites: Vec<PathBuf>,
    click_preview: bool,
    paths: HashSet<PathBuf>,
    anchor: Option<PathBuf>,
    focus: Option<PathBuf>,
    cut: HashSet<PathBuf>,
    seq: u32,
    size: Option<std::sync::Arc<std::sync::OnceLock<(u64, usize)>>>,
}
fn key() -> Id {
    Id::new("desktop_selection")
}
fn id(p: &Path) -> Id {
    Id::new(("explorer_row", true, p))
}
fn with<T>(ctx: &Context, f: impl FnOnce(&mut Selection) -> T) -> T {
    ctx.data_mut(|d| f(d.get_temp_mut_or_default::<Selection>(key())))
}
fn roots(paths: &HashSet<PathBuf>) -> Vec<PathBuf> {
    let mut list: Vec<_> = paths
        .iter()
        .filter(|p| !p.ancestors().skip(1).any(|a| paths.contains(a)))
        .cloned()
        .collect();
    list.sort();
    list
}
pub(crate) fn paths(ctx: &Context, path: &Path) -> Vec<PathBuf> {
    with(ctx, |s| {
        if s.paths.contains(path) {
            roots(&s.paths)
        } else {
            vec![path.to_owned()]
        }
    })
}
pub(super) fn selected(ctx: &Context, path: &Path, otherwise: bool) -> bool {
    let focus = ctx.memory(egui::Memory::focused);
    with(ctx, |s| {
        if s.paths.is_empty()
            || s.paths.len() == 1 && s.focus.as_ref().is_none_or(|p| focus != Some(id(p)))
        {
            otherwise
        } else {
            s.paths.contains(path)
        }
    })
}
fn feedback(ctx: &Context, text: String) {
    ctx.data_mut(|d| d.insert_temp(Id::new("file_copy_notice"), text));
}
pub(crate) fn take_notice(ctx: &Context) -> Option<String> {
    ctx.data_mut(|d| d.remove_temp(Id::new("file_copy_notice")))
}
pub(crate) fn copy(ctx: &Context, list: &[PathBuf], cut: bool) {
    #[cfg(windows)]
    if let Err(error) = crate::win_ffi::set_clipboard_paths(list, cut) {
        feedback(
            ctx,
            format!("{} · {error}", tr!("Copy failed", "Kopyalanamadı")),
        );
        return;
    }
    #[cfg(windows)]
    {
        let seq = crate::win_ffi::clipboard_sequence();
        with(ctx, |s| {
            s.seq = seq;
            s.cut.clear();
            if cut {
                s.cut.extend(list.iter().cloned());
            }
        });
    }
    #[cfg(not(windows))]
    {
        ctx.copy_text(
            list.iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join("\n"),
        );
    }
    let label = if cut {
        tr!("Cut", "Kes")
    } else {
        tr!("Copied", "Kopyalandı")
    };
    feedback(ctx, format!("{label} · {}", list.len()));
}
pub(crate) fn clear_cut(ctx: &Context) {
    #[cfg(windows)]
    if let Some(list) = with(ctx, |s| {
        (!s.cut.is_empty() && s.seq == crate::win_ffi::clipboard_sequence()).then(|| roots(&s.cut))
    }) {
        copy(ctx, &list, false);
    }
    with(ctx, |s| s.cut.clear());
}
fn paste(dir: &Path) -> Option<Op> {
    #[cfg(windows)]
    if let Some((paths, cut)) = crate::win_ffi::clipboard_paths() {
        return Some(Op::Transfer(Task {
            paths,
            dir: dir.to_owned(),
            kind: if cut { Kind::Move } else { Kind::Copy },
        }));
    }
    let _ = dir;
    None
}
pub(super) fn click_preview(ctx: &Context) -> bool {
    with(ctx, |s| s.click_preview)
}
pub(super) fn setup(ui: &mut Ui, tree: &ExplorerTree, places: &Places, click_preview: bool) {
    let root = tree.root();
    let count = with(ui.ctx(), |s| {
        s.click_preview = click_preview;
        if s.favorites != places.favorites {
            s.favorites.clone_from(&places.favorites);
        }
        if s.links != places.links {
            s.links.clone_from(&places.links);
        }
        if s.root != root {
            root.clone_into(&mut s.root);
            s.paths.clear();
            s.size = None;
            s.anchor = None;
            s.focus = None;
        }
        #[cfg(windows)]
        if s.seq != crate::win_ffi::clipboard_sequence() {
            s.cut.clear();
        }
        s.paths.len()
    });
    if count > 1 {
        ui.horizontal(|ui| {
            let (total, pending) = with(ui.ctx(), |s| {
                let pending = if s.size.is_none() {
                    Some(roots(&s.paths))
                } else {
                    None
                };
                let total = s.size.get_or_insert_with(std::sync::Arc::default);
                (total.clone(), pending)
            });
            if let Some(files) = pending {
                let repaint = ui.ctx().clone();
                let result = total.clone();
                std::thread::spawn(move || {
                    let mut bytes = 0u64;
                    let mut count = 0;
                    for path in files {
                        if std::sync::Arc::strong_count(&result) == 1 {
                            return;
                        }
                        if let Ok(meta) = std::fs::symlink_metadata(path)
                            && meta.is_file()
                        {
                            bytes = bytes.saturating_add(meta.len());
                            count += 1;
                        }
                    }
                    let _ = result.set((bytes, count));
                    repaint.request_repaint();
                });
            }
            let size = total.get().map_or_else(String::new, |(bytes, n)| {
                if *n > 0 {
                    format!(" · {:.1} KiB", *bytes as f64 / 1024.)
                } else {
                    String::new()
                }
            });
            ui.add(
                egui::Label::new(format!("{count} {}{size}", tr!("selected", "seçili"))).truncate(),
            )
            .on_hover_text(tr!(
                "Selected files, excluding folder contents",
                "Seçili dosyalar, klasör içerikleri hariç"
            ));
        });
    }
}
pub(crate) fn retain_visible(ctx: &Context, rows: &[Row]) {
    with(ctx, |s| {
        if s.paths.is_empty() {
            return;
        }
        let before = s.paths.len();
        let mut visible = HashSet::with_capacity(before.min(rows.len()));
        for row in rows.iter().filter(|r| r.is_entry()) {
            if let Some(path) = s.paths.take(&row.path) {
                visible.insert(path);
                if s.paths.is_empty() {
                    break;
                }
            }
        }
        s.paths = visible;
        if s.paths.len() != before {
            s.size = None;
            s.anchor = s.anchor.take().filter(|p| s.paths.contains(p));
            s.focus = s.focus.take().filter(|p| s.paths.contains(p));
        }
    });
}

fn select(s: &mut Selection, rows: &[Row], path: &Path, ctrl: bool, shift: bool) {
    s.size = None;
    if !ctrl {
        s.paths.clear();
    }
    if shift
        && let Some(anchor) = s.anchor.as_ref()
        && let Some(a) = rows.iter().position(|r| &r.path == anchor)
        && let Some(b) = rows.iter().position(|r| r.path == path)
    {
        s.paths.extend(
            rows[a.min(b)..=a.max(b)]
                .iter()
                .filter(|r| r.is_entry())
                .map(|r| r.path.clone()),
        );
    } else {
        if ctrl && s.paths.remove(path) {
            s.focus = rows
                .iter()
                .find(|r| r.is_entry() && s.paths.contains(&r.path))
                .map(|r| r.path.clone());
            s.anchor.clone_from(&s.focus);
            return;
        }
        s.paths.insert(path.to_owned());
        s.anchor = Some(path.to_owned());
    }
    s.focus = Some(path.to_owned());
}
pub(super) fn interact(response: &Response, row: &Row, rows: &[Row]) -> bool {
    let ctx = &response.ctx;
    let m = ctx.input(|i| i.modifiers);
    let clicked = response.clicked();
    let secondary = response.secondary_clicked() || response.drag_started();
    let multi = clicked && (m.ctrl || m.shift);
    let (selected, focus) = with(ctx, |s| {
        if clicked {
            select(s, rows, &row.path, m.ctrl, m.shift);
        }
        if secondary {
            if !s.paths.contains(&row.path) {
                select(s, rows, &row.path, false, false);
            }
            s.focus = Some(row.path.clone());
        }
        (
            s.cut.contains(&row.path),
            if multi {
                s.focus.as_deref().map(id)
            } else {
                None
            },
        )
    });
    if (clicked || secondary) && !multi && response.id != id(&row.path) {
        // The second line of a search result belongs to the same selectable file.
        ctx.memory_mut(|m| m.request_focus(id(&row.path)));
    }
    if multi && focus != Some(response.id) {
        response.surrender_focus();
        if let Some(next) = focus {
            ctx.memory_mut(|m| m.request_focus(next));
        }
    }
    if selected {
        ctx.layer_painter(response.layer_id).rect_filled(
            response.rect,
            3.,
            ctx.style().visuals.panel_fill.gamma_multiply(0.53),
        );
    }
    multi
}
pub(crate) fn favorite_dir<'a>(tree: &'a ExplorerTree, focus: Option<&Path>) -> &'a Path {
    let current = focus.or_else(|| tree.selected());
    tree.rows()
        .iter()
        .find(|r| r.is_entry() && Some(r.path.as_path()) == current)
        .map_or_else(|| tree.root(), directory)
}
fn directory(row: &Row) -> &Path {
    if matches!(row.kind, RowKind::Folder { .. }) {
        &row.path
    } else {
        row.path.parent().unwrap_or(&row.path)
    }
}
pub(super) fn root_focus(response: &Response) {
    if response.clicked() || response.secondary_clicked() {
        response.request_focus();
        response
            .ctx
            .data_mut(|d| d.insert_temp(Id::new("local_root_focus"), response.id));
    }
}
fn root_focused(ctx: &Context) -> bool {
    let root = ctx.data(|d| d.get_temp::<Id>(Id::new("local_root_focus")));
    root.is_some_and(|id| ctx.memory(|m| m.has_focus(id)))
}
pub(crate) fn focused(ctx: &Context) -> bool {
    root_focused(ctx)
        || with(ctx, |s| s.focus.as_deref().map(id))
            .is_some_and(|row| ctx.memory(|m| m.has_focus(row)))
}
pub(super) fn tree_navigation(
    ui: &Ui,
    tree: &mut ExplorerTree,
    show_all: bool,
    out: &mut Vec<Cmd>,
) {
    use super::tree_keys::{self, Step};
    let ctx = ui.ctx();
    let scope = Id::new("local_child_focus");
    let Some(step) = tree_keys::take(ui, scope, || with(ctx, |s| s.focus.as_deref().map(id)))
    else {
        return;
    };
    let Some(path) = with(ctx, |s| s.focus.clone()) else {
        return;
    };
    let Some(index) = tree
        .rows()
        .iter()
        .position(|r| r.is_entry() && r.path == path)
    else {
        return;
    };
    let row = &tree.rows()[index];
    let target = if step == Step::Previous {
        tree.rows()[..index].iter().rev().find(|r| r.is_entry())
    } else if step == Step::Next {
        tree.rows()[index + 1..].iter().find(|r| r.is_entry())
    } else if step == Step::Parent {
        if row.depth == 0 {
            if let Some(parent) = tree.root().parent() {
                out.push(Cmd::Manage(Op::Navigate(parent.to_owned())));
            }
            return;
        }
        tree.rows()[..index]
            .iter()
            .rev()
            .find(|r| r.depth < row.depth)
    } else {
        let RowKind::Folder { expanded } = row.kind else {
            return;
        };
        if !expanded {
            if step == Step::Loaded {
                return;
            }
            tree.expand(&path);
            tree.prepare_rows(show_all);
        }
        let child = tree.rows().get(index + 1);
        if child.is_some_and(|r| matches!(r.kind, RowKind::Loading) && r.path == path) {
            tree_keys::wait(ui, scope, id(&path));
            return;
        }
        child.filter(|r| r.is_entry() && r.path.parent() == Some(&path))
    };
    if let Some(target) = target {
        focus_row(ctx, tree.rows(), &target.path);
        tree.scroll_row(target.path.clone());
    }
}

fn focus_row(ctx: &Context, rows: &[Row], path: &Path) {
    with(ctx, |s| select(s, rows, path, false, false));
    ctx.memory_mut(|m| m.request_focus(id(path)));
}

pub(super) fn typeahead(ui: &Ui, scope: Id, rows: &[Row]) -> Option<usize> {
    use super::typeahead::{self, Start};
    let ctx = ui.ctx();
    let index = typeahead::pick(
        ui,
        scope,
        rows.len(),
        |focus| {
            if root_focused(ctx) || focus == Id::new("desktop_empty") {
                return Some(Start::Top);
            }
            let path = with(ctx, |s| s.focus.clone())?;
            if focus != id(&path) {
                return None;
            }
            rows.iter()
                .position(|r| r.is_entry() && r.path == path)
                .map(Start::Row)
        },
        |i| rows[i].is_entry().then_some(rows[i].name.as_str()),
    )?;
    focus_row(ctx, rows, &rows[index].path);
    Some(index)
}

pub(crate) fn keys(
    ctx: &Context,
    tree: &ExplorerTree,
    search: &crate::folder_search::Search,
) -> Option<Cmd> {
    let root = root_focused(ctx);
    let path = if root {
        tree.root().to_owned()
    } else {
        with(ctx, |s| s.focus.clone())?
    };
    if !root
        && !ctx.memory(|m| {
            m.has_focus(id(&path)) || m.had_focus_last_frame(id(&path)) && m.focused().is_none()
        })
        || egui::Popup::is_any_open(ctx)
    {
        return None;
    }
    let m = ctx.input(|i| i.modifiers);
    let mut key = None;
    ctx.input_mut(|i| {
        i.events.retain(|e| {
            let k = match e {
                egui::Event::Copy => Key::C,
                egui::Event::Paste(_) => Key::V,
                egui::Event::Cut => Key::X,
                egui::Event::Key {
                    key, pressed: true, ..
                } if (m.ctrl
                    && matches!(
                        key,
                        Key::X | Key::C | Key::V | Key::A | Key::D | Key::Y | Key::Z
                    ))
                    || (m.ctrl && m.shift && *key == Key::N)
                    || matches!(
                        key,
                        Key::Escape | Key::Enter | Key::Delete
                    )
                    // Plain arrows in the tree are handled together in tree_navigation.
                    || (matches!(key, Key::ArrowUp | Key::ArrowDown)
                        && (root || !m.is_none() || search.visible_rows().is_some()))
                    || (m.alt && matches!(key, Key::ArrowLeft | Key::ArrowRight)) =>
                {
                    *key
                }
                _ => return true,
            };
            key = Some(k);
            false
        });
    });
    #[cfg(windows)]
    {
        // File-only clipboard content need not generate a text Paste event.
        let down = crate::win_ffi::ctrl_v_down() && ctx.input(|i| i.focused);
        let was_down = ctx.data_mut(|d| {
            std::mem::replace(
                d.get_temp_mut_or_default::<bool>(Id::new("files_ctrl_v")),
                down,
            )
        });
        if down && !was_down && key.is_none() {
            key = Some(Key::V);
        }
    }
    let k = key?;
    if matches!(
        k,
        Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight
    ) {
        // Consuming the key doesn't cancel egui's end-of-frame focus jump.
        // Otherwise the next arrow goes to a different row than the selection.
        ctx.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
    }
    if root {
        return Some(if k == Key::V {
            paste(tree.root()).map_or(Cmd::Handled, Cmd::Manage)
        } else {
            Cmd::Handled
        });
    }
    let rows = search.visible_rows().unwrap_or_else(|| tree.rows());
    let i = rows.iter().position(|r| r.path == path && r.is_entry())?;
    let dir = directory(&rows[i]).to_owned();
    let files = || paths(ctx, &path);
    let op = match k {
        Key::A => {
            with(ctx, |s| {
                s.size = None;
                s.paths = rows
                    .iter()
                    .filter(|r| r.is_entry())
                    .map(|r| r.path.clone())
                    .collect();
            });
            None
        }
        Key::C | Key::X => return Some(Cmd::CopyFiles(files(), k == Key::X)),
        Key::V => paste(&dir),
        Key::Escape => {
            clear_cut(ctx);
            retain_visible(ctx, &[]);
            ctx.memory_mut(|m| m.surrender_focus(id(&path)));
            DragAndDrop::clear_payload(ctx);
            None
        }
        Key::D => path.parent().map(|d| {
            Op::Transfer(Task {
                paths: files(),
                dir: d.to_owned(),
                kind: Kind::Copy,
            })
        }),
        Key::N => Some(Op::Create(dir, true)),
        Key::Z | Key::Y => Some(Op::Undo(k == Key::Y || m.shift)),
        Key::Delete => {
            let files = files();
            if let [single] = files.as_slice()
                && !m.shift
            {
                return Some(Cmd::FileAction(
                    single.clone(),
                    crate::explorer::FileAction::Delete,
                ));
            }
            Some(Op::Remove(files, m.shift))
        }
        Key::Enter if m.alt => Some(Op::Properties(path)),
        Key::Enter if path == dir => Some(Op::Navigate(path)),
        Key::Enter => return Some(Cmd::OpenFile(path)),
        Key::ArrowLeft | Key::ArrowRight => Some(Op::History(k == Key::ArrowLeft)),
        Key::ArrowUp if m.alt => tree.root().parent().map(|p| Op::Navigate(p.to_owned())),
        Key::ArrowUp | Key::ArrowDown => {
            let next = if k == Key::ArrowUp {
                rows[..i].iter().rev().find(|r| r.is_entry())
            } else {
                rows[i + 1..].iter().find(|r| r.is_entry())
            };
            if let Some(row) = next {
                with(ctx, |s| select(s, rows, &row.path, m.ctrl, m.shift));
                ctx.memory_mut(|m| m.request_focus(id(&row.path)));
                return Some(Cmd::ScrollTo(row.path.clone()));
            }
            None
        }
        _ => None,
    };
    Some(op.map_or(Cmd::Handled, Cmd::Manage))
}
pub(super) fn creation_dir(ctx: &Context, tree: &ExplorerTree) -> PathBuf {
    let Some(path) = with(ctx, |s| s.focus.clone().filter(|p| s.paths.contains(p))) else {
        return tree.root().to_owned();
    };
    tree.rows()
        .iter()
        .find(|r| r.path == path)
        .and_then(|r| {
            if matches!(r.kind, RowKind::Folder { .. }) {
                Some(r.path.clone())
            } else {
                r.path.parent().map(Path::to_owned)
            }
        })
        .unwrap_or_else(|| tree.root().to_owned())
}
pub(super) fn create_menu(ui: &mut Ui, dir: &Path, out: &mut Vec<Cmd>) {
    use crate::menu::Symbol;
    for (icon, label, folder) in [
        (Symbol::NewFile, tr!("New file", "Yeni dosya"), false),
        (Symbol::NewFolder, tr!("New folder", "Yeni klasör"), true),
    ] {
        if icon.row(ui, label) {
            out.push(Cmd::Manage(Op::Create(dir.to_owned(), folder)));
        }
    }
    #[cfg(windows)]
    if Symbol::Table.row(ui, tr!("New table", "Yeni tablo")) {
        out.push(Cmd::Manage(Op::NewTable(dir.to_owned(), None)));
    }
}
pub(super) fn menu(ui: &mut Ui, p: &Path, dir: &Path, is_folder: bool, out: &mut Vec<Cmd>) {
    use crate::menu::{Symbol, separator};
    let list = paths(ui.ctx(), p);
    if list.len() <= 1
        && let Some((target, send, remove)) =
            with(ui.ctx(), |s| s.links.iter().find_map(|l| l.menu_for(p)))
    {
        ui.add(egui::Label::new(egui::RichText::new(&target).small()).truncate())
            .on_hover_text(&target);
        if Symbol::Upload.row(ui, crate::remote::links::menu::send_label()) {
            out.push(Cmd::Link(send));
        }
        if is_folder
            && let Some(remove) = remove
            && Symbol::Disconnect.row(ui, crate::remote::links::menu::remove_label())
        {
            out.push(Cmd::Link(remove));
        }
        separator(ui);
    }
    for (label, cut) in [(tr!("Cut", "Kes"), true), (tr!("Copy", "Kopyala"), false)] {
        let (icon, key) = if cut {
            (Symbol::Cut, "Ctrl+X")
        } else {
            (Symbol::Copy, "Ctrl+C")
        };
        if icon.key(ui, label, key, true) {
            copy(ui.ctx(), &list, cut);
        }
    }
    if Symbol::Paste.key(ui, tr!("Paste", "Yapıştır"), "Ctrl+V", true)
        && let Some(op) = paste(dir)
    {
        out.push(Cmd::Manage(op));
    }
    if Symbol::Duplicate.row(ui, tr!("Duplicate", "Çoğalt"))
        && let Some(parent) = p.parent()
    {
        out.push(Cmd::Manage(Op::Transfer(Task {
            paths: list.clone(),
            dir: parent.to_owned(),
            kind: Kind::Copy,
        })));
    }
    if list.len() > 1
        && Symbol::Delete.row(
            ui,
            &format!(
                "{} ({})",
                tr!("Delete selected", "Seçilenleri sil"),
                list.len()
            ),
        )
    {
        out.push(Cmd::Manage(Op::Remove(list, false)));
    }
    if is_folder
        && Symbol::Favorite.row(
            ui,
            if with(ui.ctx(), |s| s.favorites.iter().any(|p| p == dir)) {
                tr!("Remove favorite", "Favorilerden kaldır")
            } else {
                tr!("Add favorite", "Favorilere ekle")
            },
        )
    {
        out.push(Cmd::Manage(Op::Favorite(dir.to_owned())));
    }
    separator(ui);
    crate::menu::submenu(ui, tr!("More", "Diğer"), |ui| {
        if Symbol::Copy.row(ui, tr!("Copy name", "Adı kopyala")) {
            ui.ctx().copy_text(
                p.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
            );
        }
        if Symbol::Path.row(ui, tr!("Copy relative path", "Göreli yolu kopyala")) {
            let root = with(ui.ctx(), |s| s.root.clone());
            ui.ctx()
                .copy_text(p.strip_prefix(root).unwrap_or(p).display().to_string());
        }
        separator(ui);
        if Symbol::Terminal.row(ui, tr!("Open terminal here", "Burada terminal aç")) {
            out.push(Cmd::Manage(Op::Terminal(dir.to_owned())));
        }
        if Symbol::Info.row(ui, tr!("Properties", "Özellikler")) {
            out.push(Cmd::Manage(Op::Properties(p.to_owned())));
        }
    });
}
pub(super) fn target(ui: &Ui, rect: Rect, dir: &Path, out: &mut Vec<Cmd>) {
    let ctx = ui.ctx();
    let rect = rect.intersect(ui.clip_rect());
    if let Some(pos) = ctx.data(|d| d.get_temp::<egui::Pos2>(Id::new("external_pointer")))
        && rect.contains(pos)
    {
        let n = ctx.input(|i| i.raw.hovered_files.len());
        if n > 0 {
            ctx.data_mut(|d| d.insert_temp(Id::new("external_drop"), (rect, dir.to_owned())));
            drag::hint(ui, rect, Kind::Copy, &dir.display().to_string(), n);
        }
    }
    if !ctx.pointer_interact_pos().is_some_and(|p| rect.contains(p)) {
        return;
    }
    let release = ctx.input(|i| i.pointer.primary_released() || i.pointer.secondary_released());
    if let Some(payload) = DragAndDrop::payload::<crate::remote::work::VncDrag>(ctx)
        && payload.right
    {
        drag::hint(
            ui,
            rect,
            Kind::Copy,
            &dir.display().to_string(),
            payload.count,
        );
        if release {
            ctx.data_mut(|d| d.insert_temp(payload.id.with("vnc-local-target"), dir.to_owned()));
            DragAndDrop::clear_payload(ctx);
            ctx.request_repaint();
        }
        return;
    }
    if let Some(path) = DragAndDrop::payload::<PathBuf>(ctx) {
        let paths = paths(ctx, &path);
        let kind = ctx.input(|i| {
            super::super::remote::desktop::drag_kind(
                &path,
                dir,
                i.modifiers,
                i.pointer.secondary_down() || i.pointer.secondary_released(),
            )
        });
        let kind = if paths.iter().any(|path| dir.starts_with(path)) {
            Kind::Invalid
        } else {
            kind
        };
        drag::hint(ui, rect, kind, &dir.display().to_string(), paths.len());
        if release {
            DragAndDrop::clear_payload(ctx);
            if kind != Kind::Invalid {
                out.push(Cmd::Manage(Op::Transfer(Task {
                    paths,
                    dir: dir.to_owned(),
                    kind,
                })));
            }
        }
    } else if let Some(item) = DragAndDrop::payload::<RemoteItem>(ctx) {
        let moving =
            item.count() == 1 && !item.dir && ui.input(|i| i.modifiers.shift && !i.modifiers.ctrl);
        drag::hint(
            ui,
            rect,
            if moving { Kind::Move } else { Kind::Download },
            &dir.display().to_string(),
            item.count(),
        );
        if release {
            DragAndDrop::clear_payload(ctx);
            out.push(if moving {
                Cmd::Take(item, dir.to_owned())
            } else {
                Cmd::Download(item, dir.to_owned())
            });
        }
    }
}
pub(crate) fn external_position(ctx: &Context, pos: Option<egui::Pos2>) {
    let hover = ctx.input(|i| !i.raw.hovered_files.is_empty());
    let pos = pos.or_else(|| ctx.pointer_hover_pos());
    ctx.data_mut(|d| {
        d.remove::<(Rect, PathBuf)>(Id::new("external_drop"));
        d.remove::<egui::Pos2>(Id::new("external_pointer"));
        if hover && let Some(p) = pos {
            d.insert_temp(Id::new("external_pointer"), p);
        }
    });
}
pub(crate) fn external_drop(ctx: &Context, pos: Option<egui::Pos2>) -> Option<Op> {
    let (rect, dir) = ctx.data(|d| d.get_temp::<(Rect, PathBuf)>(Id::new("external_drop")))?;
    if !rect.contains(pos.or_else(|| ctx.pointer_hover_pos())?) {
        return None;
    }
    let paths: Vec<_> = ctx.input(|i| {
        i.raw
            .dropped_files
            .iter()
            .filter_map(|f| f.path.clone())
            .collect()
    });
    (!paths.is_empty()).then_some(Op::Transfer(Task {
        paths,
        dir,
        kind: Kind::Copy,
    }))
}
pub(super) fn marquee(
    ui: &Ui,
    empty: &Response,
    rows: &[Row],
    clip: Rect,
    height: f32,
    offset: f32,
) {
    if empty.clicked() {
        retain_visible(ui.ctx(), &[]);
    }
    if !empty.dragged_by(egui::PointerButton::Primary) {
        return;
    }
    let Some((start, end)) = ui.input(|i| i.pointer.press_origin().zip(i.pointer.interact_pos()))
    else {
        return;
    };
    let rect = Rect::from_two_pos(start, end).intersect(clip);
    let stroke = ui.visuals().selection.stroke;
    ui.painter()
        .rect_filled(rect, 2., stroke.color.gamma_multiply(0.12));
    ui.painter()
        .rect_stroke(rect, 2., stroke, egui::StrokeKind::Inside);
    let from = ((rect.top() - clip.top() + offset) / height).floor() as usize;
    let to = (((rect.bottom() - clip.top() + offset) / height).ceil() as usize).min(rows.len());
    let selected = rows.get(from..to).unwrap_or_default();
    if let Some(first) = selected.iter().find(|r| r.is_entry()) {
        with(ui.ctx(), |s| {
            s.size = None;
            s.paths = selected
                .iter()
                .filter(|r| r.is_entry())
                .map(|r| r.path.clone())
                .collect();
            s.focus = Some(first.path.clone());
            s.anchor.clone_from(&s.focus);
        });
        ui.memory_mut(|m| m.request_focus(id(&first.path)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deselected_or_hidden_items_cannot_be_targeted() {
        let rows = ["a", "b", "c"].map(|name| Row {
            name: name.into(),
            path: PathBuf::from(name),
            depth: 0,
            kind: RowKind::File { markdown: false },
        });
        let ctx = Context::default();
        with(&ctx, |s| {
            select(s, &rows, Path::new("a"), false, false);
            select(s, &rows, Path::new("b"), true, false);
            select(s, &rows, Path::new("b"), true, false);
            assert_eq!(s.focus.as_deref(), Some(Path::new("a")));
            assert_eq!(roots(&s.paths), [PathBuf::from("a")]);
            select(s, &rows, Path::new("c"), false, true);
        });
        retain_visible(&ctx, &rows[1..]);
        assert_eq!(
            paths(&ctx, Path::new("c")),
            [PathBuf::from("b"), PathBuf::from("c")]
        );
        retain_visible(&ctx, &[]);
        with(&ctx, |s| assert!(s.focus.is_none() && s.paths.is_empty()));
    }
}
