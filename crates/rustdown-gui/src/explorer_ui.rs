//! Explorer: panel drawing — header, tree rows, context menus and the
//! small painted icons (painted rather than font glyphs so they look the
//! same with any UI font).

use crate::ui_style::controls::Controls as _;
use std::path::Path;

use eframe::egui::{
    self, Align, Color32, FontId, Layout, Painter, Pos2, Rect, RichText, Sense, Shape, Stroke,
    StrokeKind, Vec2,
    panel::Side,
    text::{LayoutJob, TextFormat, TextWrapping},
    vec2,
};

use crate::{
    explorer::{ExplorerCommand, ExplorerState, FileAction, SidebarEvent, SidebarPage, SidebarTab},
    explorer_fs::{display_path, folder_display_name},
    explorer_tree::{ExplorerTree, Row, RowKind, scroll_offset_to_show},
    menu::{self, Mark},
};

// Shortcuts run before the sidebar is painted. Keep the visible folder IDs
// for egui's next hit test, including the case where the mouse moves with F5.
#[derive(Clone)]
pub(crate) enum RefreshTarget {
    Local(std::path::PathBuf),
    Remote(String, String),
}
type FolderRows = Vec<(egui::Id, RefreshTarget)>;

pub(crate) fn clear_folder_rows(ctx: &egui::Context) {
    ctx.data_mut(|data| {
        data.get_temp_mut_or_default::<FolderRows>(egui::Id::NULL)
            .clear();
    });
}
pub(crate) fn folder_widget(response: &egui::Response, target: RefreshTarget) {
    response.ctx.data_mut(|data| {
        data.get_temp_mut_or_default::<FolderRows>(egui::Id::NULL)
            .push((response.id, target));
    });
}
pub(crate) fn f5_target(ctx: &egui::Context) -> Option<RefreshTarget> {
    if !ctx.input(|i| i.modifiers.is_none() && i.key_pressed(egui::Key::F5))
        || egui::Popup::is_any_open(ctx)
        || ctx.memory(|m| m.top_modal_layer().is_some())
    {
        return None;
    }
    let focused = ctx.memory(egui::Memory::focused);
    let hovered = ctx.interaction_snapshot(|i| i.hovered.clone());
    let target = ctx.data_mut(|data| {
        let rows = data.get_temp_mut_or_default::<FolderRows>(egui::Id::NULL);
        rows.iter()
            .find(|(id, _)| hovered.contains(id))
            .or_else(|| rows.iter().find(|(id, _)| Some(*id) == focused))
            .map(|(_, target)| target.clone())
    })?;
    ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F5))
        .then_some(target)
}

/// Indent per tree level.
const INDENT: f32 = 12.0;
/// Inset of row highlights from the panel edges.
const ROW_INSET: f32 = 6.0;
/// Space before the chevron / icon column.
const ROW_LEAD: f32 = 4.0;
const CHEVRON_WIDTH: f32 = 16.0;
const ICON_WIDTH: f32 = 22.0;
const HEADER_BUTTON: f32 = 24.0;
const CORNER: f32 = 4.0;
/// Folder icon colour: a muted amber that reads on white and dark panels.
const FOLDER_COLOR: Color32 = Color32::from_rgb(0xE0, 0xAA, 0x3E);
/// Label on the vertical tab. The panel header shows the actual root.
pub(crate) const PANEL_TITLE: &str = "Klasörler";

pub(crate) fn panel_frame(style: &egui::Style) -> egui::Frame {
    egui::Frame::side_top_panel(style).inner_margin(egui::Margin::symmetric(0, 4))
}

/// Tree font: the Body text style, the size of the menus and of the
/// document's body text at 100 % zoom.
pub(crate) fn tree_font(ui: &egui::Ui) -> FontId {
    egui::TextStyle::Body.resolve(ui.style())
}

pub(crate) fn row_height(font: &FontId) -> f32 {
    (font.size + 10.0).round()
}

/// Everything inside the side panel.  Clicks become [`ExplorerCommand`]s
/// in `out`, run by the caller after drawing.
pub(crate) fn panel_contents(
    ui: &mut egui::Ui,
    state: &mut ExplorerState,
    places: &mut crate::remote::desktop::Places,
    out: &mut Vec<ExplorerCommand>,
) {
    let font = tree_font(ui);
    let show_all = state.show_all_files;
    let Some(tree) = state.tree.as_mut() else {
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), HEADER_BUTTON),
            Layout::right_to_left(Align::Center),
            |ui| {
                ui.add_space(ROW_INSET);
                pin_button(ui, state.pinned, out);
            },
        );
        let fav = ui.button(tr!("Favorites", "Favoriler"));
        menu::popup_menu(&fav)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| state.nav.favorites(ui, None, places, out));
        no_folder(ui, out);
        return;
    };
    header(ui, tree, show_all, state.pinned, &font, out);
    tree.configure(&places.view);
    state.nav.address(ui, tree.root(), places.view.hidden, out);
    state.nav.toolbar(ui, tree, places, show_all, out);
    manager::setup(ui, tree, places, state.click_preview);
    if tree.root_missing() {
        root_missing(ui, tree, &font, out);
        return;
    }
    state
        .search
        .options(places.view.hidden, places.view.shallow);
    if state.search.panel(ui, tree.root(), out, |ui, out| {
        state.nav.pins(ui, places, out);
    }) {
        return;
    }
    if let Some(err) = tree.watch_error() {
        ui.horizontal(|ui| {
            ui.add_space(ROW_INSET + ROW_LEAD);
            ui.label(
                RichText::new(tr!(
                    "Live refresh is off — use Refresh",
                    "Otomatik yenileme kapalı. Yenile'yi kullanın."
                ))
                .text_style(egui::TextStyle::Small)
                .color(ui.visuals().weak_text_color()),
            )
            .on_hover_text(err.to_owned());
        });
    }
    tree_rows(
        ui,
        tree,
        &places.view,
        show_all,
        &font,
        out,
        #[cfg(windows)]
        &mut state.icons,
    );
}

pub(crate) fn fold_name(s: &str) -> String {
    if s.is_ascii() {
        return s.to_ascii_lowercase();
    }
    folded_chars(s).collect()
}

fn folded_chars(s: &str) -> impl Iterator<Item = char> {
    s.chars()
        .flat_map(|c| if matches!(c, 'İ' | 'ı') { 'i' } else { c }.to_lowercase())
}

/// The query is folded once per search. Most source file names are ASCII.
pub(crate) fn name_matches(name: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    if !name.is_ascii() {
        return fold_name(name).contains(needle);
    }
    let first = needle.as_bytes()[0];
    let bytes = name.as_bytes();
    memchr::memchr2_iter(first, first.to_ascii_uppercase(), bytes).any(|i| {
        bytes[i..]
            .get(..needle.len())
            .is_some_and(|s| s.eq_ignore_ascii_case(needle.as_bytes()))
    })
}

pub(crate) fn folder_filter(
    ui: &mut egui::Ui,
    field: egui::Id,
    text: &mut String,
) -> egui::Response {
    filter_input(
        ui,
        field,
        text,
        tr!("Find file or folder…", "Dosya veya klasör ara…"),
    )
}
fn filter_input(
    ui: &mut egui::Ui,
    field: egui::Id,
    text: &mut String,
    hint: &str,
) -> egui::Response {
    let esc = !text.is_empty()
        && ui.memory(|m| m.has_focus(field) || m.had_focus_last_frame(field))
        && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    let stroke = if ui.memory(|m| m.has_focus(field)) {
        crate::dialog::field_focus(ui.visuals())
    } else {
        ui.visuals().widgets.inactive.bg_stroke
    };
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(4, 2))
        .corner_radius(6.)
        .stroke(stroke)
        .fill(ui.visuals().extreme_bg_color)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.;
                let (rect, _) = ui.allocate_exact_size(vec2(20., 24.), Sense::hover());
                menu::Symbol::Search.draw(
                    ui.painter(),
                    rect.center(),
                    ui.visuals().weak_text_color(),
                );
                let mut r = ui.add(
                    egui::TextEdit::singleline(text)
                        .frame(false)
                        .id(field)
                        .desired_width((ui.available_width() - 27.).max(36.))
                        .hint_text(hint),
                );
                if esc
                    || !text.is_empty()
                        && icon_button(ui, Icon::Close, tr!("Clear", "Temizle")).clicked()
                {
                    text.clear();
                    r.request_focus();
                    r.mark_changed();
                }
                r
            })
            .inner
        })
        .inner
}

pub(crate) fn name_filter(
    ui: &mut egui::Ui,
    field: egui::Id,
    text: &mut String,
    hidden: Option<&mut bool>,
) -> egui::Response {
    // egui releases keyboard focus at the beginning of an Escape frame.
    let escape = !text.is_empty()
        && ui.memory(|m| m.has_focus(field) || m.had_focus_last_frame(field))
        && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.;
        ui.add_space(4.);
        let reserve = if hidden.is_some() { 76. } else { 40. };
        let mut edit = ui.add(
            egui::TextEdit::singleline(text)
                .id(field)
                .hint_text(tr!("Search", "Ara"))
                .desired_width((ui.available_width() - reserve).max(40.)),
        );
        let clear = ui
            .add_enabled_ui(!text.is_empty(), |ui| {
                icon_button(ui, Icon::Close, tr!("Clear", "Temizle")).clicked()
            })
            .inner;
        if let Some(hidden) = hidden {
            ui.check(hidden, ".*")
                .on_hover_text(tr!("Show hidden files", "Gizli dosyaları göster"));
        }
        if clear || escape {
            text.clear();
            edit.request_focus();
            edit.mark_changed();
        }
        edit
    })
    .inner
}

