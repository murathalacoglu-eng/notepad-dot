use super::{
    Dialog, Kind, OpenWith, Profile, Rdp, RustdownApp, SidebarPage, Web, WebAction, Workspace,
    egui, err, viewer, web_url,
};
use crate::tab::Tab;
use egui::{Context, Key, Ui};
use std::time::Duration;
enum Engine {
    Boot,
    Rdp(Rdp),
    Web(Web),
    Vnc(viewer::Viewer),
    Failed(String),
}
pub(super) struct Session {
    pub profile: Profile,
    pub ready: bool,
    engine: Engine,
    address: String,
    last_url: String,
    zoom: f64,
    recorded: bool,
    temporary_trust: Option<super::Certificate>,
    was_saved: bool,
}
impl Session {
    fn new(p: Profile, was_saved: bool) -> Self {
        Self {
            address: p.address(),
            last_url: String::new(),
            profile: p,
            ready: false,
            engine: Engine::Boot,
            zoom: 1.,
            recorded: false,
            temporary_trust: None,
            was_saved,
        }
    }
    fn start(&mut self, parent: isize, ctx: &Context, rect: egui::Rect) {
        let size = rect.size() * ctx.pixels_per_point();
        self.recorded = false;
        self.ready = false;
        self.engine = match self.profile.kind {
            Kind::Rdp => {
                Rdp::new(parent, &self.profile, size.x as i32, size.y as i32).map(Engine::Rdp)
            }
            Kind::Browser => {
                let mut web = self.profile.clone();
                if let Some(cert) = &self.temporary_trust {
                    web.certificate = Some(cert.clone());
                    web.shared = false;
                    web.remember = false;
                }
                Web::new(parent, &web).map(Engine::Web).map_err(err)
            }
            Kind::Vnc => viewer::Viewer::start(&self.profile, ctx).map(Engine::Vnc),
        }
        .unwrap_or_else(Engine::Failed);
    }
    pub(super) fn matches(&self, p: &Profile) -> bool {
        self.profile.same_target(p)
    }
    pub(super) const fn failed(&self) -> bool {
        matches!(self.engine, Engine::Failed(_))
    }
    fn label(&self) -> String {
        format!("{}  ·  {}", self.profile.kind.label(), self.profile.name)
    }
    fn poll(&mut self, ctx: &Context, foreground: bool) -> bool {
        let mut failure = None;
        match &mut self.engine {
            Engine::Boot | Engine::Failed(_) => return false,
            Engine::Web(w) => {
                let s = w.data();
                if !s.error.is_empty() {
                    failure = Some(s.error.clone());
                }
                if s.ready
                    && s.warning.is_none()
                    && (s.url.starts_with("https://") || s.url.starts_with("http://"))
                    && self.last_url != s.url
                {
                    self.last_url.clone_from(&s.url);
                    self.address.clone_from(&s.url);
                }
                self.ready = s.ready;
                if self.ready
                    && !s.title.is_empty()
                    && !self.recorded
                    && url::Url::parse(&self.profile.host)
                        .ok()
                        .is_some_and(|u| u.host_str() == Some(&self.profile.name))
                {
                    self.profile.name = s.title.chars().take(64).collect();
                }
            }
            Engine::Rdp(c) => match c.poll() {
                Ok(ready) => self.ready = ready,
                Err(e) => failure = Some(e),
            },
            Engine::Vnc(v) => {
                v.poll(ctx, foreground);
                if !v.error.is_empty() {
                    failure = Some(v.error.clone());
                }
                if !v.name.is_empty() && self.profile.name == self.profile.host {
                    self.profile.name.clone_from(&v.name);
                }
                self.ready = v.active;
            }
        }
        if let Some(e) = failure {
            self.engine = Engine::Failed(e);
            self.ready = false;
        }
        if self.ready && !self.recorded {
            self.recorded = true;
            true
        } else {
            false
        }
    }
    fn place(&mut self, area: Option<egui::Rect>, scale: f32) {
        match &mut self.engine {
            Engine::Web(w) => w.place(area, scale),
            Engine::Rdp(r) => r.place(area, scale),
            _ => {}
        }
    }
}
impl Workspace {
    pub(crate) fn confirm_exit(&mut self) -> bool {
        if std::mem::take(&mut self.exit_ok) || self.sessions.is_empty() {
            return true;
        }
        self.dialog = Some(Dialog::Close);
        false
    }
    fn display(&mut self, ui: &mut Ui, id: u64, parent: isize) -> bool {
        let Some(s) = self.sessions.get_mut(&id) else {
            return false;
        };
        let mut close = false;
        let mut edit = false;
        let mut restart = false;
        let mut capture = false;
        let mut connect = false;
        let mut save = false;
        let wide = ui.available_width() >= 570.;
        let compact = ui.available_width() < 380.;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.;
            ui.spacing_mut().button_padding = egui::vec2(5., 3.);
            ui.spacing_mut().interact_size = egui::vec2(25., 26.);
            let color = if s.ready {
                egui::Color32::from_rgb(31, 166, 109)
            } else if matches!(s.engine, Engine::Failed(_)) {
                ui.visuals().error_fg_color
            } else {
                egui::Color32::from_rgb(217, 151, 22)
            };
            if s.ready || s.failed() {
                ui.colored_label(color, "●").on_hover_text(&s.profile.name);
            } else {
                ui.add(egui::Spinner::new().size(15.))
                    .on_hover_text(&s.profile.name);
            }
            if let Engine::Web(w) = &s.engine {
                if !compact {
                    if ui.button("←").on_hover_text(tr!("Back", "Geri")).clicked() {
                        w.action(WebAction::Back);
                    }
                    if ui
                        .button("→")
                        .on_hover_text(tr!("Forward", "İleri"))
                        .clicked()
                    {
                        w.action(WebAction::Forward);
                    }
                    if ui
                        .button("⟳")
                        .on_hover_text(tr!("Refresh", "Yenile"))
                        .clicked()
                    {
                        w.action(WebAction::Reload);
                    }
                    if ui.button("⌂").on_hover_text(&s.profile.host).clicked() {
                        let _ = w.navigate(&s.profile.host);
                    }
                }
                if w.data().excepted {
                    ui.colored_label(ui.visuals().warn_fg_color, "⚠ TLS");
                }
                let mut output = egui::TextEdit::singleline(&mut s.address)
                    .desired_width(
                        (ui.available_width() - if compact { 80. } else { 177. }).max(42.),
                    )
                    .id_salt(("address", id))
                    .show(ui);
                let r = output.response;
                if self.focus_address {
                    r.request_focus();
                    output
                        .state
                        .cursor
                        .set_char_range(Some(egui::text::CCursorRange::two(
                            egui::text::CCursor::new(0),
                            egui::text::CCursor::new(s.address.chars().count()),
                        )));
                    output.state.store(ui.ctx(), r.id);
                    self.focus_address = false;
                }
                connect = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                save = !compact
                    && ui
                        .button("☆")
                        .on_hover_text(tr!("Save", "Kaydet"))
                        .clicked();
                ui.menu_button("⋯", |ui| {
                    if compact && ui.button(tr!("Refresh", "Yenile")).clicked() {
                        w.action(WebAction::Reload);
                        ui.close();
                    }
                    if compact && ui.button(tr!("Save", "Kaydet")).clicked() {
                        save = true;
                        ui.close();
                    }
                    for b in [OpenWith::Chrome, OpenWith::Default] {
                        if ui.button(b.title()).clicked() {
                            if let Err(e) = b.open(&s.address) {
                                self.error = e;
                            }
                            ui.close();
                        }
                    }
                    if ui.button("F12").clicked() {
                        w.action(WebAction::DevTools);
                        ui.close();
                    }
                    if ui
                        .add(egui::Slider::new(&mut s.zoom, 0.5..=2.5).text("Zoom"))
                        .changed()
                    {
                        w.action(WebAction::Zoom(s.zoom));
                    }
                });
            } else {
                let viewer = matches!(s.engine, Engine::Vnc(_));
                let reserved = if viewer && wide {
                    435.
                } else if compact {
                    90.
                } else {
                    192.
                };
                let text = s.profile.address();
                ui.add_sized(
                    [(ui.available_width() - reserved).clamp(38., 245.), 26.],
                    egui::Label::new(egui::RichText::new(&text).strong())
                        .truncate()
                        .halign(egui::Align::Min),
                )
                .on_hover_text(text);
                if let Engine::Vnc(v) = &mut s.engine {
                    if wide {
                        v.controls(ui);
                    } else {
                        ui.menu_button("VNC", |ui| {
                            v.controls(ui);
                        });
                    }
                    if wide
                        && ui
                            .button("FTP/SFTP")
                            .on_hover_text(tr!("Transfers", "Aktarımlar"))
                            .clicked()
                    {
                        self.show_transfer = true;
                    }
                }
                if !compact
                    && ui
                        .add_enabled(s.ready, egui::Button::new(if viewer { "↻" } else { "⟳" }))
                        .on_hover_text(tr!("Reconnect", "Yeniden bağlan"))
                        .clicked()
                {
                    restart = true;
                }
                save = !compact
                    && ui
                        .button("☆")
                        .on_hover_text(tr!("Save", "Kaydet"))
                        .clicked();
            }
            if !compact
                && ui
                    .button("✎")
                    .on_hover_text(tr!("Notes", "Notlar"))
                    .clicked()
            {
                self.open_notes = !self.open_notes;
            }
            if !compact && ui.button("⛶").on_hover_text("F11").clicked() {
                capture = true;
            }
            close = ui
                .button("×")
                .on_hover_text(tr!("Disconnect", "Bağlantıyı kes"))
                .clicked();
        });
        if capture {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Fullscreen(
                    !ui.input(|i| i.viewport().fullscreen.unwrap_or(false)),
                ));
        }
        if self.open_notes {
            ui.add(egui::Label::new(s.profile.notes.as_str()).wrap());
            edit = ui.button(tr!("Edit", "Düzenle")).clicked();
        }
        if connect && let Engine::Web(w) = &s.engine {
            match web_url(&s.address).and_then(|url| w.navigate(&url).map_err(err)) {
                Ok(()) => {}
                Err(e) => self.error = e,
            }
        }
        if save || edit {
            let mut copy = s.profile.clone();
            if save {
                copy.favorite = true;
                if copy.kind == Kind::Browser && s.address != copy.host {
                    copy = Profile::new(Kind::Browser);
                    copy.host.clone_from(&s.address);
                    copy.favorite = true;
                }
            }
            self.dialog = Some(Dialog::Edit(copy));
        }
        ui.separator();
        let rect = ui.available_rect_before_wrap();
        if rect.width() < 40. || rect.height() < 40. {
            return close;
        }
        if restart || matches!(s.engine, Engine::Boot) {
            s.start(parent, ui.ctx(), rect);
        }
        let warning = if let Engine::Web(w) = &s.engine {
            w.data().warning.clone()
        } else {
            None
        };
        if let Some(cert) = warning {
            let mut once = false;
            let mut remember = false;
            ui.add_space(16.);
            ui.vertical_centered(|ui| {
                ui.set_max_width(550.);
                crate::remote::ui::dialog::card(ui, |ui| {
                    ui.label(
                        egui::RichText::new(tr!(
                            "Certificate verification failed",
                            "Sertifika doğrulanamadı"
                        ))
                        .strong()
                        .size(18.)
                        .color(ui.visuals().warn_fg_color),
                    );
                    ui.strong(&cert.site);
                    ui.weak(format!("TLS {}   ·   SHA-256", cert.status));
                    ui.add(
                        egui::Label::new(egui::RichText::new(&cert.hash).monospace().small())
                            .wrap(),
                    );
                    ui.label(tr!(
                        "Verify the fingerprint before continuing.",
                        "Devam etmeden önce sertifika parmak izini doğrulayın."
                    ));
                    ui.separator();
                    ui.horizontal_wrapped(|ui| {
                        if ui.button(tr!("Cancel", "İptal")).clicked() {
                            close = true;
                        }
                        once = ui
                            .button(tr!("Continue for this session", "Bu oturum için devam et"))
                            .clicked();
                        remember = ui
                            .button(tr!("Trust this certificate", "Bu sertifikaya güven"))
                            .clicked();
                    });
                });
            });
            if once || remember {
                s.engine = Engine::Boot;
                if remember {
                    s.temporary_trust = None;
                    s.profile.certificate = Some(cert);
                    if let Some(item) = self
                        .book
                        .items
                        .iter_mut()
                        .find(|p| p.id == s.profile.id && p.same(&s.profile))
                    {
                        item.certificate.clone_from(&s.profile.certificate);
                    } else if !s.was_saved {
                        self.book.upsert(s.profile.clone());
                        s.was_saved = true;
                    }
                    self.dirty = true;
                } else {
                    s.temporary_trust = Some(cert);
                }
            }
        } else {
            match &mut s.engine {
                Engine::Failed(e) => {
                    ui.add_space(18.);
                    ui.heading(&s.profile.name);
                    ui.colored_label(ui.visuals().error_fg_color, e.as_str());
                    if ui.button(tr!("Retry", "Yeniden dene")).clicked() {
                        s.engine = Engine::Boot;
                    }
                    if ui
                        .button(tr!("Edit connection", "Bağlantıyı düzenle"))
                        .clicked()
                    {
                        self.dialog = Some(Dialog::Edit(s.profile.clone()));
                    }
                    if s.profile.kind == Kind::Browser
                        && ui.button("Chrome").clicked()
                        && let Err(problem) = OpenWith::Chrome.open(&s.profile.host)
                    {
                        self.error = problem;
                    }
                }
                Engine::Vnc(v) => v.show(ui),
                Engine::Rdp(_) | Engine::Web(_) => {
                    self.shown.push((id, rect));
                    if !s.ready {
                        ui.spinner();
                    }
                }
                Engine::Boot => {}
            }
        }
        close
    }
}
impl RustdownApp {
    pub(crate) fn workspace_keys(&mut self, ctx: &Context) -> bool {
        if self.remote.work.modal() {
            return true;
        }
        let id = self.tab().id;
        if !self.remote.work.sessions.contains_key(&id) || self.dialog_open() {
            return false;
        }
        let shortcut = self.remote.work.sessions.get(&id).and_then(|s| {
            if let Engine::Web(w) = &s.engine {
                w.shortcut()
            } else {
                None
            }
        });
        if shortcut == Some(87) {
            self.close_tab_shortcut();
            return true;
        }
        if shortcut == Some(340) {
            self.reopen_closed_tab();
            return true;
        }
        if shortcut == Some(68) {
            if let Some(session) = self.remote.work.sessions.get(&id)
                && let Ok(mut p) = Profile::quick(Kind::Browser, &session.address)
            {
                p.favorite = true;
                self.remote.work.dialog = Some(Dialog::Edit(p));
            }
            return true;
        }
        if shortcut == Some(122) || ctx.input(|i| i.key_pressed(Key::F11)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(
                !ctx.input(|i| i.viewport().fullscreen.unwrap_or(false)),
            ));
            return true;
        }
        let ctrl = ctx.input(|i| i.modifiers.ctrl);
        if ctrl && ctx.input(|i| i.modifiers.alt && i.key_pressed(Key::Home)) {
            ctx.memory_mut(egui::Memory::stop_text_input);
            return true;
        }
        let Some(session) = self.remote.work.sessions.get(&id) else {
            return false;
        };
        if self
            .remote
            .work
            .sessions
            .values()
            .any(|s| matches!(&s.engine,Engine::Vnc(v) if v.focused()))
        {
            return true;
        }
        if let Engine::Web(w) = &session.engine {
            if shortcut == Some(76) || ctrl && ctx.input(|i| i.key_pressed(Key::L)) {
                Web::focus_parent(self.windows.parent_window());
                self.remote.work.focus_address = true;
                return true;
            }
            if ctx.input(|i| i.key_pressed(Key::F5) || i.modifiers.ctrl && i.key_pressed(Key::R)) {
                w.action(WebAction::Reload);
                return true;
            }
            if ctx.input(|i| i.key_pressed(Key::F12)) {
                w.action(WebAction::DevTools);
                return true;
            }
            if shortcut == Some(84)
                || ctrl && ctx.input(|i| i.key_pressed(Key::T) && !i.modifiers.shift)
            {
                Web::focus_parent(self.windows.parent_window());
                self.remote.work.focus_quick = true;
                self.show_sidebar_page(SidebarPage::Browser);
                return true;
            }
        }
        false
    }
    pub(crate) fn workspace_frame(&mut self, ctx: &Context) {
        let work = &mut self.remote.work;
        work.shown.clear();
        work.sessions
            .retain(|id, _| self.tabs.iter().any(|t| t.id == *id));
        if let Some(p) = work.launch.take() {
            let existing = work
                .sessions
                .iter()
                .find_map(|(id, s)| s.matches(&p).then_some(*id));
            if let Some(index) = existing.and_then(|id| self.tab_index(id)) {
                let saved = self
                    .remote
                    .work
                    .book
                    .items
                    .iter()
                    .any(|item| item.id == p.id);
                if let Some(session) = self.remote.work.sessions.get_mut(&self.tabs[index].id)
                    && session.failed()
                {
                    *session = Session::new(p, saved);
                    self.tabs[index].connection = Some(session.label());
                    if session.profile.kind == Kind::Browser {
                        self.tabs[index].browser_id = Some(session.profile.id.clone());
                    }
                }
                self.activate_tab(index);
            } else {
                let saved = self
                    .remote
                    .work
                    .book
                    .items
                    .iter()
                    .any(|item| item.id == p.id);
                let s = Session::new(p, saved);
                let tab = Tab {
                    connection: Some(s.label()),
                    browser_id: (s.profile.kind == Kind::Browser).then(|| s.profile.id.clone()),
                    ..Tab::default()
                };
                self.remote.work.sessions.insert(tab.id, s);
                self.add_tab(tab);
            }
            ctx.request_repaint();
        }
        let id = self.tab().id;
        let parent = self.windows.parent_window();
        let block = self.dialog_open() || egui::Popup::is_any_open(ctx);
        let work = &mut self.remote.work;
        if !work.sessions.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
        let active_workspace = work.sessions.contains_key(&id);
        for (tab, s) in &mut work.sessions {
            if s.poll(
                ctx,
                !block && (*tab == id || active_workspace && work.split.contains(tab)),
            ) {
                work.book.record(&s.profile);
                if s.profile.kind != Kind::Browser {
                    if let Some(item) = work
                        .book
                        .items
                        .iter_mut()
                        .find(|item| item.id == s.profile.id)
                    {
                        if item.same(&s.profile) && item.password.is_empty() && s.profile.remember {
                            item.password.clone_from(&s.profile.password);
                            item.remember = true;
                        }
                    } else if !s.was_saved && s.profile.remember && !s.profile.password.is_empty() {
                        work.book.upsert(s.profile.clone());
                    }
                }
                if let Some(t) = self.tabs.iter_mut().find(|t| t.id == *tab) {
                    t.connection = Some(s.label());
                }
                work.dirty = true;
            }
        }
        if !work.sessions.contains_key(&id) {
            return;
        }
        let mut close = None;
        egui::CentralPanel::default().show(ctx, |ui| {
            if work.sessions.len() > 1 {
                ui.horizontal(|ui| {
                    if ui.selectable_label(work.split.is_empty(), "1").clicked() {
                        work.split.clear();
                    }
                    for (label, count, vertical) in
                        [("◫", 2, true), ("⊟", 2, false), ("⊞", 4, true)]
                    {
                        if ui
                            .button(label)
                            .on_hover_text(tr!("Split", "Böl"))
                            .clicked()
                        {
                            work.vertical = vertical;
                            work.split = self
                                .tabs
                                .iter()
                                .filter(|t| t.id != id && work.sessions.contains_key(&t.id))
                                .take(count - 1)
                                .map(|t| t.id)
                                .collect();
                        }
                    }
                });
            }
            work.split
                .retain(|other| work.sessions.contains_key(other) && *other != id);
            let ids: Vec<_> = std::iter::once(id)
                .chain(work.split.iter().copied())
                .collect();
            let area = ui.available_rect_before_wrap();
            let cols = if ids.len() > 2 || ids.len() == 2 && work.vertical {
                2
            } else {
                1
            };
            let rows = ids.len().div_ceil(cols);
            let cell = egui::vec2(area.width() / cols as f32, area.height() / rows as f32);
            for (i, t) in ids.into_iter().enumerate() {
                let rect = egui::Rect::from_min_size(
                    area.min + egui::vec2((i % cols) as f32 * cell.x, (i / cols) as f32 * cell.y),
                    cell,
                )
                .shrink(2.);
                ui.scope_builder(egui::UiBuilder::new().id_salt(t).max_rect(rect), |ui| {
                    ui.set_clip_rect(rect);
                    if block {
                        ui.disable();
                    }
                    if work.display(ui, t, parent) {
                        close = Some(t);
                    }
                });
            }
        });
        if std::mem::take(&mut work.show_transfer) {
            self.show_remote_sidebar();
        }
        if let Some(id) = close {
            self.request_close_tab(id);
        }
    }
    pub(crate) fn workspace_finish(&mut self, ctx: &Context) {
        let quit = self.remote.work.dialogs(ctx);
        let blocked = self.dialog_open() || self.show_about || egui::Popup::is_any_open(ctx);
        let work = &mut self.remote.work;
        for (id, session) in &mut work.sessions {
            let area = work
                .shown
                .iter()
                .find_map(|(i, r)| (*i == *id && !blocked).then_some(*r));
            session.place(area, ctx.pixels_per_point());
        }
        if std::mem::take(&mut work.dirty) && !cfg!(test) && !self.remote.save() {
            self.remote.work.error = self.remote.message.clone();
        }
        if quit {
            self.request_exit();
        }
    }
}
