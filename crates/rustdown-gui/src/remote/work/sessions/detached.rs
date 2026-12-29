//! Active VNC windows repaint independently. Native child controls and the
//! initial window binding still run synchronously on the owning GUI thread.
use super::{
    Context, Dialog, Engine, Key, Kind, Profile, RustdownApp, Session, SidebarPage, Tab, Web, egui,
};
use crate::win_ffi::tray::{
    self,
    taskbar::{self, Window},
};
use std::{sync::Arc, time::Duration};

use super::super::rdp_bar::{Action, Mode};

#[derive(Default)]
pub(super) struct Desktop {
    feedback: Arc<std::sync::Mutex<Action>>,
    last_view: Option<(bool, bool)>,
    host: Option<Window>,
    icon: Arc<egui::IconData>,
    keys: Option<crate::win_ffi::LocalKey>,
    floating: bool,
    stretch: bool,
    docking: bool,
}

impl Desktop {
    pub(super) fn new(p: &Profile) -> Self {
        let mut window = Self {
            floating: p.kind != Kind::Vnc || !p.vnc.cover,
            ..Self::default()
        };
        window.refresh_icon(p);
        window
    }

    pub(super) fn focus(&self) {
        if let Some(host) = &self.host {
            Window::focus(host.0);
        }
    }

    pub(super) fn refresh_icon(&mut self, p: &Profile) {
        self.icon = taskbar::icon(&p.host, p.kind == Kind::Vnc);
        if let Some(host) = &mut self.host {
            host.set_icon(&self.icon);
        }
    }

