//! A folder-scoped `ConPTY` session. Hiding the panel never sends input to cmd.
mod grid;
pub(crate) mod history;
pub(crate) mod integration;
mod line;
mod profile;
use crate::RustdownApp;
use eframe::egui::{self, Color32, Event, Key};
use portable_pty::{CommandBuilder, PtySize};
pub(crate) use profile::install as install_profile;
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
    profile: Option<PathBuf>,
    paste: Option<PendingPaste>,
}

/// A pending batch is only valid for the exact CMD session that received it.
struct PendingPaste {
    screen: std::sync::Weak<Mutex<Screen>>,
    text: String,
}

fn clipboard_lines(value: &str) -> String {
    value
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .collect()
}

/// Only called after the user has chosen Run in the editable CMD preview.
/// `ConPTY` expects one Enter (CR) for each logical newline, including the final command.
fn cmd_batch(text: &str) -> Vec<u8> {
    let clean = clipboard_lines(text);
    let mut bytes = clean.replace('\n', "\r").into_bytes();
    if !bytes.is_empty() && !bytes.ends_with(b"\r") {
        bytes.push(b'\r');
    }
    bytes
}

#[derive(Default)]
pub(crate) struct Screen {
    pub(crate) ready: bool,
    pub(crate) verify: Option<String>,
    pub(crate) parser: vt100::Parser,
    pub(crate) ended: bool,
    pub(crate) error: Option<String>,
}

pub(crate) enum Request {
    Input(Vec<u8>),
    Resize(PtySize),
}

pub(crate) struct Session {
    pub(crate) remote: bool,
    pub(crate) selection: Option<[(u16, u16); 2]>,
    pub(crate) screen: Arc<Mutex<Screen>>,
    pub(crate) sender: mpsc::SyncSender<Request>,
    pub(crate) size: PtySize,
}

#[derive(Clone)]
enum Display {
    Panel(Arc<Mutex<Screen>>, egui::Context),
    Console,
}

impl Display {
    fn draw(&self, data: &[u8]) {
        match self {
            Self::Panel(screen, ctx) => {
                if let Ok(mut state) = screen.lock() {
                    state.parser.process(data);
                }
                ctx.request_repaint();
            }
            Self::Console => {
                let mut out = std::io::stdout().lock();
                let _ = out.write_all(data);
                let _ = out.flush();
            }
        }
    }
}

type ShellResult = Result<(), Box<dyn std::error::Error + Send + Sync>>;

pub(crate) fn standalone(interactive_only: bool) -> ShellResult {
    use std::io::IsTerminal as _;
    if interactive_only
        && (!crate::win_ffi::console::has_window()
            || !std::io::stdin().is_terminal()
            || !std::io::stdout().is_terminal())
    {
        return Err(std::io::Error::from(std::io::ErrorKind::NotConnected).into());
    }
    let console = crate::win_ffi::console::Console::open()?;
    let size = console.size().unwrap_or_default();
    let (sender, rx) = mpsc::sync_channel(256);
    std::thread::Builder::new()
        .name("cmd-input".into())
        .spawn(move || {
            let mut raw = std::io::stdin().lock();
            let mut buf = [0; 8192];
            while let Ok(n @ 1..) = raw.read(&mut buf) {
                if sender.send(Request::Input(buf[..n].to_vec())).is_err() {
                    break;
                }
            }
        })?;
    run(
        &std::env::current_dir()?,
        size,
        &Display::Console,
        &rx,
        true,
        Some(&console),
    )
}

