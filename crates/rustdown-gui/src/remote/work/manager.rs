use super::*;
use crate::ui_style::controls::Controls as _;
use egui::{Color32, RichText, TextEdit, Ui};
#[derive(Clone)]
enum Drag {
    Item(String),
    Folder(Kind, String),
}
fn group_name(g: &str) -> &str {
    g.rsplit('/').next().unwrap_or(g)
}
fn sub(g: &str, name: &str) -> String {
    clean_group(&format!("{g}/{name}"))
}
pub(super) fn field(
    ui: &mut Ui,
    label: &str,
    value: &mut String,
    password: bool,
) -> egui::Response {
    ui.weak(label);
    ui.add(
        TextEdit::singleline(value)
            .password(password)
            .desired_width(f32::INFINITY)
            .margin(egui::vec2(7., 4.)),
    )
}
fn browsers(ui: &mut Ui, selected: &mut OpenWith) {
    crate::ui_style::controls::Choice::from_id_salt("open with")
        .selected_text(selected.title())
        .show_ui(ui, |ui| {
            for b in [
                OpenWith::Internal,
                OpenWith::Default,
                OpenWith::Chrome,
                OpenWith::Edge,
                OpenWith::Firefox,
                OpenWith::Brave,
            ] {
                if matches!(b, OpenWith::Internal | OpenWith::Default) || b.path().is_some() {
                    ui.selectable_value(selected, b, b.title());
                }
            }
        });
}
fn primary(ui: &mut Ui, text: &str) -> bool {
    crate::ui_style::fluent::primary(ui, text, true, false)
}
impl RustdownApp {
    pub(crate) fn workspace_menu(&mut self, ui: &mut Ui, page: SidebarPage) {
        let k = Kind::page(page);
        if ui
            .button(tr!("Manage accounts", "Hesapları yönet"))
            .clicked()
        {
            self.remote
                .manage_accounts(crate::remote::profiles_text::Scope::Desktop(k));
            ui.close();
            return;
        }
        let work = &mut self.remote.work;
        if k == Kind::Vnc && crate::menu::Symbol::Settings.row(ui, vnc_title()) {
            work.dialog = Some(Dialog::VncOptions(
                work.book.vnc_defaults.unwrap_or_default(),
            ));
            ui.close();
        }
        let show = ui
            .button(format!(
                "{}  ·  {}",
                k.label(),
                tr!("Show in sidebar", "Yan panelde göster")
            ))
            .clicked();
        if ui.button(tr!("New connection", "Yeni bağlantı")).clicked() {
            work.new_profile(k);
            ui.close();
        }
        if ui.button(tr!("New folder", "Yeni klasör")).clicked() {
            work.new_folder(k);
            ui.close();
        }
        ui.separator();
        if ui.button("mRemoteNG · XML / CSV").clicked() {
            work.import_file();
        }
        if ui
            .button(tr!("Edit as text", "Metin olarak düzenle"))
            .clicked()
        {
            self.remote
                .open_text_scope(crate::remote::profiles_text::Scope::Desktop(k));
            ui.close();
            return;
        }
        if ui.button(tr!("Import", "İçe aktar")).clicked() {
            work.import_file();
        }
        if ui.button(tr!("Export", "Dışa aktar")).clicked() {
            work.export();
        }
        if work.book.recent.iter().any(|p| p.kind == k)
            && ui.button(tr!("Clear history", "Geçmişi temizle")).clicked()
        {
            work.book.recent.retain(|p| p.kind != k);
            work.dirty = true;
            ui.close();
        }
        let fav: Vec<_> = work
            .book
            .items
            .iter()
            .filter(|p| p.kind == k && p.favorite)
            .cloned()
            .collect();
        if !fav.is_empty() {
            ui.separator();
        }
        for p in fav {
            if ui.button(format!("★  {}", p.name)).clicked() {
                work.open(p);
                ui.close();
            }
        }
        if show || work.dialog.is_some() {
            self.show_sidebar_page(page);
            ui.close();
        }
    }
}
impl Workspace {
    pub(in crate::remote) fn new_profile(&mut self, k: Kind) {
        let mut p = Profile::new(k);
        p.group.clone_from(&self.panels[k.index()].group);
        self.dialog = Some(Dialog::Edit(p));
    }
    fn new_folder(&mut self, k: Kind) {
        let group = &self.panels[k.index()].group;
        self.dialog = Some(Dialog::Folder(
            k,
            String::new(),
            sub(group, "") + if group.is_empty() { "" } else { "/" },
            false,
        ));
    }
    pub(in crate::remote) fn group_actions(&mut self, ui: &mut Ui, k: Kind) {
        let folder = crate::explorer_ui::icon_button(
            ui,
            crate::explorer_ui::Icon::OpenFolder,
            tr!("New folder", "Yeni klasör"),
        );
        self.drop_at(k, "", &folder);
        if folder.clicked() {
            self.dialog = Some(Dialog::Folder(k, String::new(), String::new(), false));
        }
        if ui
            .small_button("◷")
            .on_hover_text(tr!("History", "Geçmiş"))
            .clicked()
        {
            self.panels[k.index()].history ^= true;
        }
    }
    pub(crate) fn panel(&mut self, ui: &mut Ui, page: SidebarPage) {
        let k = Kind::page(page);
        let i = k.index();
        ui.add_space(5.);
        let mut connect = false;
        ui.horizontal(|ui| {
            let hint = if k == Kind::Browser {
                "https://…"
            } else {
                "IP / host:port"
            };
            let field = ui.add(
                TextEdit::singleline(&mut self.panels[i].quick)
                    .id_salt(("quick-connect", i))
                    .hint_text(hint)
                    .desired_width(
                        (ui.available_width() - if k == Kind::Vnc { 86. } else { 49. }).max(48.),
                    )
                    .margin(egui::vec2(6., 6.)),
            );
            if self.focus_quick && k == Kind::Browser {
                field.request_focus();
                self.focus_quick = false;
            }
            connect = field.lost_focus() && ui.input(|a| a.key_pressed(egui::Key::Enter));
            connect |= ui
                .button("→")
                .on_hover_text(tr!("Connect", "Bağlan"))
                .clicked();
            if k == Kind::Vnc
                && sessions::action(ui, crate::menu::Symbol::Settings, vnc_title(), true).clicked()
            {
                self.dialog = Some(Dialog::VncOptions(
                    self.book.vnc_defaults.unwrap_or_default(),
                ));
            }
        });
        if connect {
            let text = self.panels[i].quick.clone();
            if let Err(e) = self.connect(k, &text) {
                self.error = e;
            } else {
                self.panels[i].quick.clear();
            }
        }
        let needle = self.panels[i].quick.trim().to_lowercase();
        if !needle.is_empty() {
            let matches: Vec<_> = self
                .book
                .recent
                .iter()
                .filter(|p| {
                    p.kind == k
                        && (p.host.to_lowercase().contains(&needle)
                            || p.name.to_lowercase().contains(&needle))
                })
                .take(5)
                .cloned()
                .collect();
            for p in matches {
                if ui
                    .button(tree::label(&p))
                    .on_hover_text(p.address())
                    .clicked()
                {
                    self.panels[i].quick.clear();
                    // An explicit history choice may use its saved identity.
                    // Typing a bare host still never selects credentials by IP.
                    let saved = self
                        .book
                        .items
                        .iter()
                        .find(|item| item.id == p.id && item.same_target(&p));
                    self.open(saved.cloned().unwrap_or(p));
                }
            }
        }
        ui.add_space(4.);
        ui.add(
            TextEdit::singleline(&mut self.panels[i].search)
                .hint_text(tr!("Search", "Ara"))
                .desired_width(f32::INFINITY),
        );
        ui.separator();
        let query = self.panels[i].search.trim().to_lowercase();
        let selected = self.book.find(&self.panels[i].selected);
        let height = (ui.available_height()
            - selected.map_or(0., |p| 138. + if p.notes.is_empty() { 0. } else { 57. }))
        .max(60.);
        egui::ScrollArea::vertical()
            .id_salt(("work_tree", i))
            .max_height(height)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 1.;
                // Index once per panel. Drawing a large imported tree must not scan
                // all saved profiles again for every visible row.
                let by_id: HashMap<_, _> = self
                    .book
                    .items
                    .iter()
                    .enumerate()
                    .map(|(index, p)| (p.id.clone(), index))
                    .collect();
                let fav: Vec<_> = self
                    .book
                    .items
                    .iter()
                    .filter(|p| p.kind == k && p.favorite)
                    .map(|p| p.id.clone())
                    .collect();
                if !fav.is_empty() && query.is_empty() {
                    egui::CollapsingHeader::new(format!("★  {}", tr!("Favorites", "Favoriler")))
                        .id_salt(("stars", i))
                        .show(ui, |ui| {
                            for id in fav {
                                self.row(ui, &id, 0, false, &by_id);
                            }
                        });
                }
                let mut folders = BTreeSet::new();
                let mut lists: std::collections::BTreeMap<String, Vec<String>> =
                    std::collections::BTreeMap::new();
                for g in self.book.folders.iter().filter(|v| v.0 == k).map(|v| &v.1) {
                    if g.to_lowercase().contains(&query) {
                        prefixes(&mut folders, g);
                    }
                }
                for p in self.book.items.iter().filter(|p| p.kind == k) {
                    if !query.is_empty()
                        && ![&p.name, &p.group, &p.host, &p.notes, &p.user]
                            .iter()
                            .any(|v| v.to_lowercase().contains(&query))
                    {
                        continue;
                    }
                    prefixes(&mut folders, &p.group);
                    lists.entry(p.group.clone()).or_default().push(p.id.clone());
                }
                if lists.is_empty() && folders.is_empty() {
                    if query.is_empty() {
                        if crate::ui_style::fluent::empty_state(
                            ui,
                            crate::menu::Symbol::Connect,
                            tr!("No connections yet", "Henüz bağlantı yok"),
                            Some(tr!("New connection", "Yeni bağlantı")),
                        ) {
                            self.new_profile(k);
                        }
                    } else {
                        crate::ui_style::fluent::empty_state(
                            ui,
                            crate::menu::Symbol::Search,
                            tr!("No results", "Sonuç yok"),
                            None,
                        );
                    }
                }
                for id in lists.remove("").unwrap_or_default() {
                    self.row(ui, &id, 0, false, &by_id);
                }
                let mut hidden = BTreeSet::new();
                for g in folders {
                    if g.rsplit_once('/')
                        .is_some_and(|(parent, _)| hidden.contains(parent))
                    {
                        hidden.insert(g);
                        continue;
                    }
                    let level = g.matches('/').count();
                    let key = (k, g.clone());
                    let closed = query.is_empty() && self.book.collapsed.contains(&key);
                    let r = ui
                        .push_id((&g, i), |ui| {
                            tree::row(
                                ui,
                                tree::Node::Folder(closed),
                                level,
                                group_name(&g),
                                self.panels[i].group == g && self.panels[i].selected.is_empty(),
                            )
                        })
                        .inner
                        .on_hover_text(&g);
                    if r.clicked() || r.secondary_clicked() {
                        self.panels[i].group.clone_from(&g);
                        self.panels[i].selected.clear();
                        if r.clicked() && query.is_empty() {
                            if !self.book.collapsed.remove(&key) {
                                self.book.collapsed.insert(key);
                            }
                            self.dirty = true;
                        }
                    }
                    if r.drag_started() {
                        r.dnd_set_drag_payload(Drag::Folder(k, g.clone()));
                    }
                    self.drop_at(k, &g, &r);
                    if crate::remote::rename::key(&r) {
                        self.dialog =
                            Some(Dialog::Folder(k, g.clone(), group_name(&g).into(), true));
                    }
                    crate::menu::context_menu(&r, |ui| {
                        use crate::menu::{Symbol, separator};
                        if Symbol::Add.row(ui, tr!("New connection", "Yeni bağlantı")) {
                            self.panels[i].group.clone_from(&g);
                            self.new_profile(k);
                        }
                        if Symbol::NewFolder.row(ui, tr!("New folder", "Yeni klasör")) {
                            self.panels[i].group.clone_from(&g);
                            self.new_folder(k);
                        }
                        separator(ui);
                        if crate::remote::rename::menu(ui) {
                            self.dialog =
                                Some(Dialog::Folder(k, g.clone(), group_name(&g).into(), true));
                        }
                        separator(ui);
                        if g.contains('/')
                            && Symbol::Move.row(ui, tr!("Move to root", "Ana listeye taşı"))
                        {
                            self.dirty |= self.book.move_group(k, &g, group_name(&g));
                            self.panels[i].group = group_name(&g).into();
                        }
                        if Symbol::Delete.row(ui, tr!("Delete", "Sil")) {
                            self.dialog = Some(Dialog::RemoveFolder(k, g.clone()));
                        }
                    });
                    if closed {
                        hidden.insert(g);
                        continue;
                    }
                    for id in lists.remove(&g).unwrap_or_default() {
                        self.row(ui, &id, level + 1, false, &by_id);
                    }
                }
                ui.separator();
                let recent: Vec<_> = self
                    .book
                    .recent
                    .iter()
                    .filter(|p| {
                        p.kind == k
                            && (query.is_empty()
                                || p.name.to_lowercase().contains(&query)
                                || p.host.to_lowercase().contains(&query))
                    })
                    .map(|p| p.id.clone())
                    .collect();
                if !recent.is_empty() {
                    let label = tr!("History", "Geçmiş");
                    let open = !self.panels[i].history || !query.is_empty();
                    if tree::row(
                        ui,
                        tree::Node::History(!open),
                        0,
                        &format!("{label}  ·  {}", recent.len()),
                        false,
                    )
                    .clicked()
                    {
                        self.panels[i].history = open;
                    }
                    if open {
                        ui.push_id("history", |ui| {
                            for id in recent {
                                self.row(ui, &id, 1, true, &by_id);
                            }
                        });
                    }
                }
            });
        if let Some(p) = self.book.find(&self.panels[i].selected) {
            ui.separator();
            ui.horizontal(|ui| {
                ui.add(egui::Label::new(RichText::new(&p.name).strong()).truncate());
                if ui
                    .small_button("✎")
                    .on_hover_text(tr!("Edit", "Düzenle"))
                    .clicked()
                {
                    self.dialog = Some(Dialog::Edit(p.clone()));
                }
            });
            p.copy_fields().show(ui);
            if !p.notes.is_empty() {
                egui::ScrollArea::vertical()
                    .id_salt(("note", i))
                    .max_height(52.)
                    .show(ui, |ui| {
                        ui.label(&p.notes);
                    });
            }
            let mut launch = None;
            ui.horizontal(|ui| {
                if primary(ui, tr!("Connect", "Bağlan")) {
                    launch = Some(p.clone());
                }
                if p.kind == Kind::Browser
                    && ui.button("Chrome").clicked()
                    && let Err(e) = OpenWith::Chrome.open(&p.host)
                {
                    self.error = e;
                }
            });
            if let Some(profile) = launch {
                self.open(profile);
            }
        }
    }
    fn drop_at(&mut self, k: Kind, g: &str, r: &egui::Response) {
        if r.dnd_hover_payload::<Drag>().is_some() {
            r.ctx.layer_painter(r.layer_id).rect_stroke(
                r.rect,
                4.,
                egui::Stroke::new(1.5, Color32::from_rgb(0, 132, 229)),
                egui::StrokeKind::Inside,
            );
        }
        if let Some(payload) = r.dnd_release_payload::<Drag>() {
            match &*payload {
                Drag::Item(id) => {
                    if let Some(mut p) = self.book.find(id).filter(|p| p.kind == k).cloned() {
                        if r.ctx.input(|v| v.modifiers.ctrl) {
                            p.id = vault::unique();
                        }
                        if p.group != g {
                            p.shared = false;
                        }
                        p.group = g.into();
                        self.save(p);
                    }
                }
                Drag::Folder(kind, old) if *kind == k => {
                    self.dirty |= self.book.move_group(k, old, &sub(g, group_name(old)));
                }
                Drag::Folder(..) => {}
            }
        }
    }
    fn row(
        &mut self,
        ui: &mut Ui,
        id: &str,
        depth: usize,
        recent: bool,
        by_id: &HashMap<String, usize>,
    ) {
        let Some(p) = by_id
            .get(id)
            .and_then(|i| self.book.items.get(*i))
            .or_else(|| self.book.recent.iter().find(|p| p.id == id))
        else {
            return;
        };
        let i = p.kind.index();
        let running = self.sessions.values().any(|s| s.matches(p) && s.ready);
        let selected = self.panels[i].selected == id;
        let mut text = tree::label(p);
        if p.favorite && !recent {
            text.push_str("  ★");
        }
        let r = ui
            .push_id(id, |ui| {
                tree::row(
                    ui,
                    tree::Node::Host(p.kind, running),
                    depth,
                    &text,
                    selected && !recent,
                )
            })
            .inner
            .on_hover_text(p.address());
        if r.drag_started() {
            r.dnd_set_drag_payload(Drag::Item(id.to_owned()));
        }
        let hit = r.clicked() || r.secondary_clicked();
        if hit {
            self.panels[i].selected = id.into();
            self.panels[i].group.clone_from(&p.group);
        }
        if crate::remote::rename::key(&r) {
            self.rename = Some(crate::remote::rename::Prompt::new(id, &p.name));
            return;
        }
        if !hit && !r.has_focus() && !r.context_menu_opened() && !r.hovered() {
            return;
        }
        let mut p = p.clone();
        if (r.double_clicked() && selected)
            || r.has_focus() && ui.input(|v| v.key_pressed(egui::Key::Enter))
        {
            self.open(p.clone());
        }
        if r.has_focus() && ui.input(|v| v.key_pressed(egui::Key::Delete)) {
            self.dialog = Some(Dialog::Remove(p.clone(), recent));
        }
        crate::menu::context_menu(&r, |ui| {
            use crate::menu::{Symbol, separator};
            if Symbol::Connect.key(ui, tr!("Connect", "Bağlan"), "Enter", true) {
                self.open(p.clone());
            }
            if p.kind == Kind::Browser
                && Symbol::Open.row(ui, "Chrome")
                && let Err(e) = OpenWith::Chrome.open(&p.host)
            {
                self.error = e;
            }
            separator(ui);
            if crate::remote::rename::menu(ui) {
                self.rename = Some(crate::remote::rename::Prompt::new(id, &p.name));
            }
            if !recent
                && !p.group.is_empty()
                && Symbol::Move.row(ui, tr!("Move to root", "Ana listeye taşı"))
            {
                p.group.clear();
                p.shared = false;
                self.save(p.clone());
                self.panels[i].group.clear();
            }
            if Symbol::Edit.row(ui, tr!("Edit connection", "Bağlantıyı düzenle")) {
                self.dialog = Some(Dialog::Edit(p.clone()));
            }
            if Symbol::Duplicate.row(ui, tr!("Duplicate", "Çoğalt")) {
                let mut copy = p.clone();
                copy.id = vault::unique();
                copy.password.zeroize();
                copy.certificate = None;
                copy.name.push_str(" (2)");
                self.dialog = Some(Dialog::Edit(copy));
            }
            p.copy_fields().menu(ui);
            if Symbol::Favorite.row(
                ui,
                if p.favorite {
                    tr!("Remove favorite", "Favorilerden kaldır")
                } else {
                    tr!("Add favorite", "Favorilere ekle")
                },
            ) {
                p.favorite = !p.favorite;
                self.save(p.clone());
            }
            separator(ui);
            if Symbol::Delete.key(
                ui,
                if recent {
                    tr!("Remove from history", "Geçmişten kaldır")
                } else {
                    tr!("Delete", "Sil")
                },
                "Delete",
                true,
            ) {
                self.dialog = Some(Dialog::Remove(p.clone(), recent));
            }
        });
    }
    fn validate_edit(&self, p: &mut Profile) -> Result<()> {
        if p.kind != Kind::Browser {
            p.port = self
                .editing_port
                .trim()
                .parse::<u16>()
                .ok()
                .filter(|port| *port != 0)
                .ok_or_else(|| {
                    tr!(
                        "Enter a port from 1 to 65535.",
                        "1 ile 65535 arasında bir port girin."
                    )
                    .to_owned()
                })?;
        }
        p.normalize()?;
        let original = self
            .book
            .items
            .iter()
            .find(|item| item.id == p.id)
            .or_else(|| {
                self.sessions
                    .values()
                    .find(|s| s.profile.id == p.id)
                    .map(|s| &s.profile)
            });
        if let Some(old) = original
            && (old.host != p.host || old.port != p.port)
        {
            p.certificate = None;
            // A port correction on the same desktop host keeps its credentials.
            // Never silently forward a stored password to a different host.
            if (old.host != p.host || old.kind != p.kind || p.kind == Kind::Browser)
                && !p.password.is_empty()
                && !self.password_edited
                && old.password == p.password
            {
                p.password.zeroize();
                return Err(tr!(
                    "Re-enter the password for the new address",
                    "Yeni adres için parolayı tekrar girin"
                )
                .into());
            }
        }
        if p.group.is_empty() {
            p.shared = false;
        }
        Ok(())
    }

    pub(super) fn dialogs(&mut self, ctx: &egui::Context) -> bool {
        if self.rename.is_some() {
            if let Some((id, name)) = crate::remote::rename::Prompt::show(ctx, &mut self.rename) {
                for p in self
                    .book
                    .items
                    .iter_mut()
                    .chain(&mut self.book.recent)
                    .filter(|p| p.id == id)
                {
                    p.name.clone_from(&name);
                    self.dirty = true;
                }
                for session in self.sessions.values_mut().filter(|s| s.profile.id == id) {
                    session.profile.name.clone_from(&name);
                }
            }
            return false;
        }
        let mut quit = false;
        if !self.error.is_empty() {
            egui::Modal::new("workspace-error".into()).show(ctx, |ui| {
                ui.set_max_width(440.);
                ui.heading(tr!("Connection", "Bağlantı"));
                ui.label(&self.error);
                if ui.button(tr!("Close", "Kapat")).clicked() {
                    self.error.clear();
                }
            });
            return false;
        }
        if !matches!(self.dialog, Some(Dialog::Edit(_))) {
            self.editing_profile = None;
        }
        let Some(mut d) = self.dialog.take() else {
            return false;
        };
        let mut keep = true;
        let mut request = None;
        let title = match &d {
            Dialog::VncOptions(_) => vnc_title(),
            Dialog::Edit(p) | Dialog::Login { profile: p, .. } => p.kind.label(),
            Dialog::Folder(..) | Dialog::RemoveFolder(..) => tr!("Group", "Grup"),
            Dialog::Import(..) => tr!("Import", "İçe aktar"),
            _ => tr!("Connections", "Bağlantılar"),
        };
        let closed = crate::remote::ui::dialog::sheet(
            ctx,
            "workspace_profile",
            title,
            crate::remote::ui::dialog::Mark::Server,
            488.,
            |ui| {
                ui.spacing_mut().interact_size.y = 26.;
                ui.spacing_mut().item_spacing = egui::vec2(8., 5.);
                ui.spacing_mut().button_padding = egui::vec2(10., 4.);
                match &mut d {
                    Dialog::VncOptions(options) => {
                        crate::remote::ui::dialog::card(ui, |ui| options.ui(ui));
                        ui.separator();
                        ui.horizontal(|ui| {
                            if primary(ui, tr!("Save", "Kaydet")) {
                                self.book.vnc_defaults = Some(*options);
                                self.dirty = true;
                                keep = false;
                            }
                            if ui
                                .button(tr!("Reset defaults", "Varsayılana dön"))
                                .clicked()
                            {
                                *options = vnc_options::Options::default();
                            }
                            if ui.button(tr!("Cancel", "İptal")).clicked() {
                                keep = false;
                            }
                        });
                    }
                    Dialog::Edit(p) => {
                        let first = self.editing_profile.as_ref() != Some(&p.id);
                        if first {
                            self.editing_port = p.port.to_string();
                            self.password_edited = false;
                            self.edit_error.clear();
                        }
                        let mut port_enter = false;
                        crate::remote::ui::dialog::card(ui, |ui| {
                            ui.columns(2, |c| {
                                let name = field(&mut c[0], tr!("Name", "Ad"), &mut p.name, false);
                                if first && !c[0].is_sizing_pass() {
                                    self.editing_profile = Some(p.id.clone());
                                    name.request_focus();
                                }
                                let ui = &mut c[1];
                                ui.weak(tr!("Group", "Grup"));
                                ui.horizontal(|ui| {
                                    ui.add(
                                        TextEdit::singleline(&mut p.group)
                                            .desired_width((ui.available_width() - 50.).max(60.))
                                            .margin(egui::vec2(7., 4.)),
                                    );
                                    ui.menu_button("▾", |ui| {
                                        let mut groups = BTreeSet::new();
                                        for (kind, group) in &self.book.folders {
                                            if *kind == p.kind {
                                                prefixes(&mut groups, group);
                                            }
                                        }
                                        for entry in &self.book.items {
                                            if entry.kind == p.kind {
                                                prefixes(&mut groups, &entry.group);
                                            }
                                        }
                                        if ui.button(tr!("Root", "Ana liste")).clicked() {
                                            p.group.clear();
                                            ui.close();
                                        }
                                        egui::ScrollArea::vertical().max_height(200.).show(
                                            ui,
                                            |ui| {
                                                for group in groups {
                                                    if ui
                                                        .selectable_label(p.group == group, &group)
                                                        .clicked()
                                                    {
                                                        p.group = group;
                                                        ui.close();
                                                    }
                                                }
                                            },
                                        );
                                    });
                                });
                            });
                            if p.kind == Kind::Browser {
                                field(ui, "URL", &mut p.host, false);
                            } else {
                                ui.horizontal(|ui| {
                                    let w = (ui.available_width() - 86.).max(65.);
                                    ui.vertical(|ui| {
                                        ui.set_width(w);
                                        field(ui, tr!("Host", "Sunucu"), &mut p.host, false);
                                    });
                                    ui.vertical(|ui| {
                                        ui.set_width(76.);
                                        let port = field(
                                            ui,
                                            tr!("Port", "Port"),
                                            &mut self.editing_port,
                                            false,
                                        );
                                        if port.gained_focus()
                                            && let Some(mut state) =
                                                TextEdit::load_state(ui.ctx(), port.id)
                                        {
                                            let end = egui::text::CCursor::new(
                                                self.editing_port.chars().count(),
                                            );
                                            state.cursor.set_char_range(Some(
                                                egui::text::CCursorRange::two(
                                                    egui::text::CCursor::new(0),
                                                    end,
                                                ),
                                            ));
                                            state.store(ui.ctx(), port.id);
                                        }
                                        port_enter = port.lost_focus()
                                            && ui.input(|i| i.key_pressed(egui::Key::Enter));
                                        if port.changed() {
                                            self.edit_error.clear();
                                        }
                                    });
                                });
                            }
                            if p.kind == Kind::Vnc {
                                self.password_edited |=
                                    field(ui, tr!("Password", "Parola"), &mut p.password, true)
                                        .changed();
                            } else {
                                ui.columns(2, |c| {
                                    field(
                                        &mut c[0],
                                        tr!("Username", "Kullanıcı adı"),
                                        &mut p.user,
                                        false,
                                    );
                                    self.password_edited |= field(
                                        &mut c[1],
                                        tr!("Password", "Parola"),
                                        &mut p.password,
                                        true,
                                    )
                                    .changed();
                                });
                            }
                        });
                        ui.horizontal_wrapped(|ui| {
                            ui.check(
                                &mut p.remember,
                                tr!("Remember password", "Parolayı hatırla"),
                            );
                            ui.check(&mut p.favorite, tr!("Favorite", "Favori"));
                            if p.kind != Kind::Browser {
                                ui.check(&mut p.clipboard, tr!("Share clipboard", "Panoyu paylaş"));
                                ui.check(
                                    &mut p.taskbar,
                                    tr!(
                                        "Show separately on taskbar",
                                        "Görev çubuğunda ayrı göster"
                                    ),
                                );
                            }
                        });
                        if p.kind == Kind::Browser {
                            ui.weak(tr!("Remember this password to include it in encrypted backups. WebView2-only passwords stay on this PC.","Şifreli yedeğe eklemek için Parolayı hatırla seçeneğini işaretleyin. Yalnız WebView2’deki parolalar bu bilgisayarda kalır."));
                            browsers(ui, &mut p.open);
                            if p.open == OpenWith::Internal {
                                ui.check(
                                    &mut p.browser_taskbar,
                                    tr!(
                                        "Show separately on taskbar",
                                        "Görev çubuğunda ayrı göster"
                                    ),
                                );
                            }
                            if !p.group.is_empty() {
                                ui.check(
                                    &mut p.shared,
                                    tr!(
                                        "Share cookies within this group",
                                        "Bu grupta çerezleri paylaş"
                                    ),
                                );
                            }
                            if p.certificate.is_some()
                                && ui
                                    .button(tr!("Forget certificate", "Sertifikayı unut"))
                                    .clicked()
                            {
                                p.certificate = None;
                            }
                        } else if p.kind == Kind::Rdp {
                            ui.columns(2, |cols| {
                                cols[0].weak(tr!("Resolution", "Çözünürlük"));
                                cols[1].weak(tr!("Colour depth", "Renk derinliği"));
                                {
                                    let ui = &mut cols[0];
                                    let label = |[w, h]: [u16; 2]| format!("{w} × {h}");
                                    let auto = tr!("Automatic", "Otomatik");
                                    let automatic = ui.input(|i| i.viewport().monitor_size).map_or_else(
                                        || auto.to_owned(),
                                        |screen| format!("{auto} · {}",label(display::rdp_resolution(None,Some(screen),screen,ui.ctx().pixels_per_point())))
                                    );
                                    crate::ui_style::controls::Choice::from_id_salt("rdp_resolution")
                                        .width(ui.available_width())
                                        .selected_text(
                                            p.resolution.map_or_else(|| automatic.clone(), label),
                                        )
                                        .show_ui(ui, |ui| {
                                            ui.selectable_value(&mut p.resolution, None, automatic);
                                            for size in [
                                                [1024, 768],
                                                [1280, 720],
                                                [1366, 768],
                                                [1440, 900],
                                                [1600, 900],
                                                [1920, 1080],
                                                [1920, 1200],
                                                [2560, 1440],
                                                [3840, 2160],
                                            ] {
                                                ui.selectable_value(
                                                    &mut p.resolution,
                                                    Some(size),
                                                    label(size),
                                                );
                                            }
                                        })
                                        .response
                                        .on_hover_text(tr!(
                                            "Automatic uses the current monitor resolution on the next connection.",
                                            "Otomatik, bağlantı açılırken pencerenin bulunduğu monitörün çözünürlüğünü kullanır."
                                        ));
                                }
                                crate::ui_style::controls::Choice::from_id_salt("rdp_color_depth")
                                    .width(cols[1].available_width())
                                    .selected_text(p.color_depth.label())
                                    .show_ui(&mut cols[1], |ui| {
                                        for depth in RdpColorDepth::ALL {
                                            ui.selectable_value(&mut p.color_depth, depth, depth.label());
                                        }
                                    })
                                    .response
                                    .on_hover_text(tr!(
                                        "Applies on the next connection. Default is 16-bit.",
                                        "Sonraki bağlantıda uygulanır. Varsayılan 16 bittir."
                                    ));
                            });
                        }
                        ui.weak(tr!("Notes", "Notlar"));
                        ui.add(
                            TextEdit::multiline(&mut p.notes)
                                .desired_rows(2)
                                .desired_width(f32::INFINITY),
                        );
                        if !self.edit_error.is_empty() {
                            ui.colored_label(ui.visuals().error_fg_color, &self.edit_error);
                        }
                        ui.separator();
                        ui.horizontal_wrapped(|ui| {
                            if ui.button(tr!("Cancel", "İptal")).clicked() {
                                keep = false;
                                return;
                            }
                            let save = ui
                                .button(tr!("Save", "Kaydet"))
                                .on_hover_text("Ctrl+S")
                                .clicked()
                                || ui.input_mut(|i| {
                                    i.consume_key(egui::Modifiers::CTRL, egui::Key::S)
                                });
                            let retry = matches!(p.kind, Kind::Rdp | Kind::Vnc)
                                && self.sessions.values().any(|s| s.profile.id == p.id);
                            let label = if retry {
                                tr!("Save and reconnect", "Kaydet ve yeniden bağlan")
                            } else {
                                tr!("Save and connect", "Kaydet ve bağlan")
                            };
                            let connect = primary(ui, label)
                                || ui.input_mut(|i| {
                                    i.consume_key(egui::Modifiers::CTRL, egui::Key::Enter)
                                })
                                || (port_enter && retry);
                            let save = save || port_enter;
                            if save || connect {
                                if let Err(e) = self.validate_edit(p) {
                                    self.edit_error = e;
                                    return;
                                }
                                self.save(p.clone());
                                keep = false;
                                if connect {
                                    request = Some(p.clone());
                                }
                            }
                        });
                    }
                    Dialog::Login {
                        profile: p,
                        rejected,
                        focus,
                    } => {
                        ui.heading(&p.name);
                        ui.monospace(p.address());
                        if *rejected {
                            ui.colored_label(
                                ui.visuals().error_fg_color,
                                super::rejected_message(),
                            );
                        }
                        if p.kind == Kind::Vnc {
                            ui.colored_label(
                                ui.visuals().warn_fg_color,
                                tr!(
                                    "Unencrypted VNC. Use a trusted network or VPN.",
                                    "VNC şifrelenmemiştir. Güvenilir ağ veya VPN kullanın."
                                ),
                            );
                        } else {
                            field(ui, tr!("Username", "Kullanıcı adı"), &mut p.user, false);
                        }
                        ui.weak(tr!("Password", "Parola"));
                        let password = ui.add(
                            TextEdit::singleline(&mut p.password)
                                .password(true)
                                .desired_width(f32::INFINITY)
                                .margin(egui::vec2(7., 4.)),
                        );
                        if std::mem::take(focus) {
                            password.request_focus();
                        }
                        ui.check(
                            &mut p.remember,
                            tr!("Remember password", "Parolayı hatırla"),
                        );
                        if p.kind == Kind::Rdp
                            && ui
                                .button(tr!("Edit connection", "Bağlantıyı düzenle"))
                                .clicked()
                        {
                            self.dialog = Some(Dialog::Edit(p.clone()));
                            keep = false;
                            return;
                        }
                        let allowed = !*rejected || !p.password.is_empty();
                        if ui
                            .add_enabled_ui(allowed, |ui| primary(ui, tr!("Connect", "Bağlan")))
                            .inner
                            || (allowed
                                && password.lost_focus()
                                && ui.input(|v| v.key_pressed(egui::Key::Enter)))
                        {
                            if !p.remember
                                && let Some(item) =
                                    self.book.items.iter_mut().find(|a| a.id == p.id)
                            {
                                item.password.zeroize();
                                item.remember = false;
                                self.dirty = true;
                            }
                            self.reconnect = true;
                            self.launch = Some(p.clone());
                            keep = false;
                        }
                    }
                    Dialog::Folder(k, old, value, first) => {
                        let enter =
                            crate::explorer_ui::label_input(ui, value, std::mem::take(first));
                        if old.is_empty() {
                            ui.weak("A / B / C");
                        }
                        if primary(ui, tr!("Save", "Kaydet")) || enter {
                            let name = if old.is_empty() {
                                clean_group(value)
                            } else {
                                sub(old.rsplit_once('/').map_or("", |(parent, _)| parent), value)
                            };
                            if !name.is_empty()
                                && !value.trim().is_empty()
                                && (old.is_empty() || !value.contains(['/', '\\']))
                                && (old.is_empty() || self.book.move_group(*k, old, &name))
                            {
                                self.panels[k.index()].group.clone_from(&name);
                                self.book.folders.insert((*k, name));
                                self.dirty = true;
                                keep = false;
                            }
                        }
                    }
                    Dialog::Remove(p, history) => {
                        ui.heading(&p.name);
                        ui.label(p.address());
                        if primary(ui, tr!("Delete", "Sil")) {
                            if !*history {
                                self.book.items.retain(|a| a.id != p.id);
                            }
                            self.book.recent.retain(|a| a.id != p.id);
                            self.dirty = true;
                            keep = false;
                        }
                    }
                    Dialog::RemoveFolder(k, group) => {
                        ui.heading(group.as_str());
                        ui.label(tr!(
                            "Keep accounts and move them to the root",
                            "Hesapları koru ve ana listeye taşı"
                        ));
                        if primary(ui, tr!("Delete", "Sil")) {
                            self.book
                                .folders
                                .retain(|(kind, g)| *kind != *k || !within(g, group));
                            self.book
                                .collapsed
                                .retain(|(kind, g)| *kind != *k || !within(g, group));
                            for item in &mut self.book.items {
                                if item.kind == *k && within(&item.group, group) {
                                    item.group.clear();
                                    item.shared = false;
                                }
                            }
                            self.dirty = true;
                            keep = false;
                        }
                    }
                    Dialog::Import(items, skipped) => {
                        ui.heading(format!("{} · {}", tr!("Import", "İçe aktar"), items.len()));
                        ui.label(format!("{} · {skipped}", tr!("Skipped", "Atlandı")));
                        for item in items.iter().take(12) {
                            ui.label(format!(
                                "{} · {} / {}",
                                item.kind.label(),
                                item.group,
                                item.name
                            ));
                        }
                        if !items.is_empty() && primary(ui, tr!("Import", "İçe aktar")) {
                            self.book.items.append(items);
                            self.dirty = true;
                            keep = false;
                        }
                    }
                    Dialog::Close => {
                        ui.label(tr!(
                            "Disconnect all active sessions and exit?",
                            "Tüm açık oturumların bağlantısını kesip çıkılsın mı?"
                        ));
                        if primary(ui, tr!("Disconnect", "Bağlantıyı kes")) {
                            self.exit_ok = true;
                            quit = true;
                            keep = false;
                        }
                    }
                }
                if !matches!(d, Dialog::Edit(_) | Dialog::VncOptions(_))
                    && ui.button(tr!("Cancel", "İptal")).clicked()
                {
                    keep = false;
                }
            },
        );
        if keep && !closed {
            self.dialog = Some(d);
        }
        if self.dialog.is_none() {
            self.editing_profile = None;
            self.edit_error.clear();
        }
        if let Some(p) = request {
            let reconnect = matches!(p.kind, Kind::Rdp | Kind::Vnc);
            self.request_connection(p, reconnect);
            ctx.request_repaint();
        }
        quit
    }
}
#[test]
fn changing_port_is_not_changing_the_host() -> Result<()> {
    let mut work = Workspace::default();
    let mut original = Profile::quick(Kind::Rdp, "server.example")?;
    original.password = "fixture".into();
    work.save(original.clone());
    let mut draft = original.clone();
    for invalid in ["", "0", "65536", "3x"] {
        work.editing_port = invalid.into();
        assert!(work.validate_edit(&mut draft).is_err());
        assert_eq!(draft.password, "fixture");
    }
    work.editing_port = "3399".into();
    work.validate_edit(&mut draft)?;
    assert_eq!(draft.port, 3399);
    assert_eq!(draft.password, "fixture");
    draft.host = "other.example".into();
    assert!(work.validate_edit(&mut draft).is_err());
    assert!(draft.password.is_empty());
    assert!(work.book.items[0] == original);
    Ok(())
}

