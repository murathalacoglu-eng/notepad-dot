//! A folder-scoped `ConPTY` session. Hiding the panel never sends input to cmd.
use crate::RustdownApp;
use eframe::egui::{self, Color32, Event, Key};
use portable_pty::{CommandBuilder, PtySize};
use std::{
    collections::HashMap,
    io::{Read, Write},
    num::NonZeroU16,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, mpsc},
    time::Duration,
};

#[derive(Default)]
pub(crate) struct Terminal {
    active: Option<PathBuf>,
    sessions: HashMap<PathBuf, Session>,
    focus: bool,
}

#[derive(Default)]
struct Screen {
    parser: vt100::Parser,
    ended: bool,
    error: Option<String>,
}

enum Request {
    Input(Vec<u8>),
    Resize(PtySize),
}

struct Session {
    screen: Arc<Mutex<Screen>>,
    sender: mpsc::SyncSender<Request>,
    size: PtySize,
}

fn run(
    dir: &Path,
    size: PtySize,
    screen: &Arc<Mutex<Screen>>,
    rx: &mpsc::Receiver<Request>,
    ctx: &egui::Context,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let pair = portable_pty::native_pty_system().openpty(size)?;
    let mut reader = pair.master.try_clone_reader()?;
    let mut writer = pair.master.take_writer()?;
    // portable-pty enables PSEUDOCONSOLE_INHERIT_CURSOR. ConPTY waits for
    // the initial cursor-position report before forwarding any keyboard input.
    writer.write_all(b"\x1b[1;1R")?;
    writer.flush()?;
    let root = std::env::var_os("SystemRoot").ok_or("SystemRoot")?;
    let mut command = CommandBuilder::new(PathBuf::from(root).join(r"System32\cmd.exe"));
    // Honor the same Command Processor AutoRun settings (including Clink)
    // as a normal interactive cmd.exe launched by this user.
    // Clear once after AutoRun. Showing a hidden session keeps its history.
    command.arg("/K");
    command.arg("cls");
    command.cwd(dir);
    let mut child = pair.slave.spawn_command(command)?;
    drop(pair.slave);
    let output = Arc::clone(screen);
    let repaint = ctx.clone();
    let _reader = std::thread::Builder::new()
        .name("cmd-output".into())
        .spawn(move || {
            let mut buf = [0; 8192];
            while let Ok(n @ 1..) = reader.read(&mut buf) {
                if let Ok(mut state) = output.lock() {
                    state.parser.process(&buf[..n]);
                }
                repaint.request_repaint();
            }
        })?;
    while child.try_wait()?.is_none() {
        match rx.recv_timeout(Duration::from_millis(150)) {
            Ok(Request::Input(data)) => {
                writer.write_all(&data)?;
                writer.flush()?;
            }
            Ok(Request::Resize(new_size)) => {
                pair.master.resize(new_size)?;
                if let (Some(rows), Some(cols), Ok(mut state)) = (
                    NonZeroU16::new(new_size.rows),
                    NonZeroU16::new(new_size.cols),
                    screen.lock(),
                ) {
                    state.parser.set_size(rows, cols);
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                let _ = child.kill();
                break;
            }
        }
    }
    Ok(())
}

impl Session {
    fn start(dir: PathBuf, ctx: &egui::Context) -> Self {
        let size = PtySize::default();
        let mut initial = Screen::default();
        if let (Some(rows), Some(cols)) = (NonZeroU16::new(size.rows), NonZeroU16::new(size.cols)) {
            initial.parser = vt100::Parser::new(rows, cols, 2000);
        }
        let screen = Arc::new(Mutex::new(initial));
        let output = Arc::clone(&screen);
        let (sender, rx) = mpsc::sync_channel(256);
        let ctx = ctx.clone();
        if let Err(err) = std::thread::Builder::new()
            .name("cmd-session".into())
            .spawn(move || {
                let result = run(&dir, size, &output, &rx, &ctx);
                if let Ok(mut state) = output.lock() {
                    state.ended = true;
                    state.error = result.err().map(|e| e.to_string());
                }
                ctx.request_repaint();
            })
            && let Ok(mut state) = screen.lock()
        {
            state.ended = true;
            state.error = Some(err.to_string());
        }
        Self {
            screen,
            sender,
            size,
        }
    }

    fn paint(&mut self, ui: &mut egui::Ui, focus: bool) {
        let font = egui::FontId::monospace(14.0);
        let (w, h) = ui.fonts_mut(|f| (f.glyph_width(&font, 'M'), f.row_height(&font).ceil()));
        let rect = ui.available_rect_before_wrap();
        let response = ui.interact(rect, terminal_id(), egui::Sense::click());
        if focus || response.clicked() {
            response.request_focus();
        }
        if response.has_focus() {
            ui.memory_mut(|m| {
                m.set_focus_lock_filter(
                    terminal_id(),
                    egui::EventFilter {
                        tab: true,
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        escape: true,
                    },
                );
            });
        }
        let size = PtySize {
            rows: (rect.height() / h).floor().clamp(2.0, 150.0) as u16,
            cols: (rect.width() / w).floor().clamp(10.0, 500.0) as u16,
            ..Default::default()
        };
        if self.size != size && self.sender.try_send(Request::Resize(size)).is_ok() {
            self.size = size;
        }
        let Ok(mut state) = self.screen.lock() else {
            return;
        };
        let screen = state.parser.screen_mut();
        if response.hovered() {
            let delta = ui.input(|i| i.raw_scroll_delta.y);
            if delta != 0.0 {
                let lines = (delta.abs() / h).ceil() as usize;
                let offset = screen.scrollback();
                screen.set_scrollback(if delta > 0.0 {
                    offset.saturating_add(lines)
                } else {
                    offset.saturating_sub(lines)
                });
            }
        }
        let rows: Vec<_> = screen.rows(0, size.cols).collect();
        let cursor = (response.has_focus() && !screen.hide_cursor() && screen.scrollback() == 0)
            .then(|| screen.cursor_position());
        let error = state.error.clone();
        drop(state);
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, Color32::from_rgb(18, 19, 22));
        for (i, line) in rows.iter().enumerate() {
            painter.text(
                rect.min + egui::vec2(0.0, i as f32 * h),
                egui::Align2::LEFT_TOP,
                line,
                font.clone(),
                Color32::LIGHT_GRAY,
            );
        }
        if let Some((row, col)) = cursor {
            let pos =
                rect.min + egui::vec2(f32::from(col) * w, (f32::from(row) + 1.0).mul_add(h, -2.0));
            painter.rect_filled(
                egui::Rect::from_min_size(pos, egui::vec2(w, 2.0)),
                0.0,
                Color32::WHITE,
            );
        }
        if let Some(err) = error {
            painter.text(
                rect.min,
                egui::Align2::LEFT_TOP,
                err,
                font,
                Color32::LIGHT_RED,
            );
        }
        ui.allocate_rect(rect, egui::Sense::hover());
    }
}