fn follow_folder(response: &egui::Response, folder: &Path, out: &mut Vec<ExplorerCommand>) {
    if response.clicked()
        && response
            .ctx
            .input(|i| !i.modifiers.ctrl && !i.modifiers.shift)
    {
        out.push(ExplorerCommand::Link(
            crate::remote::links::Command::Follow(folder.to_owned()),
        ));
    }
}

pub(crate) fn name_results(
    ui: &mut egui::Ui,
    root: &Path,
    rows: &[Row],
    out: &mut Vec<ExplorerCommand>,
    query: &str,
) {
    let font = tree_font(ui);
    let small = egui::TextStyle::Small.resolve(ui.style());
    let hint_h = small.size + 6.;
    ui.spacing_mut().item_spacing.y = 0.;
    let mut area = egui::ScrollArea::vertical();
    if let Some(index) = manager::typeahead(ui, egui::Id::new(("results", root, query)), rows) {
        let height = row_height(&font) + hint_h;
        let id = ui.make_persistent_id(egui::Id::new("name_results"));
        let y = egui::scroll_area::State::load(ui.ctx(), id).map_or(0., |s| s.offset.y);
        if let Some(offset) = scroll_offset_to_show(index, height, (y, ui.available_height())) {
            area = area.vertical_scroll_offset(offset);
        }
    }
    area.id_salt("name_results")
        .auto_shrink([false, false])
        .show_rows(ui, row_height(&font) + hint_h, rows.len(), |ui, range| {
            for row in rows.get(range).unwrap_or_default() {
                tree_row(
                    ui,
                    row,
                    rows,
                    manager::selected(ui.ctx(), &row.path, false),
                    true,
                    &font,
                    out,
                    None,
                    query,
                );
                let dir = row.path.parent().unwrap_or(root);
                let relative = dir.strip_prefix(root).unwrap_or(dir);
                let label = if relative.as_os_str().is_empty() {
                    folder_display_name(root)
                } else {
                    display_path(relative)
                };
                let (rect, response) = ui.allocate_exact_size(
                    vec2(ui.available_width(), hint_h),
                    Sense::click_and_drag(),
                );
                let multi = manager::interact(&response, row, rows);
                if matches!(row.kind, RowKind::Folder { .. }) {
                    if response.clicked() && !multi {
                        out.push(row.open_result());
                    }
                } else if !multi {
                    tree_file_click(&response, &row.path, out);
                }
                if response.drag_started() {
                    response.dnd_set_drag_payload(row.path.clone());
                }
                if matches!(row.kind, RowKind::Folder { .. }) {
                    follow_folder(&response, &row.path, out);
                    download_target(ui, rect, &row.path, out);
                    menu::context_menu(&response, |ui| {
                        folder_menu(ui, &row.path, Some(false), false, true, out);
                    });
                } else {
                    download_target(ui, rect, dir, out);
                    menu::context_menu(&response, |ui| file_menu(ui, &row.path, out));
                }
                ui.painter()
                    .with_clip_rect(rect.intersect(ui.clip_rect()))
                    .text(
                        rect.left_center()
                            + vec2(ROW_INSET + ROW_LEAD + CHEVRON_WIDTH + ICON_WIDTH, 0.),
                        egui::Align2::LEFT_CENTER,
                        label,
                        small.clone(),
                        ui.visuals().weak_text_color(),
                    );
                response.on_hover_text(display_path(&row.path));
            }
        });
}

fn no_folder(ui: &mut egui::Ui, out: &mut Vec<ExplorerCommand>) {
    if crate::ui_style::fluent::empty_state(
        ui,
        menu::Symbol::Folder,
        tr!("No folder open", "Açık klasör yok"),
        Some(tr!("Open folder…", "Klasör aç…")),
    ) {
        out.push(ExplorerCommand::OpenFolderDialog);
    }
}

pub(crate) fn pin_button(ui: &mut egui::Ui, pinned: bool, out: &mut Vec<ExplorerCommand>) {
    let hint = if pinned {
        tr!("Unpin panel", "Sabitlemeyi kaldır")
    } else {
        tr!("Pin panel", "Paneli sabitle")
    };
    if icon_button(ui, Icon::Pin(pinned), hint).clicked() {
        out.push(ExplorerCommand::TogglePin);
    }
}

/// In a right-to-left toolbar the collapse button is at the far right.
pub(crate) fn tree_controls(ui: &mut egui::Ui, running: bool) -> Option<bool> {
    let close = icon_button(ui, Icon::CollapseAll, tr!("Collapse all", "Tümünü daralt")).clicked();
    let open = if running {
        icon_button(
            ui,
            Icon::Close,
            tr!("Stop expanding", "Genişletmeyi durdur"),
        )
        .clicked()
    } else {
        icon_button(ui, Icon::ExpandAll, tr!("Expand all", "Tümünü genişlet")).clicked()
    };
    if close {
        Some(false)
    } else {
        open.then_some(true)
    }
}
pub(crate) fn branch_controls(ui: &mut egui::Ui) -> Option<bool> {
    let open = menu::Symbol::Expand.row(ui, tr!("Expand entire branch", "Bu dalı genişlet"));
    let close = menu::Symbol::Collapse.row(ui, tr!("Collapse entire branch", "Bu dalı daralt"));
    if close {
        Some(false)
    } else {
        open.then_some(true)
    }
}
fn header(
    ui: &mut egui::Ui,
    tree: &ExplorerTree,
    show_all: bool,
    pinned: bool,
    font: &FontId,
    out: &mut Vec<ExplorerCommand>,
) {
    let root = tree.root();
    let width = ui.available_width();
    ui.allocate_ui_with_layout(
        vec2(width, HEADER_BUTTON + 4.0),
        Layout::right_to_left(Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.add_space(ROW_INSET);
            pin_button(ui, pinned, out);
            if width >= 189.
                && icon_button(ui, Icon::OpenFolder, tr!("Open folder…", "Klasör aç…")).clicked()
            {
                out.push(ExplorerCommand::OpenFolderDialog);
            }
            if width >= 258.
                && let Some(open) = tree_controls(ui, tree.expanding())
            {
                out.push(if !open {
                    ExplorerCommand::CollapseAll
                } else if tree.expanding() {
                    ExplorerCommand::StopExpansion
                } else {
                    ExplorerCommand::ExpandBranch(root.to_owned())
                });
            }
            let dir = manager::creation_dir(ui.ctx(), tree);
            for (icon, tip, folder) in [
                (Icon::NewFolder, tr!("New folder", "Yeni klasör"), true),
                (Icon::NewFile, tr!("New file", "Yeni dosya"), false),
            ] {
                if icon_button(ui, icon, &format!("{tip} · {}", display_path(&dir))).clicked() {
                    out.push(ExplorerCommand::Manage(
                        crate::remote::desktop::Request::Create(dir.clone(), folder),
                    ));
                }
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add_space(ROW_INSET);
                let response = ui
                    .add(
                        egui::Label::new(
                            RichText::new(tr!("Folders", "Klasörler"))
                                .font(font.clone())
                                .strong(),
                        )
                        .truncate()
                        .sense(Sense::click()),
                    )
                    .on_hover_text(display_path(root));
                download_target(ui, response.rect, root, out);
                manager::root_focus(&response);
                folder_widget(&response, RefreshTarget::Local(root.to_path_buf()));
                follow_folder(&response, root, out);
                menu::context_menu(&response, |ui| {
                    folder_menu(ui, root, None, true, show_all, out);
                });
            });
        },
    );
}

fn root_missing(
    ui: &mut egui::Ui,
    tree: &ExplorerTree,
    font: &FontId,
    out: &mut Vec<ExplorerCommand>,
) {
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.label(
                RichText::new(tr_format!([], "“{}” is no longer available. It may have been moved, renamed or deleted.", "“{}” artık kullanılamıyor. Taşınmış, yeniden adlandırılmış veya silinmiş olabilir.",
                    folder_display_name(tree.root())
                ))
                .font(font.clone())
                .color(ui.visuals().weak_text_color()),
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(tr!("Close folder", "Klasörü kapat")).clicked() {
                    out.push(ExplorerCommand::CloseFolder);
                }
                if ui.button(tr!("Try again", "Tekrar dene")).clicked() {
                    out.push(ExplorerCommand::Refresh);
                }
            });
        });
}

use manager::target as download_target;
mod favorites;
pub(crate) mod manager;
pub(crate) mod navigation;
pub(crate) mod tree_keys;
pub(crate) mod typeahead;

