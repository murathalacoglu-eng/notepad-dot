//! The network inventory lives outside document sessions, preferences and DB profiles.
mod actions;
mod appearance;
mod discovery;
mod idle;
mod insight;
mod kit;
pub(crate) use appearance::wifi;
mod local;
mod model;
mod panel;
mod ports;
mod report;
mod scope;
mod store;
#[cfg(test)]
mod tests;

use crate::{
    RustdownApp,
    tab::{Tab, TabId},
};
use actions::Action;
use egui::{Context, Key, Ui};
use model::{Device, Inventory, Organization, Result};
use std::{
    collections::HashSet,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
};

pub(crate) fn title() -> &'static str {
    tr!("NETWORK", "AĞ")
}

fn epoch() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

#[derive(Default)]
enum Page {
    #[default]
    List,
    Kit(Box<kit::Kit>),
    Activity(Vec<insight::Event>),
    Idle(idle::Settings),
    Ports(Box<ports::Local>),
    Organization(Box<Organization>),
    Edit(Box<Device>),
    Details(usize, Vec<(String, String)>, usize),
    Import(Box<report::Preview>, bool, bool),
    Confirm(Action, HashSet<i64>),
    Annotate(String, String, Option<model::Kind>),
}

enum Update {
    Postponed,
    Loaded(Inventory, String),
    Scanned(Inventory, String, Option<scope::Interval>),
    PortsSaved(Inventory, i64, Vec<(String, String)>, String),
    Popup(usize, Vec<(String, String)>),
    Show(Page),
    Adapters(Vec<(String, String)>),
}

struct Job {
    background: bool,
    result: mpsc::Receiver<Result<Update>>,
    progress: mpsc::Receiver<String>,
    stop: Arc<AtomicBool>,
}

impl Drop for Job {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[derive(Default)]
struct Sort {
    column: usize,
    reverse: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Connection {
    Desktop(crate::remote::work::Kind),
    Ssh,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum PortScanMode {
    #[default]
    IncludePorts,
    HostsOnly,
}

#[derive(Default)]
pub(crate) struct Center {
    tab: Option<TabId>,
    ready: bool,
    inventory: Inventory,
    page: Page,
    popup: Option<(usize, Vec<(String, String)>)>,
    task: Option<Job>,
    selected: HashSet<i64>,
    query: String,
    interval_text: String,
    interval: Option<scope::Interval>,
    filter: usize,
    sort: Sort,
    visible: Vec<usize>,
    expanded: HashSet<String>,
    groups: std::collections::HashMap<usize, usize>,
    group_status: std::collections::HashMap<String, model::State>,
    children: HashSet<usize>,
    counts: [usize; 16],
    next_idle: Option<std::time::Instant>,
    next_expiry: Option<i64>,
    port_scan: PortScanMode,
    notice: String,
    failed: bool,
    focus: bool,
    adapters: Vec<(String, String)>,
    connections: std::collections::VecDeque<(Connection, String)>,
}

impl Center {
    pub(crate) fn active(&self, id: TabId) -> bool {
        self.tab == Some(id)
    }

    pub(crate) fn footer(&self, ui: &mut Ui, id: TabId) -> bool {
        appearance::footer(ui, self.active(id))
    }

    fn start(
        &mut self,
        ctx: &Context,
        work: impl FnOnce(&mut rusqlite::Connection, &AtomicBool, &dyn Fn(String)) -> Result<Update>
        + Send
        + 'static,
    ) {
        if self.task.is_some() {
            return;
        }
        self.failed = false;
        self.notice = tr!("Working…", "İşleniyor…").into();
        let (tx, result) = mpsc::channel();
        let (send, progress) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let cancel = stop.clone();
        let context = ctx.clone();
        let spawned = std::thread::Builder::new()
            .name("network-inventory".into())
            .spawn(move || {
                let run = || {
                    let dir = crate::app_identity::local_data_dir().ok_or_else(|| {
                        tr!(
                            "Missing application directory",
                            "Uygulama dizini bulunamadı"
                        )
                        .to_owned()
                    })?;
                    let mut db = store::connect(&dir.join("network.sqlite3"))?;
                    store::check_cancel(&cancel)?;
                    work(&mut db, &cancel, &|s| {
                        let _ = send.send(s);
                        context.request_repaint();
                    })
                };
                let _ = tx.send(run());
                context.request_repaint();
            });
        if let Err(e) = spawned {
            self.notice = e.to_string();
            self.failed = true;
        } else {
            self.task = Some(Job {
                background: false,
                result,
                progress,
                stop,
            });
        }
    }

    fn reload(&mut self, ctx: &Context, id: i64) {
        self.start(ctx, move |db, _, _| {
            Ok(Update::Loaded(store::select(db, id)?, String::new()))
        });
    }

    fn loaded(&mut self, inv: Inventory, note: String) {
        let same_org =
            inv.org.id == self.inventory.org.id && inv.org.blocks == self.inventory.org.blocks;
        let popup_state = if same_org {
            self.popup
                .take()
                .and_then(|(idx, events)| self.inventory.devices.get(idx).map(|d| (d.id, events)))
        } else {
            self.popup = None;
            None
        };
        if !same_org {
            self.expanded.clear();
            self.interval_text.clone_from(&inv.org.last_range);
            self.next_idle = None;
            self.interval = None;
            self.query.clear();
            self.filter = 0;
            self.selected.clear();
        }
        self.inventory = inv;
        if let Some((id, events)) = popup_state
            && let Some(idx) = self.inventory.devices.iter().position(|d| d.id == id)
        {
            self.popup = Some((idx, events));
        }
        self.next_expiry = self
            .inventory
            .devices
            .iter()
            .filter(|d| !d.stale)
            .map(|d| d.expires)
            .min();
        self.notice = note;
        self.page = Page::List;
        self.ready = true;
        self.recount();
        self.refresh();
    }

    fn expire_observations(&mut self, ctx: &Context, now: i64) {
        let Some(next) = self.next_expiry else {
            return;
        };
        if next <= now {
            self.next_expiry = None;
            for d in &mut self.inventory.devices {
                if !d.stale && d.expires <= now {
                    d.stale = true;
                }
                if !d.stale {
                    self.next_expiry =
                        Some(self.next_expiry.map_or(d.expires, |t| t.min(d.expires)));
                }
            }
            self.recount();
            self.refresh();
        }
        if let Some(t) = self.next_expiry {
            ctx.request_repaint_after(std::time::Duration::from_secs(t.saturating_sub(now) as u64));
        }
    }

    fn poll(&mut self, ctx: &Context) {
        let Some(task) = &self.task else {
            return;
        };
        if let Some(msg) = task.progress.try_iter().last() {
            self.notice = msg;
        }
        let result = match task.result.try_recv() {
            Ok(v) => v,
            Err(mpsc::TryRecvError::Disconnected) => {
                Err(tr!("Task interrupted", "İşlem kesildi").into())
            }
            Err(mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(250));
                return;
            }
        };
        let task_cancelled = task.stop.load(Ordering::Relaxed);
        let background = task.background;
        self.task = None;
        self.notice.clear();
        match result {
            Ok(Update::Postponed) => {
                self.next_idle =
                    Some(std::time::Instant::now() + std::time::Duration::from_secs(60));
            }
            Ok(Update::Scanned(inv, note, range)) => {
                self.interval = range;
                self.loaded(inv, note);
            }
            Ok(Update::Loaded(inv, note)) => self.loaded(inv, note),
            Ok(Update::PortsSaved(inv, id, history, note)) => {
                let reopen_popup = self.popup.is_some();
                self.loaded(inv, note);
                if let Some(i) = self.inventory.devices.iter().position(|d| d.id == id) {
                    if reopen_popup {
                        self.popup = Some((i, history));
                    } else {
                        self.page = Page::Details(i, history, 2);
                    }
                }
            }
            Ok(Update::Popup(index, history)) => {
                if index < self.inventory.devices.len() {
                    self.popup = Some((index, history));
                }
            }
            Ok(Update::Show(page)) => {
                self.popup = None;
                self.page = page;
            }
            Ok(Update::Adapters(choices)) => self.adapters = choices,
            Err(_) if background && task_cancelled => {
                self.next_idle =
                    Some(std::time::Instant::now() + std::time::Duration::from_secs(60));
            }
            Err(e) => {
                self.notice = e;
                self.failed = true;
            }
        }
    }
}

impl RustdownApp {
    pub(crate) fn open_network(&mut self) {
        if let Some(i) = self.network.tab.and_then(|id| self.tab_index(id)) {
            self.activate_tab(i);
        } else {
            let tab = Tab {
                connection: Some(title().into()),
                ..Tab::default()
            };
            self.network.tab = Some(tab.id);
            self.tabs.push(tab);
            self.activate_tab(self.tabs.len() - 1);
        }
        self.focus_editor = false;
        self.network.focus = true;
    }