fn terminal_id() -> egui::Id {
    egui::Id::new("cmd_terminal")
}

fn shortcut(event: &Event, binding: egui::KeyboardShortcut) -> bool {
    if binding != egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, Key::Quote) {
        return matches!(event,Event::Key{key,modifiers,pressed:true,..} if *key==binding.logical_key && modifiers.matches_exact(binding.modifiers));
    }
    matches!(event, Event::Key { key, physical_key, modifiers, pressed:true, .. }
        if (modifiers.ctrl || modifiers.command) && !modifiers.alt &&
           (matches!(key, Key::Backtick | Key::Quote) || matches!(physical_key,Some(Key::Backtick | Key::Quote))))
}

fn input(event: &Event) -> Option<&str> {
    match event {
        Event::Text(text) | Event::Paste(text) => Some(text),
        Event::Copy => Some("\x03"),
        Event::Key {
            key,
            pressed: true,
            modifiers,
            ..
        } => Some(match key {
            Key::Enter => "\r",
            Key::Backspace => "\x7f",
            Key::Tab => "\t",
            Key::Escape => "\x1b",
            Key::Delete => "\x1b[3~",
            Key::Home => "\x1b[H",
            Key::End => "\x1b[F",
            Key::ArrowUp => "\x1b[A",
            Key::ArrowDown => "\x1b[B",
            Key::ArrowLeft => "\x1b[D",
            Key::ArrowRight => "\x1b[C",
            Key::C if modifiers.ctrl => "\x03",
            Key::Z if modifiers.ctrl => "\x1a",
            _ => return None,
        }),
        _ => None,
    }
}

impl Terminal {
    pub(crate) const fn visible(&self) -> bool {
        self.active.is_some()
    }
    fn hide(&mut self, ctx: &egui::Context) {
        self.active = None;
        self.focus = false;
        ctx.memory_mut(|m| m.surrender_focus(terminal_id()));
    }
}

impl RustdownApp {
    fn cmd_folder(&self) -> PathBuf {
        self.tab()
            .doc
            .path
            .as_deref()
            .and_then(Path::parent)
            .filter(|dir| !dir.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .or_else(|| {
                self.explorer
                    .tree
                    .as_ref()
                    .map(|tree| tree.root().to_path_buf())
            })
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| PathBuf::from("."))
    }