pub(crate) fn indent_guides(ui: &egui::Ui, depth: usize, row_h: f32) {
    let at = ui.cursor().left_top();
    for i in 0..depth {
        let x = (i as f32).mul_add(INDENT, at.x + ROW_INSET + ROW_LEAD + CHEVRON_WIDTH / 2.);
        ui.painter().vline(
            x,
            at.y..=at.y + row_h,
            ui.visuals().widgets.noninteractive.bg_stroke,
        );
    }
}
fn tree_rows(
    ui: &mut egui::Ui,
    tree: &mut ExplorerTree,
    view: &navigation::View,
    show_all: bool,
    font: &FontId,
    out: &mut Vec<ExplorerCommand>,
    #[cfg(windows)] icons: &mut crate::shell_icons::Icons,
) {
    #[cfg(windows)]
    icons.prepare(ui.ctx());
    if tree.prepare_rows(show_all) {
        manager::retain_visible(ui.ctx(), tree.rows());
    }
    manager::tree_navigation(ui, tree, show_all, out);
    if let Some(index) = manager::typeahead(ui, egui::Id::new(("local", tree.root())), tree.rows())
    {
        tree.scroll_row(tree.rows()[index].path.clone());
    }
    let row_h = row_height(font);
    let mut area = egui::ScrollArea::vertical()
        .id_salt(("explorer_tree", tree.root()))
        .auto_shrink([false, false]);
    if tree.restore_offset.is_some() && !tree.is_loading() {
        if let Some(y) = tree.restore_offset.take() {
            area = area.vertical_scroll_offset(y);
        }
        let _ = tree.take_scroll_index();
    } else if let Some(offset) = tree
        .take_scroll_index()
        .and_then(|index| scroll_offset_to_show(index, row_h, tree.viewport))
    {
        area = area.vertical_scroll_offset(offset);
    }
    // Rows are laid out back to back so `row index * row_h` is exact.
    ui.spacing_mut().item_spacing.y = 0.0;
    let rows = tree.rows();
    let selected = tree.selected();
    let output = area.show_rows(ui, row_h, rows.len(), |ui, range| {
        crate::remote::drag::scroll(ui);
        for row in rows.get(range).unwrap_or_default() {
            let is_selected = selected == Some(row.path.as_path()) && row.is_entry();
            #[cfg(windows)]
            let icon = if matches!(row.kind, RowKind::File { .. }) {
                icons.get(&row.path)
            } else {
                None
            };
            #[cfg(not(windows))]
            let icon = None;
            let mut display;
            let row = if view.hide_extensions
                && matches!(row.kind, RowKind::File { .. })
                && let Some(stem) = row.path.file_stem()
            {
                display = row.clone();
                display.name = stem.to_string_lossy().into_owned();
                &display
            } else {
                row
            };
            if view.lines {
                indent_guides(ui, row.depth, row_h);
            }
            tree_row(
                ui,
                row,
                rows,
                manager::selected(ui.ctx(), &row.path, is_selected),
                show_all,
                font,
                out,
                icon,
                "",
            );
        }
    });
    let mut blank = output.inner_rect;
    blank.min.y += (rows.len() as f32).mul_add(row_h, -output.state.offset.y);
    if blank.is_positive() {
        download_target(ui, blank, tree.root(), out);
        let empty = ui.interact(
            blank,
            egui::Id::new("desktop_empty"),
            egui::Sense::click_and_drag(),
        );
        menu::context_menu(&empty, |ui| {
            folder_menu(ui, tree.root(), None, true, show_all, out);
        });
        manager::marquee(
            ui,
            &empty,
            rows,
            output.inner_rect,
            row_h,
            output.state.offset.y,
        );
    }
    tree.viewport = (output.state.offset.y, output.inner_rect.height());
}

#[allow(clippy::too_many_arguments)]
fn tree_row(
    ui: &mut egui::Ui,
    row: &Row,
    rows: &[Row],
    selected: bool,
    show_all: bool,
    font: &FontId,
    out: &mut Vec<ExplorerCommand>,
    icon: Option<egui::TextureId>,
    query: &str,
) {
    let id = egui::Id::new(("explorer_row", row.is_entry(), &row.path));
    let (response, elided) = paint_row(ui, row, selected, show_all, font, icon, id, query);
    let multi = row.is_entry() && manager::interact(&response, row, rows);
    if row.is_entry() && response.drag_started() {
        response.dnd_set_drag_payload(row.path.clone());
    }
    if row.is_entry()
        && let Some(op) = file_key(&response)
    {
        out.push(ExplorerCommand::FileAction(row.path.clone(), op));
    }

    match &row.kind {
        RowKind::Folder { expanded } => {
            download_target(ui, response.rect, &row.path, out);
            folder_widget(&response, RefreshTarget::Local(row.path.clone()));
            if !expanded
                && crate::remote::drag::dwell(ui, response.rect, &row.path.to_string_lossy())
            {
                out.push(ExplorerCommand::Expand(row.path.clone()));
            }
            if response.clicked() && !multi {
                out.push(ExplorerCommand::ToggleExpanded(row.path.clone()));
                follow_folder(&response, &row.path, out);
            }
            menu::context_menu(&response, |ui| {
                folder_menu(ui, &row.path, Some(*expanded), false, show_all, out);
            });
        }
        RowKind::File { .. } => {
            if let Some(parent) = row.path.parent() {
                download_target(ui, response.rect, parent, out);
            }
            if !multi {
                tree_file_click(&response, &row.path, out);
            }
            menu::context_menu(&response, |ui| file_menu(ui, &row.path, out));
        }
        _ => {
            download_target(ui, response.rect, &row.path, out);
            menu::context_menu(&response, |ui| {
                if menu::Symbol::Refresh.row(ui, tr!("Refresh", "Yenile")) {
                    out.push(ExplorerCommand::RefreshFolder(row.path.clone()));
                }
            });
        }
    }
    if elided || matches!(row.kind, RowKind::Error(_)) {
        let _ = response.on_hover_text(ExplorerTree::row_tooltip(row));
    }
}

fn tree_file_click(response: &egui::Response, path: &Path, out: &mut Vec<ExplorerCommand>) {
    if response.clicked() {
        file_click(response, path, out, manager::click_preview(&response.ctx));
    }
}

// A double-click also produces a first, ordinary click. Open one player only.
fn file_click(
    response: &egui::Response,
    path: &Path,
    out: &mut Vec<ExplorerCommand>,
    preview: bool,
) {
    if !response.clicked() {
        return;
    }
    // egui counts rapid clicks across different widgets. Only promote the
    // same file, even when the user is skimming adjacent rows quickly.
    let same_file = response.ctx.data_mut(|data| {
        let key = egui::Id::new("last_sidebar_file_click");
        let file = egui::Id::new(path);
        let previous = data.get_temp::<egui::Id>(key);
        data.insert_temp(key, file);
        previous == Some(file)
    });
    if same_file && (response.double_clicked() || response.triple_clicked()) {
        if !preview || !crate::explorer::viewer_file(path) {
            out.push(ExplorerCommand::OpenFile(path.to_owned()));
        }
    } else if preview {
        out.push(ExplorerCommand::PreviewFile(path.to_owned()));
    }
}

fn file_menu(ui: &mut egui::Ui, path: &Path, out: &mut Vec<ExplorerCommand>) {
    if menu::Symbol::Open.row(ui, tr!("Open", "Aç")) {
        out.push(ExplorerCommand::OpenFile(path.to_path_buf()));
    }
    menu::separator(ui);
    manager::menu(ui, path, path.parent().unwrap_or(path), false, out);
    path_items(ui, path, out);
    menu::separator(ui);
    if menu::Symbol::Refresh.row(ui, tr!("Refresh", "Yenile"))
        && let Some(parent) = path.parent()
    {
        out.push(ExplorerCommand::RefreshFolder(parent.to_path_buf()));
    }
    file_actions(ui, path, out);
}

/// Context menu for a folder row (`expanded` is `Some`) or the root header.
fn folder_menu(
    ui: &mut egui::Ui,
    dir: &Path,
    expanded: Option<bool>,
    is_root: bool,
    show_all: bool,
    out: &mut Vec<ExplorerCommand>,
) {
    manager::create_menu(ui, dir, out);
    menu::separator(ui);
    if let Some(expanded) = expanded {
        let label = if expanded {
            tr!("Collapse", "Daralt")
        } else {
            tr!("Expand", "Genişlet")
        };
        if (if expanded {
            menu::Symbol::Collapse
        } else {
            menu::Symbol::Expand
        })
        .row(ui, label)
        {
            out.push(ExplorerCommand::ToggleExpanded(dir.to_path_buf()));
        }
        if let Some(open) = branch_controls(ui) {
            out.push(if open {
                ExplorerCommand::ExpandBranch(dir.to_owned())
            } else {
                ExplorerCommand::CollapseBranch(dir.to_owned())
            });
        }
    }
    if menu::Symbol::Search.row(ui, tr!("Search in folder", "Klasörde ara")) {
        out.push(ExplorerCommand::SearchInFolder(Some(dir.to_path_buf())));
    }
    menu::separator(ui);
    manager::menu(ui, dir, dir, true, out);
    path_items(ui, dir, out);
    menu::separator(ui);
    if menu::Symbol::Refresh.row(ui, tr!("Refresh", "Yenile")) {
        out.push(if is_root {
            ExplorerCommand::Refresh
        } else {
            ExplorerCommand::RefreshFolder(dir.to_path_buf())
        });
    }
    if is_root {
        if menu::Symbol::Expand.row(ui, tr!("Expand all", "Tümünü genişlet")) {
            out.push(ExplorerCommand::ExpandBranch(dir.to_owned()));
        }
        if menu::Symbol::Collapse.row(ui, tr!("Collapse all", "Tümünü daralt")) {
            out.push(ExplorerCommand::CollapseAll);
        }
        if menu::plain_row(
            ui,
            tr!("Show all files", "Tüm dosyaları göster"),
            Mark::Check(show_all),
        ) {
            out.push(ExplorerCommand::ToggleShowAllFiles);
        }
        menu::separator(ui);
        if menu::Symbol::Close.row(ui, tr!("Close folder", "Klasörü kapat")) {
            out.push(ExplorerCommand::CloseFolder);
        }
    } else {
        file_actions(ui, dir, out);
    }
}