fn run(
    dir: &Path,
    mut size: PtySize,
    display: &Display,
    rx: &mpsc::Receiver<Request>,
    enhanced: bool,
    console: Option<&crate::win_ffi::console::Console>,
) -> ShellResult {
    let pair = portable_pty::native_pty_system().openpty(size)?;
    let mut reader = pair.master.try_clone_reader()?;
    let mut writer = pair.master.take_writer()?;
    // portable-pty enables PSEUDOCONSOLE_INHERIT_CURSOR. ConPTY waits for
    // the initial cursor-position report before forwarding any keyboard input.
    writer.write_all(b"\x1b[1;1R")?;
    writer.flush()?;
    let root = std::env::var_os("SystemRoot").ok_or("SystemRoot")?;
    let mut command = CommandBuilder::new(PathBuf::from(root).join(r"System32\cmd.exe"));
    let mut prompt = line::Prompt::new();
    if enhanced {
        command.arg("/D");
        command.env("NOTEPADDOT_CMD_ACTIVE", "1");
        command.env("PROMPT", prompt.variable());
    }
    command.arg("/K");
    command.arg("cls");
    command.cwd(dir);
    let mut child = pair.slave.spawn_command(command)?;
    drop(pair.slave);
    let output = display.clone();
    let (at_prompt, ready) = mpsc::channel();
    let _reader = std::thread::Builder::new()
        .name("cmd-output".into())
        .spawn(move || {
            let mut buf = [0; 8192];
            while let Ok(n @ 1..) = reader.read(&mut buf) {
                let data = &buf[..n];
                if enhanced && let Some(path) = prompt.observe(data) {
                    let _ = at_prompt.send(path);
                }
                if !matches!(output, Display::Console) || data != b"\x1b[6n" {
                    output.draw(data);
                }
            }
        })?;
    let mut line = enhanced.then(line::Line::new);
    // Input can arrive while CMD is still starting. Keep it queued until
    // the first prompt, with a bounded fallback for older console hosts.
    if let Some(editor) = &mut line
        && let Ok(path) = ready.recv_timeout(Duration::from_millis(500))
    {
        editor.ready(path);
    }
    while child.try_wait()?.is_none() {
        if let Some(next) = console.and_then(crate::win_ffi::console::Console::size)
            && size != next
        {
            pair.master.resize(next)?;
            size = next;
        }
        match rx.recv_timeout(Duration::from_millis(150)) {
            Ok(Request::Input(data)) => {
                let data = if let Some(editor) = &mut line {
                    if let Some(path) = ready.try_iter().last() {
                        editor.ready(path);
                    }
                    let (redraw, pass) = editor.input(&data, size.cols);
                    if !redraw.is_empty() {
                        display.draw(redraw.as_bytes());
                    }
                    pass
                } else {
                    data
                };
                if data.is_empty() {
                    continue;
                }
                writer.write_all(&data)?;
                writer.flush()?;
            }
            Ok(Request::Resize(new_size)) => {
                pair.master.resize(new_size)?;
                size = new_size;
                if let Display::Panel(screen, _) = display
                    && let (Some(rows), Some(cols), Ok(mut state)) = (
                        NonZeroU16::new(new_size.rows),
                        NonZeroU16::new(new_size.cols),
                        screen.lock(),
                    )
                {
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
    fn start(dir: PathBuf, ctx: &egui::Context, enhanced: bool) -> Self {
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
                let display = Display::Panel(Arc::clone(&output), ctx.clone());
                let result = run(&dir, size, &display, &rx, enhanced, None);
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
            remote: false,
            selection: None,
            screen,
            sender,
            size,
        }
    }

    fn has_selection(&self) -> bool {
        self.selection.is_some_and(|[a, b]| a != b)
    }

    fn copy_selection(&mut self, ctx: &egui::Context) {
        if let Some([a, b]) = self.selection.take()
            && a != b
            && let Ok(state) = self.screen.lock()
        {
            let (from, to) = (a.min(b), a.max(b));
            let screen = state.parser.screen();
            let cols = screen.size().1.get();
            ctx.copy_text(screen.contents_between(from.0, from.1.min(cols), to.0, to.1.min(cols)));
        }
    }

    pub(crate) fn keys(&mut self, ctx: &egui::Context, paste: &mut Option<String>) -> bool {
        let remote = self.remote;
        let selected = self.has_selection();
        let mut bytes = Vec::new();
        let mut copy = false;
        let mut request_paste = false;
        let mut pasted = false;
        ctx.input_mut(|i| {
            let shift = i.modifiers.shift;
            i.events.retain(|event| {
                if paste.is_some() {
                    return !matches!(
                        event,
                        Event::Text(_)
                            | Event::Key { .. }
                            | Event::Cut
                            | Event::Paste(_)
                            | Event::Copy
                    );
                }
                match event {
                    Event::Copy if selected || shift => copy = true,
                    Event::Key {
                        key: Key::C,
                        pressed: true,
                        modifiers,
                        ..
                    } if (modifiers.command || modifiers.ctrl)
                        && !modifiers.alt
                        && (selected || modifiers.shift) =>
                    {
                        copy = true;
                    }
                    // Some backends provide a shortcut, others deliver Event::Paste
                    // directly. Request the clipboard only if it was not already delivered.
                    Event::Key {
                        key: Key::V,
                        pressed: true,
                        modifiers,
                        ..
                    } if (modifiers.command || modifiers.ctrl) && !modifiers.alt => {
                        request_paste = true;
                    }
                    Event::Key {
                        key: Key::Insert,
                        pressed: true,
                        modifiers,
                        ..
                    } if modifiers.shift && !modifiers.alt && !modifiers.command => {
                        request_paste = true;
                    }
                    Event::Paste(value) => {
                        pasted = true;
                        let clean = clipboard_lines(value);
                        if clean.contains('\n') || (remote && value.chars().any(char::is_control)) {
                            *paste = Some(clean);
                        } else {
                            bytes.extend_from_slice(clean.as_bytes());
                        }
                    }
                    Event::Cut => bytes.push(24),
                    Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } if modifiers.command
                        && !modifiers.alt
                        && key.name().len() == 1
                        && key.name().as_bytes()[0].is_ascii_alphabetic() =>
                    {
                        bytes.push(key.name().as_bytes()[0] & 31);
                    }
                    _ => {
                        if let Some(text) = input(event) {
                            bytes.extend_from_slice(text.as_bytes());
                        } else {
                            return !matches!(event, Event::Key { .. });
                        }
                    }
                }
                false
            });
        });
        if request_paste && !pasted {
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
        }
        if copy {
            self.copy_selection(ctx);
        }
        if !bytes.is_empty()
            && let Ok(mut state) = self.screen.lock()
            && (!remote || state.ready)
        {
            state.parser.screen_mut().set_scrollback(0);
            self.selection = None;
            return self.sender.try_send(Request::Input(bytes)).is_ok();
        }
        true
    }

    pub(crate) fn paint(&mut self, ui: &mut egui::Ui, focus: bool) {
        let font = egui::FontId::monospace(14.0);
        let (w, h) = ui.fonts_mut(|f| (f.glyph_width(&font, 'M'), f.row_height(&font).ceil()));
        let rect = ui.available_rect_before_wrap();
        let response = ui.interact(rect, terminal_id(), egui::Sense::click_and_drag());
        if focus || response.clicked() || response.secondary_clicked() || response.drag_started() {
            response.request_focus();
        }
        if response.secondary_clicked() {
            if self.has_selection() {
                self.copy_selection(ui.ctx());
            } else {
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::RequestPaste);
            }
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
            self.selection = None;
            self.size = size;
        }
        let Ok(mut state) = self.screen.lock() else {
            return;
        };
        let screen = state.parser.screen_mut();
        if response.hovered() {
            let delta = ui.input(|i| i.raw_scroll_delta.y);
            if delta != 0.0 {
                self.selection = None;
                let lines = (delta.abs() / h).ceil() as usize;
                let offset = screen.scrollback();
                screen.set_scrollback(if delta > 0.0 {
                    offset.saturating_add(lines)
                } else {
                    offset.saturating_sub(lines)
                });
            }
        }
        let point = |p: egui::Pos2| {
            let (rows, cols) = screen.size();
            (
                ((p.y - rect.top()) / h)
                    .floor()
                    .clamp(0., f32::from(rows.get() - 1)) as u16,
                ((p.x - rect.left()) / w)
                    .round()
                    .clamp(0., f32::from(cols.get())) as u16,
            )
        };
        if response.clicked() || self.size != size {
            self.selection = None;
        }
        if response.drag_started_by(egui::PointerButton::Primary)
            && let Some(pos) = ui.input(|i| i.pointer.press_origin())
        {
            self.selection = Some([point(pos); 2]);
        }
        if (response.dragged_by(egui::PointerButton::Primary)
            || response.drag_stopped_by(egui::PointerButton::Primary))
            && let Some(pos) = response.interact_pointer_pos()
            && let Some(range) = &mut self.selection
        {
            range[1] = point(pos);
        }
        let cursor = (response.has_focus() && !screen.hide_cursor() && screen.scrollback() == 0)
            .then(|| screen.cursor_position());
        grid::paint(ui, rect, &font, egui::vec2(w, h), screen, self.selection);
        let error = state.error.clone();
        drop(state);
        let painter = ui.painter_at(rect);
        if let Some((row, col)) = cursor {
            let pos =
                rect.min + egui::vec2(f32::from(col) * w, (f32::from(row) + 1.0).mul_add(h, -2.0));
            painter.rect_filled(
                egui::Rect::from_min_size(pos, egui::vec2(w, 2.0)),
                0.0,
                Color32::WHITE,
            );
        }
        if let Some(err) = error
            && !self.remote
        {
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

pub(crate) fn terminal_id() -> egui::Id {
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
        Event::Text(text) => Some(text),
        Event::Copy => Some("\x03"),
        Event::Key {
            key,
            pressed: true,
            modifiers,
            ..
        } => Some(match key {
            Key::Enter => "\r",
            Key::Backspace => "\x7f",
            Key::Tab if modifiers.shift => "\x1b[Z",
            Key::Tab => "\t",
            Key::Space if modifiers.ctrl => "\0",
            Key::PageUp => "\x1b[5~",
            Key::PageDown => "\x1b[6~",
            Key::Insert => "\x1b[2~",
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
    pub(crate) const fn confirming_paste(&self) -> bool {
        self.paste.is_some()
    }

    fn send_batch(&mut self, pending: &PendingPaste) -> bool {
        let Some(session) = self
            .active
            .as_ref()
            .and_then(|dir| self.sessions.get_mut(dir))
        else {
            return false;
        };
        if !pending.screen.ptr_eq(&Arc::downgrade(&session.screen)) || session.remote {
            return false;
        }
        let data = cmd_batch(&pending.text);
        if data.is_empty() {
            return true;
        }
        let Ok(mut state) = session.screen.lock() else {
            return false;
        };
        if state.ended || session.sender.try_send(Request::Input(data)).is_err() {
            return false;
        }
        state.parser.screen_mut().set_scrollback(0);
        session.selection = None;
        true
    }

    pub(crate) fn hide(&mut self, ctx: &egui::Context) {
        self.paste = None;
        self.active = None;
        self.focus = false;
        ctx.memory_mut(|m| m.surrender_focus(terminal_id()));
    }
}

impl RustdownApp {
    fn cmd_folder(&self) -> PathBuf {
        if let Some(dir) = self
            .explorer
            .tree
            .as_ref()
            .and_then(crate::explorer_tree::ExplorerTree::selected)
            && dir.is_dir()
        {
            return dir.to_path_buf();
        }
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

    pub(crate) fn run_profile(&mut self, ctx: &egui::Context, dir: PathBuf, command: &str) {
        if self.terminal.profile.is_some() {
            self.notify(ctx, tr!("Stop", "Durdur"));
            return;
        }
        let key = dir.join("<run>");
        let session = Session::start(dir, ctx, false);
        if session
            .sender
            .try_send(Request::Input(format!("{command}\r").into_bytes()))
            .is_ok()
        {
            self.remote.ssh.hide();
            self.terminal.profile = Some(key.clone());
            self.terminal.sessions.insert(key.clone(), session);
            self.terminal.active = Some(key);
            self.terminal.focus = true;
        }
    }
    pub(crate) fn stop_profile(&mut self) {
        if let Some(key) = self.terminal.profile.take() {
            self.terminal.sessions.remove(&key);
            if self.terminal.active.as_ref() == Some(&key) {
                self.terminal.active = None;
            }
        }
    }
    pub(crate) fn toggle_terminal(&mut self, ctx: &egui::Context) {
        self.remote.ssh.hide();
        if self.terminal.visible() {
            self.terminal.hide(ctx);
            self.focus_editor = true;
        } else {
            let dir = self.cmd_folder();
            self.open_terminal_in(ctx, dir);
        }
    }
    pub(crate) fn open_terminal_in(&mut self, ctx: &egui::Context, dir: std::path::PathBuf) {
        self.remote.ssh.hide();
        {
            self.terminal
                .sessions
                .retain(|_, s| !s.screen.lock().is_ok_and(|state| state.ended));
            self.terminal
                .sessions
                .entry(dir.clone())
                .or_insert_with(|| Session::start(dir.clone(), ctx, true));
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
        if !ctx.memory(|m| m.has_focus(terminal_id())) {
            return false;
        }
        let ssh_key = crate::shortcuts::mapped(
            ctx,
            egui::KeyboardShortcut::new(
                egui::Modifiers::COMMAND.plus(egui::Modifiers::SHIFT),
                Key::J,
            ),
        );
        if ctx.input_mut(|i| i.consume_shortcut(&ssh_key)) {
            self.toggle_ssh(ctx);
            return true;
        }
        if self.remote.ssh.visible() {
            self.remote.ssh.keys(ctx);
            return true;
        }
        let Some(session) = self
            .terminal
            .active
            .as_ref()
            .and_then(|p| self.terminal.sessions.get_mut(p))
        else {
            return false;
        };
        let mut paste = None;
        if !session.keys(ctx, &mut paste) {
            self.notify(ctx, tr!("Could not send input", "Girdi gönderilemedi"));
        } else if let Some(text) = paste.filter(|s| !s.is_empty()) {
            self.terminal.paste = Some(PendingPaste {
                screen: Arc::downgrade(&session.screen),
                text,
            });
        }
        true
    }

    pub(crate) fn cmd_paste_dialog(&mut self, ctx: &egui::Context) {
        use crate::dialog::{self, Role};
        let Some(mut pending) = self.terminal.paste.take() else {
            return;
        };
        let width = (ctx.content_rect().width() - 24.).clamp(270., 690.);
        let choice = dialog::show_wide(
            ctx,
            "cmd_paste",
            width,
            tr!("Preview paste", "Yapıştırmayı önizle"),
            |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.strong("CMD");
                    ui.colored_label(
                        ui.visuals().warn_fg_color,
                        tr!(
                            "Pasted lines can run immediately.",
                            "Yapıştırılan satırlar hemen çalışabilir."
                        ),
                    );
                });
                egui::ScrollArea::vertical()
                    .id_salt("cmd_lines")
                    .max_height((ctx.content_rect().height() * 0.45).min(330.))
                    .show(ui, |ui| {
                        let content = ui.add(
                            egui::TextEdit::multiline(&mut pending.text)
                                .code_editor()
                                .desired_rows(4)
                                .desired_width(f32::INFINITY),
                        );
                        crate::ui_style::paste::literal(&content);
                    });
            },
            &[
                (tr!("Run", "Çalıştır"), Role::Explicit),
                (tr!("Cancel", "İptal"), Role::Secondary),
            ],
            Some(1),
        );
        match choice {
            None => self.terminal.paste = Some(pending),
            Some(action) => {
                if action == 0 && !self.terminal.send_batch(&pending) {
                    self.notify(ctx, tr!("Could not send input", "Girdi gönderilemedi"));
                }
                self.terminal.focus = true;
                ctx.memory_mut(|m| m.request_focus(terminal_id()));
            }
        }
    }

    pub(crate) fn show_terminal(&mut self, ctx: &egui::Context) {
        self.ssh_tick(ctx);
        if self.remote.ssh.visible() {
            self.show_ssh(ctx);
            return;
        }
        let Some(dir) = self.terminal.active.as_ref() else {
            return;
        };
        let Some(session) = self.terminal.sessions.get_mut(dir) else {
            return;
        };
        if crate::split::hidden(ctx) {
            return;
        }
        let mut ssh = false;
        let mut hide = false;
        let mut end = false;
        let split = crate::split::remember(ctx, "cmd_panel");
        egui::TopBottomPanel::bottom(split.id)
            .resizable(true)
            .default_height(206.0)
            .min_height(88.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.strong("CMD").on_hover_text(dir.display().to_string());
                    ssh = ui.small_button("SSH").clicked();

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
            if self.terminal.profile.as_ref() == Some(dir) {
                self.terminal.profile = None;
            }
            self.terminal.sessions.remove(dir);
        }
        if ssh {
            self.toggle_ssh(ctx);
        } else if hide || end {
            self.toggle_terminal(ctx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fake_cmd() -> (Session, mpsc::Receiver<Request>) {
        let (sender, rx) = mpsc::sync_channel(12);
        (
            Session {
                remote: false,
                selection: None,
                screen: Arc::new(Mutex::new(Screen::default())),
                sender,
                size: PtySize::default(),
            },
            rx,
        )
    }

    fn paste_key(key: Key, modifiers: egui::Modifiers) -> Event {
        Event::Key {
            key,
            modifiers,
            pressed: true,
            repeat: false,
            physical_key: None,
        }
    }

    #[test]
    fn cmd_resize_survives_minimize_and_temporary_clipping() {
        use egui::{PointerButton, pos2, vec2};
        let ctx = crate::test_harness::Harness::new().ctx;
        let mut app = RustdownApp::default();
        let (session, _rx) = fake_cmd();
        let dir = PathBuf::from("test");
        app.terminal.active = Some(dir.clone());
        app.terminal.sessions.insert(dir, session);
        let mut frame = |height, minimized, events| {
            let mut raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    vec2(980., height),
                )),
                events,
                ..Default::default()
            };
            raw.viewports.entry(raw.viewport_id).or_default().minimized = Some(minimized);
            let mut used = 0.;
            let _ = ctx.run(raw, |ctx| {
                app.show_terminal(ctx);
                used = height - ctx.available_rect().height();
            });
            used
        };
        let normal = frame(800., false, vec![]);
        let start = pos2(400., 800. - normal);
        let tall = start - vec2(0., 170.);
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(
            800.,
            false,
            vec![Event::PointerMoved(start), button(start, true)],
        );
        frame(800., false, vec![Event::PointerMoved(tall)]);
        frame(800., false, vec![button(tall, false)]);
        let preferred = frame(800., false, vec![]);
        assert!(preferred > normal + 150.);
        for _ in 0..2 {
            assert!(frame(120., true, vec![]).abs() < 1.);
            assert!(frame(180., false, vec![]) < 181.);
            assert!((frame(800., false, vec![]) - preferred).abs() < 1.);
        }
    }

    #[test]
    fn cmd_paste_keeps_lines_and_waits_for_confirmation() -> Result<(), String> {
        let (session, rx) = fake_cmd();
        let dir = PathBuf::from("test");
        let mut app = RustdownApp::default();
        app.terminal.active = Some(dir.clone());
        app.terminal.sessions.insert(dir.clone(), session);
        let ctx = egui::Context::default();
        let mut input = crate::diagnostics::diagnostics_raw_input();
        input.events = vec![
            paste_key(Key::V, egui::Modifiers::COMMAND),
            Event::Paste("echo bir\r\necho iki\necho üç\recho dört".into()),
            paste_key(Key::Enter, egui::Modifiers::NONE),
        ];
        let out = ctx.run(input, |ctx| {
            ctx.memory_mut(|m| m.request_focus(terminal_id()));
            assert!(app.terminal_keys(ctx));
        });
        assert!(
            !crate::test_harness::commands(&out).contains(&egui::ViewportCommand::RequestPaste)
        );
        assert!(rx.try_recv().is_err());
        let mut pending = app.terminal.paste.take().ok_or("missing preview")?;
        assert_eq!(pending.text, "echo bir\necho iki\necho üç\necho dört");
        pending.text.push('\n');
        assert!(app.terminal.send_batch(&pending));
        assert!(
            matches!(rx.try_recv(),Ok(Request::Input(data)) if data=="echo bir\recho iki\recho üç\recho dört\r".as_bytes())
        );
        assert!(rx.try_recv().is_err());
        let (replacement, other) = fake_cmd();
        app.terminal.sessions.insert(dir, replacement);
        assert!(!app.terminal.send_batch(&pending));
        assert!(other.try_recv().is_err());
        Ok(())
    }

    #[test]
    fn cmd_single_line_is_not_executed_and_paste_shortcuts_request_clipboard() {
        let (mut session, rx) = fake_cmd();
        let ctx = egui::Context::default();
        let mut pending = None;
        for (key, mods) in [
            (Key::V, egui::Modifiers::COMMAND),
            (
                Key::V,
                egui::Modifiers::COMMAND.plus(egui::Modifiers::SHIFT),
            ),
            (Key::Insert, egui::Modifiers::SHIFT),
        ] {
            let mut input = crate::diagnostics::diagnostics_raw_input();
            input.events = vec![paste_key(key, mods)];
            let out = ctx.run(input, |ctx| {
                assert!(session.keys(ctx, &mut pending));
            });
            assert!(
                crate::test_harness::commands(&out).contains(&egui::ViewportCommand::RequestPaste)
            );
            assert!(rx.try_recv().is_err());
        }
        let mut input = crate::diagnostics::diagnostics_raw_input();
        input.events = vec![Event::Paste("echo C:\\test\\abc\x1b".into())];
        let _ = ctx.run(input, |ctx| {
            assert!(session.keys(ctx, &mut pending));
        });
        assert!(pending.is_none());
        assert!(matches!(rx.try_recv(),Ok(Request::Input(data)) if data==br"echo C:\test\abc"));
        assert_eq!(cmd_batch("one\r\ntwo"), b"one\rtwo\r");
        assert_eq!(cmd_batch("one\n\ntwo\n"), b"one\r\rtwo\r");
    }

    #[test]
    fn cmd_copy_with_selection_and_interrupt_without_it() -> Result<(), String> {
        let (mut session, rx) = fake_cmd();
        session
            .screen
            .lock()
            .map_err(|_| "screen")?
            .parser
            .process("aTürkçe\r\nson".as_bytes());
        let ctx = egui::Context::default();
        for event in [
            Event::Copy,
            paste_key(Key::C, egui::Modifiers::CTRL),
            paste_key(
                Key::C,
                egui::Modifiers::COMMAND.plus(egui::Modifiers::SHIFT),
            ),
        ] {
            session.selection = Some([(1, 3), (0, 1)]);
            let mut input = crate::diagnostics::diagnostics_raw_input();
            input.events.push(event);
            let out = ctx.run(input, |ctx| assert!(session.keys(ctx, &mut None)));
            assert!(out.platform_output.commands.iter().any(
                |cmd| matches!(cmd, egui::OutputCommand::CopyText(text) if text == "Türkçe\nson")
            ));
            assert!(rx.try_recv().is_err());
        }
        let mut input = crate::diagnostics::diagnostics_raw_input();
        input.events.push(Event::Copy);
        let _ = ctx.run(input, |ctx| assert!(session.keys(ctx, &mut None)));
        assert!(matches!(rx.try_recv(), Ok(Request::Input(bytes)) if bytes == [3]));
        Ok(())
    }

    #[test]
    fn cmd_prefers_selected_folder_and_falls_back_to_document() -> std::io::Result<()> {
        let root = tempfile::tempdir()?;
        let selected = root.path().join("seçili");
        let doc = root.path().join("src");
        std::fs::create_dir(&selected)?;
        std::fs::create_dir(&doc)?;
        let mut app = RustdownApp::default();
        app.tab_mut().doc.path = Some(doc.join("file.txt"));
        let mut tree = crate::explorer_tree::ExplorerTree::new(root.path().to_owned());
        tree.toggle_expanded(&selected);
        app.explorer.tree = Some(tree);
        assert_eq!(app.cmd_folder(), selected);
        if let Some(tree) = &mut app.explorer.tree {
            tree.reveal(None);
        }
        assert_eq!(app.cmd_folder(), doc);
        Ok(())
    }

    #[test]
    fn cmd_mouse_selection_right_click_copies_instead_of_pasting() -> Result<(), String> {
        let (mut session, rx) = fake_cmd();
        session
            .screen
            .lock()
            .map_err(|_| "screen")?
            .parser
            .process(b"sample");
        let ctx = crate::test_harness::Harness::new().ctx;
        let mut frame = |events| {
            let mut input = crate::diagnostics::diagnostics_raw_input();
            input.events = events;
            ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| session.paint(ui, false));
            })
        };
        let _ = frame(vec![]);
        let rect = ctx.read_response(terminal_id()).ok_or("terminal")?.rect;
        let cell = ctx.fonts_mut(|f| f.glyph_width(&egui::FontId::monospace(14.), 'M'));
        assert!(cell > 0.);
        let start = rect.min + egui::vec2(1., 5.);
        let end = start + egui::vec2(cell * 6., 0.);
        let pointer = |pos, button, pressed| Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let _ = frame(vec![Event::PointerMoved(start)]);
        let _ = frame(vec![pointer(start, egui::PointerButton::Primary, true)]);
        let _ = frame(vec![Event::PointerMoved(end)]);
        let _ = frame(vec![pointer(end, egui::PointerButton::Primary, false)]);
        let _ = frame(vec![pointer(end, egui::PointerButton::Secondary, true)]);
        let out = frame(vec![pointer(end, egui::PointerButton::Secondary, false)]);
        assert!(
            out.platform_output
                .commands
                .iter()
                .any(|c| matches!(c, egui::OutputCommand::CopyText(s) if s == "sample"))
        );
        assert!(
            !crate::test_harness::commands(&out).contains(&egui::ViewportCommand::RequestPaste)
        );
        assert!(rx.try_iter().all(|r| matches!(r, Request::Resize(_))));
        Ok(())
    }

    #[test]
    fn right_click_focuses_terminal_and_requests_paste() {
        let (mut session, _rx) = fake_cmd();
        let ctx = egui::Context::default();
        let pos = egui::pos2(55., 50.);
        let mut requests = 0;
        for pressed in [None, Some(true), Some(false)] {
            let mut input = crate::diagnostics::diagnostics_raw_input();
            input.events.push(Event::PointerMoved(pos));
            if let Some(pressed) = pressed {
                input.events.push(Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Secondary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            let out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| session.paint(ui, false));
            });
            requests += crate::test_harness::commands(&out)
                .iter()
                .filter(|c| **c == egui::ViewportCommand::RequestPaste)
                .count();
        }
        assert_eq!(requests, 1);
        assert!(ctx.memory(|m| m.has_focus(terminal_id())));
    }

    #[test]
    fn enhanced_cmd_completes_in_current_folder_and_passes_interactive_input()
    -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        std::fs::create_dir(dir.path().join("demo files"))?;
        std::fs::write(dir.path().join("demo files").join("example.txt"), "OK")?;
        let ctx = egui::Context::default();
        let session = Session::start(dir.path().to_owned(), &ctx, true);
        let send = |cmd: &[u8]| {
            session
                .sender
                .send(Request::Input(cmd.to_vec()))
                .map_err(|_| "send")
        };
        let wait = |needle: &str| -> Result<(), String> {
            let end = std::time::Instant::now() + Duration::from_secs(8);
            loop {
                let text = session
                    .screen
                    .lock()
                    .map_err(|_| "screen")?
                    .parser
                    .screen()
                    .contents()
                    .replace('\n', "");
                if text.contains(needle) {
                    return Ok(());
                }
                if std::time::Instant::now() > end {
                    return Err(format!("{needle:?} missing: {text:?}"));
                }
                std::thread::sleep(Duration::from_millis(30));
            }
        };
        wait(">")?;
        send(b" cd demo")?;
        send(b"\t")?;
        wait("demo files")?;
        send(b"\r")?;
        wait("demo files>")?;
        send(b"type exa")?;
        send(b"\t")?;
        wait("example.txt")?;
        send(b"\x1b")?;
        send(b"set /p check=TEST_INPUT:")?;
        send(b"\r")?;
        wait("TEST_INPUT:")?;
        send(b"sample\r")?;
        send(b"echo verify_%check%_end\r")?;
        wait("verify_sample_end")?;
        Ok(())
    }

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
