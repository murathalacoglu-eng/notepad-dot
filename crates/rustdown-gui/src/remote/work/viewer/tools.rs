//! The same controls drive a tab and a standalone VNC window.
use super::super::sessions::action;
use super::{Viewer, X11Event, egui};
use crate::{menu::Symbol, ui_style::controls::Controls as _};
use std::path::PathBuf;

#[derive(Default)]
pub(super) struct Tools {
    pub(super) paused: bool,
    pub(super) refocus: bool,
    pub(super) latch: [bool; 2],
    pub(super) paste_down: bool,
    pub(super) remote_clipboard: Option<u32>,
    pub(super) area: egui::Vec2,
    pub(super) latched_key: Option<u32>,
    notice: Option<(std::time::Instant, &'static str)>,
}

impl Viewer {
    pub fn set_clipboard(&mut self, enabled: bool) {
        let enabled = enabled && !self.clipboard_disabled;
        self.clipboard = enabled;
        if !enabled {
            self.files.disable();
            self.tools.refocus = false;
            self.tools.remote_clipboard = None;
        }
    }

    // A desktop key press must never take the user to the file manager.
    pub(super) fn desktop_paste(&mut self, text: Option<String>) {
        if !self.accepts_files() {
            return;
        }
        if self.tools.remote_clipboard == Some(crate::win_ffi::clipboard_sequence()) {
            self.combo(u32::from(b'v'));
            return;
        }
        if let Some((paths, _)) = crate::win_ffi::clipboard_paths() {
            self.desktop_file_paste(&paths);
        } else if let Some(text) = text
            .or_else(crate::win_ffi::clipboard_text)
            .filter(|s| !s.is_empty() && s.len() <= 1024 * 1024)
        {
            self.send_text(text);
        } else {
            self.combo(u32::from(b'v'));
        }
    }
    fn desktop_file_paste(&mut self, paths: &[PathBuf]) {
        if self.files.request_target(paths) {
            self.bridge_key(0xffd5);
        } else {
            self.combo(u32::from(b'v'));
        }
    }
    fn paste_button(&mut self) {
        if !self.accepts_files() {
            return;
        }
        if let Some((paths, _)) = crate::win_ffi::clipboard_paths() {
            if self.files.request_target(&paths) {
                self.bridge_key(0xffd5);
            } else {
                self.offer_files(paths);
            }
            return;
        }
        if let Some(text) =
            crate::win_ffi::clipboard_text().filter(|s| !s.is_empty() && s.len() <= 1024 * 1024)
        {
            self.send_text(text);
        } else if self.files.supported
            && let Some(image) = crate::win_ffi::clipboard_image()
        {
            if let Err(problem) = self.files.image_file(image) {
                self.files.open(Vec::new());
                self.files.notice = problem;
            }
        } else {
            self.tools.notice = Some((
                std::time::Instant::now(),
                tr!(
                    "Copy text up to 1 MiB or a file first.",
                    "Önce en fazla 1 MiB metin veya dosya kopyalayın."
                ),
            ));
        }
    }

    fn send_text(&mut self, text: String) {
        if self.accepts_files()
            && self.tx.capacity() >= 8
            && self.tx.try_send(X11Event::CopyText(text)).is_ok()
        {
            self.combo(u32::from(b'v'));
            self.tools.refocus = true;
        }
    }