fn path_items(ui: &mut egui::Ui, path: &Path, out: &mut Vec<ExplorerCommand>) {
    if menu::Symbol::Path.row(ui, tr!("Copy path", "Yolu kopyala")) {
        out.push(ExplorerCommand::CopyPath(path.to_path_buf()));
    }
    if let Some(command) = reveal_item(ui, Some(path)) {
        out.push(command);
    }
}

/// A shared action for the folder tree and recent files.
pub(crate) fn reveal_item(ui: &mut egui::Ui, path: Option<&Path>) -> Option<ExplorerCommand> {
    if menu::menu_row(
        ui,
        tr!("Reveal in File Explorer", "Klasörde göster"),
        Mark::Action(menu::Symbol::Folder),
        &menu::Trailing::Nothing,
        path.is_some(),
    )
    .clicked()
    {
        let path = path?;
        ui.close();
        return Some(ExplorerCommand::RevealInFileExplorer(
            crate::explorer_fs::normalize_root(path),
        ));
    }
    None
}

// ── Painted icons ───────────────────────────────────────────────────────

/// The panel header icons (the folder tree's and the outline's).
#[derive(Clone, Copy)]
pub(crate) enum Icon {
    Pin(bool),
    OpenFolder,
    Refresh,
    CollapseAll,
    ExpandAll,
    /// Back to the top of the document.
    Top,
    Up,
    Add,
    NewNote,
    NewFolder,
    NewFile,
    Accounts,
    Down,
    Close,
}

/// Fixed-size panel action. Only the primary new-note action has a persistent fill.
pub(crate) fn icon_button(ui: &mut egui::Ui, icon: Icon, tooltip: &str) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(HEADER_BUTTON), Sense::click());
    let visuals = ui.visuals();
    let painter = ui.painter();
    let primary = matches!(icon, Icon::NewNote);
    if primary {
        let fill = crate::ui_style::accent_fill(visuals);
        painter.rect_filled(
            rect,
            CORNER,
            if response.hovered() {
                fill.gamma_multiply(0.85)
            } else {
                fill
            },
        );
    } else if response.hovered() {
        painter.rect_filled(rect, CORNER, visuals.widgets.hovered.weak_bg_fill);
    }
    let color = if primary {
        if visuals.dark_mode {
            Color32::BLACK
        } else {
            Color32::WHITE
        }
    } else if response.hovered() {
        visuals.strong_text_color()
    } else {
        visuals.text_color()
    };
    let stroke = Stroke::new(1.3, color);
    let c = rect.center();
    match icon {
        Icon::Pin(pinned) => {
            let point = |x: f32, y: f32| {
                c + if pinned {
                    vec2(x, y)
                } else {
                    vec2(
                        (x - y) * std::f32::consts::FRAC_1_SQRT_2,
                        (x + y) * std::f32::consts::FRAC_1_SQRT_2,
                    )
                }
            };
            let head = vec![
                point(-3.5, -6.0),
                point(3.5, -6.0),
                point(2.5, -4.5),
                point(2.5, -0.5),
                point(5.0, 2.0),
                point(-5.0, 2.0),
                point(-2.5, -0.5),
                point(-2.5, -4.5),
            ];
            if pinned {
                painter.rect_filled(
                    Rect::from_min_max(point(-2.5, -5.5), point(2.5, 1.5)),
                    0.0,
                    color,
                );
            }
            painter.add(Shape::closed_line(head, stroke));
            painter.line_segment([point(0.0, 2.0), point(0.0, 7.0)], stroke);
        }
        Icon::Close => {
            let d = 4.0;
            painter.line_segment([c + vec2(-d, -d), c + vec2(d, d)], stroke);
            painter.line_segment([c + vec2(-d, d), c + vec2(d, -d)], stroke);
        }
        Icon::CollapseAll | Icon::ExpandAll => {
            let square = Rect::from_center_size(c, Vec2::splat(10.0));
            painter.rect_stroke(square, 1.5, stroke, StrokeKind::Middle);
            painter.line_segment([c + vec2(-2.5, 0.0), c + vec2(2.5, 0.0)], stroke);
            if matches!(icon, Icon::ExpandAll) {
                painter.line_segment([c + vec2(0.0, -2.5), c + vec2(0.0, 2.5)], stroke);
            }
        }
        Icon::NewFolder => menu::Symbol::NewFolder.draw(painter, c, color),
        Icon::NewFile => menu::Symbol::NewFile.draw(painter, c, color),
        Icon::Add | Icon::NewNote => {
            painter.line_segment([c - vec2(6., 0.), c + vec2(6., 0.)], stroke);
            painter.line_segment([c - vec2(0., 6.), c + vec2(0., 6.)], stroke);
        }
        Icon::Accounts => {
            for y in [-4., 4.] {
                let pos = c + vec2(0., y);
                painter.rect_stroke(
                    Rect::from_center_size(pos, vec2(15., 6.)),
                    2.,
                    stroke,
                    StrokeKind::Middle,
                );
                painter.circle_filled(pos - vec2(4., 0.), 1., color);
            }
        }
        Icon::Down => paint_chevron(painter, c, true, color),
        Icon::Up => {
            let pos = c;
            painter.add(Shape::line(
                vec![
                    pos + vec2(-4., -1.),
                    pos - vec2(0., 5.),
                    pos + vec2(4., -1.),
                ],
                stroke,
            ));
            painter.line_segment([pos - vec2(0., 5.), pos + vec2(0., 4.)], stroke);
        }
        Icon::Top => {
            // An arrow up to a bar.
            painter.line_segment([c + vec2(-4.5, -5.0), c + vec2(4.5, -5.0)], stroke);
            painter.line_segment([c + vec2(0.0, 5.0), c + vec2(0.0, -2.5)], stroke);
            painter.line_segment([c + vec2(-3.5, 1.0), c + vec2(0.0, -2.5)], stroke);
            painter.line_segment([c + vec2(3.5, 1.0), c + vec2(0.0, -2.5)], stroke);
        }
        Icon::Refresh => paint_refresh(painter, c, 5.0, stroke),
        Icon::OpenFolder => paint_open_folder(painter, c, stroke),
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tooltip));
    response
        .on_hover_text(tooltip)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// An open folder: the back with its tab, and the front flap tilted open.
fn paint_open_folder(painter: &Painter, c: Pos2, stroke: Stroke) {
    let p = |x: f32, y: f32| c + vec2(x, y);
    let back = vec![
        p(-6.0, 4.5),
        p(-6.0, -4.5),
        p(-2.0, -4.5),
        p(-0.5, -3.0),
        p(4.5, -3.0),
        p(4.5, -0.5),
    ];
    painter.add(Shape::line(back, stroke));
    let front = vec![p(-6.0, 4.5), p(-3.5, -0.5), p(7.0, -0.5), p(4.5, 4.5)];
    painter.add(Shape::closed_line(front, stroke));
}

/// A clockwise circular arrow.
fn paint_refresh(painter: &Painter, center: Pos2, radius: f32, stroke: Stroke) {
    use std::f32::consts::{FRAC_PI_2, TAU};
    const SEGMENTS: u8 = 24;
    // Screen y points down, so increasing angles run clockwise.
    let start = -FRAC_PI_2 + 0.6;
    let sweep = TAU - 1.1;
    let points: Vec<Pos2> = (0..=SEGMENTS)
        .map(|i| center + radius * Vec2::angled(start + sweep * f32::from(i) / f32::from(SEGMENTS)))
        .collect();
    painter.add(Shape::line(points, stroke));
    let end_angle = start + sweep;
    let end = center + radius * Vec2::angled(end_angle);
    let along = Vec2::angled(end_angle + FRAC_PI_2);
    let across = Vec2::angled(end_angle);
    let head = 2.6;
    painter.add(Shape::convex_polygon(
        vec![end + along * head, end + across * head, end - across * head],
        stroke.color,
        Stroke::NONE,
    ));
}

pub(crate) fn paint_chevron(painter: &Painter, c: Pos2, expanded: bool, color: Color32) {
    let s = 3.5;
    let points = if expanded {
        vec![
            c + vec2(-s, -s / 2.0),
            c + vec2(0.0, s / 2.0),
            c + vec2(s, -s / 2.0),
        ]
    } else {
        vec![
            c + vec2(-s / 2.0, -s),
            c + vec2(s / 2.0, 0.0),
            c + vec2(-s / 2.0, s),
        ]
    };
    painter.add(Shape::line(points, Stroke::new(1.3, color)));
}

pub(crate) fn paint_folder(painter: &Painter, c: Pos2) {
    let body = Rect::from_center_size(c + vec2(0.0, 1.0), vec2(15.0, 10.5));
    let tab = Rect::from_min_size(body.left_top() + vec2(0.0, -2.5), vec2(6.5, 4.0));
    painter.rect_filled(tab, 1.0, FOLDER_COLOR);
    painter.rect_filled(body, 1.5, FOLDER_COLOR);
}

