mod detached;
use super::rdp_bar;
use super::{
    Dialog, Kind, OpenWith, Profile, Rdp, RustdownApp, SidebarPage, Web, WebAction, Workspace,
    egui, err, viewer, web_url,
};
use crate::{menu::Symbol, tab::Tab};
use egui::{Context, Key, Ui};
use std::time::Duration;
pub(super) fn action(ui: &mut Ui, symbol: Symbol, hint: &str, enabled: bool) -> egui::Response {
    let response = ui.add_enabled(
        enabled,
        egui::Button::new("")
            .min_size(egui::vec2(28., 26.))
            .frame(false),
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, hint));
    let color = if !enabled {
        ui.visuals().weak_text_color()
    } else if response.hovered() && symbol == Symbol::Close {
        ui.visuals().error_fg_color
    } else if response.hovered() || response.has_focus() {
        ui.visuals().hyperlink_color
    } else {
        ui.visuals().text_color()
    };
    if enabled && (response.hovered() || response.has_focus()) {
        ui.painter()
            .rect_filled(response.rect, 5., color.gamma_multiply(0.12));
    }
    symbol.draw(ui.painter(), response.rect.center(), color);
    response.on_hover_text(hint).on_disabled_hover_text(hint)
}

fn endpoint(ui: &mut Ui, address: &str, reserved: f32) {
    // Only take the text's natural width, including on an ultrawide monitor.
    let max = (ui.available_width() - reserved).clamp(24., 270.);
    let title = egui::WidgetText::from(egui::RichText::new(address).strong()).into_galley(
        ui,
        Some(egui::TextWrapMode::Truncate),
        max,
        egui::TextStyle::Button,
    );
    ui.label(title).on_hover_text(address);
    ui.add_space(3.);
    ui.separator();
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DesktopAction {
    Taskbar,
    Edit,
    Favorite,
    Reconnect,
    Disconnect,
    Fullscreen,
}

enum Engine {
    Boot,
    Rdp(Rdp),
    Web(Web),
    Vnc(viewer::Shared),
    Rejected,
    Failed(String),
}
pub(super) struct Session {
    window: Option<detached::Desktop>,
    window_pending: Option<bool>,
    pub profile: Profile,
    pub ready: bool,
    engine: Engine,
    address: String,
    last_url: String,
    zoom: f64,
    rdp_zoom: super::display::Zoom,
    rdp_size: egui::Vec2,
    recorded: bool,
    temporary_trust: Option<super::Certificate>,
    was_saved: bool,
    replace: Option<zeroize::Zeroizing<String>>,
}
impl Session {
    fn new(p: Profile, saved: Option<&Profile>) -> Self {
        let replace = saved
            .filter(|item| {
                item.same(&p) && p.kind == Kind::Vnc && p.remember && item.password != p.password
            })
            .map(|item| zeroize::Zeroizing::new(item.password.clone()));
        Self {
            window: None,
            window_pending: p.separate_window().then_some(true),
            address: p.address(),
            last_url: String::new(),
            profile: p,
            ready: false,
            engine: Engine::Boot,
            zoom: 1.,
            rdp_zoom: super::display::Zoom::default(),
            rdp_size: egui::Vec2::ZERO,
            recorded: false,
            temporary_trust: None,
            was_saved: saved.is_some(),
            replace,
        }
    }
    fn start(&mut self, parent: isize, ctx: &Context, rect: egui::Rect) {
        self.recorded = false;
        self.ready = false;
        self.engine = match self.profile.kind {
            Kind::Rdp => {
                let [width, height] = super::display::rdp_resolution(
                    self.profile.resolution,
                    ctx.input(|i| i.viewport().monitor_size),
                    rect.size(),
                    ctx.pixels_per_point(),
                );
                self.rdp_size = egui::vec2(f32::from(width), f32::from(height));
                Rdp::new(parent, &self.profile, i32::from(width), i32::from(height))
                    .map(Engine::Rdp)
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
            Kind::Vnc => viewer::Viewer::start(&self.profile, ctx).map(|v| {
                Engine::Vnc(viewer::Shared(std::sync::Arc::new(std::sync::Mutex::new(
                    v,
                ))))
            }),
        }
        .unwrap_or_else(Engine::Failed);
    }
    pub(super) fn saved(&mut self, p: &Profile) {
        self.was_saved = true;
        if self.profile.separate_window() != p.separate_window() && self.profile.same_target(p) {
            self.window_pending = Some(p.separate_window());
            self.profile.taskbar = p.taskbar;
            self.profile.browser_taskbar = p.browser_taskbar;
        }
        if self.profile.kind == Kind::Rdp
            && !self.ready
            && (!self.profile.same(p)
                || self.profile.password != p.password
                || self.profile.resolution != p.resolution
                || self.profile.color_depth != p.color_depth
                || self.profile.clipboard != p.clipboard)
        {
            // Cancel only the stale attempt. Saving must not start a network operation.
            self.engine = Engine::Failed(
                tr!(
                    "Settings saved. Ready to retry.",
                    "Ayarlar kaydedildi. Yeniden bağlanabilirsiniz."
                )
                .into(),
            );
            self.profile = p.clone();
            self.address = p.address();
        } else if self.profile.same(p) {
            if let Engine::Vnc(v) = &mut self.engine
                && p.clipboard != self.profile.clipboard
            {
                self.profile.clipboard = p.clipboard;
                v.lock().set_clipboard(p.clipboard);
            }
            self.profile.notes.clone_from(&p.notes);
            self.profile.name.clone_from(&p.name);
            if !p.remember {
                use zeroize::Zeroize as _;
                self.profile.remember = false;
                self.profile.password.zeroize();
            }
        }
    }
    fn latest<'a>(&'a self, book: &'a super::Book) -> &'a Profile {
        book.items
            .iter()
            .find(|p| p.id == self.profile.id && p.kind == self.profile.kind)
            .unwrap_or(&self.profile)
    }
    pub(super) fn matches(&self, p: &Profile) -> bool {
        self.profile.same_target(p)
    }
    pub(super) const fn failed(&self) -> bool {
        matches!(self.engine, Engine::Failed(_) | Engine::Rejected)
    }
    fn label(&self) -> String {
        format!("{}  ·  {}", self.profile.kind.label(), self.profile.name)
    }
    fn poll(&mut self, ctx: &Context, foreground: bool) {
        let mut failure = None;
        match &mut self.engine {
            Engine::Boot | Engine::Rejected | Engine::Failed(_) => return,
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
                let mut v = v.lock();
                if v.poll(ctx, foreground) {
                    drop(v);
                    use zeroize::Zeroize as _;
                    self.profile.password.zeroize();
                    self.replace = None;
                    self.engine = Engine::Rejected;
                    self.ready = false;
                    return;
                }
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
    }
    fn accepts_files(&self) -> bool {
        self.ready
            && match &self.engine {
                Engine::Rdp(_) => self.profile.clipboard,
                Engine::Vnc(v) => v.lock().accepts_files(),
                _ => false,
            }
    }
    fn button_label() -> &'static str {
        tr!("Show separately on taskbar", "Görev çubuğunda ayrı göster")
    }
    fn taskbar_action(ui: &mut Ui) -> bool {
        action(ui, Symbol::Taskbar, Self::button_label(), true).clicked()
    }
    fn rdp_toolbar(&mut self, ui: &mut Ui, color: egui::Color32) -> Option<DesktopAction> {
        use egui::{Align, Button, Color32, Layout, RichText, vec2};
        let mut result = None;
        let width = ui.available_width();
        let wide = width >= 540.;
        let zoom = width >= 350. && self.ready;
        let edit = width >= 210.;
        let reconnect = width >= 445.;
        let hint = tr!("Fill screen", "Ekranı kapla");
        let shortcut = format!("{hint}  ·  Ctrl+Alt+Enter  /  F11");
        let address = self.profile.address();
        let status = if self.ready {
            tr!("Connected", "Bağlı")
        } else if self.failed() {
            tr!("Disconnected", "Bağlantı kesildi")
        } else {
            tr!("Connecting", "Bağlanıyor")
        };
        let (icon, response) = ui.allocate_exact_size(vec2(24., 26.), egui::Sense::hover());
        self.profile
            .kind
            .paint(ui.painter(), icon.center(), ui.visuals().dark_mode);
        let at = icon.center() + vec2(7., 5.);
        ui.painter().circle_filled(at, 4.5, ui.visuals().panel_fill);
        ui.painter().circle_filled(at, 3.5, color);
        response.on_hover_text(status);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let more = ui
                .add(Button::new("•••").frame(false).min_size(vec2(30., 26.)))
                .on_hover_text(tr!("Connection options", "Bağlantı seçenekleri"));
            crate::menu::popup_menu(&more).show(|ui| {
                ui.strong(&self.profile.name);
                ui.weak(format!("{status}  ·  {address}"));
                crate::menu::separator(ui);
                if !edit && Symbol::Edit.row(ui, tr!("Edit connection", "Bağlantıyı düzenle")) {
                    result = Some(DesktopAction::Edit);
                }
                if !reconnect && Symbol::Refresh.row(ui, tr!("Reconnect", "Yeniden bağlan")) {
                    result = Some(DesktopAction::Reconnect);
                }
                if !zoom && self.ready {
                    self.rdp_zoom.controls(ui, self.rdp_size);
                }
                if !wide && Symbol::Taskbar.row(ui, Self::button_label()) {
                    result = Some(DesktopAction::Taskbar);
                }
                if Symbol::Copy.row(ui, tr!("Copy address", "Adresi kopyala")) {
                    ui.ctx().copy_text(address.clone());
                    ui.close();
                }
                if Symbol::Favorite.row(ui, tr!("Save as favorite", "Favori olarak kaydet")) {
                    result = Some(DesktopAction::Favorite);
                }
                crate::menu::separator(ui);
                if Symbol::Disconnect.row(ui, tr!("Disconnect", "Bağlantıyı kes")) {
                    result = Some(DesktopAction::Disconnect);
                }
                if result.is_some() {
                    ui.close();
                }
            });
            if wide && self.ready {
                let button = ui.add(
                    Button::new(RichText::new(hint).size(13.).strong().color(Color32::WHITE))
                        .min_size(vec2(96., 27.))
                        .corner_radius(6.)
                        .fill(Color32::from_rgb(0, 100, 182)),
                );
                if button.on_hover_text(&shortcut).clicked() {
                    result = Some(DesktopAction::Fullscreen);
                }
            } else if self.ready && action(ui, Symbol::Fullscreen, &shortcut, true).clicked() {
                result = Some(DesktopAction::Fullscreen);
            }
            if wide && Self::taskbar_action(ui) {
                result = Some(DesktopAction::Taskbar);
            }
            if zoom {
                self.rdp_zoom.controls(ui, self.rdp_size);
            }
            if edit {
                if zoom {
                    ui.separator();
                }
                let pencil = action(
                    ui,
                    Symbol::Edit,
                    tr!("Edit connection", "Bağlantıyı düzenle"),
                    true,
                );
                if pencil.clicked() {
                    result = Some(DesktopAction::Edit);
                }
                if !self.profile.notes.is_empty() {
                    pencil.on_hover_text(&self.profile.notes);
                }
            }
            if reconnect
                && action(
                    ui,
                    Symbol::Refresh,
                    tr!("Reconnect", "Yeniden bağlan"),
                    true,
                )
                .clicked()
            {
                result = Some(DesktopAction::Reconnect);
            }
            if ui.available_width() > 32. {
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let name = &self.profile.name;
                    let custom = !name.is_empty() && name != &self.profile.host && name != &address;
                    let title = if custom { name } else { &address };
                    let response = ui.add(
                        egui::Label::new(RichText::new(title).size(13.5).strong())
                            .truncate()
                            .sense(egui::Sense::click()),
                    );
                    if response.clicked() {
                        result = Some(DesktopAction::Edit);
                    }
                    response
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(tr!("Edit connection", "Bağlantıyı düzenle"));
                    if custom && ui.available_width() > 100. {
                        ui.add_space(5.);
                        ui.add(
                            egui::Label::new(RichText::new(&address).weak().size(12.5)).truncate(),
                        );
                    }
                });
            }
        });
        result
    }

    fn caption(
        &mut self,
        ctx: &Context,
        stretch: &mut bool,
        mode: rdp_bar::Mode,
    ) -> rdp_bar::Action {
        let mut vnc = if let Engine::Vnc(v) = &mut self.engine {
            Some(v.lock())
        } else {
            None
        };
        rdp_bar::show(ctx, &self.profile, vnc.as_deref_mut(), stretch, mode)
    }
    fn render_rdp(
        &mut self,
        ui: &mut Ui,
        id: u64,
        shown: &mut Vec<(u64, egui::Rect)>,
        fill: Option<bool>,
    ) {
        if let Engine::Rdp(client) = &mut self.engine {
            client.expanded = fill.is_some();
            self.rdp_zoom
                .for_screen(fill)
                .show(ui, self.rdp_size, |ui, canvas| {
                    let visible = canvas.intersect(ui.clip_rect());
                    if visible.is_positive() {
                        client.canvas = Some(canvas);
                        shown.push((id, visible));
                    }
                });
            if !self.ready {
                ui.spinner();
            }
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
    pub(in crate::remote) fn vnc_running(&self) -> bool {
        self.sessions.values().any(
            |s| matches!(&s.engine,Engine::Vnc(v) if v.0.try_lock().is_ok_and(|v|v.files.busy())),
        )
    }
    pub(in crate::remote) fn vnc_rows(&self, ui: &mut Ui) {
        for s in self.sessions.values() {
            if let Engine::Vnc(v) = &s.engine
                && let Ok(v) = v.0.try_lock()
                && v.files.busy()
            {
                v.files.status(ui, &s.profile.host);
            }
        }
    }
    pub(in crate::remote) fn vnc_drop(&self, ctx: &Context, pos: Option<egui::Pos2>) -> bool {
        for (id, rect) in &self.shown {
            if let Some(s) = self.sessions.get(id)
                && let Engine::Vnc(v) = &s.engine
                && ctx.input(|i| {
                    pos.or_else(|| i.pointer.hover_pos())
                        .is_some_and(|p| rect.contains(p))
                        && !i.raw.dropped_files.is_empty()
                })
            {
                v.lock().offer_files(ctx.input(|i| {
                    i.raw
                        .dropped_files
                        .iter()
                        .filter_map(|f| f.path.clone())
                        .collect()
                }));
                return true;
            }
        }
        false
    }
    pub(super) fn live_web(&self, id: u64) -> Option<&Web> {
        if let Engine::Web(w) = &self.sessions.get(&id)?.engine {
            Some(w)
        } else {
            None
        }
    }
    pub(crate) fn taskbar_label(&self, id: u64) -> Option<&'static str> {
        self.sessions.get(&id).map(|_| Session::button_label())
    }
    pub(crate) fn toggle_taskbar(&mut self, id: u64) {
        if let Some(s) = self.sessions.get_mut(&id) {
            s.window_pending = Some(s.window.is_none());
        }
    }
    pub(crate) const fn fullscreen(&self) -> bool {
        self.fullscreen.is_some()
    }
    fn toggle_fullscreen(&mut self, ctx: &Context, id: u64) {
        let enable = if let Some((_, previous)) = self.fullscreen.take() {
            previous
        } else {
            self.desktop_cover = self
                .sessions
                .get(&id)
                .is_some_and(|s| s.profile.kind != Kind::Browser);
            self.exit_bar_until = if self.desktop_cover {
                0.
            } else {
                ctx.input(|i| i.time) + 2.5
            };
            let previous = ctx.input(|i| {
                if self.desktop_cover {
                    i.viewport().maximized
                } else {
                    i.viewport().fullscreen
                }
            });
            self.fullscreen = Some((id, previous.unwrap_or(false)));
            true
        };
        self.expand = None;
        if let Some(Session {
            engine: Engine::Web(w),
            ..
        }) = self.sessions.get(&id)
        {
            w.set_expanded(self.fullscreen.is_some());
        }
        ctx.send_viewport_cmd(if self.desktop_cover {
            egui::ViewportCommand::Maximized(enable)
        } else {
            egui::ViewportCommand::Fullscreen(enable)
        });
        ctx.request_repaint();
    }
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
        let detached = ui.ctx().viewport_id() != egui::ViewportId::ROOT;
        if !detached && self.fullscreen.is_some() && s.ready {
            if self.desktop_cover {
                let fill = Some(self.stretch);
                match &mut s.engine {
                    Engine::Vnc(v) => {
                        self.shown.push((id, ui.available_rect_before_wrap()));
                        v.lock().show(ui);
                    }
                    Engine::Rdp(_) => s.render_rdp(ui, id, &mut self.shown, fill),
                    _ => {}
                }
                return false;
            }
            let mut area = ui.available_rect_before_wrap();
            // Child windows cover egui widgets and don't deliver pointer moves
            // to the parent. Reveal the exit strip using client coordinates.
            let now = ui.input(|i| i.time);
            let pointer = crate::win_ffi::drop_position(parent)
                .filter(|_| parent != 0)
                .map(|(x, y)| egui::pos2(x as f32, y as f32) / ui.ctx().pixels_per_point())
                .or_else(|| ui.input(|i| i.pointer.hover_pos()));
            if pointer.is_some_and(|p| {
                area.contains(p)
                    && p.y - area.top() <= if now < self.exit_bar_until { 42. } else { 6. }
            }) {
                self.exit_bar_until = now + 0.8;
            }
            if now < self.exit_bar_until {
                let mut strip = area;
                strip.set_height(36.);
                ui.painter()
                    .rect_filled(strip, 0., egui::Color32::from_rgb(29, 41, 56));
                let mut row = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(strip.shrink2(egui::vec2(12., 2.)))
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                );
                if row
                    .button(tr!(
                        "Exit full screen  ·  Esc / F11",
                        "Tam ekrandan çık  ·  Esc / F11"
                    ))
                    .clicked()
                {
                    self.expand = Some(id);
                    ui.ctx().request_repaint();
                }
                area.min.y = strip.max.y;
                ui.set_clip_rect(area);
            }
            if matches!(s.engine, Engine::Web(_)) {
                self.shown.push((id, area));
            }
            return false;
        }
        let mut close = false;
        let mut edit = false;
        let mut restart = false;
        let mut capture = false;
        let mut toggle_button = false;
        let mut connect = false;
        let mut save = false;
        let wide = ui.available_width() >= 720.;
        let compact = ui.available_width()
            < if s.profile.kind == Kind::Browser {
                520.
            } else {
                390.
            };
        let tiny = ui.available_width() < 275.;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.;
            ui.spacing_mut().button_padding = egui::vec2(5., 3.);
            ui.spacing_mut().interact_size = egui::vec2(25., 26.);
            let color = if s.ready {
                egui::Color32::from_rgb(31, 166, 109)
            } else if s.failed() {
                ui.visuals().error_fg_color
            } else {
                egui::Color32::from_rgb(217, 151, 22)
            };
            if s.profile.kind == Kind::Rdp {
                match s.rdp_toolbar(ui, color) {
                    Some(DesktopAction::Taskbar) => toggle_button = true,
                    Some(DesktopAction::Edit) => edit = true,
                    Some(DesktopAction::Favorite) => save = true,
                    Some(DesktopAction::Reconnect) => restart = true,
                    Some(DesktopAction::Disconnect) => close = true,
                    Some(DesktopAction::Fullscreen) => capture = true,
                    None => {}
                }
                return;
            }
            if s.ready || s.failed() {
                let (dot, response) =
                    ui.allocate_exact_size(egui::vec2(14., 22.), egui::Sense::hover());
                ui.painter().circle_filled(dot.center(), 4., color);
                response.on_hover_text(&s.profile.name);
            } else {
                ui.add(egui::Spinner::new().size(15.))
                    .on_hover_text(&s.profile.name);
            }
            if let Engine::Web(w) = &s.engine {
                let origin = w.site();
                let has_password = origin.as_ref().is_some_and(|site| self.book.has_site(site));
                let hint = tr!(
                    "Site passwords · included in encrypted backups",
                    "Site parolaları · şifreli yedeğe dahil"
                );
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
                if w.data().automatic {
                    if ui
                        .button(egui::RichText::new("⚠ TLS").color(ui.visuals().warn_fg_color))
                        .on_hover_text(tr!(
                            "Stop trusting this site automatically",
                            "Bu adrese otomatik güvenmeyi kaldır"
                        ))
                        .clicked()
                    {
                        match Web::trust_site(&s.profile.host, false) {
                            Ok(()) => {
                                s.temporary_trust = None;
                                restart = true;
                            }
                            Err(error) => self.error = error.to_string(),
                        }
                    }
                } else if w.data().excepted {
                    ui.colored_label(ui.visuals().warn_fg_color, "⚠ TLS");
                }
                let mut output = egui::TextEdit::singleline(&mut s.address)
                    .desired_width(
                        (ui.available_width()
                            - if tiny {
                                104.
                            } else if compact {
                                166.
                            } else {
                                199.
                            })
                        .max(30.),
                    )
                    .id_salt(("address", id))
                    .show(ui);
                let r = output.response;
                crate::menu::context_menu(&r, |ui| {
                    if crate::menu::Symbol::Code.row(ui, tr!("Measure site", "Siteyi ölç")) {
                        crate::remote::api::from_text(ui.ctx(), s.address.clone(), true);
                    }
                });
                if self.focus_address == Some(id) {
                    r.request_focus();
                    output
                        .state
                        .cursor
                        .set_char_range(Some(egui::text::CCursorRange::two(
                            egui::text::CCursor::new(0),
                            egui::text::CCursor::new(s.address.chars().count()),
                        )));
                    output.state.store(ui.ctx(), r.id);
                    self.focus_address = None;
                }
                connect = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                if !tiny {
                    let key = action(ui, Symbol::SiteKey, hint, origin.is_some());
                    if has_password {
                        ui.painter().circle_filled(
                            key.rect.right_top() + egui::vec2(-4., 5.),
                            3.,
                            egui::Color32::from_rgb(27, 168, 114),
                        );
                    }
                    if key.clicked()
                        && let Some(site) = &origin
                    {
                        self.site_editor = Some(super::sites::Editor::new(id, site, &self.book));
                    }
                }
                save =
                    !compact && action(ui, Symbol::Favorite, tr!("Save", "Kaydet"), true).clicked();
                ui.menu_button("⋯", |ui| {
                    if let Some(site) = &origin
                        && Symbol::SiteKey.row(ui, tr!("Site passwords", "Site parolaları"))
                    {
                        self.site_editor = Some(super::sites::Editor::new(id, site, &self.book));
                        ui.close();
                    }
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
                    if ui.available_width() > 1170. {
                        985.
                    } else {
                        645.
                    }
                } else if compact {
                    206.
                } else {
                    291.
                };
                if !tiny {
                    endpoint(ui, &s.profile.address(), reserved);
                }
                if let Engine::Vnc(v) = &mut s.engine {
                    let mut v = v.lock();
                    if wide {
                        let width = (ui.available_width() - 168.).max(235.);
                        v.controls(ui, width);
                    } else {
                        v.compact(ui);
                    }
                }
                if !compact {
                    ui.separator();
                    restart = action(
                        ui,
                        Symbol::Refresh,
                        tr!("Reconnect", "Yeniden bağlan"),
                        s.ready,
                    )
                    .clicked();
                    save = action(ui, Symbol::Favorite, tr!("Save", "Kaydet"), true).clicked();
                }
            }
            let pencil = action(
                ui,
                Symbol::Edit,
                tr!("Edit connection", "Bağlantıyı düzenle"),
                true,
            );
            edit = pencil.clicked();
            if !s.profile.notes.is_empty() {
                pencil.on_hover_text(&s.profile.notes);
            }
            if detached {
                return;
            }
            if !tiny {
                toggle_button = Session::taskbar_action(ui);
            }
            if !tiny || s.profile.kind != Kind::Browser {
                capture = action(
                    ui,
                    Symbol::Fullscreen,
                    if s.profile.kind == Kind::Browser {
                        tr!("Full screen · F11", "Tam ekran · F11")
                    } else {
                        tr!("Fill screen · F11", "Ekranı kapla · F11")
                    },
                    s.ready,
                )
                .clicked();
            }
            ui.separator();
            close = action(ui, Symbol::Close, tr!("Disconnect", "Bağlantıyı kes"), true).clicked();
        });
        if capture && s.ready {
            self.expand = Some(id);
            ui.ctx().request_repaint();
        }
        if connect && let Engine::Web(w) = &s.engine {
            match web_url(&s.address).and_then(|url| w.navigate(&url).map_err(err)) {
                Ok(()) => {}
                Err(e) => self.error = e,
            }
        }
        if save || edit {
            // A running session may predate an edit to this account.
            let mut copy = s.latest(&self.book).clone();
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
        if s.profile.kind == Kind::Rdp
            && self
                .paste_hint
                .is_some_and(|t| t.elapsed() < Duration::from_secs(8))
        {
            ui.strong(tr!(
                "Files copied. Press Ctrl+V inside the remote folder.",
                "Dosyalar panoda. Uzak klasörde Ctrl+V ile yapıştırın."
            ));
        }
        let rect = ui.available_rect_before_wrap();
        if rect.width() < 40. || rect.height() < 40. {
            return close;
        }
        if restart && s.profile.kind == Kind::Rdp {
            let current = s.latest(&self.book).clone();
            self.request_connection(current, true);
            ui.ctx().request_repaint();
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
            let mut automatic = false;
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
                        automatic = ui.button(tr!("Always trust this address", "Bu adrese her zaman güven"))
                            .on_hover_text(tr!("Includes new certificates. The server identity may be unverified.", "Yeni sertifikalar da kabul edilir. Sunucunun kimliği doğrulanamayabilir."))
                            .clicked();
                    });
                });
            });
            if automatic {
                match Web::trust_site(&cert.site, true) {
                    Ok(()) => {
                        s.temporary_trust = None;
                        s.engine = Engine::Boot;
                        ui.ctx().request_repaint();
                    }
                    Err(error) => self.error = error.to_string(),
                }
            } else if once || remember {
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
                        if s.profile.kind == Kind::Rdp {
                            let current = s.latest(&self.book).clone();
                            self.request_connection(current, true);
                            ui.ctx().request_repaint();
                            return close;
                        } else if s.profile.kind == Kind::Vnc && s.profile.password.is_empty() {
                            self.dialog = Some(Dialog::Login {
                                profile: s.profile.clone(),
                                rejected: false,
                                focus: true,
                            });
                        } else {
                            s.engine = Engine::Boot;
                        }
                    }
                    if ui
                        .button(tr!("Edit connection", "Bağlantıyı düzenle"))
                        .clicked()
                    {
                        self.dialog = Some(Dialog::Edit(s.latest(&self.book).clone()));
                    }
                    if s.profile.kind == Kind::Browser
                        && ui.button("Chrome").clicked()
                        && let Err(problem) = OpenWith::Chrome.open(&s.profile.host)
                    {
                        self.error = problem;
                    }
                }
                Engine::Vnc(v) => {
                    if !detached {
                        self.shown.push((id, rect));
                    }
                    v.lock().show(ui);
                }
                Engine::Rdp(_) => s.render_rdp(ui, id, &mut self.shown, None),
                Engine::Web(_) => {
                    self.shown.push((id, rect));
                    if !s.ready {
                        ui.spinner();
                    }
                }
                Engine::Rejected | Engine::Boot => {}
            }
        }
        if toggle_button {
            self.toggle_taskbar(id);
        }
        close
    }
}
impl RustdownApp {
    pub(crate) fn workspace_keys(&mut self, ctx: &Context) -> bool {
        let active = self.tab().id;
        if let Some((id, _)) = self.remote.work.fullscreen
            && (id != active || self.remote.work.sessions.get(&id).is_none_or(|s| !s.ready))
        {
            self.remote.work.toggle_fullscreen(ctx, id);
        }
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
        let expanded = self.remote.work.fullscreen();
        let is_rdp = self
            .remote
            .work
            .sessions
            .get(&id)
            .is_some_and(|s| s.profile.kind == Kind::Rdp);
        let local = self
            .remote
            .work
            .rdp_keys
            .as_ref()
            .is_some_and(crate::win_ffi::LocalKey::take_press)
            && is_rdp;
        let native = self.remote.work.sessions.iter_mut().find_map(|(tab, s)| {
            if s.window.is_none()
                && let Engine::Rdp(client) = &mut s.engine
                && let Some(toggle) = client.take_fullscreen()
                && (toggle || expanded && *tab == id)
            {
                Some(*tab)
            } else {
                None
            }
        });
        let toggle_key = ctx.input_mut(|i| {
            let mut toggle = false;
            i.events.retain(|event| {
                if let egui::Event::Key {
                    key,
                    physical_key,
                    modifiers,
                    pressed,
                    repeat,
                    ..
                } = event
                    && (*key == Key::F11
                        || *physical_key == Some(Key::F11)
                        || expanded && *key == Key::Escape
                        || is_rdp
                            && *key == Key::Enter
                            && modifiers.ctrl
                            && modifiers.alt
                            && !modifiers.shift)
                {
                    toggle |= *pressed && !*repeat;
                    return false;
                }
                true
            });
            toggle
        });
        if let Some(tab) = self.remote.work.expand.take().or(native).or_else(|| {
            (shortcut == Some(122) || expanded && shortcut == Some(27) || toggle_key || local)
                .then_some(id)
        }) && (tab == id || self.remote.work.split.contains(&tab))
            && self.remote.work.sessions.get(&tab).is_some_and(|s| s.ready)
        {
            if let Some(index) = self.tab_index(tab)
                && tab != id
            {
                if let Some(other) = self
                    .remote
                    .work
                    .split
                    .iter_mut()
                    .find(|other| **other == tab)
                {
                    *other = id;
                }
                self.activate_tab(index);
            }
            self.remote.work.toggle_fullscreen(ctx, tab);
            return true;
        }
        if toggle_key || ctx.input(|i| i.key_pressed(Key::F11)) {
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
        if !crate::explorer_ui::manager::focused(ctx)
            && self
                .remote
                .work
                .sessions
                .values()
                .any(|s| matches!(&s.engine,Engine::Vnc(v) if v.lock().focused()))
        {
            return true;
        }
        if let Engine::Web(w) = &session.engine {
            if shortcut == Some(76) || ctrl && ctx.input(|i| i.key_pressed(Key::L)) {
                Web::focus_parent(self.windows.parent_window());
                self.remote.work.focus_address = Some(id);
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
            .retain(|id, s| s.window.is_some() || self.tabs.iter().any(|t| t.id == *id));
        if let Some(mut p) = work.launch.take() {
            work.book.apply_vnc_settings(&mut p);
            let reconnect = std::mem::take(&mut work.reconnect);
            let existing = work
                .sessions
                .iter()
                .find_map(|(id, s)| s.matches(&p).then_some(*id))
                .or_else(|| {
                    work.sessions.iter().find_map(|(id, s)| {
                        (matches!(p.kind, Kind::Rdp | Kind::Vnc)
                            && s.profile.kind == p.kind
                            && s.profile.id == p.id
                            && (reconnect || !s.ready))
                            .then_some(*id)
                    })
                });
            if let Some(id) = existing
                && let Some(s) = work.sessions.get_mut(&id)
                && let Some(mut window) = s.window.take()
            {
                window.focus();
                if s.failed() || (s.profile.id == p.id && (reconnect || !s.matches(&p))) {
                    let saved = work.book.items.iter().find(|item| item.id == p.id);
                    *s = Session::new(p, saved);
                    s.window_pending = None;
                    window.refresh_icon(&s.profile);
                }
                s.window = Some(window);
            } else if let Some(index) = existing.and_then(|id| self.tab_index(id)) {
                let saved = self
                    .remote
                    .work
                    .book
                    .items
                    .iter()
                    .find(|item| item.id == p.id);
                if let Some(session) = self.remote.work.sessions.get_mut(&self.tabs[index].id)
                    && (session.failed()
                        || (session.profile.id == p.id && (reconnect || !session.matches(&p))))
                {
                    *session = Session::new(p, saved);
                    // Reconnecting the same tab keeps its one-off choice.
                    session.window_pending = None;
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
                    .find(|item| item.id == p.id);
                let mut s = Session::new(p, saved);
                let tab = Tab {
                    connection: Some(s.label()),
                    browser_id: (s.profile.kind == Kind::Browser).then(|| s.profile.id.clone()),
                    ..Tab::default()
                };
                let tab_id = tab.id;
                if s.window_pending.take() == Some(true) && self.can_detach(ctx) {
                    s.window = Some(detached::Desktop::new(&s.profile));
                } else {
                    self.add_tab(tab);
                }
                self.remote.work.sessions.insert(tab_id, s);
            }
            ctx.request_repaint();
        }
        self.desktop_windows(ctx);
        let remote = &mut self.remote;
        for s in remote.work.sessions.values() {
            if let Engine::Vnc(v) = &s.engine
                && let Ok(mut v) = v.0.try_lock()
            {
                remote.work.vnc_clipboard.append(&mut v.files.keep);
                if let Some(view) = v.files.changed.take() {
                    for item in remote
                        .work
                        .book
                        .items
                        .iter_mut()
                        .chain(&mut remote.work.book.recent)
                    {
                        if (item.id == s.profile.id || item.same(&s.profile))
                            && item.kind == Kind::Vnc
                            && item.host.eq_ignore_ascii_case(&s.profile.host)
                            && item.port == s.profile.port
                        {
                            item.file_view = Some(view.clone());
                            remote.work.dirty = true;
                        }
                    }
                }
                for mut log in v.files.logs.drain(..) {
                    log.account = format!("VNC · {}", s.profile.host);
                    if log.error.is_some() {
                        remote.problems.push(remote.history.len());
                    }
                    remote.history.push_front(log);
                }
            }
        }
        let id = self.tab().id;
        let parent = self.windows.parent_window();
        let modal = self.dialog_open();
        let block = modal || egui::Popup::is_any_open(ctx);
        let work = &mut self.remote.work;
        if !work.sessions.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
        let active_workspace = work.sessions.contains_key(&id);
        for (tab, s) in &mut work.sessions {
            if let Engine::Web(w) = &s.engine
                && w.take_fill_failure()
            {
                work.error=tr!("Could not fill this form. Use the key button to copy your login.","Bu form doldurulamadı. Anahtar düğmesinden giriş bilgilerini kopyalayabilirsiniz.").into();
            }
            if s.window.is_none() {
                s.poll(
                    ctx,
                    !block
                        && (*tab == id
                            || active_workspace
                                && work.fullscreen.is_none()
                                && work.split.contains(tab)),
                );
            }
            if s.ready && !s.recorded {
                if s.profile.kind == Kind::Vnc
                    && s.profile.vnc.cover
                    && s.window.is_none()
                    && *tab == id
                    && work.fullscreen.is_none()
                {
                    work.expand = Some(id);
                    ctx.request_repaint();
                }
                s.recorded = true;
                work.book.record(&s.profile);
                if s.profile.kind != Kind::Browser {
                    if let Some(item) = work
                        .book
                        .items
                        .iter_mut()
                        .find(|item| item.id == s.profile.id)
                    {
                        if item.same(&s.profile)
                            && s.profile.remember
                            && (item.password.is_empty()
                                || s.replace
                                    .as_ref()
                                    .is_some_and(|before| **before == item.password))
                        {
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
                s.replace = None;
                work.dirty = true;
            }
            if *tab == id && !block && work.dialog.is_none() && matches!(s.engine, Engine::Rejected)
            {
                s.engine = Engine::Failed(super::rejected_message().into());
                work.dialog = Some(Dialog::Login {
                    profile: s.profile.clone(),
                    rejected: true,
                    focus: true,
                });
            }
        }
        if !work.sessions.contains_key(&id) {
            return;
        }
        let mut close = None;
        let mut file_drop = None;
        let fullscreen = work.fullscreen();
        if fullscreen && work.desktop_cover {
            if let Some(s) = work.sessions.get_mut(&id) {
                match s.caption(ctx, &mut work.stretch, rdp_bar::Mode::Tab) {
                    rdp_bar::Action::Edit => {
                        work.dialog = Some(Dialog::Edit(s.latest(&work.book).clone()));
                        ctx.request_repaint();
                    }
                    rdp_bar::Action::Close => close = Some(id),
                    rdp_bar::Action::Toggle => {
                        work.expand = Some(id);
                        ctx.request_repaint();
                    }
                    _ => {}
                }
            }
        } else if fullscreen {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
        let mut panel = egui::CentralPanel::default();
        if fullscreen {
            panel = panel.frame(egui::Frame::NONE.fill(egui::Color32::BLACK));
        }
        panel.show(ctx, |ui| {
            if !fullscreen
                && work
                    .sessions
                    .values()
                    .filter(|s| s.window.is_none())
                    .nth(1)
                    .is_some()
            {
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
                .chain(work.split.iter().copied().filter(|_| !fullscreen))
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
                .shrink(if fullscreen { 0. } else { 2. });
                ui.scope_builder(egui::UiBuilder::new().id_salt(t).max_rect(rect), |ui| {
                    ui.set_clip_rect(rect);
                    if modal {
                        ui.disable();
                    }
                    if !block
                        && let Some(session) = work.sessions.get(&t)
                        && session.ready
                        && session.profile.kind != Kind::Browser
                        && let Some(source) = egui::DragAndDrop::payload::<std::path::PathBuf>(ctx)
                    {
                        let accepts = session.accepts_files();
                        let prompt = if !accepts {
                            tr!(
                                "Clipboard sharing is off or this session is read-only.",
                                "Pano paylaşımı kapalı veya oturum salt okunur."
                            )
                        } else if session.profile.kind == Kind::Rdp {
                            tr!(
                                "Drop to copy, then paste in the remote folder with Ctrl+V",
                                "Kopyalamak için bırakın, uzak klasörde Ctrl+V ile yapıştırın"
                            )
                        } else {
                            tr!(
                                "Drop to choose a destination folder",
                                "Hedef klasörü seçmek için bırakın"
                            )
                        };
                        let over = ui.rect_contains_pointer(rect);
                        let ink = ui.visuals().text_color();
                        ui.painter().rect_filled(
                            rect,
                            8.,
                            ui.visuals()
                                .selection
                                .bg_fill
                                .gamma_multiply(if accepts && over { 0.18 } else { 0.07 }),
                        );
                        ui.centered_and_justified(|ui| {
                            ui.label(
                                egui::RichText::new(format!("{}\n{prompt}", session.profile.name))
                                    .color(ink)
                                    .strong(),
                            );
                        });
                        if over && accepts && ctx.input(|i| i.pointer.primary_released()) {
                            let paths = crate::explorer_ui::manager::paths(ctx, &source);
                            egui::DragAndDrop::clear_payload(ctx);
                            if let Engine::Vnc(v) = &session.engine {
                                v.lock().offer_files(paths);
                                ctx.request_repaint();
                            } else {
                                file_drop = Some(paths);
                            }
                        }
                        return;
                    }
                    if work.display(ui, t, parent) {
                        close = Some(t);
                    }
                });
            }
        });
        if let Some(files) = file_drop {
            self.remote.rdp_drop(ctx, &files);
        }
        if let Some(id) = close {
            self.request_close_tab(id);
        }
    }
    pub(crate) fn workspace_finish(&mut self, ctx: &Context) {
        if self.remote.work.modal() && !self.remote.work.sessions.is_empty() {
            Web::focus_local_input(self.windows.parent_window());
        }
        let renaming = self.remote.work.rename.is_some();
        let quit = if self.remote.work.site_editor.is_some() {
            self.remote.site_password_dialog(ctx);
            false
        } else {
            self.remote.work.dialogs(ctx)
        };
        if renaming && self.remote.work.rename.is_none() {
            for tab in &mut self.tabs {
                if let Some(s) = self.remote.work.sessions.get(&tab.id) {
                    tab.connection = Some(s.label());
                }
            }
        }
        let blocked = self.dialog_open() || self.show_about || egui::Popup::is_any_open(ctx);
        let parent = self.windows.parent_window();
        let active = self.tab().id;
        let work = &mut self.remote.work;
        if !work.modal()
            && let Some(id) = work.return_to_window.take()
            && let Some(window) = work.sessions.get(&id).and_then(|s| s.window.as_ref())
            && ctx.input(|i| i.focused)
        {
            window.focus();
        }
        // The embedded control may consume keys before our STA sees them.
        // Stop handling them immediately when hidden, editing a form or outside RDP.
        let expanded = work.fullscreen();
        if parent != 0
            && !blocked
            && (expanded || work.split.is_empty())
            && work.shown.iter().any(|(id, _)| *id == active)
            && work
                .sessions
                .get(&active)
                .is_some_and(|s| s.ready && matches!(s.engine, Engine::Rdp(_)))
        {
            work.rdp_keys
                .get_or_insert_with(|| crate::win_ffi::LocalKey::for_rdp(parent, ctx, expanded))
                .set_expanded(expanded);
        } else {
            work.rdp_keys = None;
        }
        for (id, session) in &mut work.sessions {
            if session.window.is_some() {
                continue;
            }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_browser_profiles_use_tabs_and_explicit_window_choice_survives_restore()
    -> Result<(), String> {
        let mut old: Profile = serde_json::from_str(
            r#"{"kind":"Browser","host":"https://demo.invalid","port":443,"taskbar":false}"#,
        )
        .map_err(err)?;
        old.normalize()?;
        assert!(!old.separate_window());
        old.browser_taskbar = true;
        let mut restored: Profile =
            serde_json::from_str(&serde_json::to_string(&old).map_err(err)?).map_err(err)?;
        restored.normalize()?;
        assert!(restored.separate_window());
        Ok(())
    }
    #[test]
    fn desktops_open_in_windows_and_browser_in_a_tab_until_changed() -> Result<(), String> {
        let mut work = Workspace::default();
        for kind in [Kind::Rdp, Kind::Vnc, Kind::Browser] {
            let mut profile = Profile::quick(kind, "demo.invalid")?;
            let separate = kind != Kind::Browser;
            assert_eq!(profile.separate_window(), separate);
            profile.normalize()?;
            let mut session = Session::new(profile.clone(), None);
            assert_eq!(session.window_pending, separate.then_some(true));
            profile.taskbar = false;
            profile.browser_taskbar = !separate;
            session.saved(&profile);
            assert_eq!(session.window_pending, Some(!separate));
            work.sessions.insert(1, session);
            assert!(work.taskbar_label(1).is_some());
        }
        assert!(work.taskbar_label(2).is_none());
        Ok(())
    }

    #[test]
    fn editing_a_bad_rdp_port_reuses_one_tab_and_its_saved_password() -> Result<(), String> {
        use crate::test_harness::{Harness, find_text};
        let ctx = Harness::new().ctx;
        let mut app = RustdownApp::default();
        let mut p = Profile::quick(Kind::Rdp, "demo.example:3399")?;
        p.password = "fixture".into();
        app.remote.work.save(p.clone());
        app.remote.work.open(p.clone());
        let frame = |app: &mut RustdownApp, events| {
            let mut input = crate::diagnostics::diagnostics_raw_input();
            input.events = events;
            ctx.run(input, |ctx| {
                app.workspace_keys(ctx);
                app.workspace_frame(ctx);
                app.workspace_finish(ctx);
            })
        };
        frame(&mut app, vec![]);
        let id = app.tab().id;
        assert!(app.remote.work.sessions[&id].failed());
        app.remote.work.dialog = Some(Dialog::Edit(p.clone()));
        for _ in 0..4 {
            frame(&mut app, vec![]);
        }
        let out = frame(&mut app, vec![]);
        let pos = find_text(&out, "3399").ok_or("missing port")?.center();
        for pressed in [true, false] {
            frame(
                &mut app,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
        }
        frame(&mut app, vec![egui::Event::Text("3389".into())]);
        assert_eq!(app.remote.work.editing_port, "3389");
        frame(
            &mut app,
            vec![egui::Event::Key {
                key: Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        frame(&mut app, vec![]);
        let work = &app.remote.work;
        assert!(!work.modal(), "{}", work.edit_error);
        assert_eq!(app.tab().id, id);
        assert_eq!(work.sessions.len(), 1);
        let item = work.book.find(&p.id).ok_or("missing profile")?;
        assert_eq!(item.port, 3389);
        assert_eq!(item.password, "fixture");
        assert!(work.sessions[&id].profile == *item);
        Ok(())
    }

    #[test]
    fn save_does_not_redirect_a_live_session_or_leave_a_pending_attempt_on_the_old_port()
    -> Result<(), String> {
        let mut work = Workspace::default();
        let mut p = Profile::quick(Kind::Rdp, "server.example:3399")?;
        p.password = "fixture".into();
        work.save(p.clone());
        let mut s = Session::new(p.clone(), Some(&p));
        s.ready = true;
        work.sessions.insert(1, s);
        p.port = 3389;
        work.save(p.clone());
        let session = &work.sessions[&1];
        assert!(session.ready && session.profile.port == 3399);
        assert_eq!(session.latest(&work.book).port, 3389);
        assert!(work.launch.is_none());
        work.sessions.insert(1, Session::new(p.clone(), Some(&p)));
        p.port = 3390;
        work.save(p);
        assert!(work.sessions[&1].failed());
        assert_eq!(work.sessions[&1].profile.port, 3390);
        Ok(())
    }

    #[test]
    fn rdp_color_change_waits_for_reconnect_and_replaces_pending_settings() -> Result<(), String> {
        let mut work = Workspace::default();
        let mut p = Profile::quick(Kind::Rdp, "server.example")?;
        let mut active = Session::new(p.clone(), Some(&p));
        active.ready = true;
        work.sessions.insert(1, active);
        work.sessions.insert(2, Session::new(p.clone(), Some(&p)));
        p.color_depth = crate::remote::work::RdpColorDepth::Bpp24;
        work.save(p);
        assert_eq!(work.sessions[&1].profile.color_depth as u8, 16);
        assert_eq!(work.sessions[&1].latest(&work.book).color_depth as u8, 24);
        assert_eq!(work.sessions[&2].profile.color_depth as u8, 24);
        assert!(work.sessions[&2].failed());
        assert!(work.launch.is_none());
        Ok(())
    }

    #[test]
    fn rdp_profile_keeps_local_keyboard_input() -> Result<(), String> {
        let ctx = crate::test_harness::Harness::new().ctx;
        let mut app = crate::RustdownApp::default();
        let id = app.tab().id;
        let profile = Profile::quick(Kind::Rdp, "demo.example")?;
        let mut session = Session::new(profile.clone(), None);
        session.engine = Engine::Failed("offline".into());
        session.ready = true;
        app.remote.work.sessions.insert(id, session);
        app.remote.work.dialog = Some(Dialog::Edit(profile));
        for step in 0..6 {
            let mut input = crate::diagnostics::diagnostics_raw_input();
            if step == 4 {
                input.events.push(egui::Event::Text("YEREL".into()));
            }
            let _ = ctx.run(input, |ctx| {
                app.workspace_keys(ctx);
                app.workspace_frame(ctx);
                app.workspace_finish(ctx);
            });
        }
        assert!(
            matches!(app.remote.work.dialog,Some(Dialog::Edit(ref p)) if p.name.contains("YEREL"))
        );
        Ok(())
    }
    #[test]
    fn pencil_opens_current_profile_in_one_click_without_an_extra_row() -> Result<(), String> {
        use crate::test_harness::{Harness, find_text};
        let ctx = Harness::new().ctx;
        let mut work = Workspace::default();
        let mut p = Profile::quick(Kind::Rdp, "demo.example")?;
        let mut session = Session::new(p.clone(), Some(&p));
        session.engine = Engine::Failed("offline".into());
        work.sessions.insert(1, session);
        p.notes = "latest notes".into();
        work.book.upsert(p);
        let mut pos = egui::Pos2::ZERO;
        for step in 0..3 {
            let mut input = crate::diagnostics::diagnostics_raw_input();
            if step > 0 {
                input.events.push(egui::Event::PointerMoved(pos));
                input.events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: step == 1,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            let output = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    work.display(ui, 1, 0);
                });
            });
            if step == 0 {
                pos = find_text(&output, "\u{e70f}")
                    .or_else(|| find_text(&output, "✎"))
                    .ok_or("missing edit icon")?
                    .center();
                assert!(pos.y < 50.);
            }
        }
        assert!(matches!(work.dialog, Some(Dialog::Edit(ref p)) if p.notes == "latest notes"));
        Ok(())
    }
    #[test]
    fn rdp_toolbar_places_actions_on_the_right_and_new_shortcut_restores_tab() -> Result<(), String>
    {
        use crate::test_harness::{Harness, find_text};
        let ctx = Harness::new().ctx;
        let mut app = RustdownApp::default();
        let id = app.tab().id;
        let mut profile = Profile::quick(Kind::Rdp, "demo.example:3391")?;
        profile.name = "Office".into();
        let mut s = Session::new(profile, None);
        s.ready = true;
        // Exercise the real toolbar without booting an ActiveX client on the test host.
        let mut clicked = None;
        let mut pos = egui::Pos2::ZERO;
        for step in 0..3 {
            let mut input = crate::diagnostics::diagnostics_raw_input();
            if step > 0 {
                input.events.push(egui::Event::PointerMoved(pos));
                input.events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: step == 1,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            let output = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        clicked = s.rdp_toolbar(ui, egui::Color32::GREEN);
                    });
                });
            });
            if step == 0 {
                let title = find_text(&output, "Office").ok_or("no name")?;
                let addr = find_text(&output, "demo.example:3391").ok_or("no address")?;
                pos = find_text(&output, tr!("Fill screen", "Ekranı kapla"))
                    .ok_or("no fullscreen")?
                    .center();
                assert!(title.right() < addr.left() && addr.right() < pos.x && pos.x > 800.);
                assert!((title.center().y - pos.y).abs() < 5.);
            }
        }
        assert!(matches!(clicked, Some(DesktopAction::Fullscreen)));
        app.remote.work.sessions.insert(id, s);
        app.remote.work.expand = Some(id);
        for expected in [true, false] {
            let mut input = crate::diagnostics::diagnostics_raw_input();
            if !expected {
                input.events.push(egui::Event::Key {
                    key: Key::Enter,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::CTRL | egui::Modifiers::ALT,
                });
            }
            let _ = ctx.run(input, |ctx| {
                app.workspace_keys(ctx);
            });
            assert_eq!(app.remote.work.fullscreen(), expected);
            assert!(app.remote.work.sessions[&id].ready);
        }
        Ok(())
    }
    #[test]
    fn f11_is_reversible_for_one_session_and_leaves_the_layout_untouched() -> Result<(), String> {
        for kind in [Kind::Vnc, Kind::Rdp] {
            let mut app = RustdownApp::default();
            let ctx = crate::test_harness::Harness::new().ctx;
            let id = app.tab().id;
            let mut s = Session::new(Profile::quick(kind, "fixture.example")?, None);
            s.ready = true;
            app.remote.work.sessions.insert(id, s);
            app.remote.work.split = vec![id + 1];
            // Press, auto-repeat while held, release, then press again.
            for (step, (pressed, expected)) in
                [(true, true), (true, true), (false, true), (true, false)]
                    .into_iter()
                    .enumerate()
            {
                let mut input = crate::diagnostics::diagnostics_raw_input();
                input.events.push(egui::Event::Key {
                    key: Key::F11,
                    physical_key: None,
                    pressed,
                    repeat: step == 1,
                    modifiers: egui::Modifiers::NONE,
                });
                let _ = ctx.run(input, |ctx| {
                    app.workspace_keys(ctx);
                });
                assert_eq!(
                    app.remote.work.fullscreen(),
                    expected,
                    "{kind:?} step {step}"
                );
                assert_eq!(app.remote.work.split, vec![id + 1]);
            }
        }
        Ok(())
    }
    #[test]
    fn fullscreen_toolbar_and_escape_restore_the_session_without_disconnect() -> Result<(), String>
    {
        for kind in [Kind::Browser, Kind::Vnc, Kind::Rdp] {
            let mut app = RustdownApp::default();
            let ctx = crate::test_harness::Harness::new().ctx;
            let id = app.tab().id;
            let mut s = Session::new(Profile::quick(kind, "demo.example")?, None);
            s.ready = true;
            app.remote.work.sessions.insert(id, s);
            for via_escape in [false, true] {
                app.remote.work.expand = Some(id);
                let output = ctx.run(crate::diagnostics::diagnostics_raw_input(), |ctx| {
                    app.workspace_keys(ctx);
                });
                assert!(app.remote.work.fullscreen());
                let commands = &output.viewport_output[&egui::ViewportId::ROOT].commands;
                assert!(commands.iter().any(|cmd| if kind == Kind::Browser {
                    matches!(cmd, egui::ViewportCommand::Fullscreen(true))
                } else {
                    matches!(cmd, egui::ViewportCommand::Maximized(true))
                }));
                let mut input = crate::diagnostics::diagnostics_raw_input();
                if via_escape {
                    input.events.push(egui::Event::Key {
                        key: Key::Escape,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    });
                } else {
                    app.remote.work.expand = Some(id);
                }
                let _ = ctx.run(input, |ctx| {
                    app.workspace_keys(ctx);
                });
                assert!(!app.remote.work.fullscreen());
                assert!(app.remote.work.sessions[&id].ready);
            }
        }
        Ok(())
    }
    #[test]
    fn vnc_retry_is_prompted_once_in_the_existing_tab() -> Result<(), String> {
        let mut app = RustdownApp::default();
        let ctx = crate::test_harness::Harness::new().ctx;
        let mut p = Profile::quick(Kind::Vnc, "lab.invalid")?;
        p.password = "fixture".into();
        app.remote.work.save(p.clone());
        let id = app.tab().id;
        let mut s = Session::new(p, None);
        s.profile.password.clear();
        s.engine = Engine::Rejected;
        app.remote.work.sessions.insert(id, s);
        let _ = ctx.run(crate::diagnostics::diagnostics_raw_input(), |ctx| {
            app.workspace_frame(ctx);
        });
        assert!(
            matches!(app.remote.work.dialog.take(),Some(Dialog::Login{rejected:true,profile,..}) if profile.password.is_empty())
        );
        let _ = ctx.run(crate::diagnostics::diagnostics_raw_input(), |ctx| {
            app.workspace_frame(ctx);
        });
        assert!(app.remote.work.dialog.is_none());
        assert_eq!(app.remote.work.sessions.len(), 1);
        assert_eq!(app.remote.work.book.items[0].password, "fixture");
        Ok(())
    }
}