    pub fn offer_files(&mut self, paths: Vec<PathBuf>) {
        if !self.accepts_files() || paths.is_empty() {
            return;
        }
        if self.files.supported {
            self.files.open(paths);
        } else {
            self.tools.notice = Some((
                std::time::Instant::now(),
                tr!(
                    "No TightVNC file transfer support",
                    "Sunucu TightVNC dosya aktarımını desteklemiyor"
                ),
            ));
        }
    }
    fn bridge_key(&mut self, code: u32) {
        self.modifiers([false; 3]);
        self.key(code, true);
        self.key(code, false);
    }
    pub(super) fn copy_selection(&mut self) {
        self.tools.remote_clipboard = Some(crate::win_ffi::clipboard_sequence());
        self.combo(99);
        if self.accepts_files() && self.files.request_copy() {
            self.bridge_key(0xffd4);
        }
    }
    fn clipboard_buttons(&mut self, ui: &mut egui::Ui) {
        let enabled = self.accepts_files() && self.active;
        let off = tr!(
            "Enable clipboard sharing and remote control",
            "Pano paylaşımını ve uzaktan denetimi açın"
        );
        if self.files.supported
            && action(
                ui,
                Symbol::Folder,
                if enabled {
                    tr!("VNC file transfer", "VNC dosya aktarımı")
                } else {
                    off
                },
                enabled,
            )
            .clicked()
        {
            if self.files.visible {
                self.files.visible = false;
            } else {
                self.files.open(Vec::new());
            }
        }
        if self.files.visible && enabled {
            return;
        }
        if action(
            ui,
            Symbol::Copy,
            if enabled {
                tr!(
                    "Copy remote selection · Ctrl+C",
                    "Uzak seçimi kopyala · Ctrl+C"
                )
            } else {
                off
            },
            enabled,
        )
        .clicked()
        {
            self.copy_selection();
            self.tools.refocus = true;
        }
        if action(
            ui,
            Symbol::Paste,
            if enabled {
                tr!(
                    "Paste text or transfer files",
                    "Metni yapıştır veya dosya gönder"
                )
            } else {
                off
            },
            enabled,
        )
        .clicked()
        {
            self.paste_button();
        }
    }
    fn keyboard_buttons(&mut self, ui: &mut egui::Ui) {
        ui.add_enabled_ui(!self.readonly && !self.tools.paused && self.active, |ui| {
            if ui
                .button("Ctrl+Alt+Del")
                .on_hover_text(tr!(
                    "Send Ctrl+Alt+Delete",
                    "Uzak bilgisayara Ctrl+Alt+Del gönder"
                ))
                .clicked()
            {
                self.attention();
                self.tools.refocus = true;
            }
            if ui
                .button("Win")
                .on_hover_text(tr!("Windows key", "Windows tuşu"))
                .clicked()
            {
                self.key(0xffeb, true);
                self.key(0xffeb, false);
                self.tools.refocus = true;
            }
            for (i, name) in ["Ctrl", "Alt"].into_iter().enumerate() {
                if ui
                    .selectable_label(self.tools.latch[i], name)
                    .on_hover_text(tr!(
                        "Hold until the next key or click",
                        "Sonraki tuşa veya tıklamaya kadar basılı tut"
                    ))
                    .clicked()
                {
                    self.tools.latch[i] = !self.tools.latch[i];
                    self.tools.refocus = true;
                }
            }
        });
    }
    fn playback(&mut self, ui: &mut egui::Ui) {
        let paused = self.tools.paused;
        if ui
            .add_enabled(
                self.active,
                egui::Button::new(if paused { "▶" } else { "Ⅱ" }).selected(paused),
            )
            .on_hover_text(if paused {
                tr!("Resume", "Devam et")
            } else {
                tr!("Pause display and input", "Görüntüyü ve denetimi duraklat")
            })
            .clicked()
        {
            self.release();
            self.tools.paused = !paused;
            if paused {
                self.input(X11Event::FullRefresh);
            }
        }
        if action(
            ui,
            Symbol::Refresh,
            tr!("Refresh entire screen", "Tüm ekranı yenile"),
            !self.tools.paused,
        )
        .clicked()
        {
            self.input(X11Event::FullRefresh);
        }
    }
    fn zoom_buttons(&mut self, ui: &mut egui::Ui, size: egui::Vec2) {
        for (up, label, hint) in [
            (false, "−", tr!("Zoom out", "Uzaklaştır")),
            (true, "+", tr!("Zoom in", "Yakınlaştır")),
        ] {
            if ui.button(label).on_hover_text(hint).clicked() {
                self.zoom
                    .step(up, self.tools.area, size, ui.ctx().pixels_per_point());
            }
        }
        if ui
            .button("1:1")
            .on_hover_text(tr!("Actual size / fit", "Gerçek boyut / sığdır"))
            .clicked()
        {
            self.zoom.actual_or_fit();
        }
    }
    fn settings(&mut self, ui: &mut egui::Ui) {
        if ui
            .check(&mut self.readonly, tr!("Read only", "Salt okunur"))
            .changed()
        {
            if self.readonly {
                self.files.disable();
            }
            self.release();
        }
        let mut shared = self.clipboard;
        if ui
            .add_enabled_ui(!self.clipboard_disabled, |ui| {
                ui.check(&mut shared, tr!("Share clipboard", "Panoyu paylaş"))
                    .changed()
            })
            .inner
        {
            self.set_clipboard(shared);
        }
        ui.separator();
        if self.files.supported && self.accepts_files() {
            self.files.bridge_control(ui);
            self.files.options(ui);
        }
        ui.weak(&self.name);
        if let Some(t) = &self.texture {
            let [w, h] = t.size();
            ui.weak(format!("{w} × {h}"));
        }
    }
    fn file_bar(&mut self, ui: &mut egui::Ui, compact: bool) {
        ui.spacing_mut().item_spacing.x = 3.;
        if compact {
            if action(
                ui,
                Symbol::View,
                tr!("Remote desktop", "Uzak masaüstü"),
                true,
            )
            .clicked()
            {
                self.files.visible = false;
            }
        } else {
            if ui
                .selectable_label(false, tr!("Desktop", "Masaüstü"))
                .clicked()
            {
                self.files.visible = false;
            }
            let _ = ui.selectable_label(true, tr!("Files", "Dosyalar"));
        }
        ui.menu_button("⋯", |ui| {
            crate::menu::popup_style(ui.style_mut());
            self.settings(ui);
        });
    }
    pub fn controls(&mut self, ui: &mut egui::Ui, width: f32) {
        if self.files.visible && self.accepts_files() {
            self.file_bar(ui, width < 225.);
            return;
        }
        let width = if self.files.supported {
            width - 30.
        } else {
            width
        };
        let size = self.texture.as_ref().map(egui::TextureHandle::size_vec2);
        let before = size.map(|s| self.screens.crop(s));
        let expanded = width >= 760.;
        let quick = width >= 420.;
        ui.spacing_mut().item_spacing.x = 3.;
        ui.spacing_mut().button_padding = egui::vec2(4., 2.);
        if expanded {
            self.playback(ui);
            ui.separator();
            self.keyboard_buttons(ui);
            ui.separator();
        }
        self.clipboard_buttons(ui);
        ui.separator();
        if let Some(s) = size {
            self.zoom.auto_button(ui);
            self.screens.controls(ui, s);
            if quick {
                self.screens.quick(ui, s);
            }
            if width >= 320. {
                ui.separator();
                if expanded {
                    self.zoom_buttons(ui, self.screens.crop(s).size());
                }
                self.zoom.controls(ui, self.screens.crop(s).size());
            }
        }
        ui.menu_button(
            if self.tools.paused && !expanded {
                "▶"
            } else {
                "⋯"
            },
            |ui| {
                if !expanded {
                    ui.horizontal(|ui| self.playback(ui));
                    ui.horizontal(|ui| self.keyboard_buttons(ui));
                    if let Some(s) = size {
                        ui.horizontal(|ui| {
                            self.zoom_buttons(ui, self.screens.crop(s).size());
                            if width < 320. {
                                self.zoom.controls(ui, self.screens.crop(s).size());
                            }
                        });
                    }
                    ui.separator();
                }
                self.settings(ui);
            },
        )
        .response
        .on_hover_text(tr!(
            "VNC controls and session information",
            "VNC denetimleri ve oturum bilgileri"
        ));
        if before != size.map(|s| self.screens.crop(s)) {
            self.release();
        }
        self.notice(ui);
    }
    pub fn compact(&mut self, ui: &mut egui::Ui) {
        if self.files.visible && self.accepts_files() {
            self.file_bar(ui, true);
            return;
        }
        if self.texture.is_some() {
            self.zoom.auto_button(ui);
        }
        ui.menu_button("VNC", |ui| {
            ui.horizontal(|ui| {
                self.playback(ui);
                ui.separator();
                self.clipboard_buttons(ui);
            });
            ui.horizontal(|ui| self.keyboard_buttons(ui));
            if let Some(size) = self.texture.as_ref().map(egui::TextureHandle::size_vec2) {
                let before = self.screens.crop(size);
                ui.horizontal(|ui| {
                    self.screens.controls(ui, size);
                    self.screens.quick(ui, size);
                });
                let crop = self.screens.crop(size);
                ui.horizontal(|ui| {
                    self.zoom_buttons(ui, crop.size());
                    self.zoom.controls(ui, crop.size());
                });
                if crop != before {
                    self.release();
                }
            }
            self.settings(ui);
        });
        self.notice(ui);
    }
    fn notice(&mut self, ui: &egui::Ui) {
        if self.tools.refocus && egui::Popup::is_any_open(ui.ctx()) {
            egui::Popup::close_all(ui.ctx());
        }
        self.files.toast(ui);
        if let Some((start, text)) = self.tools.notice {
            if start.elapsed().as_secs() >= 3 {
                self.tools.notice = None;
                return;
            }
            let pos = ui.cursor().left_bottom() + egui::vec2(-160., 4.);
            egui::Area::new(ui.id().with("vnc-notice"))
                .order(egui::Order::Tooltip)
                .fixed_pos(pos)
                .interactable(false)
                .show(ui.ctx(), |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.label(text);
                    });
                });
            ui.ctx().request_repaint_after(
                std::time::Duration::from_secs(3).saturating_sub(start.elapsed()),
            );
        }
    }
}