/// A page outline; Markdown files get text lines.
fn paint_file(painter: &Painter, c: Pos2, markdown: bool, color: Color32) {
    let page = Rect::from_center_size(c, vec2(11.0, 14.0));
    let stroke = Stroke::new(1.1, color);
    painter.rect_stroke(page, 1.5, stroke, StrokeKind::Inside);
    if markdown {
        for dy in [-3.0, 0.0, 3.0] {
            painter.line_segment(
                [
                    Pos2::new(page.left() + 3.0, c.y + dy),
                    Pos2::new(page.right() - 3.0, c.y + dy),
                ],
                Stroke::new(1.0, color),
            );
        }
    }
}

fn sidebar_limit(sizes: &mut [f32], available: f32) -> f32 {
    sizes.sort_by(f32::total_cmp);
    let mut remaining = available;
    let mut limit = 166.;
    for (i, size) in sizes.iter().enumerate() {
        let share = (remaining / (sizes.len() - i) as f32).floor();
        if *size > share {
            limit = share.max(26.);
            break;
        }
        remaining -= *size;
    }
    limit
}

/// Compact, clockwise labels keep the strips one icon wide.
pub(crate) fn sidebar_tabs(
    ui: &mut egui::Ui,
    side: Side,
    active: [Option<SidebarTab>; 2],
    tabs: impl Iterator<Item = SidebarTab>,
    count: usize,
    remote: &mut crate::remote::Remote,
) -> Option<SidebarEvent> {
    let mut event = None;
    let mut rows = [Rect::NOTHING; SidebarPage::ALL.len() + 1];
    let mut source = None;
    let mut font = tree_font(ui);
    font.size = font.size.clamp(12., 14.);
    // Share only the remaining space after short labels (DB, SSH, etc.)
    // have taken what they need. Fall back to icons on very short windows.
    let available = (count.saturating_sub(1) as f32)
        .mul_add(-5., ui.available_height())
        .max(0.);
    let entries: Vec<_> = tabs
        .map(|tab| {
            let (page, title) = match tab {
                SidebarTab::Page(p) => (Some(p), p.rail_title()),
                SidebarTab::Ftp => (None, "FTP/SFTP"),
            };
            let width = ui
                .painter()
                .layout_no_wrap(title.to_owned(), font.clone(), Color32::WHITE)
                .size()
                .x;
            (tab, page, title, (width + 38.).clamp(64., 166.))
        })
        .collect();
    let mut sizes: Vec<_> = entries.iter().map(|e| e.3).collect();
    let limit = sidebar_limit(&mut sizes, available);
    ui.spacing_mut().item_spacing.y = 5.;
    for (index, (tab, page, title, natural)) in entries.into_iter().enumerate() {
        let height = natural.min(limit);
        let selected = active.contains(&Some(tab));
        let color = if selected && !ui.visuals().dark_mode {
            crate::ui_style::fluent::BLUE
        } else if selected {
            ui.visuals().strong_text_color()
        } else {
            ui.visuals().text_color()
        };
        let mut job = LayoutJob::simple_singleline(title.to_owned(), font.clone(), color);
        job.wrap = TextWrapping::truncate_at_width((height - 37.0).max(1.0));
        let text = ui.painter().layout_job(job);
        let tab_size = vec2(ui.available_width(), height);
        let (_, rect) = ui.allocate_space(tab_size);
        rows[index] = rect;
        let response = ui.interact(
            rect,
            egui::Id::new(("sidebar_tab", tab.key())),
            Sense::click_and_drag(),
        );
        if response.drag_started_by(egui::PointerButton::Primary) {
            response.dnd_set_drag_payload(tab);
        }
        if egui::DragAndDrop::payload::<SidebarTab>(ui.ctx()).as_deref() == Some(&tab) {
            source = Some(index);
        }
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::Button, true, selected, title)
        });
        let painter = ui.painter();
        let visuals = ui.visuals();
        let accent = crate::ui_style::accent_fill(visuals);
        let surface = rect.shrink2(vec2(3., 0.));
        let hover = response.hovered() || response.has_focus();
        let fill = if selected && !visuals.dark_mode {
            crate::ui_style::fluent::SELECTED
        } else if selected {
            visuals.selection.bg_fill.gamma_multiply(0.28)
        } else if hover {
            visuals.widgets.hovered.weak_bg_fill
        } else {
            Color32::TRANSPARENT
        };
        painter.rect_filled(surface, 8., fill);
        if source == Some(index) {
            painter.rect_stroke(surface, 8., Stroke::new(1.5, accent), StrokeKind::Inside);
        }
        if selected {
            painter.rect_filled(
                Rect::from_center_size(
                    if side == Side::Left {
                        rect.left_center() + vec2(2., 0.)
                    } else {
                        rect.right_center() - vec2(2., 0.)
                    },
                    vec2(3., rect.height().min(40.)),
                ),
                2.,
                accent,
            );
        }
        let center = if height < 60. {
            rect.center()
        } else {
            Pos2::new(rect.center().x, rect.top() + 16.)
        };
        match page {
            None => paint_ftp(painter, center, accent),
            #[cfg(windows)]
            Some(SidebarPage::Database) => crate::remote::database::icon(painter, center, accent),
            #[cfg(windows)]
            Some(SidebarPage::Api) => {
                painter.text(
                    center,
                    egui::Align2::CENTER_CENTER,
                    "{ }",
                    egui::FontId::monospace(14.),
                    accent,
                );
            }
            #[cfg(windows)]
            Some(SidebarPage::Git) => crate::remote::jobs::git_icon(painter, center),
            #[cfg(windows)]
            Some(SidebarPage::Ssh) => {
                crate::connection_icon::ssh(painter, center, visuals.dark_mode);
            }
            Some(SidebarPage::Folders) => paint_folder(painter, center),
            #[cfg(windows)]
            Some(page @ (SidebarPage::Rdp | SidebarPage::Vnc | SidebarPage::Browser)) => {
                crate::remote::work::Kind::page(page).paint(painter, center, visuals.dark_mode);
            }
            Some(SidebarPage::Drafts) => paint_file(painter, center, false, accent),
            Some(SidebarPage::Notes) => paint_note(painter, center, accent),
            Some(SidebarPage::Recent) => {
                let stroke = Stroke::new(1.5, accent);
                painter.circle_stroke(center, 6.5, stroke);
                painter.line_segment([center - vec2(0.0, 4.0), center], stroke);
                painter.line_segment([center, center + vec2(3.0, 1.8)], stroke);
            }
        }
        if height >= 60. {
            let origin = Pos2::new(center.x + text.size().y / 2.0, rect.top() + 29.0);
            painter.add(
                egui::epaint::TextShape::new(origin, text, color)
                    .with_angle(std::f32::consts::FRAC_PI_2),
            );
        }
        if response.clicked() {
            event = Some(SidebarEvent::Select(tab));
        }
        menu::context_menu(&response, |ui| {
            let (label, target) = match side {
                Side::Left => (tr!("Move to right", "Sağa taşı"), Side::Right),
                Side::Right => (tr!("Move to left", "Sola taşı"), Side::Left),
            };
            if menu::Symbol::Move.row(ui, label) {
                event = Some(SidebarEvent::Move(tab, target, usize::MAX));
            }
        });
        if page.is_none() && egui::DragAndDrop::has_payload_of_type::<std::path::PathBuf>(ui.ctx())
        {
            if let Some(path) = response.dnd_release_payload::<std::path::PathBuf>()
                && let Some(id) = remote.active.clone()
            {
                remote.drop_local(&id, &path);
            }
        } else if page == Some(SidebarPage::Folders)
            && egui::DragAndDrop::has_payload_of_type::<crate::remote::RemoteItem>(ui.ctx())
            && let Some(item) = response.dnd_release_payload::<crate::remote::RemoteItem>()
        {
            remote.drop_remote(&item);
        }
        let tip = match page {
            #[cfg(windows)]
            Some(SidebarPage::Database) => SidebarPage::Database.title(),
            _ => title,
        };
        response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(tip);
    }
    if let Some(tab) = egui::DragAndDrop::payload::<SidebarTab>(ui.ctx())
        && let Some(pos) = ui.ctx().pointer_interact_pos()
        && ui.clip_rect().contains(pos)
        && rows[0].x_range().contains(pos.x)
    {
        let rows = &rows[..count];
        let boundary = rows.partition_point(|rect| rect.center().y < pos.y);
        let to = boundary - usize::from(source.is_some_and(|i| i < boundary));
        let y = rows
            .get(boundary)
            .map_or_else(|| rows[count - 1].bottom() + 2., |r| r.top() - 2.);
        let clip = ui.clip_rect();
        let line = y.max(clip.top() + 2.).min(clip.bottom() - 2.);
        ui.painter().hline(
            rows[0].x_range().shrink(3.),
            line,
            Stroke::new(3., crate::ui_style::accent_fill(ui.visuals())),
        );
        if pos.y < clip.top() + 16. || pos.y > clip.bottom() - 16. {
            ui.scroll_with_delta(vec2(0., if pos.y < clip.center().y { 12. } else { -12. }));
        }
        if ui.input(|i| i.pointer.primary_released()) {
            event = Some(SidebarEvent::Move(*tab, side, to));
        }
    }
    event
}

