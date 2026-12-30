use super::{Request, model::masked};
use crate::{
    explorer::SidebarTab,
    menu::{self, Symbol},
    remote::{Remote, vault, work::directory},
};
use egui::{Key, Modifiers, Ui};
use std::collections::HashSet;
impl Remote {
    pub(crate) fn api_tools(&mut self, ui: &mut Ui, tab: SidebarTab) {
        ui.strong("API");
        if ui
            .button("＋")
            .on_hover_text(tr!("New request", "Yeni istek"))
            .clicked()
        {
            self.api.new = Some(Request {
                group: self.api.group.clone(),
                ..Request::default()
            });
        }
        if ui
            .button("＋ ▱")
            .on_hover_text(tr!("New folder", "Yeni klasör"))
            .clicked()
        {
            directory::new_root(ui, tab);
        }
    }
    pub(super) fn save_api(&mut self, id: u64) -> bool {
        let Some(page) = self.api.tabs.get(&id) else {
            return false;
        };
        let mut req = page.req.clone();
        if !req.group.is_empty() && !self.work.book.ftp_groups.folders.contains(&req.group) {
            req.group.clear();
        }
        req.remember = page.remember;
        if !page.remember {
            req.secret.clear();
            for pair in req.vars.iter_mut().flatten() {
                pair.value.clear();
            }
            for h in &mut req.headers {
                if !matches!(
                    h.name.to_ascii_lowercase().as_str(),
                    "content-type" | "accept" | "accept-language"
                ) {
                    h.value.clear();
                }
            }
        }
        let old = self.work.book.api.clone();
        if let Some(prev) = self
            .work
            .book
            .api
            .entries
            .iter_mut()
            .find(|v| v.id == req.id)
        {
            *prev = req;
        } else {
            self.work.book.api.entries.push(req);
        }
        let ok = self.save();
        if !ok {
            self.work.book.api = old;
        }
        if let Some(p) = self.api.tabs.get_mut(&id) {
            if ok {
                p.req.remember = p.remember;
                p.base = p.req.clone();
                p.message = tr!("Saved in vault", "Kasaya kaydedildi").into();
            } else {
                p.message.clone_from(&self.message);
            }
        }
        ok
    }
    pub(crate) fn api_sidebar(&mut self, ui: &mut Ui) {
        let a = &mut self.api;
        let library = &mut self.work.book.api;
        crate::explorer_ui::name_filter(ui, ui.id().with("api-filter"), &mut a.search, None);
        let q = crate::notes::fold(a.search.trim());
        let mut paths = vec![String::new()];
        paths.extend(self.work.book.ftp_groups.folders.iter().cloned());
        directory::sort_paths(ui, &mut paths);
        let mut visible = Vec::new();
        let mut drag = None;
        let mut range = None;
        let mut all = false;
        let mut changed = false;
        let mut hidden = HashSet::new();
        let mut move_to = None;
        let mut edit = None;
        let opening_edit = a.edit.is_none();
        if !a.message.is_empty() {
            ui.colored_label(ui.visuals().error_fg_color, &a.message);
        }
        egui::ScrollArea::vertical()
            .id_salt("api-requests")
            .show(ui, |ui| {
                directory::scroll_drag(ui);
                ui.spacing_mut().item_spacing.y = 1.;
                for g in &paths {
                    if !g.is_empty() {
                        if hidden.contains(g.rsplit_once('/').map_or("", |v| v.0)) {
                            hidden.insert(g.clone());
                            continue;
                        }
                        let closed = q.is_empty() && library.closed.contains(g);
                        let (r, add) = ui
                            .push_id(g, |ui| directory::folder(ui, g, closed, a.group == *g))
                            .inner;
                        if r.clicked() {
                            a.group.clone_from(g);
                            if !library.closed.remove(g) {
                                library.closed.insert(g.clone());
                            }
                            changed = true;
                        }
                        if add {
                            a.new = Some(Request {
                                group: g.clone(),
                                ..Request::default()
                            });
                        }
                        if closed {
                            hidden.insert(g.clone());
                            continue;
                        }
                    }
                    for req in library.entries.iter().filter(|v| v.group == *g) {
                        let line = format!("{}   {}", req.method, req.label());
                        if !q.is_empty()
                            && !crate::notes::fold(&format!("{line} {} {g}", masked(&req.url)))
                                .contains(&q)
                        {
                            continue;
                        }
                        let id = &req.id;
                        let selected = a.selection.contains(id);
                        let r = ui
                            .push_id(id, |ui| {
                                let space = if g.is_empty() {
                                    0.
                                } else {
                                    (g.matches('/').count() + 1) as f32 * 14.
                                };
                                ui.horizontal(|ui| {
                                    ui.add_space(space);
                                    let color = if selected {
                                        ui.visuals().selection.stroke.color
                                    } else {
                                        ui.visuals().hyperlink_color
                                    };
                                    ui.add_sized(
                                        [ui.available_width(), 27.],
                                        egui::Button::selectable(
                                            selected,
                                            egui::RichText::new(line).color(color),
                                        )
                                        .truncate()
                                        .sense(egui::Sense::click_and_drag()),
                                    )
                                })
                                .inner
                            })
                            .inner
                            .on_hover_text(masked(&req.url));
                        let m = ui.input(|i| i.modifiers);
                        if r.clicked() || r.secondary_clicked() || r.drag_started() {
                            r.request_focus();
                            if r.clicked() && m.shift {
                                range = Some(visible.len());
                            } else if r.clicked() && m.ctrl {
                                if !a.selection.remove(id) {
                                    a.selection.insert(id.clone());
                                }
                            } else if r.clicked() || !selected {
                                a.selection = HashSet::from([id.clone()]);
                                a.anchor.clone_from(id);
                            }
                            if r.clicked() && !m.ctrl && !m.shift {
                                a.open = Some(id.clone());
                                a.preview_requested = !r.double_clicked();
                            }
                        }
                        if r.drag_started() {
                            drag = Some(r.clone());
                        }
                        if r.has_focus() && !egui::Popup::is_any_open(ui.ctx()) && a.edit.is_none()
                        {
                            if ui.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::A)) {
                                all = true;
                            }
                            if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) {
                                a.open = Some(id.clone());
                            }
                            if crate::explorer_ui::rename_key(&r) {
                                a.edit = Some((id.clone(), req.label(), false));
                            }
                            if crate::explorer_ui::delete_key(&r) {
                                a.edit = Some((id.clone(), req.label(), true));
                            }
                        }
                        menu::context_menu(&r, |ui| {
                            if Symbol::Open.row(ui, tr!("Open", "Aç")) {
                                a.open = Some(id.clone());
                            }
                            if req.method == "GET"
                                && Symbol::View.row(ui, tr!("Measure site", "Siteyi ölç"))
                            {
                                a.measure = Some(id.clone());
                            }
                            if Symbol::Duplicate.row(ui, tr!("Duplicate", "Çoğalt")) {
                                a.new = Some(Request {
                                    id: vault::unique(),
                                    name: format!("{} (2)", req.label()),
                                    ..req.clone()
                                });
                            }
                            if Symbol::Rename.key(ui, tr!("Rename", "Yeniden adlandır"), "F2", true)
                            {
                                a.edit = Some((id.clone(), req.label(), false));
                            }
                            menu::submenu(ui, tr!("Move to folder", "Klasöre taşı"), |ui| {
                                for folder in &paths {
                                    if Symbol::Folder
                                        .row(ui, if folder.is_empty() { "/" } else { folder })
                                    {
                                        move_to = Some(folder.clone());
                                    }
                                }
                            });
                            menu::separator(ui);
                            if Symbol::Copy.row(ui, tr!("Copy masked cURL", "Maskeli cURL kopyala"))
                            {
                                ui.ctx().copy_text(req.curl());
                            }
                            if Symbol::Delete.key(ui, tr!("Delete", "Sil"), "Delete", true) {
                                a.edit = Some((id.clone(), req.label(), true));
                            }
                        });
                        visible.push(id.clone());
                    }
                }
                if !library.history.is_empty() {
                    ui.separator();
                    egui::CollapsingHeader::new(tr!("History", "Geçmiş"))
                        .default_open(false)
                        .show(ui, |ui| {
                            for line in &library.history {
                                ui.small(line);
                            }
                        });
                }
            });
        if all {
            a.selection = visible.iter().cloned().collect();
        }
        if let Some(end) = range {
            let start = visible.iter().position(|v| *v == a.anchor).unwrap_or(end);
            a.selection = visible[start.min(end)..=start.max(end)]
                .iter()
                .cloned()
                .collect();
        }
        if let Some(r) = drag {
            let ids: Vec<_> = visible
                .iter()
                .filter(|v| a.selection.contains(*v))
                .cloned()
                .collect();
            directory::drag_api(&r, &ids);
        }
        if let Some((id, name, delete)) = &mut a.edit {
            use crate::dialog::{self, Role};
            let mut enter = false;
            let choice = dialog::show(
                ui.ctx(),
                "api-name",
                if *delete {
                    tr!("Delete request?", "İstek silinsin mi?")
                } else {
                    tr!("Rename", "Yeniden adlandır")
                },
                |ui| {
                    if *delete {
                        ui.label(&*name);
                    } else {
                        dialog::field_label(ui, tr!("Request name", "İstek adı"));
                        enter = crate::explorer_ui::label_input(ui, name, opening_edit);
                    }
                },
                &[
                    if *delete {
                        (tr!("Delete", "Sil"), Role::Destructive)
                    } else {
                        (tr!("Save", "Kaydet"), Role::Primary)
                    },
                    (tr!("Cancel", "Vazgeç"), Role::Secondary),
                ],
                Some(1),
            );
            if (choice == Some(0) || (enter && choice.is_none())) && !name.trim().is_empty() {
                edit = Some((id.clone(), name.clone(), *delete));
            }
            if choice == Some(1) || edit.is_some() {
                a.edit = None;
            }
        }
        if changed {
            self.work.mark_api_dirty();
        }
        if edit.is_some() || move_to.is_some() {
            let old = self.work.book.api.clone();
            let a = &mut self.api;
            self.work.book.api.entries.retain_mut(|req| {
                if let Some((id, name, delete)) = &edit
                    && req.id == *id
                {
                    if *delete {
                        return false;
                    }
                    req.name.clone_from(name);
                }
                if let Some(g) = &move_to
                    && a.selection.contains(&req.id)
                    && visible.contains(&req.id)
                {
                    req.group.clone_from(g);
                }
                true
            });
            if self.save() {
                if let Some((id, name, delete)) = edit {
                    for p in self.api.tabs.values_mut().filter(|p| p.req.id == id) {
                        if delete {
                            p.req.id = vault::unique();
                            p.base.id.clone_from(&p.req.id);
                        } else {
                            p.req.name.clone_from(&name);
                            p.base.name.clone_from(&name);
                        }
                    }
                }
            } else {
                self.work.book.api = old;
                self.api.message.clone_from(&self.message);
            }
        }
    }
}
