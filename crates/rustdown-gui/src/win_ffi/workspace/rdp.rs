//! No `ActiveX` call (including Disconnect or Release) may run on the editor's thread.
use super::{Profile, RdpControl};
use std::{
    sync::mpsc,
    time::{Duration, Instant},
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_MENU, VK_RETURN};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, MSG, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, PM_REMOVE,
    PeekMessageW, QS_ALLINPUT, TranslateMessage, WM_KEYDOWN, WM_KEYUP, WM_QUIT, WM_SYSKEYDOWN,
    WM_SYSKEYUP,
};

#[derive(Clone, Copy, PartialEq)]
struct Placement {
    generation: u64,
    parent: isize,
    area: Option<egui::Rect>,
    scale: f32,
    canvas: Option<egui::Rect>,
    expanded: bool,
    toolbar: Option<egui::Rect>,
}
type Status = Result<bool, String>;
enum Event {
    Parent(u64),
    Ready(bool),
    Fullscreen,
    ExitFullscreen,
}
type Update = Result<Event, String>;

pub(crate) struct Rdp {
    parent: isize,
    generation: u64,
    acknowledged: u64,
    positions: mpsc::Sender<Placement>,
    events: mpsc::Receiver<Update>,
    shown: Option<Placement>,
    pub(crate) canvas: Option<egui::Rect>,
    pub(crate) toolbar: Option<egui::Rect>,
    last_change: Instant,
    ready: bool,
    fullscreen: Option<bool>,
    pub(crate) expanded: bool,
}
impl Rdp {
    pub(crate) fn new(
        parent: isize,
        profile: &Profile,
        width: i32,
        height: i32,
    ) -> Result<Self, String> {
        if parent == 0 {
            return Err("RDP · HWND".into());
        }
        let (positions, rx) = mpsc::channel();
        let (tx, events) = mpsc::channel();
        let mut profile = profile.clone();
        std::thread::Builder::new()
            .name("rdp-sta".into())
            .spawn(move || {
                let result = run(parent, &mut profile, width, height, &rx, &tx);
                if let Err(error) = result {
                    let _ = tx.send(Err(error));
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Self {
            parent,
            generation: 0,
            acknowledged: 0,
            positions,
            events,
            shown: None,
            canvas: None,
            toolbar: None,
            last_change: Instant::now(),
            ready: false,
            fullscreen: None,
            expanded: false,
        })
    }
    pub(crate) const fn take_fullscreen(&mut self) -> Option<bool> {
        self.fullscreen.take()
    }
    pub(crate) fn poll(&mut self) -> Status {
        loop {
            match self.events.try_recv() {
                Ok(Ok(Event::Parent(generation))) => self.acknowledged = generation,
                Ok(Ok(Event::Fullscreen)) => self.fullscreen = Some(true),
                Ok(Ok(Event::ExitFullscreen)) => self.fullscreen = Some(false),
                Ok(Ok(Event::Ready(value))) => {
                    self.ready = value;
                    self.last_change = Instant::now();
                }
                Ok(Err(message)) => return Err(message),
                Err(mpsc::TryRecvError::Disconnected) => {
                    return Err(tr!("Disconnected", "Bağlantı kesildi").into());
                }
                Err(mpsc::TryRecvError::Empty) => break,
            }
        }
        if !self.ready && self.last_change.elapsed() > Duration::from_secs(35) {
            return Err(tr!(
                "Connection timed out. Check the network and server.",
                "Bağlantı zaman aşımına uğradı. Ağı ve sunucuyu kontrol edin."
            )
            .into());
        }
        Ok(self.ready)
    }
    pub(crate) fn switch_parent(&mut self, parent: isize) -> bool {
        if self.parent != parent {
            self.parent = parent;
            self.generation += 1;
            self.place(None, 1.);
            return false;
        }
        self.acknowledged == self.generation
    }
    pub(crate) fn place(&mut self, area: Option<egui::Rect>, scale: f32) {
        let update = Placement {
            generation: self.generation,
            parent: self.parent,
            area,
            scale,
            canvas: area.and(self.canvas),
            expanded: self.expanded,
            toolbar: area.and(self.toolbar).filter(|_| self.expanded),
        };
        if self.shown != Some(update) {
            self.shown = Some(update);
            let _ = self.positions.send(update);
        }
    }
}

// The UI only sends bounds. Dropping the sender cancels the session without
// waiting for the worker, even if Windows is currently prompting for credentials.
fn run(
    parent: isize,
    profile: &mut Profile,
    width: i32,
    height: i32,
    rx: &mpsc::Receiver<Placement>,
    tx: &mpsc::Sender<Update>,
) -> Result<(), String> {
    use zeroize::Zeroize as _;
    let Ok(initial) = rx.recv() else {
        return Ok(());
    };
    let client = RdpControl::new(parent, profile, width, height);
    profile.password.zeroize();
    let mut client = client.map_err(|e| e.to_string())?;
    let mut position = initial;
    let mut attached = parent;
    let mut acknowledged = 0;
    let mut connected = None;
    let mut check = Instant::now();
    let mut started = None;
    loop {
        loop {
            match rx.try_recv() {
                Ok(next) => position = next,
                Err(mpsc::TryRecvError::Disconnected) => return Ok(()),
                Err(mpsc::TryRecvError::Empty) => break,
            }
        }
        if position.parent != attached {
            client.place(None, 1., None, None);
            client
                .reparent(position.parent)
                .map_err(|e| e.to_string())?;
            attached = position.parent;
        }
        if acknowledged != position.generation {
            acknowledged = position.generation;
            if tx.send(Ok(Event::Parent(acknowledged))).is_err() {
                return Ok(());
            }
        }
        client.place(
            position.area,
            position.scale,
            position.canvas,
            position.toolbar,
        );
        if started.is_none() && position.area.is_some() {
            started = Some(Instant::now());
            client.connect().map_err(|e| e.to_string())?;
        }
        if let Some(since) = started
            && Instant::now() >= check
        {
            check = Instant::now() + Duration::from_millis(175);
            let state = client.state();
            if !matches!(state, 1 | 2)
                && (connected == Some(true) || since.elapsed() > Duration::from_secs(1))
            {
                let _ = tx.send(Err(format!(
                    "RDP · {} ({})",
                    tr!("Disconnected", "Bağlantı kesildi"),
                    client.reason()
                )));
                return Ok(());
            }
            let ready = state == 1;
            if connected != Some(ready) {
                connected = Some(ready);
                if tx.send(Ok(Event::Ready(ready))).is_err() {
                    return Ok(());
                }
            }
        }
        if !pump(Some((tx, position.expanded))) {
            return Ok(());
        }
    }
}

#[allow(unsafe_code)]
fn pump(tx: Option<(&mpsc::Sender<Update>, bool)>) -> bool {
    // SAFETY: dispatch only this STA's own messages with a live stack MSG.
    // Bound the batch so continuous desktop updates cannot starve cancellation.
    unsafe {
        let mut msg = MSG::default();
        for _ in 0..96 {
            if !PeekMessageW(&raw mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                break;
            }
            if msg.message == WM_QUIT {
                return false;
            }
            // In a split view, the focused STA identifies the pane to expand.
            if let Some((tx, expanded)) = tx
                && matches!(
                    msg.message,
                    WM_KEYDOWN | WM_KEYUP | WM_SYSKEYDOWN | WM_SYSKEYUP
                )
                && (msg.wParam.0 == 122
                    || expanded && msg.wParam.0 == 27
                    || msg.wParam.0 == usize::from(VK_RETURN.0)
                        && GetKeyState(i32::from(VK_CONTROL.0)) < 0
                        && GetKeyState(i32::from(VK_MENU.0)) < 0)
            {
                if matches!(msg.message, WM_KEYDOWN | WM_SYSKEYDOWN)
                    && msg.lParam.0 & (1 << 30) == 0
                {
                    let _ = tx.send(Ok(if msg.wParam.0 == 27 {
                        Event::ExitFullscreen
                    } else {
                        Event::Fullscreen
                    }));
                }
                continue;
            }
            let _ = TranslateMessage(&raw const msg);
            DispatchMessageW(&raw const msg);
        }
        let _ = MsgWaitForMultipleObjectsEx(None, 25, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires installed Windows RDP ActiveX"]
    fn native_desktop_rdp_stalled_loopback_cancel() -> Result<(), Box<dyn std::error::Error>> {
        let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
        listener.set_nonblocking(true)?;
        let host = super::super::tests::parent()?;
        let mut profile = Profile::default();
        profile.host = "127.0.0.1".into();
        profile.port = listener.local_addr()?.port();
        profile.user = "notepad-test".into();
        profile.password = "fixture".into();
        let mut session = Rdp::new(host.0.0 as isize, &profile, 1024, 768)?;
        let area = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1024., 768.));
        session.place(Some(area), 1.);
        let until = Instant::now() + Duration::from_secs(10);
        let (stream, _) = loop {
            if let Ok(connection) = listener.accept() {
                break connection;
            }
            session.poll()?;
            if Instant::now() >= until {
                return Err("RDP worker did not reach the loopback listener".into());
            }
            pump(None);
        };
        // The listener deliberately never answers. UI work must continue.
        let second = super::super::tests::parent()?;
        for target in [second.0.0 as isize, host.0.0 as isize] {
            while !session.switch_parent(target) {
                if Instant::now() >= until {
                    return Err("No acknowledgement from RDP on window change".into());
                }
                session.poll()?;
                pump(None);
            }
            session.place(Some(area), 1.);
        }
        for _ in 0..8 {
            let start = Instant::now();
            assert!(!session.poll()?);
            session.place(None, 1.);
            session.place(Some(area), 1.);
            assert!(start.elapsed() < Duration::from_millis(200));
            pump(None);
        }
        drop(session.positions);
        drop(stream);
        while Instant::now() < until {
            if matches!(
                session.events.try_recv(),
                Err(mpsc::TryRecvError::Disconnected)
            ) {
                return Ok(());
            }
            pump(None);
        }
        Err("RDP control did not exit".into())
    }
}