pub(crate) fn paint_ftp(painter: &Painter, center: Pos2, accent: Color32) {
    for d in [-3.5, 3.5] {
        painter.rect_stroke(
            Rect::from_center_size(center + vec2(0., d), vec2(14., 5.)),
            1.,
            Stroke::new(1.4, accent),
            egui::StrokeKind::Inside,
        );
    }
}
pub(crate) fn paint_note(painter: &Painter, c: Pos2, accent: Color32) {
    let stroke = Stroke::new(1.3, accent);
    let p = |x, y| c + vec2(x, y);
    painter.add(Shape::line(
        vec![
            p(-6., -7.),
            p(6., -7.),
            p(6., 3.),
            p(2., 7.),
            p(-6., 7.),
            p(-6., -7.),
        ],
        stroke,
    ));
    painter.add(Shape::line(vec![p(2., 7.), p(2., 3.), p(6., 3.)], stroke));
    for y in [-3., 0.] {
        painter.line_segment([p(-3., y), p(3., y)], stroke);
    }
}

struct FileListLayout {
    body: FontId,
    small: FontId,
    line: f32,
    height: f32,
}

const FILE_LIST_PADDING: f32 = 3.0;

pub(crate) fn file_list_panel(
    ui: &mut egui::Ui,
    state: &mut ExplorerState,
    page: SidebarPage,
    files: &[std::path::PathBuf],
    active: Option<&Path>,
    out: &mut Vec<ExplorerCommand>,
) {
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), HEADER_BUTTON + 4.0),
        Layout::right_to_left(Align::Center),
        |ui| {
            if page == SidebarPage::Notes {
                let count = 4.;
                ui.spacing_mut().item_spacing.x =
                    ((ui.available_width() - 70.) / count - HEADER_BUTTON).clamp(1., 6.);
            }
            ui.add_space(ROW_INSET);
            pin_button(ui, state.pinned, out);
            if page == SidebarPage::Notes {
                let add = icon_button(ui, Icon::NewNote, tr!("New", "Yeni"));
                menu::popup_menu(&add).show(|ui| {
                    if menu::Symbol::Document.row(ui, tr!("New note", "Yeni not")) {
                        out.push(ExplorerCommand::NewNote);
                    }
                    #[cfg(windows)]
                    if menu::Symbol::Table.row(ui, tr!("New table", "Yeni tablo")) {
                        out.push(ExplorerCommand::NewSheet);
                    }
                    if !state.note_groups.folders.is_empty() {
                        menu::separator(ui);
                        for (symbol, label, expand) in [
                            (
                                menu::Symbol::Expand,
                                tr!("Expand all", "Tümünü genişlet"),
                                true,
                            ),
                            (
                                menu::Symbol::Collapse,
                                tr!("Collapse all", "Tümünü daralt"),
                                false,
                            ),
                        ] {
                            if symbol.row(ui, label) {
                                state
                                    .note_panel
                                    .expand_branch(&state.note_groups, "", expand);
                            }
                        }
                    }
                });
                state.note_panel.button(ui);
                if icon_button(ui, Icon::Refresh, tr!("Refresh", "Yenile")).clicked() {
                    state.notes.refresh();
                    ui.ctx().request_repaint();
                }
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add_space(ROW_INSET + ROW_LEAD);
                ui.add(egui::Label::new(RichText::new(page.title()).strong()).truncate());
            });
        },
    );
    let notes = page == SidebarPage::Notes;
    let recent = page == SidebarPage::Recent;
    let files = if page == SidebarPage::Drafts {
        state.drafts.files.as_slice()
    } else {
        files
    };
    use crate::groups::{Kind, Row as GroupRow};
    let mut rows = Vec::new();
    let search = if notes {
        let id = ui.id().with("note_search_height");
        if crate::groups::Panel::dragging_notes(ui) {
            let h = ui
                .data(|d| d.get_temp::<f32>(id))
                .unwrap_or_else(|| ui.spacing().interact_size.y);
            state.note_panel.note_root(ui, &state.note_groups, h);
        } else {
            let y = ui.cursor().top();
            name_filter(ui, ui.id().with("note_search"), &mut state.note_query, None);
            let h = ui.cursor().top() - y - ui.spacing().item_spacing.y;
            ui.data_mut(|d| d.insert_temp(id, h));
        }
        let query = crate::notes::fold(state.note_query.trim());
        rows = state.note_groups.rows(
            &query,
            state
                .notes
                .files
                .iter()
                .enumerate()
                .map(|(i, e)| (i, e.key(), e.matches(&query))),
        );
        !query.is_empty()
    } else {
        false
    };
    let len = if notes { rows.len() } else { files.len() };
    let (loaded, error) = if notes {
        (state.notes.loaded, &state.notes.error)
    } else {
        (state.drafts.loaded, &state.drafts.error)
    };
    if len == 0 || (!recent && error.is_some()) {
        let message;
        let hint = if recent {
            tr!("No recent files", "Son dosya yok")
        } else if let Some(err) = error {
            message = crate::explorer_fs::listing_error_message(err);
            &message
        } else if !loaded {
            tr!("Loading…", "Yükleniyor…")
        } else if !notes {
            tr!("No drafts", "Taslak yok")
        } else if state.notes.files.is_empty() {
            tr!("New note", "Yeni not")
        } else {
            tr!("No results", "Sonuç yok")
        };
        if notes && loaded && error.is_none() && state.notes.files.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(18.);
                if ui.button(format!("+  {hint}")).clicked() {
                    out.push(ExplorerCommand::NewNote);
                }
            });
        } else {
            crate::ui_style::fluent::empty_state(
                ui,
                if recent {
                    menu::Symbol::Open
                } else {
                    menu::Symbol::Edit
                },
                hint,
                None,
            );
        }
        return;
    }
    #[cfg(windows)]
    state.icons.prepare(ui.ctx());
    let body = tree_font(ui);
    let small = egui::TextStyle::Small.resolve(ui.style());
    let (line, sub) = ui.fonts_mut(|fonts| (fonts.row_height(&body), fonts.row_height(&small)));
    let layout = FileListLayout {
        body,
        small,
        line,
        height: 2.0_f32.mul_add(FILE_LIST_PADDING, line + sub),
    };
    ui.spacing_mut().item_spacing.y = 0.;
    #[cfg(windows)]
    let height = if notes {
        crate::remote::work::tree::height(ui)
    } else {
        layout.height
    };
    #[cfg(not(windows))]
    let height = layout.height;
    egui::ScrollArea::vertical()
        .id_salt(("file_list", SidebarTab::Page(page).key()))
        .auto_shrink([false, false])
        .show_rows(ui, height, len + usize::from(recent), |ui, range| {
            if notes && crate::groups::Panel::dragging_notes(ui) {
                crate::remote::drag::scroll_list(ui);
            }
            for index in range {
                let (entry, indent) = match rows.get(index) {
                    Some(GroupRow::Folder(g, closed)) => {
                        let top = ui.cursor().top();
                        if state
                            .note_panel
                            .folder(ui, &state.note_groups, Kind::Notes, g, *closed, search)
                            .0
                        {
                            out.push(ExplorerCommand::NewNote);
                        }
                        #[cfg(windows)]
                        if std::mem::take(&mut state.note_panel.new_table) {
                            out.push(ExplorerCommand::NewSheet);
                        }
                        ui.add_space((height - (ui.cursor().top() - top)).max(0.));
                        continue;
                    }
                    Some(GroupRow::Item(i, depth)) => (state.notes.files.get(*i), *depth),
                    None => (None, 0),
                };
                let Some(path) = entry.map(|e| &e.path).or_else(|| files.get(index)) else {
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.add_space(ROW_INSET);
                        if ui
                            .button(tr!("Clear recent files", "Listeyi temizle"))
                            .clicked()
                        {
                            out.push(ExplorerCommand::ClearRecent);
                        }
                    });
                    continue;
                };
                #[cfg(windows)]
                let icon = if notes { None } else { state.icons.get(path) };
                #[cfg(not(windows))]
                let icon = None;
                let selected = active.is_some_and(|current| {
                    current == path
                        || (cfg!(windows)
                            && display_path(current).eq_ignore_ascii_case(&display_path(path)))
                });
                if let Some(e) = entry {
                    note_row(
                        ui,
                        e,
                        indent,
                        selected,
                        &state.note_groups,
                        &mut state.note_panel,
                        out,
                    );
                } else {
                    file_list_row(ui, path, selected, icon, &layout, out);
                }
            }
        });
}

fn note_row(
    ui: &mut egui::Ui,
    entry: &crate::notes::Entry,
    depth: usize,
    selected: bool,
    groups: &crate::groups::Groups,
    panel: &mut crate::groups::Panel,
    out: &mut Vec<ExplorerCommand>,
) {
    let path = &entry.path;
    let title = path.file_name().unwrap_or_default().to_string_lossy();
    #[cfg(windows)]
    let response = ui
        .push_id(path, |ui| {
            use crate::remote::work::tree::{self, Node};
            tree::row(
                ui,
                if crate::notes::is_table(path) {
                    Node::Table
                } else {
                    Node::Entry(crate::groups::Kind::Notes, false)
                },
                depth,
                &title,
                selected,
            )
        })
        .inner;
    #[cfg(not(windows))]
    let response = ui.add(
        egui::Button::new(format!("{}{}", "  ".repeat(depth), title))
            .selected(selected)
            .sense(Sense::click_and_drag()),
    );
    panel.item(&response, groups, crate::groups::Kind::Notes, entry.key());
    if response.clicked() || response.secondary_clicked() {
        response.request_focus();
    }
    if response.clicked() {
        out.push(ExplorerCommand::OpenFile(path.clone()));
    }
    if let Some(action) = file_key(&response) {
        out.push(ExplorerCommand::FileAction(path.clone(), action));
    }
    menu::context_menu(&response, |ui| {
        if menu::Symbol::Open.row(ui, tr!("Open", "Aç")) {
            out.push(ExplorerCommand::OpenFile(path.clone()));
        }
        panel.move_menu(ui, groups, entry.key());
        menu::separator(ui);
        path_items(ui, path, out);
        file_actions(ui, path, out);
    });
    response.on_hover_text(format!(
        "{title}\n{}\n{}",
        entry.preview,
        display_path(path)
    ));
}