#[cfg(test)]
pub(in crate::remote::work) mod tests {
    use super::*;
    use crate::test_harness::{Harness, find_text};
    pub(in crate::remote::work) fn fixture(
        ctx: &egui::Context,
    ) -> (Viewer, tokio::sync::mpsc::Receiver<X11Event>) {
        let (tx, keys) = tokio::sync::mpsc::channel(64);
        let mut viewer = Viewer {
            paint_to: super::super::Repaint::default(),
            rx: std::sync::mpsc::channel().1,
            tx,
            texture: Some(ctx.load_texture(
                "demo",
                egui::ColorImage::filled([128, 48], egui::Color32::BLACK),
                egui::TextureOptions::LINEAR,
            )),
            frame: std::sync::Arc::default(),
            _stop: tokio::sync::oneshot::channel().0,
            zoom: super::super::Zoom::default(),
            screens: super::super::screens::Screens::default(),
            readonly: false,
            pointer: super::super::pointer::Pointer::default(),
            mods: [false; 3],
            focus: false,
            clipboard: true,
            clipboard_disabled: false,
            tools: Tools::default(),
            files: super::super::files::Files::default(),
            name: "Test".to_owned(),
            error: String::new(),
            active: true,
        };
        viewer.screens.update(
            (0..2)
                .map(|n| vnc::ScreenLayout {
                    id: u32::from(n),
                    x: n * 64,
                    y: 0,
                    width: 64,
                    height: 48,
                    flags: 0,
                })
                .collect(),
        );
        (viewer, keys)
    }
    #[test]
    fn remote_clipboard_updates_only_the_focused_viewer() -> Result<(), String> {
        let ctx = Harness::new().ctx;
        let (mut viewer, _keys) = fixture(&ctx);
        let (sender, receiver) = std::sync::mpsc::channel();
        viewer.rx = receiver;
        for (foreground, focused, shared, expected) in [
            (false, true, true, false),
            (true, false, true, false),
            (true, true, false, false),
            (true, true, true, true),
        ] {
            viewer.focus = true;
            viewer.set_clipboard(shared);
            sender
                .send(super::super::Message::Update(vnc::VncEvent::Text(
                    "İstanbul\nİzmir".into(),
                )))
                .map_err(|e| e.to_string())?;
            let mut input = crate::diagnostics::diagnostics_raw_input();
            input.focused = focused;
            let out = ctx.run(input, |ctx| {
                viewer.poll(ctx, foreground);
            });
            let sent = out.platform_output.commands.iter().any(
                |cmd| matches!(cmd, egui::OutputCommand::CopyText(text) if text=="İstanbul\nİzmir"),
            );
            assert_eq!(sent, expected);
        }
        Ok(())
    }
    #[test]
    fn vnc_caption_keeps_close_and_resize_clear_at_multiple_widths() -> Result<(), String> {
        use super::super::super::{Kind, Profile, rdp_bar};
        use crate::title_bar::CaptionButton;
        let ctx = Harness::new().ctx;
        let (mut viewer, _keys) = fixture(&ctx);
        let profile = Profile::quick(Kind::Vnc, "demo.invalid")?;
        for (width, dark) in [
            (420., false),
            (640., true),
            (980., true),
            (1280., false),
            (1600., true),
        ] {
            ctx.set_visuals(if dark {
                egui::Visuals::dark()
            } else {
                egui::Visuals::light()
            });
            let mut input = crate::diagnostics::diagnostics_raw_input();
            let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 540.));
            input.screen_rect = Some(rect);
            let out = ctx.run(input, |ctx| {
                rdp_bar::show(
                    ctx,
                    &profile,
                    Some(&mut viewer),
                    &mut false,
                    rdp_bar::Mode::Window,
                );
            });
            let end = CaptionButton::Minimize.rect(rect).left();
            for label in [
                "Ctrl",
                "Alt",
                "Win",
                "Ctrl+Alt+Del",
                "1:1",
                "2",
                "1",
                "VNC",
                tr!("Move to tab", "Sekmeye al"),
            ] {
                if let Some(bounds) = find_text(&out, label) {
                    assert!(
                        bounds.right() <= end && bounds.bottom() <= rdp_bar::CAPTION_HEIGHT,
                        "{width} {label} {bounds:?}"
                    );
                }
            }
            if width >= 1280. {
                assert!(find_text(&out, "2").is_some());
                assert!(find_text(&out, "Ctrl+Alt+Del").is_some());
            }
        }
        Ok(())
    }
    #[test]
    fn desktop_ctrl_v_does_not_open_the_transfer_panel() -> Result<(), String> {
        let (mut v, mut keys) = fixture(&Harness::new().ctx);
        v.files.supported = true;
        v.desktop_file_paste(&[PathBuf::from("example.xls")]);
        assert!(!v.files.visible);
        for (code, down) in [(0xffe3, true), (118, true), (118, false), (0xffe3, false)] {
            let Ok(X11Event::KeyEvent(k)) = keys.try_recv() else {
                return Err("missing VNC key".into());
            };
            assert_eq!((k.keycode, k.down), (code, down));
        }
        assert!(keys.is_empty());
        Ok(())
    }
    #[test]
    fn paste_sends_text_before_ctrl_v_and_respects_privacy_modes() -> Result<(), String> {
        let (mut v, mut keys) = fixture(&Harness::new().ctx);
        for (paused, readonly, share) in [
            (true, false, true),
            (false, true, true),
            (false, false, false),
            (false, false, true),
        ] {
            v.tools.paused = paused;
            v.readonly = readonly;
            v.clipboard = share;
            v.send_text("  test\n".to_owned());
            if paused || readonly || !share {
                assert!(keys.is_empty());
            }
        }
        assert!(matches!(keys.try_recv(),Ok(X11Event::CopyText(s)) if s=="  test\n"));
        for (key, down) in [(0xffe3, true), (118, true), (118, false), (0xffe3, false)] {
            let Ok(X11Event::KeyEvent(k)) = keys.try_recv() else {
                return Err("missing key".into());
            };
            assert_eq!((k.keycode, k.down), (key, down));
        }
        assert!(keys.is_empty());
        Ok(())
    }
    #[test]
    fn responsive_bar_switches_screens_and_stays_within_budget() -> Result<(), String> {
        let ctx = Harness::new().ctx;
        let (mut viewer, _keys) = fixture(&ctx);
        viewer.files.supported = true;
        let mut draw = |width: f32, events| {
            let mut input = crate::diagnostics::diagnostics_raw_input();
            input.events = events;
            let mut occupied = 0.;
            let output = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.allocate_ui_with_layout(
                        egui::vec2(width, 28.),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            let left = ui.cursor().left();
                            viewer.controls(ui, width);
                            occupied = ui.cursor().left() - left;
                        },
                    );
                });
            });
            assert!(occupied <= width + 4., "toolbar took {occupied} of {width}");
            output
        };
        for width in [235., 320., 420., 610., 765.] {
            draw(width, vec![]);
        }
        let out = draw(780., vec![]);
        let pos = find_text(&out, "2").ok_or("monitor 2 missing")?.center();
        for pressed in [true, false] {
            draw(
                780.,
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
        let crop = viewer.screens.crop(egui::vec2(128., 48.));
        assert_eq!(crop.min, egui::pos2(64., 0.));
        Ok(())
    }
}
