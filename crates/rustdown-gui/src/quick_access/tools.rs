use super::{Action, Board, Kind, Launcher, Rename, Slot, Sort};
use crate::menu::Symbol;
use egui::{Color32, RichText, Ui, vec2};

use std::sync::Arc;

pub(super) struct VisibleList {
    revision: u64,
    group: usize,
    query: String,
    filter: Option<Kind>,
    counts: [usize; Kind::ALL.len()],
    slots: Arc<[Slot]>,
}

pub(super) fn move_menu(
    ui: &mut Ui,
    board: &Board,
    source: Slot,
    multiple: bool,
    action: &mut Option<Action>,
) {
    for (i, g) in board.groups.iter().enumerate() {
        if (i != source.0 || multiple) && Symbol::Folder.row(ui, g.title(i)) {
            *action = Some(Action::Move(source, Slot(i, usize::MAX)));
        }
    }
    crate::menu::separator(ui);
    if Symbol::NewFolder.row(ui, tr!("New group…", "Yeni gruba taşı…")) {
        *action = Some(Action::Rename(Rename::Move(source)));
    }
    if Symbol::Expand.row(ui, tr!("Move to top", "En başa taşı")) {
        *action = Some(Action::Move(source, Slot(source.0, 0)));
    }
    if Symbol::Collapse.row(ui, tr!("Move to end", "En sona taşı")) {
        *action = Some(Action::Move(source, Slot(source.0, usize::MAX)));
    }
}
impl Launcher {
    pub(super) fn controls(&self, ui: &mut Ui, action: &mut Option<Action>) {
        let group = &self.board.groups[self.board.current];
        let ready = group
            .links
            .iter()
            .all(|item| self.catalog.kind(item).is_some());
        ui.add_enabled_ui(self.query.is_empty() && group.links.len() > 1, |ui| {
            ui.menu_button(tr!("↕ Sort", "↕ Sırala"), |ui| {
                ui.weak(group.title(self.board.current));
                for mode in Sort::ALL {
                    let enabled = ready || !matches!(mode, Sort::Type | Sort::Extension);
                    if ui
                        .add_enabled(enabled, egui::Button::new(mode.label()))
                        .on_disabled_hover_text(tr!(
                            "Reading shortcut types…",
                            "Kısayol türleri okunuyor…"
                        ))
                        .clicked()
                    {
                        *action = Some(Action::Sort(mode));
                        ui.close();
                    }
                }
            })
            .response
            .on_hover_text(tr!("Sort the whole group", "Grubun tamamını sırala"));
        });
        if ui
            .button(if self.board.list {
                tr!("Grid", "Simgeler")
            } else {
                tr!("List", "Liste")
            })
            .clicked()
        {
            *action = Some(Action::Layout);
        }
        if !self.undo.is_empty()
            && ui
                .button(tr!("↶ Undo", "↶ Geri al"))
                .on_hover_text("Ctrl+Z")
                .clicked()
        {
            *action = Some(Action::Undo);
        }
        if !self.redo.is_empty()
            && ui
                .button(tr!("↷ Redo", "↷ Yinele"))
                .on_hover_text("Ctrl+Y")
                .clicked()
        {
            *action = Some(Action::Redo);
        }
    }
    pub(super) fn visible_list(&mut self) -> ([usize; Kind::ALL.len()], Arc<[Slot]>) {
        let revision = self.catalog.revision;
        let group = self.board.current;
        if self.cached_list.as_ref().is_none_or(|c| {
            c.revision != revision
                || c.group != group
                || c.filter != self.filter
                || c.query != self.query
        }) {
            self.cached_list = None;
        }
        if let Some(c) = &self.cached_list {
            return (c.counts, c.slots.clone());
        }
        let base = self.search_results();
        let mut counts = [0_usize; Kind::ALL.len()];
        for &s in &base {
            if let Some(k) = self.board.link(s).and_then(|item| self.catalog.kind(item)) {
                counts[k as usize] += 1;
            }
        }
        if self.filter.is_some_and(|k| counts[k as usize] == 0) {
            self.filter = None;
        }
        let slots = self.filter_results(base).into();
        let c = self.cached_list.insert(VisibleList {
            revision,
            group,
            query: self.query.clone(),
            filter: self.filter,
            counts,
            slots,
        });
        (c.counts, c.slots.clone())
    }
    pub(super) fn actions(&mut self, ui: &mut Ui, action: &mut Option<Action>) -> Arc<[Slot]> {
        let (counts, visible) = self.visible_list();
        ui.scope(|ui| {
            if self.edit.is_some() {
                ui.disable();
            }
            ui.horizontal_wrapped(|ui| {
                ui.set_min_height(30.);
                ui.spacing_mut().button_padding = vec2(8., 4.);
                ui.spacing_mut().item_spacing.x = 6.;
                if self.selecting {
                    let n = self.selected.len();
                    ui.strong(format!("{n} {}", tr!("selected", "seçili")));
                    ui.separator();
                    if ui
                        .button(tr!("Select all", "Tümünü seç"))
                        .on_hover_text("Ctrl+A")
                        .clicked()
                    {
                        self.selected = visible.iter().copied().collect();
                        self.anchor = self.selected.first().copied();
                    }
                    if ui.button(tr!("Invert", "Tersini seç")).clicked() {
                        self.selected = visible
                            .iter()
                            .copied()
                            .filter(|s| !self.selected.contains(s))
                            .collect();
                        self.anchor = None;
                    }
                    if let Some(first) = self.selected.first().copied() {
                        ui.menu_button(tr!("Move to", "Taşı"), |ui| {
                            move_menu(ui, &self.board, first, n > 1, action);
                        });
                        if ui
                            .button(tr!("＋ Group from selection", "＋ Seçimden grup"))
                            .clicked()
                        {
                            *action = Some(Action::Rename(Rename::Move(first)));
                        }
                        let red = if ui.visuals().dark_mode {
                            Color32::from_rgb(255, 149, 139)
                        } else {
                            Color32::from_rgb(183, 42, 36)
                        };
                        if ui
                            .button(RichText::new(tr!("Remove", "Kaldır")).color(red))
                            .on_hover_text(tr!(
                                "Delete · Original files stay on disk",
                                "Delete · Asıl dosyalar bilgisayarda kalır"
                            ))
                            .clicked()
                        {
                            *action = Some(Action::Remove(first));
                        }
                    }
                    if ui
                        .button(tr!("Done", "Bitti"))
                        .on_hover_text("Esc")
                        .clicked()
                    {
                        self.clear_selection();
                    }
                } else {
                    if ui
                        .button(tr!("☑ Select", "☑ Seç"))
                        .on_hover_text(tr!(
                            "Ctrl+click to toggle, Shift+click for a range",
                            "Ctrl+tık ile tek tek, Shift+tık ile aralık seç"
                        ))
                        .clicked()
                    {
                        self.selecting = true;
                    }
                    ui.separator();
                    let label = self
                        .filter
                        .map_or_else(|| tr!("All types", "Tüm türler"), Kind::title);
                    ui.menu_button(label, |ui| {
                        if ui
                            .selectable_label(self.filter.is_none(), tr!("All types", "Tüm türler"))
                            .clicked()
                        {
                            self.filter = None;
                            ui.close();
                        }
                        for k in Kind::ALL {
                            let n = counts[k as usize];
                            if n > 0
                                && ui
                                    .selectable_label(
                                        self.filter == Some(k),
                                        format!("{}    {n}", k.title()),
                                    )
                                    .clicked()
                            {
                                self.filter = Some(k);
                                ui.close();
                            }
                        }
                    });
                    ui.weak(format!("{} {}", visible.len(), tr!("items", "öğe")));
                    if !self.message.is_empty() {
                        ui.separator();
                        ui.add(egui::Label::new(RichText::new(&self.message).weak()).truncate())
                            .on_hover_text(&self.message);
                    }
                }
            });
        });
        visible
    }
}