fn file_list_row(
    ui: &mut egui::Ui,
    path: &Path,
    selected: bool,
    icon: Option<egui::TextureId>,
    layout: &FileListLayout,
    out: &mut Vec<ExplorerCommand>,
) {
    let line = layout.line;
    let (rect, _) =
        ui.allocate_exact_size(vec2(ui.available_width(), layout.height), Sense::hover());
    let response = ui.interact(rect, ui.id().with(path), Sense::click());
    if response.clicked() || response.secondary_clicked() {
        response.request_focus();
    }
    let name = folder_display_name(path);
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Button, true, selected, &name)
    });
    let painter = ui.painter();
    let visuals = ui.visuals();
    let highlight = rect.shrink2(vec2(ROW_INSET, 0.0));
    if selected {
        painter.rect_filled(
            highlight,
            CORNER,
            visuals.selection.bg_fill.gamma_multiply(0.24),
        );
        painter.rect_filled(
            Rect::from_center_size(highlight.left_center() + vec2(1.5, 0.0), vec2(3.0, line)),
            1.5,
            crate::ui_style::accent_fill(visuals),
        );
    } else if response.hovered() || response.context_menu_opened() {
        painter.rect_filled(highlight, CORNER, visuals.widgets.hovered.weak_bg_fill);
    }
    let center = highlight.left_center() + vec2(15.0, 0.0);
    if let Some(texture) = icon {
        painter.image(
            texture,
            Rect::from_center_size(center, Vec2::splat(16.0)),
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        paint_file(
            painter,
            center,
            crate::is_markdown_path(path),
            visuals.weak_text_color(),
        );
    }
    let x = center.x + 15.0;
    let top = rect.top() + FILE_LIST_PADDING;
    let folder = path.parent().map_or_else(String::new, folder_display_name);
    let width = (highlight.right() - x - 4.0).max(1.0);
    let name = file_label(ui, &name, &layout.body, width, visuals.text_color());
    painter.galley(Pos2::new(x, top), name, visuals.text_color());
    let mut job =
        LayoutJob::simple_singleline(folder, layout.small.clone(), visuals.weak_text_color());
    job.wrap = TextWrapping::truncate_at_width(width);
    painter.galley(
        Pos2::new(x, top + line),
        painter.layout_job(job),
        visuals.weak_text_color(),
    );
    file_click(&response, path, out, true);
    if track_row_focus(&response) && rename_key(&response) {
        out.push(ExplorerCommand::FileAction(
            path.to_owned(),
            FileAction::Rename,
        ));
    }
    menu::context_menu(&response, |ui| {
        if menu::Symbol::Open.row(ui, tr!("Open", "Aç")) {
            out.push(ExplorerCommand::OpenFile(path.to_path_buf()));
        }
        menu::separator(ui);
        path_items(ui, path, out);
        if menu::Symbol::Rename.key(ui, FileAction::Rename.label(), "F2", true) {
            out.push(ExplorerCommand::FileAction(
                path.to_owned(),
                FileAction::Rename,
            ));
        }
    });
    response.on_hover_text(display_path(path));
}

/// Reserve the real suffix before shortening the stem. Keep compound
/// suffixes such as .gs.md together when they fit.
pub(crate) fn fit_filename<'a>(
    painter: &Painter,
    name: &'a str,
    font: &FontId,
    width: f32,
) -> std::borrow::Cow<'a, str> {
    use unicode_segmentation::UnicodeSegmentation as _;
    let Some((stem, ext)) = name
        .rsplit_once('.')
        .filter(|(s, e)| !s.is_empty() && !e.is_empty())
    else {
        return name.into();
    };
    let measure = |s: &str| painter.layout_no_wrap(s.to_owned(), font.clone(), Color32::WHITE);
    let full = measure(name);
    if full.size().x <= width {
        return name.into();
    }
    let mut tail = format!("….{ext}");
    if let Some((_, second)) = stem.rsplit_once('.')
        && !second.is_empty()
        && second.len() <= 8
        && second.chars().all(char::is_alphanumeric)
    {
        let compound = format!("….{second}.{ext}");
        if measure(&compound).size().x + font.size <= width {
            tail = compound;
        }
    }
    let room = width - measure(&tail).size().x - 1.;
    if room < 0. {
        return format!(".{ext}").into();
    }
    let take = full.rows.first().map_or(0, |row| {
        row.glyphs.iter().take_while(|g| g.max_x() <= room).count()
    });
    let limit = stem.char_indices().nth(take).map_or(stem.len(), |(i, _)| i);
    let end = stem
        .grapheme_indices(true)
        .map(|(i, g)| i + g.len())
        .take_while(|&i| i <= limit)
        .last()
        .unwrap_or(0);
    format!("{}{tail}", &stem[..end]).into()
}

pub(crate) fn file_label(
    ui: &egui::Ui,
    name: &str,
    font: &FontId,
    width: f32,
    color: Color32,
) -> std::sync::Arc<egui::Galley> {
    let text = fit_filename(ui.painter(), name, font, width);
    let mut job = LayoutJob::default();
    let split = text.rfind('.').unwrap_or(text.len());
    job.append(&text[..split], 0., TextFormat::simple(font.clone(), color));
    job.append(
        &text[split..],
        0.,
        TextFormat::simple(font.clone(), ui.visuals().hyperlink_color),
    );
    job.wrap = TextWrapping::truncate_at_width(width);
    ui.painter().layout_job(job)
}

fn match_range(text: &str, query: &str) -> Option<std::ops::Range<usize>> {
    if query.is_empty() {
        return None;
    }
    let needle = fold_name(query);
    let lower = fold_name(text);
    let start = lower.find(&needle)?;
    let a = lower[..start].chars().count();
    let mut offsets = text.char_indices().map(|(i, _)| i);
    let from = offsets.nth(a)?;
    let end = offsets
        .nth(needle.chars().count() - 1)
        .unwrap_or(text.len());
    Some(from..end)
}
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_row(
    ui: &mut egui::Ui,
    row: &Row,
    selected: bool,
    show_all: bool,
    font: &FontId,
    icon: Option<egui::TextureId>,
    id: egui::Id,
    query: &str,
) -> (egui::Response, bool) {
    let row_h = row_height(font);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::hover());
    let response = ui.interact(rect, id, Sense::click_and_drag());
    if row.is_entry() && (response.clicked() || response.secondary_clicked()) {
        response.request_focus();
    }
    let selected = selected || (row.is_entry() && response.has_focus());
    let visuals = ui.visuals();
    let painter = ui.painter();
    let highlight = rect.shrink2(vec2(ROW_INSET, 1.0));
    if selected {
        painter.rect_filled(
            highlight,
            CORNER,
            visuals.selection.bg_fill.gamma_multiply(0.35),
        );
        let accent = Rect::from_center_size(
            Pos2::new(highlight.left() + 1.5, highlight.center().y),
            vec2(3.0, (row_h * 0.55).round()),
        );
        painter.rect_filled(accent, 1.5, crate::ui_style::accent_fill(visuals));
    } else if row.is_entry() && (response.hovered() || response.context_menu_opened()) {
        painter.rect_filled(highlight, CORNER, visuals.widgets.hovered.weak_bg_fill);
    }

    let weak = visuals.weak_text_color();
    let center_y = rect.center().y;
    let mut x = (row.depth as f32).mul_add(INDENT, rect.left() + ROW_INSET + ROW_LEAD);
    if let RowKind::Folder { expanded } = row.kind {
        paint_chevron(
            painter,
            Pos2::new(x + CHEVRON_WIDTH / 2.0, center_y),
            expanded,
            if expanded {
                crate::ui_style::accent_fill(visuals)
            } else {
                weak
            },
        );
    }
    x += CHEVRON_WIDTH;
    #[cfg(windows)]
    let table = matches!(row.kind, RowKind::File { .. }) && crate::notes::is_table(&row.path);
    #[cfg(not(windows))]
    let table = false;
    if table {
        #[cfg(windows)]
        menu::Symbol::Table.draw(
            painter,
            Pos2::new(x + 8., center_y),
            Color32::from_rgb(22, 157, 141),
        );
        x += ICON_WIDTH;
    } else if let Some(icon) = icon {
        let target = Rect::from_center_size(Pos2::new(x + 8.0, center_y), vec2(16.0, 16.0));
        painter.image(
            icon,
            target,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
        x += ICON_WIDTH;
    } else {
        match row.kind {
            RowKind::Folder { expanded } => {
                let center = Pos2::new(x + ICON_WIDTH / 2. - 3., center_y);
                if expanded {
                    paint_open_folder(painter, center, Stroke::new(1.5, FOLDER_COLOR));
                } else {
                    paint_folder(painter, center);
                }
                x += ICON_WIDTH;
            }
            RowKind::File { markdown } => {
                paint_file(
                    painter,
                    Pos2::new(x + ICON_WIDTH / 2.0 - 3.0, center_y),
                    markdown,
                    weak,
                );
                x += ICON_WIDTH;
            }
            _ => {}
        }
    }
    let (text, color, italics) = match &row.kind {
        RowKind::Folder { .. } | RowKind::File { .. } => {
            let color = if selected || matches!(row.kind, RowKind::Folder { expanded: true }) {
                visuals.strong_text_color()
            } else {
                visuals.text_color()
            };
            (row.name.as_str(), color, false)
        }
        RowKind::Loading => (tr!("Loading…", "Yükleniyor…"), weak, true),
        RowKind::Empty if show_all => (tr!("Empty folder", "Klasör boş"), weak, true),
        RowKind::Empty => (tr!("No matching files.", "Eşleşen dosya yok."), weak, true),
        RowKind::Error(message) => (message.as_str(), visuals.error_fg_color, false),
    };
    let width = (highlight.right() - 4.0 - x).max(0.0);
    let galley = if matches!(row.kind, RowKind::File { .. })
        && row.path.file_name().is_some_and(|n| n == text)
    {
        if query.is_empty() {
            file_label(ui, text, font, width, color)
        } else {
            let displayed = fit_filename(painter, text, font, width);
            row_label(ui, &displayed, query, font, color, italics, width)
        }
    } else {
        row_label(ui, text, query, font, color, italics, width)
    };
    let elided = galley.elided || galley.text() != text;
    painter.galley(
        Pos2::new(x, center_y - galley.size().y / 2.0),
        galley,
        color,
    );
    (response, elided)
}