    fn show(
        &mut self,
        root: &Context,
        parent: isize,
        id: u64,
        app: &mut RustdownApp,
    ) -> Result<Action, String> {
        let viewport = egui::ViewportId::from_hash_of(("notepad-desktop", id));
        let title = if self.host.is_some() {
            app.remote.work.sessions.get(&id).ok_or("Session")?.label()
        } else {
            format!("NotepadDot.P{}.T{id}", std::process::id())
        };
        let builder = egui::ViewportBuilder::default()
            .with_title(&title)
            .with_icon(self.icon.clone())
            .with_taskbar(true)
            .with_decorations(false)
            .with_inner_size([960., 600.])
            .with_min_inner_size([420., 260.]);
        if !self.docking
            && let Some(host) = self.host.as_ref()
            && let Some(session) = app.remote.work.sessions.get(&id)
            && session.ready
            && let Engine::Vnc(viewer) = &session.engine
            && viewer.healthy()
        {
            let action = std::mem::take(&mut *self.feedback.lock().map_err(super::err)?);
            if action == Action::Toggle {
                if host.fit(host.0, self.floating) {
                    self.floating = !self.floating;
                }
            } else if matches!(action, Action::Close | Action::Dock) {
                viewer.lock().target(egui::ViewportId::ROOT);
                return Ok(action);
            }
            let blocked = app.remote.work.modal() || action == Action::Edit;
            let floating = self.floating;
            let redraw =
                viewer.lock().target(viewport) || self.last_view != Some((blocked, floating));
            self.last_view = Some((blocked, floating));
            let feedback = Arc::clone(&self.feedback);
            let weak = Arc::downgrade(&viewer.0);
            let profile = session.profile.public_copy();
            root.show_viewport_deferred(viewport, builder, move |ctx, _| {
                let Some(shared) = weak.upgrade() else {
                    return;
                };
                let mut v = shared
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                let action = render_vnc(ctx, &mut v, &profile, floating, blocked);
                let notify = action != Action::Stay || !v.error.is_empty();
                drop(v);
                if notify {
                    if action != Action::Stay
                        && let Ok(mut pending) = feedback.lock()
                    {
                        *pending = action;
                    }
                    ctx.request_repaint_of(egui::ViewportId::ROOT);
                }
            });
            if redraw {
                root.request_repaint_of(viewport);
            }
            return Ok(if action == Action::Edit {
                action
            } else {
                Action::Stay
            });
        }
        self.last_view = None;
        root.show_viewport_immediate(viewport, builder, |ctx, _| {
            if self.host.is_none() {
                let mut host = Window::bind(&title, id)?;
                host.set_icon(&self.icon);
                if !host.fit(parent, !self.floating) {
                    return Err("Monitor".into());
                }
                self.host = Some(host);
                root.request_repaint_of(egui::ViewportId::ROOT);
            }
            let hwnd = self.host.as_ref().ok_or("HWND")?.0;
            if ctx.input(|i| i.viewport().close_requested()) {
                return Ok(Action::Close);
            }
            let work = &mut app.remote.work;
            let blocked = work.modal();
            let s = work.sessions.get_mut(&id).ok_or("Session")?;
            s.poll(ctx, true);
            let browser = s.profile.kind == Kind::Browser;
            if let Engine::Web(web) = &mut s.engine {
                let target = if self.docking { parent } else { hwnd };
                match web.reparent(target) {
                    Ok(true) => web.set_expanded(!self.docking && !self.floating),
                    Ok(false) => {
                        ctx.request_repaint_after(Duration::from_millis(30));
                        return Ok(Action::Stay);
                    }
                    Err(e) if self.docking => {
                        self.docking = false;
                        work.error = e.to_string();
                        activate_editor(parent);
                        return Ok(Action::Stay);
                    }
                    Err(e) => return Err(e.to_string()),
                }
            }
            if matches!(s.engine, Engine::Rejected) {
                self.docking = true;
            }
            if self.docking {
                if let Engine::Rdp(client) = &mut s.engine
                    && !client.switch_parent(parent)
                {
                    ctx.request_repaint_after(Duration::from_millis(16));
                    return Ok(Action::Stay);
                }
                return Ok(Action::Dock);
            }
            // Reserve the caption before positioning the native ActiveX child.
            // It must stay reachable even when the remote desktop owns input.
            let mut action = self.controls(ctx, hwnd, s);
            let margin = if self.floating {
                crate::title_bar::show_resize_edges(ctx);
                egui::Margin {
                    top: 0,
                    left: 5,
                    right: 5,
                    bottom: 5,
                }
            } else {
                egui::Margin::ZERO
            };
            if browser {
                let result = self.browser(ctx, app, id, hwnd, margin);
                if result != Action::Stay {
                    action = result;
                }
            } else {
                egui::CentralPanel::default()
                    .frame(
                        egui::Frame::NONE
                            .fill(egui::Color32::BLACK)
                            .inner_margin(margin),
                    )
                    .show(ctx, |ui| {
                        let rect = ui.available_rect_before_wrap();
                        if !rect.is_positive() {
                            return;
                        }
                        if matches!(s.engine, Engine::Boot) {
                            s.start(hwnd, ctx, rect);
                        }
                        match &mut s.engine {
                            Engine::Rdp(client) => {
                                client.switch_parent(hwnd);
                                let mut shown = Vec::new();
                                s.render_rdp(ui, id, &mut shown, Some(self.stretch));
                                s.place(
                                    shown.first().map(|(_, area)| *area),
                                    ctx.pixels_per_point(),
                                );
                            }
                            Engine::Vnc(v) => {
                                if blocked {
                                    ui.disable();
                                }
                                v.lock().show(ui);
                            }
                            Engine::Failed(problem) => {
                                let problem = problem.clone();
                                ui.vertical_centered(|ui| {
                                    ui.add_space((rect.height() * 0.38).max(16.));
                                    ui.heading(
                                        egui::RichText::new(&s.profile.name)
                                            .color(egui::Color32::WHITE),
                                    );
                                    ui.colored_label(egui::Color32::LIGHT_RED, problem.as_str());
                                    if ui.button(tr!("Retry", "Yeniden dene")).clicked() {
                                        s.engine = Engine::Boot;
                                    }
                                    if ui.button(tr!("Move to tab", "Sekmeye al")).clicked() {
                                        action = Action::Dock;
                                    }
                                    if ui.button(tr!("Close", "Kapat")).clicked() {
                                        action = Action::Close;
                                    }
                                });
                            }
                            _ => {}
                        }
                    });
            }
            if action == Action::Toggle {
                if let Some(host) = &self.host {
                    if ctx.input(|i| i.viewport().maximized == Some(true)) {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false));
                    }
                    if host.fit(hwnd, self.floating) {
                        self.floating = !self.floating;
                        ctx.request_repaint();
                    }
                }
                action = Action::Stay;
            }
            if action == Action::Dock
                && (browser
                    || app
                        .remote
                        .work
                        .sessions
                        .get(&id)
                        .is_some_and(|s| matches!(s.engine, Engine::Rdp(_))))
            {
                self.docking = true;
                ctx.request_repaint();
                action = Action::Stay;
            }
            Ok(action)
        })
    }

    fn browser(
        &self,
        ctx: &Context,
        app: &mut RustdownApp,
        id: u64,
        hwnd: isize,
        margin: egui::Margin,
    ) -> Action {
        let parent = app.windows.parent_window();
        let work = &mut app.remote.work;
        let blocked = work.modal();
        let mut result = Action::Stay;
        if !blocked
            && let Some(s) = work.sessions.get(&id)
            && let Engine::Web(web) = &s.engine
        {
            let key = web.shortcut();
            let ctrl = |key| ctx.input(|i| i.modifiers.ctrl && i.key_pressed(key));
            if key == Some(87) || ctrl(Key::W) {
                return Action::Close;
            }
            if key == Some(340) || ctrl(Key::T) && ctx.input(|i| i.modifiers.shift) {
                activate_editor(parent);
                app.reopen_closed_tab();
                return Action::Stay;
            }
            if key == Some(84) || ctrl(Key::T) {
                work.focus_quick = true;
                activate_editor(parent);
                app.show_sidebar_page(SidebarPage::Browser);
                return Action::Stay;
            }
            if key == Some(76) || ctrl(Key::L) {
                Web::focus_parent(hwnd);
                work.focus_address = Some(id);
            }
            if (key == Some(68) || ctrl(Key::D))
                && let Ok(mut p) = Profile::quick(Kind::Browser, &s.address)
            {
                p.favorite = true;
                work.dialog = Some(Dialog::Edit(p));
            }
            if key == Some(122) || key == Some(27) && !self.floating {
                result = Action::Toggle;
            }
            if ctrl(Key::R) || ctx.input(|i| i.key_pressed(Key::F5)) {
                web.action(super::WebAction::Reload);
            }
            if ctx.input(|i| i.key_pressed(Key::F12)) {
                web.action(super::WebAction::DevTools);
            }
        }
        // Share navigation, credential and certificate UI with the tab, but
        // never pass viewport-relative bounds through the main window's layout.
        let start = work.shown.len();
        egui::CentralPanel::default()
            .frame(egui::Frame::central_panel(&ctx.style()).inner_margin(margin))
            .show(ctx, |ui| {
                if blocked {
                    ui.disable();
                }
                ui.add_space(3.);
                if work.display(ui, id, hwnd) {
                    result = Action::Close;
                }
            });
        let area = work.shown.get(start).map(|(_, rect)| *rect);
        work.shown.truncate(start);
        let modal = work.modal();
        if let Some(s) = work.sessions.get_mut(&id) {
            let hide = egui::Popup::is_any_open(ctx) || modal;
            s.place(area.filter(|_| !hide), ctx.pixels_per_point());
        }
        if modal && !blocked {
            work.return_to_window = Some(id);
            activate_editor(parent);
        }
        result
    }

    fn controls(&mut self, ctx: &Context, hwnd: isize, s: &mut Session) -> Action {
        let mut toggle = ctx.input_mut(|i| {
            i.consume_key(egui::Modifiers::NONE, Key::F11)
                || !self.floating && i.consume_key(egui::Modifiers::NONE, Key::Escape)
                || i.consume_key(egui::Modifiers::CTRL | egui::Modifiers::ALT, Key::Enter)
        });
        if let Engine::Rdp(client) = &mut s.engine {
            client.toolbar = None;
            ctx.request_repaint_after(Duration::from_millis(65));
            let keys = self.keys.get_or_insert_with(|| {
                crate::win_ffi::LocalKey::for_rdp(hwnd, ctx, !self.floating)
            });
            keys.set_expanded(!self.floating);
            toggle |= keys.take_press();
            toggle |= client
                .take_fullscreen()
                .is_some_and(|on| on || !self.floating);
        } else {
            self.keys = None;
        }
        let mode = if self.floating {
            Mode::Window
        } else {
            Mode::Cover
        };
        let action = s.caption(ctx, &mut self.stretch, mode);
        if toggle && action == Action::Stay {
            Action::Toggle
        } else {
            action
        }
    }
}