fn vnc_title() -> &'static str {
    tr!("VNC · General settings", "VNC · Genel ayarlar")
}
fn prefixes(folders: &mut BTreeSet<String>, path: &str) {
    let mut g = path;
    while !g.is_empty() {
        if !folders.insert(g.to_string()) {
            break;
        }
        g = g.rsplit_once('/').map_or("", |p| p.0);
    }
}

impl crate::remote::Remote {
    pub(in crate::remote) fn desktop_accounts(&mut self, ui: &mut Ui, k: Kind) {
        let mut leave = false;
        ui.horizontal_wrapped(|ui| {
            if primary(ui, tr!("New connection", "Yeni bağlantı")) {
                self.work.new_profile(k);
                leave = true;
            }
            if ui.button(tr!("Import", "İçe aktar")).clicked() {
                self.work.import_file();
                leave = self.work.modal();
            }
            if ui.button(tr!("Export", "Dışa aktar")).clicked() {
                self.work.export();
                leave = self.work.modal();
            }
            if ui
                .button(tr!("Edit as text", "Metin olarak düzenle"))
                .clicked()
            {
                self.open_text_scope(self.manager_scope);
            }
        });
        ui.add(
            TextEdit::singleline(&mut self.filter)
                .hint_text(tr!("Search", "Ara"))
                .desired_width(f32::INFINITY)
                .margin(egui::vec2(8., 6.)),
        );
        let filter = self.filter.to_lowercase();
        let mut entries: Vec<_> = self
            .work
            .book
            .items
            .iter()
            .filter(|p| {
                p.kind == k
                    && [&p.group, &p.name, &p.host, &p.user]
                        .iter()
                        .any(|v| v.to_lowercase().contains(&filter))
            })
            .collect();
        entries.sort_by_key(|p| (&p.group, &p.name));
        if entries.is_empty() {
            ui.weak(tr!("No results", "Sonuç yok"));
        }
        let mut connect = None;
        for p in entries {
            ui.push_id(&p.id, |ui| {
                crate::remote::ui::dialog::card(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (rect, _) =
                            ui.allocate_exact_size(egui::vec2(19., 18.), egui::Sense::hover());
                        k.paint(ui.painter(), rect.center(), ui.visuals().dark_mode);
                        if crate::remote::rename::account_label(
                            ui,
                            &p.name,
                            egui::RichText::new(&p.name).strong(),
                        ) {
                            self.work.rename =
                                Some(crate::remote::rename::Prompt::new(&p.id, &p.name));
                            leave = true;
                        }
                    });
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(if p.group.is_empty() {
                                p.address()
                            } else {
                                format!("{}  ·  {}", p.group, p.address())
                            })
                            .weak(),
                        )
                        .truncate(),
                    )
                    .on_hover_text(p.address());
                    ui.horizontal_wrapped(|ui| {
                        if ui.button(tr!("Connect", "Bağlan")).clicked() {
                            connect = Some(p.clone());
                            leave = true;
                        }
                        if ui.button(tr!("Edit", "Düzenle")).clicked() {
                            self.work.dialog = Some(Dialog::Edit(p.clone()));
                            leave = true;
                        }
                        if ui.button(tr!("Remove", "Kaldır")).clicked() {
                            self.work.dialog = Some(Dialog::Remove(p.clone(), false));
                            leave = true;
                        }
                    });
                });
            });
        }
        if let Some(p) = connect {
            self.work.open(p);
        }
        if leave {
            self.manager = false;
        }
    }
}