fn row_label(
    ui: &egui::Ui,
    text: &str,
    query: &str,
    font: &FontId,
    color: Color32,
    italics: bool,
    width: f32,
) -> std::sync::Arc<egui::Galley> {
    let visuals = ui.visuals();
    let mut job = LayoutJob::default();
    let fmt = TextFormat {
        font_id: font.clone(),
        color,
        italics,
        ..Default::default()
    };
    if let Some(range) = match_range(text, query) {
        job.append(&text[..range.start], 0., fmt.clone());
        job.append(
            &text[range.clone()],
            0.,
            TextFormat {
                background: visuals.selection.bg_fill.gamma_multiply(0.55),
                ..fmt.clone()
            },
        );
        job.append(&text[range.end..], 0., fmt);
    } else {
        job.append(text, 0., fmt);
    }
    job.wrap = TextWrapping::truncate_at_width(width);
    ui.painter().layout_job(job)
}

pub(crate) fn row_focused(ctx: &egui::Context) -> bool {
    let last = ctx.data(|d| d.get_temp::<egui::Id>(egui::Id::new("file_row_focus")));
    last.is_some_and(|id| ctx.memory(|m| m.has_focus(id)))
}
pub(crate) fn track_row_focus(response: &egui::Response) -> bool {
    let ctx = &response.ctx;
    if !response.has_focus()
        || egui::Popup::is_any_open(ctx)
        || ctx.memory(|m| m.top_modal_layer().is_some())
    {
        return false;
    }
    ctx.data_mut(|d| d.insert_temp(egui::Id::new("file_row_focus"), response.id));
    true
}
pub(crate) fn rename_key(row: &egui::Response) -> bool {
    if row.clicked() || row.secondary_clicked() {
        row.request_focus();
    }
    row.has_focus()
        && !egui::Popup::is_any_open(&row.ctx)
        && row.ctx.memory(|m| {
            m.top_modal_layer()
                .is_none_or(|layer| layer == row.layer_id)
        })
        && row.ctx.input_mut(|i| {
            i.modifiers.is_none() && i.consume_key(egui::Modifiers::NONE, egui::Key::F2)
        })
}

pub(crate) fn delete_key(row: &egui::Response) -> bool {
    row.has_focus()
        && !egui::Popup::is_any_open(&row.ctx)
        && row.ctx.memory(|m| {
            m.top_modal_layer()
                .is_none_or(|layer| layer == row.layer_id)
        })
        && crate::dialog::take_key(&row.ctx, egui::Key::Delete)
}

pub(crate) fn file_key(response: &egui::Response) -> Option<FileAction> {
    if !track_row_focus(response) {
        return None;
    }
    if delete_key(response) {
        return Some(FileAction::Delete);
    }
    response.ctx.input_mut(|i| {
        if !i.modifiers.is_none() {
            return None;
        }
        if i.consume_key(egui::Modifiers::NONE, egui::Key::F2) {
            Some(FileAction::Rename)
        } else {
            None
        }
    })
}

pub(crate) fn action_menu(ui: &mut egui::Ui) -> Option<FileAction> {
    for (action, key) in [(FileAction::Rename, "F2"), (FileAction::Delete, "Delete")] {
        if matches!(action, FileAction::Delete) {
            menu::separator(ui);
        }
        if menu::menu_row(
            ui,
            action.label(),
            Mark::Action(match action {
                FileAction::Rename => menu::Symbol::Rename,
                FileAction::Delete => menu::Symbol::Delete,
            }),
            &menu::Trailing::Shortcut(key.into()),
            true,
        )
        .clicked()
        {
            ui.close();
            return Some(action);
        }
    }
    None
}
fn file_actions(ui: &mut egui::Ui, path: &Path, out: &mut Vec<ExplorerCommand>) {
    menu::separator(ui);
    if let Some(action) = action_menu(ui) {
        out.push(ExplorerCommand::FileAction(path.to_path_buf(), action));
    }
}
pub(crate) fn name_input(ui: &mut egui::Ui, name: &mut String, focus: bool) -> bool {
    rename_input(ui, name, focus, true)
}

pub(crate) fn label_input(ui: &mut egui::Ui, name: &mut String, focus: bool) -> bool {
    rename_input(ui, name, focus, false)
}

fn rename_input(ui: &mut egui::Ui, name: &mut String, focus: bool, file: bool) -> bool {
    let mut output = ui
        .scope(|ui| {
            crate::dialog::form(ui);
            crate::dialog::input(name).show(ui)
        })
        .inner;
    if focus {
        output.response.request_focus();
        let end = name
            .rsplit_once('.')
            .filter(|(stem, _)| file && !stem.is_empty())
            .map_or(name.as_str(), |(stem, _)| stem)
            .chars()
            .count();
        output
            .state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::two(
                egui::text::CCursor::new(0),
                egui::text::CCursor::new(end),
            )));
        output.state.store(ui.ctx(), output.response.id);
    }
    output.response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
}

#[cfg(test)]
mod sidebar_layout_tests {
    use super::sidebar_limit;

    #[test]
    fn filenames_preserve_suffixes_in_narrow_panels() {
        let ctx = egui::Context::default();
        assert!(crate::ui_style::configure_fonts(&ctx).is_ok());
        let _ = ctx.run(crate::diagnostics::diagnostics_raw_input(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let font = super::tree_font(ui);
                for suffix in [".gs.md", ".html", ".tar.gz", ".GS", ".js"] {
                    let name = format!("İstanbul_uzun_dosya_adı_🌍_Türkçe{suffix}");
                    let g = super::file_label(ui, &name, &font, 116., ui.visuals().text_color());
                    assert!(
                        g.text().contains('…') && g.text().ends_with(suffix),
                        "{}",
                        g.text()
                    );
                    assert!(!g.elided);
                }
                let short = "TatilUygula.gs.md";
                assert_eq!(super::fit_filename(ui.painter(), short, &font, 290.), short);
            });
        });
    }
    #[cfg(windows)]
    #[test]
    fn notes_header_buttons_share_size_and_center() {
        use super::{HEADER_BUTTON, Icon, icon_button};
        use eframe::egui;
        let ctx = crate::test_harness::Harness::new().ctx;
        for (width, dark, scale) in [(210., false, 1.), (350., true, 1.5)] {
            ctx.set_pixels_per_point(scale);
            ctx.set_visuals(if dark {
                egui::Visuals::dark()
            } else {
                egui::Visuals::light()
            });
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(crate::test_harness::SCREEN),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        ui.allocate_ui_with_layout(
                            egui::vec2(width, HEADER_BUTTON + 4.),
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                let buttons = [
                                    Icon::Pin(true),
                                    Icon::NewNote,
                                    Icon::NewFolder,
                                    Icon::Refresh,
                                ]
                                .map(|icon| icon_button(ui, icon, "").rect);
                                for rect in buttons {
                                    assert_eq!(rect.size(), egui::Vec2::splat(HEADER_BUTTON));
                                    assert!((rect.center().y - buttons[0].center().y).abs() < 0.01);
                                }
                            },
                        );
                    });
                },
            );
        }
    }
    #[test]
    fn short_titles_leave_room_for_the_browser_and_ftp() {
        let mut natural = [103., 66., 67., 67., 104., 64.];
        let limit = sidebar_limit(&mut natural, 490.);
        assert!(limit >= 104.);
        let limit = sidebar_limit(&mut natural, 402.);
        let occupied: f32 = natural.iter().map(|h| h.min(limit)).sum();
        assert!(occupied <= 402. && limit > 66.);
        assert!(sidebar_limit(&mut natural, 220.) < 60.);
    }
}