fn render_vnc(
    ctx: &Context,
    v: &mut super::viewer::Viewer,
    profile: &Profile,
    floating: bool,
    blocked: bool,
) -> Action {
    if ctx.input(|i| i.viewport().close_requested()) {
        return Action::Close;
    }
    let toggle = ctx.input_mut(|i| {
        i.consume_key(egui::Modifiers::NONE, Key::F11)
            || !v.files.visible && !floating && i.consume_key(egui::Modifiers::NONE, Key::Escape)
            || i.consume_key(egui::Modifiers::CTRL | egui::Modifiers::ALT, Key::Enter)
    });
    v.poll(ctx, !blocked);
    let mode = if floating { Mode::Window } else { Mode::Cover };
    let mut stretch = false;
    let action = super::rdp_bar::show(ctx, profile, Some(v), &mut stretch, mode);
    let margin = if floating {
        crate::title_bar::show_resize_edges(ctx);
        egui::Margin {
            top: 0,
            left: 5,
            right: 5,
            bottom: 5,
        }
    } else {
        egui::Margin::ZERO
    };
    egui::CentralPanel::default()
        .frame(
            egui::Frame::NONE
                .fill(egui::Color32::BLACK)
                .inner_margin(margin),
        )
        .show(ctx, |ui| {
            if blocked {
                ui.disable();
            }
            v.show(ui);
        });
    if toggle && action == Action::Stay {
        Action::Toggle
    } else {
        action
    }
}
fn activate_editor(parent: isize) {
    if !tray::restore(parent) {
        Window::focus(parent);
    }
}

