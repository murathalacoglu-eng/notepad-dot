use super::*;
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
fn field(ui: &mut Ui, label: &str, value: &mut String, password: bool) {
    ui.weak(label);
    ui.add(
        TextEdit::singleline(value)
            .password(password)
            .desired_width(f32::INFINITY)
            .margin(egui::vec2(8., 6.)),
    );
}
fn browsers(ui: &mut Ui, selected: &mut OpenWith) {
    egui::ComboBox::from_id_salt("open with")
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
    ui.add(
        egui::Button::new(RichText::new(text).strong().color(Color32::WHITE))
            .min_size(egui::vec2(88., 30.))
            .fill(Color32::from_rgb(0, 100, 182)),
    )
    .clicked()
}
impl RustdownApp {
    pub(crate) fn workspace_menu(&mut self, ui: &mut Ui, page: SidebarPage) {
        let k = Kind::page(page);
        let work = &mut self.remote.work;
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
            work.edit_text(false);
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
                work.open(p, false);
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
    fn new_profile(&mut self, k: Kind) {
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
        ));
    }
    pub(crate) fn header(&mut self, ui: &mut Ui, page: SidebarPage) {
        let k = Kind::page(page);
        ui.strong(k.label());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .button("＋")
                .on_hover_text(tr!("New connection", "Yeni bağlantı"))
                .clicked()
            {
                self.new_profile(k);
            }
            if ui
                .button("📁")
                .on_hover_text(tr!("New folder", "Yeni klasör"))
                .clicked()
            {
                self.new_folder(k);
            }
            if ui
                .button("◷")
                .on_hover_text(tr!("History", "Geçmiş"))
                .clicked()
            {
                self.panels[k.index()].history ^= true;
            }
        });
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
                    .desired_width((ui.available_width() - 49.).max(48.))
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
                if ui.button(format!("{} · {}", p.name, p.address())).clicked() {
                    self.panels[i].quick.clear();
                    self.open(p, false);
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
        let selected = self.book.find(&self.panels[i].selected).cloned();
        let height = (ui.available_height() - if selected.is_some() { 160. } else { 0. }).max(70.);
        egui::ScrollArea::vertical()
            .id_salt(("work_tree", i))
            .max_height(height)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.;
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
                        .horizontal(|ui| {
                            ui.add_space(10. * level.min(10) as f32);
                            ui.add(
                                egui::Button::selectable(
                                    self.panels[i].group == g && self.panels[i].selected.is_empty(),
                                    RichText::new(format!(
                                        "{}  📁  {}",
                                        if closed { "▸" } else { "▾" },
                                        group_name(&g)
                                    ))
                                    .strong(),
                                )
                                .sense(egui::Sense::click_and_drag())
                                .truncate()
                                .min_size(egui::vec2(ui.available_width(), 25.)),
                            )
                        })
                        .inner;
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
                    r.context_menu(|ui| {
                        if ui.button(tr!("New connection", "Yeni bağlantı")).clicked() {
                            self.new_profile(k);
                            ui.close();
                        }
                        if ui.button(tr!("New folder", "Yeni klasör")).clicked() {
                            self.new_folder(k);
                            ui.close();
                        }
                        if ui.button(tr!("Rename", "Yeniden adlandır")).clicked() {
                            self.dialog = Some(Dialog::Folder(k, g.clone(), g.clone()));
                            ui.close();
                        }
                        if ui.button(tr!("Delete", "Sil")).clicked() {
                            self.dialog = Some(Dialog::RemoveFolder(k, g.clone()));
                            ui.close();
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
                let root = ui.add(
                    egui::Button::selectable(false, RichText::new(" / ").weak())
                        .min_size(egui::vec2(ui.available_width(), 20.)),
                );
                if root.clicked() {
                    self.panels[i].group.clear();
                    self.panels[i].selected.clear();
                }
                self.drop_at(k, "", &root);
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
                    if ui
                        .selectable_label(
                            open,
                            format!(
                                "{}  {label}  ·  {}",
                                if open { "▾" } else { "▸" },
                                recent.len()
                            ),
                        )
                        .clicked()
                    {
                        self.panels[i].history = open;
                    }
                    if open {
                        ui.push_id("history", |ui| {
                            for id in recent {
                                self.row(ui, &id, 0, true, &by_id);
                            }
                        });
                    }
                }
            });
        if let Some(p) = selected {
            ui.separator();
            ui.horizontal(|ui| {
                ui.strong(&p.name);
                if ui
                    .small_button("✎")
                    .on_hover_text(tr!("Edit", "Düzenle"))
                    .clicked()
                {
                    self.dialog = Some(Dialog::Edit(p.clone()));
                }
            });
            ui.add(egui::Label::new(RichText::new(p.address()).small().weak()).truncate())
                .on_hover_text(p.address());
            if !p.user.is_empty() {
                ui.small(&p.user);
            }
            egui::ScrollArea::vertical()
                .id_salt(("note", i))
                .max_height(52.)
                .show(ui, |ui| {
                    ui.label(&p.notes);
                });
            ui.horizontal(|ui| {
                if primary(ui, tr!("Connect", "Bağlan")) {
                    self.open(p.clone(), false);
                }
                if p.kind == Kind::Browser
                    && ui.button("Chrome").clicked()
                    && let Err(e) = OpenWith::Chrome.open(&p.host)
                {
                    self.error = e;
                }
            });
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
        let running = self
            .sessions
            .values()
            .any(|s| s.profile.id == id && s.ready);
        let selected = self.panels[i].selected == id;
        let text = if recent {
            format!("{}  ·  {}", p.name, p.address())
        } else {
            p.name.clone()
        };
        let label = if running {
            RichText::new(format!("●  {text}")).color(Color32::from_rgb(32, 165, 103))
        } else {
            RichText::new(format!("{}  {text}", if p.favorite { "★" } else { "▫" }))
        };
        let r = ui
            .push_id(id, |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(10. * depth.min(10) as f32);
                    ui.add(
                        egui::Button::selectable(selected, label)
                            .sense(egui::Sense::click_and_drag())
                            .min_size(egui::vec2(ui.available_width(), 24.))
                            .truncate(),
                    )
                })
                .inner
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
        if !hit && !r.has_focus() && !r.context_menu_opened() && !r.hovered() {
            return;
        }
        let mut p = p.clone();
        if (r.double_clicked() && selected)
            || r.has_focus() && ui.input(|v| v.key_pressed(egui::Key::Enter))
        {
            self.open(p.clone(), false);
        }
        if r.has_focus() && ui.input(|v| v.key_pressed(egui::Key::F2)) {
            self.dialog = Some(Dialog::Edit(p.clone()));
        }
        if r.has_focus() && ui.input(|v| v.key_pressed(egui::Key::Delete)) {
            self.dialog = Some(Dialog::Remove(p.clone(), recent));
        }
        r.context_menu(|ui| {
            if ui.button(tr!("Connect", "Bağlan")).clicked() {
                self.open(p.clone(), false);
                ui.close();
            }
            if ui
                .button(tr!("Open in new tab", "Yeni sekmede aç"))
                .clicked()
            {
                p.open = OpenWith::Internal;
                self.open(p.clone(), true);
                ui.close();
            }
            if p.kind == Kind::Browser && ui.button("Chrome").clicked() {
                if let Err(e) = OpenWith::Chrome.open(&p.host) {
                    self.error = e;
                }
                ui.close();
            }
            if ui.button(tr!("Edit", "Düzenle")).clicked() {
                self.dialog = Some(Dialog::Edit(p.clone()));
                ui.close();
            }
            if ui.button(tr!("Duplicate", "Çoğalt")).clicked() {
                p.id = vault::unique();
                p.name.push_str(" (2)");
                self.dialog = Some(Dialog::Edit(p.clone()));
                ui.close();
            }
            if ui.button(tr!("Copy address", "Adresi kopyala")).clicked() {
                ui.ctx().copy_text(p.address());
                ui.close();
            }
            if ui.button("★").clicked() {
                p.favorite = !p.favorite;
                self.save(p.clone());
                ui.close();
            }
            if ui.button(tr!("Delete", "Sil")).clicked() {
                self.dialog = Some(Dialog::Remove(p.clone(), recent));
                ui.close();
            }
        });
    }
    pub(super) fn dialogs(&mut self, ctx: &egui::Context) -> bool {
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
        let Some(mut d) = self.dialog.take() else {
            return false;
        };
        let mut keep = true;
        let mut request = None;
        let mut open = true;
        egui::Window::new(tr!("Connections", "Bağlantılar"))
            .id("workspace-dialog".into())
            .open(&mut open)
            .collapsible(false)
            .default_width(414.)
            .resizable(true)
            .vscroll(true)
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 6.;
                match &mut d {
                    Dialog::Edit(p) => {
                        ui.heading(p.kind.label());
                        field(ui, tr!("Name", "Ad"), &mut p.name, false);
                        field(ui, tr!("Group", "Grup"), &mut p.group, false);
                        ui.horizontal(|ui| {
                            let browser = p.kind == Kind::Browser;
                            ui.vertical(|ui| {
                                ui.set_width(
                                    (ui.available_width() - if browser { 0. } else { 95. })
                                        .max(90.),
                                );
                                field(
                                    ui,
                                    if browser {
                                        "URL"
                                    } else {
                                        tr!("Host", "Sunucu")
                                    },
                                    &mut p.host,
                                    false,
                                );
                            });
                            if !browser {
                                ui.vertical(|ui| {
                                    ui.weak(tr!("Port", "Port"));
                                    ui.add(egui::DragValue::new(&mut p.port).range(1..=65535));
                                });
                            }
                        });
                        if p.kind != Kind::Vnc {
                            field(ui, tr!("Username", "Kullanıcı adı"), &mut p.user, false);
                        }
                        field(ui, tr!("Password", "Parola"), &mut p.password, true);
                        ui.horizontal_wrapped(|ui| {
                            ui.checkbox(
                                &mut p.remember,
                                tr!("Remember password", "Parolayı hatırla"),
                            );
                            ui.checkbox(&mut p.favorite, tr!("Favorite", "Favori"));
                        });
                        if p.kind == Kind::Browser {
                            browsers(ui, &mut p.open);
                            if !p.group.is_empty() {
                                ui.checkbox(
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
                        } else {
                            ui.checkbox(&mut p.clipboard, tr!("Share clipboard", "Panoyu paylaş"));
                        }
                        ui.weak(tr!("Notes", "Notlar"));
                        ui.add(
                            TextEdit::multiline(&mut p.notes)
                                .desired_rows(3)
                                .desired_width(f32::INFINITY),
                        );
                        ui.separator();
                        ui.horizontal_wrapped(|ui| {
                            let save = ui.button(tr!("Save", "Kaydet")).clicked();
                            let connect = primary(ui, tr!("Save and connect", "Kaydet ve bağlan"));
                            if save || connect {
                                if let Err(e) = p.normalize() {
                                    self.error = e;
                                    return;
                                }
                                if self
                                    .book
                                    .find(&p.id)
                                    .is_some_and(|old| old.host != p.host || old.port != p.port)
                                {
                                    p.certificate = None;
                                    if !p.password.is_empty()
                                        && self
                                            .book
                                            .find(&p.id)
                                            .is_some_and(|old| old.password == p.password)
                                    {
                                        p.password.zeroize();
                                        self.error = tr!(
                                            "Re-enter the password for the new address",
                                            "Yeni adres için parolayı tekrar girin"
                                        )
                                        .into();
                                        return;
                                    }
                                }
                                if p.group.is_empty() {
                                    p.shared = false;
                                }
                                self.save(p.clone());
                                keep = false;
                                if connect {
                                    request = Some((p.clone(), false));
                                }
                            }
                        });
                    }
                    Dialog::Login(p, extra) => {
                        ui.heading(&p.name);
                        ui.monospace(p.address());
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
                        field(ui, tr!("Password", "Parola"), &mut p.password, true);
                        ui.checkbox(
                            &mut p.remember,
                            tr!("Remember password", "Parolayı hatırla"),
                        );
                        if primary(ui, tr!("Connect", "Bağlan"))
                            || ui.input(|v| v.key_pressed(egui::Key::Enter))
                        {
                            p.consent = true;
                            if !p.remember
                                && let Some(item) =
                                    self.book.items.iter_mut().find(|a| a.id == p.id)
                            {
                                item.password.zeroize();
                                item.remember = false;
                                self.dirty = true;
                            }
                            self.launch = Some((p.clone(), *extra));
                            keep = false;
                        }
                    }
                    Dialog::Folder(k, old, value) => {
                        field(ui, tr!("Group", "Grup"), value, false);
                        ui.weak("A / B / C");
                        if primary(ui, tr!("Save", "Kaydet"))
                            || ui.input(|v| v.key_pressed(egui::Key::Enter))
                        {
                            let name = clean_group(value);
                            if !name.is_empty()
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
                    Dialog::Text(text, include) => {
                        if ui
                            .checkbox(include, tr!("Include passwords", "Parolaları dahil et"))
                            .changed()
                        {
                            self.edit_text(*include);
                            keep = false;
                            return;
                        }
                        ui.add(
                            TextEdit::multiline(text)
                                .font(egui::TextStyle::Monospace)
                                .desired_width(f32::INFINITY)
                                .desired_rows(17),
                        );
                        if primary(ui, tr!("Import", "İçe aktar")) {
                            self.import_text(text);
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
                if ui.button(tr!("Cancel", "İptal")).clicked() {
                    keep = false;
                }
            });
        if keep && open && !ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.dialog = Some(d);
        } else if let Dialog::Text(mut text, _) = d {
            text.zeroize();
        }
        if let Some((p, extra)) = request {
            self.open(p, extra);
        }
        quit
    }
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
