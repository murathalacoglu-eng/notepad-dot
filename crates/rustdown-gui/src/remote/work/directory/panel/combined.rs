use super::{
    ALL, API, Action, Arc, DB, FTP, HashSet, Id, Index, Remote, SSH, SidebarTab, Symbol, Ui, View,
    drop, egui, fold, folder, key, parent, scope, send, sort_paths, title, tree,
};
use crate::groups::Kind;
use crate::ui_style::controls::Controls as _;
impl Remote {
    fn online_set(&self) -> HashSet<String> {
        self.views
            .keys()
            .map(|id| key(FTP, id))
            .chain(self.ssh.online_ids().iter().map(|id| key(SSH, id)))
            .chain(self.db_online_ids().iter().map(|id| key(DB, id)))
            .chain(
                self.work
                    .sessions
                    .values()
                    .filter(|s| s.ready)
                    .map(|s| key(s.profile.kind.index(), &s.profile.id)),
            )
            .collect()
    }
    pub(crate) fn directory_bar(&mut self, ui: &mut Ui, tab: SidebarTab) -> bool {
        let base = scope(tab);
        let online = self.online_set();
        if self
            .work
            .organizer
            .cache
            .as_ref()
            .is_none_or(|c| c.online != online)
        {
            self.work.organizer.cache = Some(Arc::new(Index::build(self, online)));
        }
        let organizer = &mut self.work.organizer;
        let Some(data) = organizer.cache.clone() else {
            return false;
        };
        let d = &data.directory;
        let mut combined = organizer.all == Some(base);
        let i = if combined { ALL } else { base };
        let dragging = drop::active(ui);
        let bar = ui.horizontal(|ui| {
            if dragging {
                drop::root(ui, i, d);
                return;
            }

            ui.spacing_mut().item_spacing.x = 3.;
            if ui.selectable_label(!combined, title(base)).clicked() {
                combined = false;
            }
            if ui
                .selectable_label(combined, tr!("All", "Tümü"))
                .on_hover_text(title(ALL))
                .clicked()
            {
                combined = true;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.menu_button("⋯", |ui| {
                    crate::menu::popup_style(ui.style_mut());
                    for (k, (mut val, label)) in [
                        (
                            !d.hide_empty[i],
                            tr!("Show empty folders", "Boş klasörleri göster"),
                        ),
                        (
                            !d.hide_counts[i],
                            tr!("Show counts", "Bağlantı sayılarını göster"),
                        ),
                        (
                            d.favorites_first,
                            tr!("Favorites first", "Favorileri üstte göster"),
                        ),
                        (
                            d.follow,
                            tr!(
                                "Follow folder across tabs",
                                "Sekmeler arasında klasörü takip et"
                            ),
                        ),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        if ui.check(&mut val, label).changed() {
                            send(ui.ctx(), i, Action::Toggle(k));
                            ui.close();
                        }
                    }
                    if i != API {
                        ui.check(
                            &mut organizer.online[i],
                            tr!("Connected only", "Yalnızca bağlı olanlar"),
                        );
                    }
                    crate::menu::separator(ui);
                    if Symbol::NewFolder.row(ui, tr!("New folder", "Yeni klasör")) {
                        send(ui.ctx(), i, Action::New(String::new()));
                    }
                    if Symbol::Expand.row(ui, tr!("Expand all", "Tümünü genişlet")) {
                        send(ui.ctx(), i, Action::Expand(true));
                    }
                    if Symbol::Collapse.row(ui, tr!("Collapse all", "Tümünü daralt")) {
                        send(ui.ctx(), i, Action::Expand(false));
                    }
                    if organizer.clipboard.is_some()
                        && Symbol::Paste.row(ui, tr!("Paste at root", "Ana listeye yapıştır"))
                    {
                        send(ui.ctx(), i, Action::Paste(String::new()));
                    }
                    if Symbol::Undo.key(
                        ui,
                        tr!("Undo folder change", "Klasör işlemini geri al"),
                        "Ctrl+Z",
                        !organizer.undo.is_empty(),
                    ) {
                        send(ui.ctx(), i, Action::Undo);
                    }
                });
                if !d.nodes.is_empty()
                    && ui.available_width() > 55.
                    && let Some(open) = crate::explorer_ui::tree_controls(ui, false)
                {
                    send(ui.ctx(), i, Action::Expand(open));
                }
                if organizer.online[i]
                    && ui
                        .small_button("● ×")
                        .on_hover_text(tr!("Clear filter", "Filtreyi temizle"))
                        .clicked()
                {
                    organizer.online[i] = false;
                }
            });
        });
        if !dragging {
            drop::remember_height(ui, i, bar.response.rect.height());
        }
        if combined {
            organizer.all = Some(base);
        } else if organizer.all == Some(base) {
            organizer.all = None;
        }
        let i = if combined { ALL } else { base };
        let frame = ui.ctx().cumulative_frame_nr();
        let just_opened = organizer.last[i].is_none_or(|prev| frame.saturating_sub(prev) > 1);
        if just_opened && let Some(panel) = self.work.panels.get_mut(i) {
            panel.history = false;
        }
        let follow = just_opened
            && d.follow
            && !organizer.group.is_empty()
            && d.nodes.contains_key(&organizer.group);
        let scroll = if follow {
            organizer.group.clone()
        } else {
            String::new()
        };
        organizer.last[i] = Some(frame);
        let view = View {
            scope: i,
            data,
            online: organizer.online[i],
            scroll: scroll.clone(),
        };