impl RustdownApp {
    pub(super) fn can_detach(&self, ctx: &Context) -> bool {
        self.windows.parent_window() != 0 && !ctx.embed_viewports()
    }

    fn detach_tab(&mut self, id: u64) {
        let Some(index) = self.tab_index(id) else {
            return;
        };
        let work = &mut self.remote.work;
        let Some(session) = work.sessions.get_mut(&id) else {
            return;
        };
        session.window = Some(Desktop::new(&session.profile));
        work.split.retain(|other| *other != id);
        self.store_active_mode();
        self.tabs.remove(index);
        if self.tabs.is_empty() {
            self.tabs.push(Tab::default());
        }
        if index < self.active {
            self.active -= 1;
        }
        self.active = self.active.min(self.tabs.len() - 1);
        self.on_active_tab_changed();
    }

    fn dock_tab(&mut self, id: u64) {
        let Some(s) = self.remote.work.sessions.get_mut(&id) else {
            return;
        };
        s.window = None;
        let tab = Tab {
            id,
            connection: Some(s.label()),
            browser_id: (s.profile.kind == Kind::Browser).then(|| s.profile.id.clone()),
            ..Tab::default()
        };
        self.add_tab(tab);
        let parent = self.windows.parent_window();
        if !tray::restore(parent) {
            Window::focus(parent);
        }
    }

