use super::{
    Instant,
    browser::{Browser, Edit, Pane},
    egui::{self, Align2, Color32, FontId, Ui},
    navigation::{display, select_text},
    panel::size,
    panes::{Cmd, menu},
};
use crate::{menu::Symbol, remote::work::VncDrag as Drag};
use std::fmt::Write as _;
pub(super) fn stamp(ms: u64) -> String {
    if ms == 0 {
        String::new()
    } else {
        crate::win_ffi::file_local_date(ms).unwrap_or_default()
    }
}
fn columns(width: f32, pane: &Pane) -> [f32; 4] {
    let mut out = [width, 0., 0., 0.];
    for (n, width, min) in [(1, 78., 190.), (3, 134., 380.), (2, 72., 500.)] {
        if width >= min {
            let saved = pane.view.widths[n - 1];
            let set = if saved == 0 {
                width
            } else {
                f32::from(saved).max(52.)
            };
            out[n] = set.min((out[0] - 100.).max(0.));
            out[0] -= out[n];
        }
    }
    out
}
fn cell(rect: egui::Rect, n: usize) -> (egui::Pos2, Align2) {
    if n == 1 {
        (
            rect.right_center() - egui::vec2(8., 0.),
            Align2::RIGHT_CENTER,
        )
    } else {
        (
            rect.left_center() + egui::vec2(if n == 0 { 25. } else { 6. }, 0.),
            Align2::LEFT_CENTER,
        )
    }
}
fn header(ui: &mut Ui, pane: &mut Pane, widths: [f32; 4]) {
    let (r, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 24.), egui::Sense::hover());
    ui.painter().rect_filled(r, 0., ui.visuals().faint_bg_color);
    let line = ui.visuals().widgets.noninteractive.bg_stroke;
    ui.painter().hline(r.x_range(), r.bottom(), line);
    let mut x = r.left();
    for (n, title) in [
        tr!("Name", "Ad"),
        tr!("Size", "Boyut"),
        tr!("Type", "Tür"),
        tr!("Modified", "Değiştirme tarihi"),
    ]
    .iter()
    .enumerate()
    {
        let width = widths[n];
        if width <= 0. {
            continue;
        }
        let rect = egui::Rect::from_min_size(egui::pos2(x, r.top()), egui::vec2(width, 24.));
        let button = ui.interact(
            rect.shrink2(egui::vec2(4., 0.)),
            ui.id().with(("column", n)),
            egui::Sense::click(),
        );
        if button.clicked() {
            pane.desc = pane.sort == n && !pane.desc;
            pane.sort = n;
            pane.order();
        }
        if button.hovered() {
            ui.painter()
                .rect_filled(rect, 0., ui.visuals().widgets.hovered.bg_fill);
        }
        let (pos, align) = cell(rect, n);
        let arrow = if pane.sort != n {
            ""
        } else if pane.desc {
            " ↓"
        } else {
            " ↑"
        };
        ui.painter()
            .with_clip_rect(rect.intersect(ui.clip_rect()))
            .text(
                pos,
                align,
                format!("{title}{arrow}"),
                FontId::proportional(12.),
                ui.visuals().text_color(),
            );
        if n != 0 {
            ui.painter().vline(x, rect.y_range(), line);
            let grip = egui::Rect::from_center_size(rect.left_center(), egui::vec2(8., 22.));
            let handle = ui
                .interact(
                    grip,
                    ui.id().with(("resize", n)),
                    egui::Sense::click_and_drag(),
                )
                .on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
            if handle.dragged() {
                pane.view.widths[n - 1] = (width - handle.drag_delta().x).clamp(52., 400.) as u16;
            }
            if handle.double_clicked() {
                let longest = pane
                    .entries
                    .iter()
                    .map(|e| match n {
                        1 => size(e.size).len(),
                        2 => e.kind().chars().count(),
                        _ => 17,
                    })
                    .max()
                    .unwrap_or(0);
                pane.view.widths[n - 1] = (longest * 8 + 18).clamp(65, 300) as u16;
            }
        }
        x += width;
    }
}
fn editor(ui: &mut Ui, r: egui::Rect, edit: &mut Edit, select: bool, file: bool) -> Option<bool> {
    let (text, rename) = match edit {
        Edit::Create(s) => (s, false),
        Edit::Rename(_, s) => (s, true),
        Edit::Delete(_) => return None,
    };
    let field = ui.put(r, egui::TextEdit::singleline(text).id_salt("rename"));
    if select {
        let end = if rename && file {
            text.rsplit_once('.')
                .filter(|(s, _)| !s.is_empty())
                .map_or(text.as_str(), |view| view.0)
        } else {
            text.as_str()
        };
        select_text(ui, &field, end.chars().count());
    }
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        return Some(false);
    }
    if field.lost_focus() {
        let changed = match edit {
            Edit::Rename(old, new) => old != new && !new.trim().is_empty(),
            Edit::Create(s) => !s.trim().is_empty(),
            Edit::Delete(_) => false,
        };
        return Some(changed);
    }
    None
}
pub(super) struct View<'a> {
    pub host: &'a str,
    pub keys: &'a [(String, u8)],
    pub id: egui::Id,
    pub can_edit: bool,
}
impl Browser {
    pub fn pane(&mut self, ui: &mut Ui, right: bool, view: &View<'_>) -> Option<Cmd> {
        let (pane, other) = if right {
            (&mut self.remote, &self.local)
        } else {
            (&mut self.local, &self.remote)
        };
        let area = ui.available_rect_before_wrap();
        if ui.rect_contains_pointer(area) && ui.input(|i| i.pointer.any_pressed()) {
            self.right = right;
        }
        let active = self.right == right;
        let accent = ui.visuals().hyperlink_color;
        let border = ui.visuals().widgets.noninteractive.bg_stroke;
        ui.painter().rect(
            area,
            5.,
            ui.visuals().extreme_bg_color,
            if active {
                egui::Stroke::new(1., accent)
            } else {
                border
            },
            egui::StrokeKind::Inside,
        );
        ui.spacing_mut().item_spacing.y = 1.;
        let head = if right {
            tr!("REMOTE", "UZAK")
        } else {
            tr!("THIS COMPUTER", "BU BİLGİSAYAR")
        };
        ui.horizontal(|ui| {
            ui.add_space(4.);
            let (r, _) = ui.allocate_exact_size(egui::vec2(17., 22.), egui::Sense::hover());
            (if right {
                Symbol::Connect
            } else {
                Symbol::Folder
            })
            .draw(ui.painter(), r.center(), accent);
            let text = if right && !view.host.is_empty() {
                format!("{head}  ·  {}", view.host)
            } else {
                head.to_string()
            };
            ui.add(
                egui::Label::new(
                    egui::RichText::new(text)
                        .strong()
                        .size(13.)
                        .color(if active {
                            accent
                        } else {
                            ui.visuals().text_color()
                        }),
                )
                .truncate(),
            )
            .on_hover_text(view.host);
        });
        let mut cmd = pane.nav(ui, right);
        if ui.rect_contains_pointer(area) {
            if ui.input(|i| i.pointer.button_pressed(egui::PointerButton::Extra1)) {
                cmd = Some(Cmd::Back);
            }
            if ui.input(|i| i.pointer.button_pressed(egui::PointerButton::Extra2)) {
                cmd = Some(Cmd::Forward);
            }
        }
        let widths = columns((ui.available_width() - 12.).max(60.), pane);
        header(ui, pane, widths);
        let mut body = ui.available_rect_before_wrap();
        body.max.y -= 24.;
        let row_h = f32::from(self.density).mul_add(3., 25.);
        let parent = usize::from(pane.parent(right).is_some());
        let edit = self
            .dialog
            .as_mut()
            .filter(|(side, _)| *side == right)
            .map(|(_, e)| e);
        let creating = usize::from(matches!(edit, Some(Edit::Create(_))));
        let offset = parent + creating;
        let drag = egui::DragAndDrop::payload::<Drag>(ui.ctx()).filter(|d| d.id == view.id);
        let same = drag.as_ref().is_some_and(|d| d.right == right);
        let cut = ui.input(|i| !i.modifiers.ctrl && (same || i.modifiers.shift));
        let dragging = drag.is_some();
        let over = dragging && ui.rect_contains_pointer(body);
        let release = over && ui.input(|i| i.pointer.primary_released());
        let mut drop_path = display(&pane.path);
        let mut hit_dir = false;
        if release && !same {
            cmd = Some(Cmd::Drop(None, cut));
        }
        let scroll = egui::ScrollArea::vertical()
            .id_salt((&pane.path, right))
            .max_height(body.height().max(1.))
            .auto_shrink([false; 2]);
        ui.spacing_mut().item_spacing.y = 0.;
        let mut edit = edit;
        let mut scroll = scroll;
        if let Some(pos) = pane.seek.take() {
            scroll = scroll.vertical_scroll_offset(
                ((pos + offset) as f32)
                    .mul_add(row_h, -(body.height() * 0.45))
                    .max(0.),
            );
        }
        let nrows = pane.rows.len() + offset;
        let draw_rows = |ui: &mut Ui, range: std::ops::Range<usize>| {
            if over && let Some(mouse) = ui.input(|i| i.pointer.hover_pos()) {
                let speed = if mouse.y < body.top() + 24. {
                    9.
                } else if mouse.y > body.bottom() - 24. {
                    -9.
                } else {
                    0.
                };
                if speed != 0. {
                    ui.scroll_with_delta(egui::vec2(0., speed));
                    ui.ctx().request_repaint();
                }
            }
            for pos in range {
                let dims = egui::vec2(ui.available_width(), row_h);
                if pos < parent {
                    let (rect, r) = ui.allocate_exact_size(dims, egui::Sense::click());
                    let up = same
                        && over
                        && ui.rect_contains_pointer(rect)
                        && pane.parent(right).is_some_and(|path| path != "/");
                    if up {
                        hit_dir = true;
                        drop_path = display(&pane.parent(right).unwrap_or_default());
                        if release {
                            cmd = Some(Cmd::Relocate(None, cut));
                        }
                    }
                    if up || r.hovered() {
                        ui.painter()
                            .rect_filled(rect, 2., ui.visuals().widgets.hovered.bg_fill);
                    }
                    Symbol::Folder.draw(
                        ui.painter(),
                        rect.left_center() + egui::vec2(12., 0.),
                        accent,
                    );
                    ui.painter().text(
                        rect.left_center() + egui::vec2(25., 0.),
                        Align2::LEFT_CENTER,
                        tr!("..  Parent folder", "..  Üst klasör"),
                        FontId::proportional(13.),
                        ui.visuals().weak_text_color(),
                    );
                    if r.clicked() && view.can_edit {
                        cmd = Some(Cmd::Up);
                    }
                    continue;
                }
                let index = pos.checked_sub(offset).map(|n| pane.rows[n]);
                if let Some(edit) = edit.as_deref_mut()
                    && (index.is_none()
                        || matches!(edit,Edit::Rename(name,_) if index.is_some_and(|i|*name==pane.entries[i].name)))
                {
                    let (mut rect, _) = ui.allocate_exact_size(dims, egui::Sense::hover());
                    rect.min.x += 22.;
                    if let Some(ok) = editor(
                        ui,
                        rect,
                        edit,
                        std::mem::take(&mut self.edit_focus),
                        index.is_some_and(|n| !pane.entries[n].dir),
                    ) {
                        self.edit_done = Some(ok);
                    }
                    continue;
                }
                let Some(i) = index else { continue };
                let (rect, r) = ui.allocate_exact_size(dims, egui::Sense::click_and_drag());
                let hit = over
                    && ui.rect_contains_pointer(rect)
                    && pane.entries[i].dir
                    && !(same && pane.selected.contains(&i));
                if hit {
                    hit_dir = true;
                    drop_path = display(&super::transfer::child(&pane.path, &pane.entries[i].name));
                    if release {
                        cmd = Some(if same {
                            Cmd::Relocate(Some(i), cut)
                        } else {
                            Cmd::Drop(Some(i), cut)
                        });
                    } else if let Some((side, n, time)) = self.hover
                        && side == right
                        && n == i
                    {
                        if !same && time.elapsed().as_millis() >= 700 {
                            self.hover = None;
                            pane.address.clone_from(&drop_path);
                            cmd = Some(Cmd::Go);
                        }
                    } else {
                        self.hover = Some((right, i, Instant::now()));
                    }
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(80));
                }
                if view.can_edit
                    && (r.clicked()
                        || ((r.secondary_clicked() || r.drag_started())
                            && !pane.selected.contains(&i)))
                {
                    self.right = right;
                    r.request_focus();
                    pane.focus = Some(r.id);
                    pane.select(pos - offset, ui.input(|i| i.modifiers));
                }
                if view.can_edit && r.double_clicked() && pane.entries[i].dir {
                    cmd = Some(Cmd::Open);
                }
                if pane.path != "/" && view.can_edit {
                    r.dnd_set_drag_payload(Drag {
                        right,
                        id: view.id,
                        count: pane.selected.len(),
                    });
                    crate::menu::context_menu(&r, |ui| {
                        if let Some(c) = menu(ui, right, pane, false, view.keys, &other.view.target)
                        {
                            cmd = Some(c);
                        }
                    });
                }
                let item = &pane.entries[i];
                let selected = pane.selected.contains(&i);
                let ink = if hit || selected && active {
                    ui.visuals().selection.stroke.color
                } else {
                    ui.visuals().text_color()
                };
                let faded = self.cut.as_ref().is_some_and(|c| {
                    c.right == right && c.dir == pane.path && c.names.contains(&item.name)
                });
                let ink = if faded { ink.gamma_multiply(0.55) } else { ink };
                if selected || hit || r.hovered() {
                    let fill = if hit || selected && active {
                        ui.visuals().selection.bg_fill
                    } else if selected {
                        accent.gamma_multiply(0.16)
                    } else {
                        ui.visuals().widgets.hovered.bg_fill
                    };
                    ui.painter().rect_filled(rect, 2., fill);
                }
                if pane.different.contains(&i) {
                    ui.painter().vline(
                        rect.left() + 2.,
                        rect.y_range(),
                        egui::Stroke::new(3., ui.visuals().warn_fg_color),
                    );
                }
                let center = rect.left_center() + egui::vec2(12., 0.);
                if let Some(icon) = self.icons.for_entry(&item.name, item.dir) {
                    ui.painter().image(
                        icon,
                        egui::Rect::from_center_size(center, egui::vec2(16., 16.)),
                        egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
                        if faded {
                            Color32::from_white_alpha(110)
                        } else {
                            Color32::WHITE
                        },
                    );
                } else {
                    (if item.dir {
                        Symbol::Folder
                    } else {
                        Symbol::Document
                    })
                    .draw(ui.painter(), center, ink);
                }
                let mut x = rect.left();
                for (n, width) in widths.iter().copied().enumerate() {
                    if width <= 0. {
                        continue;
                    }
                    let text = match n {
                        0 => item.name.clone(),
                        1 if item.dir => String::new(),
                        1 => size(item.size),
                        2 => item.kind(),
                        _ => stamp(item.modified),
                    };
                    let clip = egui::Rect::from_min_size(
                        egui::pos2(x, rect.top()),
                        egui::vec2(width, row_h),
                    );
                    let (pos, align) = cell(clip, n);
                    let painter = ui.painter().with_clip_rect(clip.intersect(ui.clip_rect()));
                    let font = FontId::proportional(if n == 0 { 13.5 } else { 12. });
                    if n == 0 {
                        let galley = painter.layout_no_wrap(text.clone(), font.clone(), ink);
                        if galley.size().x > width - 30. {
                            painter
                                .with_clip_rect(
                                    egui::Rect::from_min_max(
                                        clip.min,
                                        clip.max - egui::vec2(18., 0.),
                                    )
                                    .intersect(ui.clip_rect()),
                                )
                                .galley(pos - egui::vec2(0., galley.size().y / 2.), galley, ink);
                            painter.text(
                                clip.right_center(),
                                Align2::RIGHT_CENTER,
                                "… ",
                                font,
                                ink,
                            );
                        } else {
                            painter.text(pos, align, text, font, ink);
                        }
                    } else {
                        painter.text(pos, align, text, font, ink);
                    }
                    x += width;
                }
                r.on_hover_text(format!(
                    "{}  ·  {}  {}",
                    item.name,
                    item.kind(),
                    stamp(item.modified)
                ));
            }
        };
        let out = scroll.show_rows(ui, row_h, nrows, draw_rows);
        if !hit_dir && self.hover.is_some_and(|handle| handle.0 == right) {
            self.hover = None;
        }
        let mut blank = body;
        blank.min.y += (row_h * (pane.rows.len() + offset) as f32 - out.state.offset.y).max(0.);
        if blank.height() > 1. && view.can_edit {
            let r = ui.interact(blank, ui.id().with("blank"), egui::Sense::click());
            if r.clicked() {
                pane.selected.clear();
            }
            crate::menu::context_menu(&r, |ui| {
                if let Some(c) = menu(ui, right, pane, true, view.keys, "") {
                    pane.selected.clear();
                    cmd = Some(c);
                }
            });
            if pane.rows.is_empty() {
                ui.painter().text(
                    blank.center(),
                    Align2::CENTER_CENTER,
                    if pane.entries.is_empty() {
                        tr!("Empty folder", "Klasör boş")
                    } else {
                        tr!("No matches", "Eşleşme yok")
                    },
                    FontId::proportional(13.),
                    ui.visuals().weak_text_color(),
                );
            }
        }
        if over && (!same || hit_dir) {
            ui.painter().rect_stroke(
                body,
                3.,
                egui::Stroke::new(2., accent),
                egui::StrokeKind::Inside,
            );
            if let Some(pt) = ui.input(|i| i.pointer.hover_pos()) {
                let src = if same { &*pane } else { other };
                let action = if cut {
                    tr!("Move", "Taşı")
                } else {
                    tr!("Copy", "Kopyala")
                };
                let info = format!(
                    "{action} · {}  ·  {}  →  {drop_path}",
                    src.selected.len(),
                    size(src.bytes())
                );
                egui::Area::new(view.id.with("target"))
                    .interactable(false)
                    .order(egui::Order::Tooltip)
                    .fixed_pos(pt + egui::vec2(13., 15.))
                    .show(ui.ctx(), |ui| {
                        egui::Frame::popup(ui.style()).show(ui, |ui| ui.label(info))
                    });
            }
        }
        if matches!(cmd, Some(Cmd::Drop(..) | Cmd::Relocate(..))) {
            egui::DragAndDrop::clear_payload(ui.ctx());
        }
        let mut status = format!("{} {}", pane.rows.len(), tr!("items", "öğe"));
        if !pane.selected.is_empty() {
            let _ = write!(
                status,
                "  ·  {} {}  ·  {}",
                pane.selected.len(),
                tr!("selected", "seçili"),
                size(pane.bytes())
            );
        }
        if self.compare {
            let _ = write!(
                status,
                "  ·  {} {}",
                pane.different.len(),
                tr!("different", "farklı")
            );
        }
        ui.painter().hline(body.x_range(), body.bottom(), border);
        ui.painter().text(
            egui::pos2(body.left() + 7., body.bottom() + 12.),
            Align2::LEFT_CENTER,
            status,
            FontId::proportional(12.),
            ui.visuals().weak_text_color(),
        );
        cmd
    }
}
impl Pane {
    fn bytes(&self) -> u64 {
        self.selected
            .iter()
            .filter_map(|i| self.entries.get(*i))
            .filter(|e| !e.dir)
            .fold(0u64, |s, e| s.saturating_add(e.size))
    }
}