        ui.data_mut(|t| t.insert_temp(Id::new("connection-directory"), view.clone()));
        if !organizer.error.is_empty() && !organizer.modal() {
            ui.colored_label(ui.visuals().error_fg_color, &organizer.error);
        }
        if follow {
            self.focus_group(i, &scroll);
        }
        if combined {
            self.combined(ui, &view);
        }
        combined
    }
    fn combined(&mut self, ui: &mut Ui, view: &View) {
        let organizer = &mut self.work.organizer;
        crate::explorer_ui::name_filter(
            ui,
            ui.id().with("all-search"),
            &mut organizer.search,
            None,
        );
        let q = fold(organizer.search.trim());
        let mut paths = vec![String::new()];
        paths.extend(view.data.directory.nodes.keys().cloned());
        sort_paths(ui, &mut paths);
        let mut hidden = HashSet::new();
        let mut open = None;
        let mut order = Vec::new();
        let mut range = None;
        let mut select_all = false;
        let mut dragging = None;
        let mut matches = HashSet::new();
        if !q.is_empty() {
            for (g, items) in &view.data.items {
                if items.iter().any(|item| fold(&item.label).contains(&q)) || fold(g).contains(&q) {
                    let mut p = g.as_str();
                    while !p.is_empty() {
                        matches.insert(p);
                        p = parent(p);
                    }
                }
            }
        }
        egui::ScrollArea::vertical()
            .id_salt("all-tree")
            .show(ui, |ui| {
                super::scroll_drag(ui);
                ui.spacing_mut().item_spacing.y = 0.;
                for g in paths {
                    let mut depth = 0;
                    if !g.is_empty() {
                        if hidden.contains(parent(&g)) {
                            hidden.insert(g);
                            continue;
                        }
                        if !q.is_empty() && !matches.contains(g.as_str()) && !fold(&g).contains(&q)
                        {
                            continue;
                        }
                        depth = g.matches('/').count() + 1;
                        let closed =
                            q.is_empty() && self.work.book.directory.all_closed.contains(&g);
                        let (r, _) = ui
                            .push_id(&g, |ui| folder(ui, &g, closed, organizer.group == g))
                            .inner;
                        if r.has_focus()
                            && ui.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::A))
                        {
                            select_all = true;
                        }
                        if r.clicked() {
                            if closed {
                                self.work.book.directory.all_closed.remove(&g);
                            } else {
                                self.work.book.directory.all_closed.insert(g.clone());
                            }
                            self.work.dirty = true;
                        }
                        if closed {
                            hidden.insert(g);
                            continue;
                        }
                    }
                    let Some(items) = view.data.items.get(&g) else {
                        continue;
                    };
                    for item in items {
                        let id = key(item.scope, &item.id);
                        let live = view.data.online.contains(&id);
                        if view.online && !live
                            || !q.is_empty()
                                && !fold(&g).contains(&q)
                                && !fold(&item.label).contains(&q)
                        {
                            continue;
                        }
                        let node = match item.scope {
                            FTP => tree::Node::Entry(Kind::Ftp, live),
                            SSH => tree::Node::Entry(Kind::Ssh, live),
                            DB => tree::Node::Database(true, live),
                            API => tree::Node::Host(crate::remote::work::Kind::Browser, false),
                            i => tree::Node::Host(super::KINDS[i], live),
                        };
                        let selected = organizer.selected.contains(&id);
                        let r = ui
                            .push_id(&id, |ui| {
                                tree::row_detail(
                                    ui,
                                    node,
                                    depth,
                                    &item.label,
                                    selected,
                                    Some(title(item.scope)),
                                )
                            })
                            .inner;
                        if r.has_focus()
                            && ui.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::A))
                        {
                            select_all = true;
                        }
                        if r.clicked() || r.drag_started() {
                            r.request_focus();
                            let m = ui.input(|s| s.modifiers);
                            if r.clicked()
                                && m.shift
                                && let Some(anchor) = &organizer.anchor
                            {
                                range = Some((anchor.clone(), order.len()));
                            } else if r.clicked() && m.ctrl && selected {
                                organizer.selected.remove(&id);
                            } else if !r.drag_started() || !selected {
                                if !m.ctrl {
                                    organizer.selected.clear();
                                }
                                organizer.selected.insert(id.clone());
                                organizer.anchor = Some(id.clone());
                            }
                            organizer.group.clone_from(&g);
                        }
                        // egui counts rapid clicks on different widgets together.
                        // Only two clicks on this exact account can open a session.
                        if r.clicked() && ui.input(|s| s.modifiers.is_none()) {
                            let last = ui.id().with("combined-last-account");
                            let previous = ui.data_mut(|d| d.remove_temp::<String>(last));
                            if selected
                                && previous.as_ref() == Some(&id)
                                && (r.double_clicked() || r.triple_clicked())
                            {
                                open = Some(item);
                            } else {
                                ui.data_mut(|d| d.insert_temp(last, id.clone()));
                            }
                        }
                        if r.drag_started() {
                            dragging = Some((r, g.clone()));
                        }
                        order.push(id);
                    }
                }
            });
        if select_all {
            organizer.selected = order.iter().cloned().collect();
            organizer.anchor = order.first().cloned();
            ui.ctx().request_repaint();
        } else if let Some((anchor, end)) = range {
            let start = order.iter().position(|id| id == &anchor).unwrap_or(end);
            organizer.selected = order[start.min(end)..=start.max(end)]
                .iter()
                .cloned()
                .collect();
        }
        // Freeze the visible selection on pointer-down. Expanding a target must
        // neither add its hidden children nor drop the original selection.
        if let Some((response, source)) = dragging {
            let keys: Vec<_> = order
                .into_iter()
                .filter(|id| organizer.selected.contains(id))
                .collect();
            let same = view.data.items.get(&source).is_some_and(|items| {
                items
                    .iter()
                    .filter(|x| organizer.selected.contains(&key(x.scope, &x.id)))
                    .count()
                    == keys.len()
            });
            if !keys.is_empty() {
                response.dnd_set_drag_payload(drop::Payload::Accounts {
                    keys,
                    source: same.then_some(source),
                    profile: None,
                });
            }
        }
        if let Some(item) = open {
            organizer.all = None;
            organizer.reveal = match item.scope {
                FTP => Some(SidebarTab::Ftp),
                API => Some(SidebarTab::Page(crate::explorer::SidebarPage::Api)),
                DB => Some(SidebarTab::Page(crate::explorer::SidebarPage::Database)),
                SSH => Some(SidebarTab::Page(crate::explorer::SidebarPage::Ssh)),
                _ => None,
            };
            self.open_combined(ui, item);
        }
    }
    fn open_combined(&mut self, ui: &Ui, item: &super::Item) {
        match item.scope {
            FTP => {
                if self.active.as_ref() != Some(&item.id) {
                    self.open_panel(item.id.clone());
                }
            }
            SSH => self.ssh.open(&item.id, None, false),
            API => self.api.open = Some(item.id.clone()),
            DB => self.open_db_from_tree(ui.ctx(), &item.id),
            _ => {
                self.work.sheet_open(&item.id);
            }
        }
    }
}
