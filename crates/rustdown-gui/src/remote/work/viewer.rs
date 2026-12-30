mod files;
pub(super) use files::FileView;
mod frame;
mod pointer;
mod screens;
mod tools;
#[cfg(test)]
pub(super) use tools::tests::fixture;
mod wire;
use super::display::Zoom;
use super::{Profile, Result, egui, err};
use std::sync::{Arc, Mutex};
use std::{
    sync::mpsc,
    time::{Duration, Instant},
};
use tokio::sync::mpsc as channel;
use vnc::{VncConnector, VncEvent, X11Event};
// The session owns the viewer. A deferred viewport uses a weak handle so closing
// the session still cancels the network worker immediately.
pub(super) struct Shared(pub Arc<Mutex<Viewer>>);
impl Shared {
    pub fn healthy(&self) -> bool {
        self.lock().error.is_empty()
    }
    pub fn lock(&self) -> std::sync::MutexGuard<'_, Viewer> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}
#[derive(Clone, Default)]
struct Repaint(Arc<Mutex<egui::ViewportId>>);
impl Repaint {
    fn wake(&self, ctx: &egui::Context) {
        let id = *self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        ctx.request_repaint_of(id);
    }
}
enum Message {
    Ready(mpsc::Receiver<(u8, Vec<u8>)>),
    Name(String),
    Update(VncEvent),
    Failure(String),
    Rejected,
}
#[allow(clippy::struct_excessive_bools)]
pub(super) struct Viewer {
    pub(super) files: files::Files,
    paint_to: Repaint,
    rx: mpsc::Receiver<Message>,
    tx: channel::Sender<X11Event>,
    texture: Option<egui::TextureHandle>,
    frame: Arc<Mutex<frame::Frame>>,
    _stop: tokio::sync::oneshot::Sender<()>,
    zoom: Zoom,
    screens: screens::Screens,
    readonly: bool,
    pointer: pointer::Pointer,
    mods: [bool; 3],
    focus: bool,
    clipboard: bool,
    clipboard_disabled: bool,
    tools: tools::Tools,
    pub name: String,
    pub error: String,
    pub active: bool,
}
fn send(tx: &mpsc::SyncSender<Message>, msg: Message, ctx: &egui::Context) -> Result<()> {
    tx.send(msg).map_err(err)?;
    ctx.request_repaint();
    Ok(())
}
async fn worker(
    p: Profile,
    tx: &mpsc::SyncSender<Message>,
    rx: &mut channel::Receiver<X11Event>,
    motion: &mut tokio::sync::watch::Receiver<Option<(u16, u16, u8)>>,
    frame: &Arc<Mutex<frame::Frame>>,
    ctx: &egui::Context,
    paint_to: &Repaint,
) -> Result<()> {
    let client = tokio::time::timeout(Duration::from_secs(20), async {
        let stream = tokio::net::TcpStream::connect((p.host.as_str(), p.port))
            .await
            .map_err(err)?;
        stream.set_nodelay(true).map_err(err)?;
        // vnc-rs reports RFB 3.8 refusals as General(server_text). Only
        // treat them as login failures after a password challenge.
        let (challenged, mut challenge) = tokio::sync::oneshot::channel();
        let password = p.password.clone();
        let codecs = p.vnc.encodings();
        let stream = wire::Stream::new(stream, p.vnc, &codecs);
        let mut connector = VncConnector::new(stream).set_auth_method(async move {
            let _ = challenged.send(());
            Ok(password)
        });
        for codec in codecs {
            connector = connector.add_encoding(codec);
        }
        let client = connector
            .allow_shared(p.vnc.shared)
            .set_pixel_format(p.vnc.pixels())
            .build()
            .map_err(err)?
            .try_start()
            .await;
        match client {
            Ok(started) => started.finish().map(Some).map_err(err),
            Err(vnc::VncError::WrongPassword | vnc::VncError::NoPassword) => Ok(None),
            Err(vnc::VncError::General(_)) if challenge.try_recv().is_ok() => Ok(None),
            Err(e) => Err(err(e)),
        }
    })
    .await
    .map_err(err)??;
    let Some(client) = client else {
        return send(tx, Message::Rejected, ctx);
    };
    send(
        tx,
        Message::Name(
            client
                .server_name()
                .chars()
                .filter(|c| !c.is_control())
                .take(128)
                .collect(),
        ),
        ctx,
    )?;
    let max_side = ctx.input(|i| i.max_texture_side);
    let mut refresh = tokio::time::interval(Duration::from_millis(16));
    refresh.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut last_request = Instant::now();
    let mut updated = false;
    let mut file_replies = None;
    let mut waiting = false;
    // Never reorder tiles or let expensive JPEG decoding block pointer writes.
    let mut decoding = tokio::task::JoinSet::<Result<bool>>::new();
    loop {
        tokio::select! {
            biased;
            input = rx.recv()=>match input {
                Some(e)=>{
                    if matches!(e,X11Event::FileTransfer(_)){waiting=true;}
                    let interactive=matches!(e,X11Event::PointerEvent(_)|X11Event::KeyEvent(_));
                    client.input(e).await.map_err(err)?;
                    updated |= interactive;
                    if interactive && last_request.elapsed()>=Duration::from_millis(16){
                        client.input(X11Event::Refresh).await.map_err(err)?;
                        last_request=Instant::now();
                        updated=false;
                    }
                },
                None=>break,
            },
            moved=motion.changed()=>{
                if moved.is_err(){break;}
                let latest=*motion.borrow_and_update();
                if let Some(pos)=latest {
                    client.input(X11Event::PointerEvent(pos.into())).await.map_err(err)?;
                    // Some servers answer incremental requests with zero tiles.
                    // Hover and drag feedback must not wait for the idle timer.
                    updated=true;
                }
            }
            _=refresh.tick()=>{
                if updated || last_request.elapsed()>Duration::from_millis(250) {
                    client.input(X11Event::Refresh).await.map_err(err)?;
                    last_request=Instant::now();
                    updated=false;
                }
            }
            Some(result)=decoding.join_next(), if !decoding.is_empty()=>{
                if result.map_err(err)?? {paint_to.wake(ctx);}
            }
            event=client.recv_event(),if decoding.is_empty()=>match event.map_err(err)? {
                VncEvent::Error(e)=>return Err(e),
                VncEvent::FileTransferReady=>{
                    let (sender,inbox)=mpsc::sync_channel(1);
                    file_replies=Some(sender);
                    send(tx,Message::Ready(inbox),ctx)?;
                }
                VncEvent::FileTransfer(code,data)=>{
                    if !std::mem::take(&mut waiting) || file_replies.as_ref().is_none_or(|s|s.try_send((code,data)).is_err()){
                        return Err(tr!("Unexpected VNC file response","Beklenmeyen VNC dosya yanıtı").into());
                    }
                }
                VncEvent::Bell if p.vnc.bell=>{
                    if tx.try_send(Message::Update(VncEvent::Bell)).is_ok(){paint_to.wake(ctx);}
                }
                VncEvent::SetCursor(rect,data)=>{
                    updated=true;
                    if p.vnc.cursor==super::vnc_options::Cursor::Rich && rect.width<=128 && rect.height<=128 &&
                       tx.try_send(Message::Update(VncEvent::SetCursor(rect,data))).is_ok(){paint_to.wake(ctx);}
                }
                VncEvent::Text(t) if t.len()<=1024*1024=>{
                    if tx.try_send(Message::Update(VncEvent::Text(t))).is_ok(){paint_to.wake(ctx);}
                }
                event=>{
                    updated=true;
                    if matches!(&event,VncEvent::JpegImage(..)) ||
                       matches!(&event,VncEvent::RawImage(_,data) if data.len()>=262_144) {
                        let target=Arc::clone(frame);
                        decoding.spawn_blocking(move || target.lock().map_err(err)?.apply(event,max_side));
                        continue;
                    }
                    let repaint=frame.lock().map_err(err)?.apply(event,max_side)?;
                    if repaint {paint_to.wake(ctx);}
                }
            }
        }
    }
    client.close().await.map_err(err)
}
impl Viewer {
    pub fn target(&self, id: egui::ViewportId) -> bool {
        let mut current = self
            .paint_to
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        std::mem::replace(&mut *current, id) != id
    }
    pub fn start(p: &Profile, ctx: &egui::Context) -> Result<Self> {
        let (output, rx) = mpsc::sync_channel(16);
        let (tx, mut input) = channel::channel(512);
        let pointer = pointer::Pointer::new(p.vnc);
        let mut motion = pointer.subscribe();
        let (stop, cancel) = tokio::sync::oneshot::channel();
        let ctx = ctx.clone();
        let profile = p.clone();
        let frame = Arc::new(Mutex::new(frame::Frame::new(p.vnc.low_color)));
        let incoming = Arc::clone(&frame);
        let paint_to = Repaint::default();
        let target = paint_to.clone();
        std::thread::Builder::new()
            .name("vnc-session".into())
            .spawn(move || {
                let run = || {
                    // Keep socket writes runnable while a framebuffer is being decoded.
                    let rt = tokio::runtime::Builder::new_multi_thread()
                        .worker_threads(2)
                        .enable_all()
                        .build()
                        .map_err(err)?;
                    rt.block_on(async {
                        // A dropped tab cancels DNS, authentication and reads as well as a live session.
                        tokio::select! {
                            result=worker(profile,&output,&mut input,&mut motion,&incoming,&ctx,&target)=>result,
                            _=cancel=>Ok(()),
                        }
                    })
                };
                if let Err(e) = run() {
                    let _ = send(&output, Message::Failure(e), &ctx);
                    target.wake(&ctx);
                }
            })
            .map_err(err)?;
        Ok(Self {
            files: files::Files::for_profile(p),
            paint_to,
            rx,
            tx,
            _stop: stop,
            texture: None,
            frame,
            zoom: Zoom::at(p.vnc.scale),
            screens: screens::Screens::default(),
            readonly: p.vnc.readonly,
            pointer,
            mods: [false; 3],
            focus: false,
            clipboard: p.clipboard && !p.vnc.disable_clipboard,
            clipboard_disabled: p.vnc.disable_clipboard,
            tools: tools::Tools::default(),
            name: String::new(),
            error: String::new(),
            active: false,
        })
    }
    pub fn poll(&mut self, ctx: &egui::Context, foreground: bool) -> bool {
        self.files.poll(ctx, self.accepts_files());
        if ctx.viewport_id() == egui::ViewportId::ROOT {
            self.target(egui::ViewportId::ROOT);
        }
        for _ in 0..48 {
            match self.rx.try_recv() {
                Ok(Message::Name(name)) => self.name = name,
                Ok(Message::Ready(inbox)) => self.files.enable(self.tx.clone(), inbox),
                Ok(Message::Update(VncEvent::Bell)) => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                }
                Ok(Message::Update(VncEvent::SetCursor(rect, pixels))) => {
                    self.pointer.update_icon(ctx, rect, &pixels);
                }
                Ok(Message::Update(VncEvent::Text(s))) if s.starts_with("NPD1:") => {
                    if self.accepts_files() {
                        self.files.receive(&s);
                    }
                }
                Ok(Message::Update(VncEvent::Text(s)))
                    if foreground
                        && ctx.input(|i| i.focused)
                        && self.accepts_files()
                        && !self.files.visible
                        && self.focus
                        && s.len() <= 1024 * 1024 =>
                {
                    ctx.copy_text(s);
                }
                Ok(Message::Rejected) => return true,
                Ok(Message::Failure(e)) => {
                    self.error = e;
                    break;
                }
                Ok(_) => {}
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.error = tr!("Disconnected", "Bağlantı kesildi").into();
                    break;
                }
                Err(mpsc::TryRecvError::Empty) => break,
            }
        }
        if foreground && !self.tools.paused {
            let update = if let Ok(mut frame) = self.frame.try_lock() {
                if let Some(layout) = frame.screens.take() {
                    self.screens.update(layout);
                }
                frame.take(ctx)
            } else {
                ctx.request_repaint_after(Duration::from_millis(10));
                None
            };
            if let Some((pos, image, new)) = update {
                if !new && let Some(texture) = &mut self.texture {
                    texture.set_partial(pos, image, egui::TextureOptions::LINEAR);
                } else {
                    self.texture =
                        Some(ctx.load_texture("desktop", image, egui::TextureOptions::LINEAR));
                }
                self.active = true;
            }
        }
        if !foreground || !ctx.input(|i| i.focused) {
            self.release();
        }
        false
    }
    fn input(&self, e: X11Event) {
        let _ = self.tx.try_send(e);
    }
    fn key(&self, key: u32, down: bool) {
        self.input(X11Event::KeyEvent((key, down).into()));
    }
    fn modifiers(&mut self, v: [bool; 3]) {
        for (i, k) in [0xffe3, 0xffe1, 0xffe9].into_iter().enumerate() {
            if v[i] != self.mods[i] {
                self.key(k, v[i]);
            }
        }
        self.mods = v;
    }
    fn combo(&mut self, k: u32) {
        self.modifiers([true, false, false]);
        self.key(k, true);
        self.key(k, false);
        self.modifiers([false; 3]);
    }
    pub fn attention(&mut self) {
        self.modifiers([true, false, true]);
        self.key(0xffff, true);
        self.key(0xffff, false);
        self.modifiers([false; 3]);
    }
    fn release(&mut self) {
        if let Some(key) = self.tools.latched_key.take() {
            self.key(key, false);
        }
        self.tools.latch = [false; 2];
        self.tools.refocus = false;
        self.tools.paste_down = false;
        if self.focus {
            self.modifiers([false; 3]);
            self.focus = false;
        }
        self.pointer.release(&self.tx);
    }
    pub const fn accepts_files(&self) -> bool {
        self.clipboard && !self.readonly && !self.tools.paused
    }
    pub const fn focused(&self) -> bool {
        self.focus
    }
    pub fn show(&mut self, ui: &mut egui::Ui) {
        if self.accepts_files() && ui.is_enabled() {
            if ui.ctx().viewport_id() != egui::ViewportId::ROOT {
                let paths = ui
                    .input_mut(|i| std::mem::take(&mut i.raw.dropped_files))
                    .into_iter()
                    .filter_map(|f| f.path)
                    .collect::<Vec<_>>();
                if !paths.is_empty() {
                    self.offer_files(paths);
                }
            }
            if self.files.visible {
                self.release();
                self.files.show(ui);
                return;
            }
        }
        let Some(texture) = self.texture.as_ref() else {
            ui.spinner();
            return;
        };
        let texture_id = texture.id();
        let size = texture.size_vec2();
        let crop = self.screens.crop(size);
        let uv = egui::Rect::from_min_max(
            (crop.min.to_vec2() / size).to_pos2(),
            (crop.max.to_vec2() / size).to_pos2(),
        );
        self.tools.area = ui.available_size();
        self.zoom.canvas(ui, crop.size(), true, |ui, rect| {
            self.desktop(ui, rect, texture_id, uv, crop);
        });
    }
    fn desktop(
        &mut self,
        ui: &mut egui::Ui,
        rect: egui::Rect,
        texture_id: egui::TextureId,
        uv: egui::Rect,
        crop: egui::Rect,
    ) {
        let rect_info = ui.allocate_rect(rect, egui::Sense::click_and_drag());
        ui.painter()
            .image(texture_id, rect, uv, egui::Color32::WHITE);
        if self.readonly
            || self.tools.paused
            || !ui.is_enabled()
            || (!self.tools.refocus && egui::Popup::is_any_open(ui.ctx()))
            || !ui.input(|i| i.focused)
        {
            self.release();
            return;
        }
        let refocus = std::mem::take(&mut self.tools.refocus);
        let visible = rect.intersect(ui.clip_rect());
        if rect_info.hovered() {
            self.pointer.paint(ui, rect, crop);
        }
        let press=ui.input(|i| i.events.iter().any(|e|matches!(e,egui::Event::PointerButton{pressed:true,pos,..} if visible.contains(*pos))));
        if refocus || press {
            rect_info.request_focus();
            self.focus = true;
        }
        if !refocus && !press && (rect_info.clicked_elsewhere() || !rect_info.has_focus()) {
            self.release();
        }
        let [ctrl, alt] = self.tools.latch;
        if self.focus {
            let m = ui.input(|i| i.modifiers);
            self.modifiers([m.ctrl || ctrl, m.shift, m.alt || alt]);
        }
        if !refocus && ui.ctx().current_pass_index() == 0 {
            let released = ui.input(|i| self.pointer.handle(&self.tx, i, visible, rect, crop));
            if released && (ctrl || alt) {
                self.tools.latch = [false; 2];
                self.modifiers([false; 3]);
            }
        }
        if !self.focus {
            return;
        }
        let paste = ui.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Paste(text) => Some(text.clone()),
                _ => None,
            })
        });
        // File-only Windows clipboards may not generate egui's Paste event.
        let down = crate::win_ffi::ctrl_v_down()
            || ui.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::V));
        let was_down = std::mem::replace(&mut self.tools.paste_down, down);
        let pasting = (paste.is_some() || down) && !was_down;
        if pasting && self.accepts_files() {
            self.desktop_paste(paste);
        }
        ui.input(|i| {
            let m = i.modifiers;
            let mut used = false;
            for e in &i.events {
                match e {
                    egui::Event::Key {
                        key: egui::Key::V, ..
                    } if (pasting || down || was_down) && self.accepts_files() => {}
                    egui::Event::Copy => self.copy_selection(),
                    egui::Event::Key {
                        key: egui::Key::C,
                        pressed: true,
                        repeat: false,
                        ..
                    } if m.ctrl && !m.alt && !m.shift && !i.events.contains(&egui::Event::Copy) => {
                        self.copy_selection();
                    }
                    egui::Event::Cut => {
                        self.tools.remote_clipboard = Some(crate::win_ffi::clipboard_sequence());
                        self.combo(120);
                    }
                    egui::Event::Text(s) if !ctrl && !alt && (!m.ctrl || m.alt) => {
                        let saved = self.mods;
                        self.modifiers([false; 3]);
                        for c in s.chars() {
                            let k = if c as u32 <= 255 {
                                c as u32
                            } else {
                                0x0100_0000 | c as u32
                            };
                            self.key(k, true);
                            self.key(k, false);
                        }
                        self.modifiers(saved);
                    }
                    egui::Event::Key {
                        key: egui::Key::F11,
                        ..
                    } => {}
                    egui::Event::Key { key, pressed, .. } => {
                        let released = !*pressed
                            && self.tools.latched_key.is_some()
                            && keysym(*key, true) == self.tools.latched_key;
                        if let Some(code) = keysym(*key, released || ctrl || alt || m.ctrl || m.alt)
                        {
                            self.key(code, *pressed);
                            if released {
                                self.tools.latched_key = None;
                            }
                            if *pressed && (ctrl || alt) {
                                self.tools.latched_key = Some(code);
                            }
                            used |= *pressed && (ctrl || alt);
                        }
                    }
                    _ => {}
                }
            }
            if used {
                self.tools.latch = [false; 2];
                self.modifiers([m.ctrl, m.shift, m.alt]);
            }
        });
    }
}
fn keysym(key: egui::Key, shortcut: bool) -> Option<u32> {
    use egui::Key as K;
    Some(match key {
        K::ArrowLeft => 0xff51,
        K::ArrowRight => 0xff53,
        K::ArrowUp => 0xff52,
        K::ArrowDown => 0xff54,
        K::Backspace => 0xff08,
        K::Tab => 0xff09,
        K::Enter => 0xff0d,
        K::Escape => 0xff1b,
        K::Delete => 0xffff,
        K::Insert => 0xff63,
        K::Home => 0xff50,
        K::End => 0xff57,
        K::PageUp => 0xff55,
        K::PageDown => 0xff56,
        k if (K::F1..=K::F12).contains(&k) => 0xffbe + (k as u32 - K::F1 as u32),
        k if shortcut && k.name().len() == 1 => {
            u32::from(k.name().as_bytes()[0].to_ascii_lowercase())
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read as _, Write as _};
    use vnc::PixelFormat;
    #[test]
    fn low_color_session_requests_exclusive_access_and_decodes_raw_pixels()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
        let mut p = Profile::quick(super::super::Kind::Vnc, &listener.local_addr()?.to_string())?;
        p.vnc.low_color = true;
        p.vnc.shared = false;
        p.vnc.copy_rect = false;
        p.vnc.readonly = true;
        let server = std::thread::spawn(move || -> std::io::Result<()> {
            let (mut socket, _) = listener.accept()?;
            socket.set_read_timeout(Some(Duration::from_secs(5)))?;
            socket.write_all(b"RFB 003.008\n")?;
            socket.read_exact(&mut [0; 12])?;
            socket.write_all(&[1, 1])?;
            socket.read_exact(&mut [0])?;
            socket.write_all(&[0; 4])?;
            let mut shared = [1];
            socket.read_exact(&mut shared)?;
            assert_eq!(shared, [0]);
            socket.write_all(&[0, 32, 0, 32])?;
            socket.write_all(&Vec::<u8>::from(PixelFormat::rgba()))?;
            socket.write_all(b"\x00\x00\x00\x03Lab")?;
            let mut setup = [0; 24];
            socket.read_exact(&mut setup)?;
            assert_eq!(&setup[4..6], &[8, 8]);
            let mut encodings = vec![0; usize::from(setup[23]) * 4];
            socket.read_exact(&mut encodings)?;
            assert_eq!(&encodings[0..4], &16_i32.to_be_bytes());
            assert_eq!(encodings.len(), 16);
            socket.read_exact(&mut [0; 10])?;
            socket.write_all(&[0, 0, 0, 1, 0, 0, 0, 0, 0, 1, 0, 1, 0, 0, 0, 0, 7])?;
            socket.write_all(b"\x03\0\0\0\0\0\0\x02ok")?;
            socket.read_exact(&mut [0; 10])
        });
        let v = Viewer::start(&p, &egui::Context::default())?;
        assert!(v.readonly && !v.accepts_files());
        assert!(matches!(
            v.rx.recv_timeout(Duration::from_secs(5))?,
            Message::Name(_)
        ));
        assert!(matches!(
            v.rx.recv_timeout(Duration::from_secs(5))?,
            Message::Update(VncEvent::Text(_))
        ));
        assert_eq!(v.frame.lock().map_err(err)?.pixels[0], egui::Color32::RED);
        server.join().map_err(|_| "fixture failed")??;
        Ok(())
    }
    #[test]
    fn vnc_refusal_is_distinct_from_network_failure()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        for reject in [true, false] {
            let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
            let mut p =
                Profile::quick(super::super::Kind::Vnc, &listener.local_addr()?.to_string())?;
            p.password = "fixture".into();
            let server = std::thread::spawn(move || -> std::io::Result<()> {
                let (mut socket, _) = listener.accept()?;
                socket.set_read_timeout(Some(Duration::from_secs(4)))?;
                if reject {
                    socket.write_all(b"RFB 003.008\n")?;
                    socket.read_exact(&mut [0; 12])?;
                    socket.write_all(&[1, 2])?;
                    socket.read_exact(&mut [0])?;
                    socket.write_all(&[1; 16])?;
                    socket.read_exact(&mut [0; 16])?;
                    socket.write_all(b"\0\0\0\x01\0\0\0\x06denied")?;
                }
                Ok(())
            });
            let v = Viewer::start(&p, &egui::Context::default())?;
            let outcome = v.rx.recv_timeout(Duration::from_secs(5))?;
            assert!(matches!(
                (reject, outcome),
                (true, Message::Rejected) | (false, Message::Failure(_))
            ));
            server.join().map_err(|_| "fixture failed")??;
        }
        Ok(())
    }
    #[test]
    fn pointer_writes_continue_while_full_hd_tile_is_pending()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
        let profile = Profile::quick(super::super::Kind::Vnc, &listener.local_addr()?.to_string())?;
        let (start, go) = mpsc::channel();
        let (sent, ready) = mpsc::channel();
        let server = std::thread::spawn(move || -> std::io::Result<()> {
            let (mut socket, _) = listener.accept()?;
            socket.set_read_timeout(Some(Duration::from_secs(6)))?;
            socket.set_write_timeout(Some(Duration::from_secs(6)))?;
            socket.write_all(b"RFB 003.008\n")?;
            socket.read_exact(&mut [0; 12])?;
            socket.write_all(&[1, 1])?;
            socket.read_exact(&mut [0])?;
            socket.write_all(&[0; 4])?;
            socket.read_exact(&mut [0])?;
            socket.write_all(&[7, 128, 4, 56])?;
            socket.write_all(&Vec::<u8>::from(PixelFormat::rgba()))?;
            socket.write_all(b"\x00\x00\x00\x03Lab")?;
            let mut setup = [0; 24];
            socket.read_exact(&mut setup)?;
            socket.read_exact(&mut vec![0; usize::from(setup[23]) * 4 + 10])?;
            socket.write_all(b"\x03\0\0\0\0\0\0\x02ok")?;
            go.recv_timeout(Duration::from_secs(6))
                .map_err(std::io::Error::other)?;
            socket.write_all(&[0, 0, 0, 1, 0, 0, 0, 0, 7, 128, 4, 56, 0, 0, 0, 0])?;
            socket.write_all(&vec![0x3f; 1920 * 1080 * 4])?;
            sent.send(()).map_err(std::io::Error::other)?;
            for mask in [1, 0] {
                loop {
                    let mut tag = [0];
                    socket.read_exact(&mut tag)?;
                    if tag[0] == 3 {
                        socket.read_exact(&mut [0; 9])?;
                        continue;
                    }
                    assert_eq!(tag, [5]);
                    let mut message = [0; 5];
                    socket.read_exact(&mut message)?;
                    assert_eq!(message, [mask, 0, 50, 0, 60]);
                    break;
                }
            }
            Ok(())
        });
        let v = Viewer::start(&profile, &egui::Context::default())?;
        assert!(matches!(
            v.rx.recv_timeout(Duration::from_secs(6))?,
            Message::Name(_)
        ));
        assert!(matches!(
            v.rx.recv_timeout(Duration::from_secs(6))?,
            Message::Update(VncEvent::Text(_))
        ));
        // Hold the frame as a slow renderer would. No pointer write should need this lock.
        let busy = v.frame.lock().map_err(err)?;
        start.send(())?;
        ready.recv_timeout(Duration::from_secs(6))?;
        let started = Instant::now();
        for mask in [1, 0] {
            v.input(X11Event::PointerEvent((50, 60, mask).into()));
        }
        let result = server.join().map_err(|_| "fixture failed")?;
        drop(busy);
        result?;
        eprintln!(
            "Full HD pending, loopback press + release in {:?}",
            started.elapsed()
        );
        Ok(())
    }
    #[test]
    fn native_desktop_vnc_loopback() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
        let p = Profile::quick(super::super::Kind::Vnc, &listener.local_addr()?.to_string())?;
        let server = std::thread::spawn(move || -> std::io::Result<()> {
            let (mut socket, _) = listener.accept()?;
            socket.set_read_timeout(Some(Duration::from_secs(6)))?;
            socket.write_all(b"RFB 003.008\n")?;
            let mut version = [0; 12];
            socket.read_exact(&mut version)?;
            socket.write_all(&[1, 1])?;
            let mut choice = [0];
            socket.read_exact(&mut choice)?;
            socket.write_all(&[0; 4])?;
            socket.read_exact(&mut choice)?;
            socket.write_all(&[0, 32, 0, 32])?;
            socket.write_all(&Vec::<u8>::from(PixelFormat::rgba()))?;
            socket.write_all(b"\x00\x00\x00\x06Lab-PC")?;
            let mut setup = [0; 24];
            socket.read_exact(&mut setup)?;
            let count = usize::from(u16::from_be_bytes([setup[22], setup[23]]));
            let mut encodings = vec![0; count * 4];
            socket.read_exact(&mut encodings)?;
            assert!(encodings.chunks_exact(4).any(|v| v == [0, 0, 0, 7]));
            assert!(
                encodings
                    .chunks_exact(4)
                    .any(|v| v == (-26_i32).to_be_bytes())
            );
            assert!(
                encodings
                    .chunks_exact(4)
                    .any(|v| v == (-239_i32).to_be_bytes())
            );
            assert!(
                encodings
                    .chunks_exact(4)
                    .any(|v| v == (-308_i32).to_be_bytes())
            );
            socket.read_exact(&mut [0; 10])?;
            // A real ExtendedDesktopSize message with three side-by-side screens.
            socket.write_all(&[
                0, 0, 0, 1, 0, 0, 0, 0, 0, 32, 0, 32, 255, 255, 254, 204, 3, 0, 0, 0,
            ])?;
            for (id, x, width) in [(1, 0, 10), (2, 10, 10), (3, 20, 12)] {
                socket.write_all(&[0, 0, 0, id, 0, x, 0, 0, 0, width, 0, 32, 0, 0, 0, 0])?;
            }
            socket.write_all(&[
                0, 0, 0, 1, 0, 0, 0, 0, 0, 1, 0, 1, 0, 0, 0, 0, 15, 22, 34, 255,
            ])?;
            // Tight solid fill followed by a CopyRect from the first tile.
            socket.write_all(&[
                0, 0, 0, 2, 0, 1, 0, 0, 0, 10, 0, 2, 0, 0, 0, 7, 0x80, 80, 80, 80, 0, 12, 0, 0, 0,
                1, 0, 1, 0, 0, 0, 1, 0, 0, 0, 0,
            ])?;
            // Deliver a Tight JPEG tile before the clipboard marker.
            let mut jpeg = Vec::new();
            image::codecs::jpeg::JpegEncoder::new(&mut jpeg)
                .encode(&[64, 64, 64], 1, 1, image::ExtendedColorType::Rgb8)
                .map_err(std::io::Error::other)?;
            assert!((128..16384).contains(&jpeg.len()));
            socket.write_all(&[
                0,
                0,
                0,
                1,
                0,
                15,
                0,
                0,
                0,
                1,
                0,
                1,
                0,
                0,
                0,
                7,
                0x90,
                (jpeg.len() as u8) | 0x80,
                (jpeg.len() >> 7) as u8,
            ])?;
            socket.write_all(&jpeg)?;
            socket.write_all(b"\x03\0\0\0\0\0\0\x04read")?;
            let mut transitions = 0;
            loop {
                let mut code = [0];
                socket.read_exact(&mut code)?;
                match code[0] {
                    3 => socket.read_exact(&mut [0; 9])?,
                    5 => {
                        let mut event = [0; 5];
                        socket.read_exact(&mut event)?;
                        let mask = u8::from(transitions % 2 == 0);
                        assert_eq!(event, [mask, 0, 23, 0, 12]);
                        transitions += 1;
                    }
                    6 => {
                        assert_eq!(transitions, 200);
                        let mut copied = [0; 12];
                        socket.read_exact(&mut copied)?;
                        assert_eq!(&copied[7..], b"write");
                        return Ok(());
                    }
                    _ => return Err(std::io::Error::other("unexpected client packet")),
                }
            }
        });
        let mut v = Viewer::start(&p, &egui::Context::default())?;
        let mut name = false;
        loop {
            match v.rx.recv_timeout(Duration::from_secs(7))? {
                Message::Name(n) => name = n == "Lab-PC",
                Message::Update(VncEvent::Text(t)) => {
                    assert_eq!(t, "read");
                    break;
                }
                Message::Rejected => return Err("unexpected password prompt".into()),
                Message::Failure(e) => return Err(e.into()),
                Message::Update(_) | Message::Ready(_) => {}
            }
        }
        assert!(name);
        assert_eq!(
            v.frame.lock().map_err(err)?.pixels.first(),
            Some(&egui::Color32::from_rgb(15, 22, 34))
        );
        {
            let frame = v.frame.lock().map_err(err)?;
            let layout = frame.screens.as_ref().ok_or("missing VNC layout")?;
            assert_eq!(layout.len(), 3);
            assert_eq!((layout[2].x, layout[2].width), (20, 12));
            assert_eq!(frame.pixels[1], egui::Color32::from_gray(80));
            assert_eq!(frame.pixels[12], frame.pixels[0]);
            assert!(frame.pixels[15].r().abs_diff(64) <= 2);
            drop(frame);
        }
        let started = Instant::now();
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(32., 32.));
        let mut input = egui::InputState::default();
        for _ in 0..100 {
            for pressed in [true, false] {
                input.events.push(egui::Event::PointerButton {
                    pos: egui::pos2(23., 12.),
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                });
            }
        }
        v.pointer.handle(&v.tx, &input, rect, rect, rect);
        v.input(X11Event::CopyText("write".into()));
        server.join().map_err(|_| "fixture failed")??;
        eprintln!(
            "100 loopback clicks and clipboard message in {:?}",
            started.elapsed()
        );
        Ok(())
    }
}