    pub(crate) fn toggle_terminal(&mut self, ctx: &egui::Context) {
        if self.terminal.visible() {
            self.terminal.hide(ctx);
            self.focus_editor = true;
        } else {
            let dir = self.cmd_folder();
            self.terminal
                .sessions
                .retain(|_, s| !s.screen.lock().is_ok_and(|state| state.ended));
            self.terminal
                .sessions
                .entry(dir.clone())
                .or_insert_with(|| Session::start(dir.clone(), ctx));
            self.terminal.active = Some(dir);
            self.terminal.focus = true;
            self.focus_editor = false;
        }
    }

    pub(crate) fn terminal_keys(&mut self, ctx: &egui::Context) -> bool {
        let binding = crate::shortcuts::mapped(
            ctx,
            egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, Key::Quote),
        );
        let toggle = ctx.input_mut(|i| {
            let mut toggle = false;
            i.events.retain(|e| {
                if !shortcut(e, binding) {
                    return true;
                }
                toggle |= matches!(e, Event::Key { repeat: false, .. });
                false
            });
            toggle
        });
        if toggle {
            self.toggle_terminal(ctx);
            return true;
        }
        if !self.terminal.visible() || !ctx.memory(|m| m.has_focus(terminal_id())) {
            return false;
        }
        let Some(session) = self
            .terminal
            .active
            .as_ref()
            .and_then(|p| self.terminal.sessions.get(p))
        else {
            return false;
        };
        let mut bytes = Vec::new();
        ctx.input_mut(|i| {
            i.events.retain(|e| {
                if let Some(text) = input(e) {
                    if matches!(e, Event::Paste(_)) {
                        bytes.extend_from_slice(text.replace(['\r', '\n'], " ").as_bytes());
                    } else {
                        bytes.extend_from_slice(text.as_bytes());
                    }
                    return false;
                }
                !matches!(e, Event::Key { .. } | Event::Cut)
            });
        });
        if !bytes.is_empty() {
            if let Ok(mut state) = session.screen.lock() {
                state.parser.screen_mut().set_scrollback(0);
            }
            let _ = session.sender.try_send(Request::Input(bytes));
        }
        true
    }

    pub(crate) fn show_terminal(&mut self, ctx: &egui::Context) {
        let Some(dir) = self.terminal.active.as_ref() else {
            return;
        };
        let Some(session) = self.terminal.sessions.get_mut(dir) else {
            return;
        };
        let mut hide = false;
        let mut end = false;
        egui::TopBottomPanel::bottom("cmd_panel")
            .resizable(true)
            .default_height(206.0)
            .min_height(88.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.strong("CMD").on_hover_text(dir.display().to_string());

                    let shortcut = crate::shortcuts::mapped(
                        ctx,
                        egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, Key::Quote),
                    );
                    if ui
                        .small_button("−")
                        .on_hover_text(crate::shortcuts::display(ctx, shortcut))
                        .clicked()
                    {
                        hide = true;
                    }
                    if ui
                        .small_button("×")
                        .on_hover_text(tr!("Close", "Kapat"))
                        .clicked()
                    {
                        end = true;
                    }
                    ui.add(egui::Label::new(dir.display().to_string()).truncate());
                });
                session.paint(ui, std::mem::take(&mut self.terminal.focus));
            });
        if end {
            self.terminal.sessions.remove(dir);
        }
        if hide || end {
            self.toggle_terminal(ctx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cmd_starts_in_the_documents_directory_and_survives_hiding() {
        let mut app = RustdownApp::default();
        let ctx = egui::Context::default();
        let Ok(dir) = std::env::current_dir() else {
            return;
        };
        app.tab_mut().doc.path = Some(dir.join("note.md"));
        app.toggle_terminal(&ctx);
        assert_eq!(app.terminal.active.as_ref(), Some(&dir));
        app.toggle_terminal(&ctx);
        assert!(!app.terminal.visible());
        app.toggle_terminal(&ctx);
        assert_eq!(app.terminal.sessions.len(), 1);
        let s = &app.terminal.sessions[&dir];
        assert!(
            s.sender
                .send(Request::Input(b"echo NP_%CD%_OK\r".to_vec()))
                .is_ok()
        );
        let end = std::time::Instant::now() + Duration::from_secs(12);
        let expected = format!("NP_{}_OK", dir.display()).to_lowercase();
        let mut output = String::new();
        while std::time::Instant::now() < end {
            if let Ok(screen) = s.screen.lock() {
                assert!(screen.error.is_none(), "{:?}", screen.error);
                output = screen
                    .parser
                    .screen()
                    .contents()
                    .replace('\n', "")
                    .to_lowercase();
                if output.contains(&expected) {
                    return;
                }
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(output.contains(&expected), "{output}");
    }
}