    pub(super) fn desktop_windows(&mut self, ctx: &Context) {
        let parent = self.windows.parent_window();
        let ids: Vec<u64> = self
            .remote
            .work
            .sessions
            .iter()
            .filter_map(|(&id, s)| (s.window.is_some() || s.window_pending.is_some()).then_some(id))
            .collect();
        for id in ids {
            let work = &mut self.remote.work;
            let Some(s) = work.sessions.get_mut(&id) else {
                continue;
            };
            match s.window_pending.take() {
                Some(true) if s.window.is_none() => {
                    if work.fullscreen.is_some_and(|(tab, _)| tab == id) {
                        work.toggle_fullscreen(ctx, id);
                    }
                    if self.can_detach(ctx) {
                        self.detach_tab(id);
                    }
                }
                Some(false) => {
                    if let Some(win) = &mut s.window {
                        win.docking = true;
                    }
                }
                _ => {}
            }
            let Some(s) = self.remote.work.sessions.get_mut(&id) else {
                continue;
            };
            let Some(mut window) = s.window.take() else {
                continue;
            };
            let action = window.show(ctx, parent, id, self);
            match action {
                Ok(Action::Close) => {
                    if let Some(s) = self.remote.work.sessions.remove(&id)
                        && s.profile.kind == Kind::Browser
                    {
                        let tab = Tab {
                            id,
                            connection: Some(s.label()),
                            browser_id: Some(s.profile.id.clone()),
                            ..Tab::default()
                        };
                        self.closed_tabs.remember(&tab, self.tabs.len());
                    }
                }
                Ok(Action::Dock) => self.dock_tab(id),
                Ok(Action::Edit) => {
                    let work = &mut self.remote.work;
                    let blocked = work.modal();
                    if let Some(s) = work.sessions.get_mut(&id) {
                        s.window = Some(window);
                        if !blocked {
                            work.dialog = Some(Dialog::Edit(s.latest(&work.book).clone()));
                            work.return_to_window = Some(id);
                            activate_editor(parent);
                        }
                    }
                }
                Err(e) => {
                    self.remote.work.error = format!(
                        "{} · {e}",
                        tr!("Could not open a separate window", "Ayrı pencere açılamadı")
                    );
                    self.dock_tab(id);
                }
                _ => {
                    if let Some(s) = self.remote.work.sessions.get_mut(&id) {
                        s.window = Some(window);
                    }
                    continue;
                }
            }
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn deferred_vnc_window_tracks_resize_and_clicks_without_redrawing_editor() -> Result<(), String>
    {
        use crate::test_harness::{Harness, find_text};
        let ctx = Harness::new().ctx;
        ctx.set_embed_viewports(false);
        let id = egui::ViewportId::from_hash_of("vnc-render-test");
        let profile = Profile::quick(Kind::Vnc, "demo.invalid")?;
        let (viewer, mut rx) = super::super::viewer::fixture(&ctx);
        assert!(viewer.target(id));
        let shared = Arc::new(std::sync::Mutex::new(viewer));
        let output = ctx.run(crate::diagnostics::diagnostics_raw_input(), |root| {
            let viewer = Arc::clone(&shared);
            let profile = profile.clone();
            root.show_viewport_deferred(id, egui::ViewportBuilder::default(), move |ctx, _| {
                let mut v = viewer
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                render_vnc(ctx, &mut v, &profile, true, false);
            });
        });
        let callback = output.viewport_output[&id]
            .viewport_ui_cb
            .as_ref()
            .ok_or("deferred")?;
        for width in [480., 1280., 720.] {
            let pos = egui::pos2(width * 0.5, 240.);
            for pass in 0..4 {
                let mut raw = crate::diagnostics::diagnostics_raw_input();
                raw.focused = true;
                raw.viewport_id = id;
                raw.viewports.entry(id).or_default().parent = Some(egui::ViewportId::ROOT);
                raw.screen_rect = Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 460.),
                ));
                if pass == 0 {
                    raw.events.push(egui::Event::PointerMoved(pos));
                }
                if pass >= 2 {
                    raw.events.push(egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: pass == 2,
                        modifiers: egui::Modifiers::NONE,
                    });
                }
                let out = ctx.run(raw, |ctx| callback(ctx));
                if pass == 1 {
                    assert!(
                        find_text(&out, "A").is_some(),
                        "missing auto button at {width}"
                    );
                }
            }
            let mut masks = vec![];
            while let Ok(event) = rx.try_recv() {
                if let vnc::X11Event::PointerEvent(p) = event {
                    masks.push(p.bottons);
                }
            }
            assert_eq!(masks, [1, 0]);
        }
        Ok(())
    }
    #[test]
    fn right_caption_controls_only_its_desktop() -> Result<(), String> {
        use crate::test_harness::{Harness, commands};
        let ctx = Harness::new().ctx;
        let mut s = Session::new(Profile::quick(Kind::Rdp, "demo.invalid")?, None);
        let mut desktop = Desktop::new(&s.profile);
        for (distance, expected) in [
            (23., Action::Close),
            (69., Action::Toggle),
            (115., Action::Stay),
        ] {
            for step in 0..4 {
                let mut input = crate::diagnostics::diagnostics_raw_input();
                let pos = egui::pos2(
                    input.screen_rect.ok_or("missing viewport")?.right() - distance,
                    17.,
                );
                input.events.push(egui::Event::PointerMoved(pos));
                if step >= 2 {
                    input.events.push(egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: step == 2,
                        modifiers: egui::Modifiers::NONE,
                    });
                }
                let mut action = Action::Stay;
                let out = ctx.run(input, |ctx| {
                    action = desktop.controls(ctx, 0, &mut s);
                });
                if step == 3 {
                    assert!(action == expected, "caption offset {distance}");
                    assert_eq!(
                        commands(&out).contains(&egui::ViewportCommand::Minimized(true)),
                        expected == Action::Stay
                    );
                    assert!(!commands(&out).contains(&egui::ViewportCommand::Close));
                }
            }
        }
        Ok(())
    }
    #[test]
    fn caption_is_visible_without_hover_and_never_overlaps_the_desktop() -> Result<(), String> {
        use super::super::super::rdp_bar::CAPTION_HEIGHT;
        use crate::test_harness::{Harness, find_text};
        for kind in [Kind::Rdp, Kind::Vnc, Kind::Browser] {
            let ctx = Harness::new().ctx;
            let mut session = Session::new(Profile::quick(kind, "demo.invalid")?, None);
            let mut desktop = Desktop::new(&session.profile);
            assert!(desktop.floating);
            for (time, mode) in [
                (0., Mode::Window),
                (60., Mode::Cover),
                (120., Mode::Window),
                (180., Mode::Tab),
            ] {
                desktop.floating = mode == Mode::Window;
                let mut input = crate::diagnostics::diagnostics_raw_input();
                input.time = Some(time);
                let out = ctx.run(input, |ctx| {
                    if mode == Mode::Tab {
                        session.caption(ctx, &mut desktop.stretch, Mode::Tab);
                    } else {
                        desktop.controls(ctx, 0, &mut session);
                    }
                    egui::CentralPanel::default()
                        .frame(egui::Frame::NONE)
                        .show(ctx, |ui| {
                            assert!(
                                (ui.available_rect_before_wrap().top() - CAPTION_HEIGHT).abs()
                                    < 0.1
                            );
                        });
                });
                let title = find_text(&out, "demo.invalid").ok_or("caption hidden")?;
                assert!(title.bottom() <= CAPTION_HEIGHT);
            }
        }
        Ok(())
    }
    #[test]
    fn detaching_and_docking_move_only_the_session() -> Result<(), String> {
        let mut app = RustdownApp::default();
        app.tab_mut().doc.text = "unsaved note".to_owned().into();
        app.tab_mut().doc.dirty = true;
        let original = app.tab().id;
        for kind in [Kind::Rdp, Kind::Vnc, Kind::Browser] {
            let session = Session::new(Profile::quick(kind, "demo.invalid")?, None);
            let tab = Tab {
                connection: Some(session.label()),
                ..Tab::default()
            };
            let id = tab.id;
            app.remote.work.sessions.insert(id, session);
            app.add_tab(tab);
            app.detach_tab(id);
            assert_eq!(app.tab().id, original);
            assert!(app.tab_index(id).is_none());
            assert!(app.remote.work.sessions[&id].window.is_some());
            app.dock_tab(id);
            assert_eq!(app.tab().browser_id.is_some(), kind == Kind::Browser);
            assert_eq!(app.tab().id, id);
            assert!(app.remote.work.sessions[&id].window.is_none());
            app.close_tab_now(app.active);
            assert_eq!(app.tab().doc.text.as_str(), "unsaved note");
            assert!(app.tab().doc.dirty);
        }
        Ok(())
    }
}