    pub(crate) fn network_input(&mut self, ctx: &Context) -> bool {
        if !self.network.active(self.tab().id) || self.dialog_open() {
            return false;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, Key::F)) {
            self.network.focus = true;
            return true;
        }
        ctx.wants_keyboard_input()
            && !ctx.input(|i| {
                i.modifiers.ctrl
                    && [Key::W, Key::N, Key::O, Key::Tab, Key::T]
                        .iter()
                        .any(|key| i.key_pressed(*key))
            })
    }

    pub(crate) fn network_frame(&mut self, ctx: &Context) {
        if let Some(id) = self.network.tab
            && self.tab_index(id).is_none()
        {
            self.network = Center::default();
        }
        self.network.cancel_active_refresh();
        self.network.poll(ctx);
        if !self.dialog_open() {
            self.network.tick_idle(ctx);
        }
        if !self.dialog_open()
            && let Some((kind, host)) = self.network.connections.pop_front()
        {
            let result = match kind {
                Connection::Desktop(kind) => self.remote.work.connect(kind, &host),
                Connection::Ssh => self
                    .remote
                    .new_network_ssh(&host, &self.network.inventory.org.name),
            };
            if let Err(msg) = result {
                self.network.failed = true;
                self.network.notice = msg;
                self.network.connections.clear();
            }
            ctx.request_repaint();
        }
        if !self.network.active(self.tab().id) {
            return;
        }
        if self.network.next_expiry.is_some() {
            self.network.expire_observations(ctx, epoch());
        }
        if !self.network.ready && !self.network.failed && self.network.task.is_none() {
            self.network.reload(ctx, 0);
        }
        let modal = self.dialog_open();
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(crate::ui_style::fluent::CANVAS)
                    .inner_margin(12),
            )
            .show(ctx, |ui| {
                ui.style_mut().visuals = crate::ui_style::notepad_light_visuals();
                if modal {
                    ui.disable();
                }
                self.network.draw(ui);
            });
    }
}
