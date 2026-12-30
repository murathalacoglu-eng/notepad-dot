//! Native request tabs. The vault owns the saved library, never live requests or responses.
mod grid;
mod http;
mod measure;
mod model;
mod panel;
mod report;
#[cfg(test)]
mod tests;
mod view;
use crate::{RustdownApp, explorer::SidebarPage, tab::Tab};
use egui::{Context, Id, Key, Modifiers};
use measure::{Sample, Summary};
pub(in crate::remote) use model::Library;
use model::{Reply, Request, Result};
use std::{
    collections::{HashMap, HashSet},
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
use tokio::sync::oneshot;

pub(crate) fn from_text(ctx: &Context, s: String, measure: bool) {
    ctx.data_mut(|d| d.insert_temp(Id::new("api-open"), (s, measure)));
    ctx.request_repaint();
}
#[derive(Default)]
pub(crate) struct Manager {
    tabs: HashMap<u64, Page>,
    pub(super) open: Option<String>,
    pub(super) group: String,
    new: Option<Request>,
    search: String,
    selection: HashSet<String>,
    anchor: String,
    edit: Option<(String, String, bool)>,
    was_open: bool,
    preview_requested: bool,
    measure: Option<String>,
    preview: Option<u64>,
    close: Option<u64>,
    message: String,
}
impl Manager {
    pub(crate) fn closed(&mut self, id: u64) {
        self.tabs.remove(&id);
    }
    pub(crate) fn confirm(&mut self, id: Option<u64>) -> bool {
        if let Some((&k, _)) = self
            .tabs
            .iter()
            .find(|(k, p)| id.is_none_or(|x| x == **k) && p.dirty())
        {
            self.close = Some(k);
            false
        } else {
            true
        }
    }
}
enum Answer {
    Api(Reply),
    Report(Summary),
}
struct Running {
    stop: oneshot::Sender<()>,
    end: mpsc::Receiver<Result<Answer>>,
    rows: mpsc::Receiver<Sample>,
    started: Instant,
}
struct Slot(bool);
static REQUESTS: AtomicUsize = AtomicUsize::new(0);
static MEASURE: AtomicUsize = AtomicUsize::new(0);
fn slots(site: bool) -> &'static AtomicUsize {
    if site { &MEASURE } else { &REQUESTS }
}
impl Drop for Slot {
    fn drop(&mut self) {
        slots(self.0).fetch_sub(1, Ordering::AcqRel);
    }
}
impl Running {
    fn start(ctx: &Context, p: &Page) -> Result<Self> {
        let site = p.site;
        let mode = p.demo;
        let req = p.req.clone();
        let files = p.files.clone();
        let addr = if site && mode != 0 {
            String::new()
        } else {
            let v = req.expand(&req.url)?;
            model::parse_url(&v)?;
            v
        };
        slots(site)
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |v| {
                (v < if site { 1 } else { 6 }).then_some(v + 1)
            })
            .map_err(|_| tr!("Another job is running", "Başka bir işlem çalışıyor"))?;
        let slot = Slot(site);
        let wake = ctx.clone();
        let (stop, cancel) = oneshot::channel();
        let (tx, end) = mpsc::channel();
        let (progress, rows) = mpsc::channel();
        std::thread::Builder::new()
            .name("api-worker".into())
            .spawn(move || {
                let _slot = slot;
                let result = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|_| "HTTP".to_string())
                    .and_then(|rt| {
                        rt.block_on(async move {
                            let task = async move {
                                if site {
                                    measure::run(req.plan, addr, mode, progress)
                                        .await
                                        .map(Answer::Report)
                                } else {
                                    http::send(req, files).await.map(Answer::Api)
                                }
                            };
                            tokio::select! {
                                biased;
                                _=cancel=>Err(tr!("Cancelled","İptal edildi").into()),
                                out=task=>out,
                            }
                        })
                    });
                let _ = tx.send(result);
                wake.request_repaint();
            })
            .map_err(|_| "HTTP")?;
        Ok(Self {
            stop,
            end,
            rows,
            started: Instant::now(),
        })
    }
}
#[derive(Default)]
#[allow(clippy::struct_excessive_bools)]
struct Page {
    req: Request,
    base: Request,
    files: http::Files,
    site: bool,
    demo: usize,
    edit: usize,
    show: usize,
    ratio: f32,
    find: String,
    search: bool,
    focus_find: bool,
    import: String,
    running: Option<Running>,
    reply: Option<Reply>,
    previous: Option<Reply>,
    rows: Vec<Sample>,
    summary: Option<Summary>,
    last_summary: Option<Summary>,
    report_tab: usize,
    only_errors: bool,
    sort: usize,
    desc: bool,
    message: String,
    send: bool,
    save: bool,
    confirm: bool,
    doc: Option<String>,
    remember: bool,
    save_report: bool,
}
impl Page {
    fn new(req: Request) -> Self {
        Self {
            base: req.clone(),
            remember: req.remember,
            req,
            ratio: 0.39,
            ..Self::default()
        }
    }
    fn dirty(&self) -> bool {
        self.req != self.base || self.req.remember != self.remember
    }
    fn title(&self) -> String {
        format!(
            "{} · {}{}",
            if self.site {
                tr!("Site test", "Site Ölçüm")
            } else {
                &self.req.method
            },
            self.req.label(),
            if self.dirty() { " *" } else { "" }
        )
    }
    fn start(&mut self, ctx: &Context) {
        self.send = false;
        if self.running.is_some() {
            return;
        }
        if !self.site
            && self.req.env == 2
            && !matches!(self.req.method.as_str(), "GET" | "HEAD" | "OPTIONS")
            && !self.confirm
        {
            self.confirm = true;
            return;
        }
        self.confirm = false;
        match Running::start(ctx, self) {
            Ok(job) => {
                self.message.clear();
                if !self.site {
                    self.search = false;
                    self.focus_find = false;
                }
                if self.site {
                    self.rows.clear();
                    if self.summary.is_some() {
                        self.last_summary = self.summary.take();
                    }
                }
                self.running = Some(job);
                if !self.site {
                    self.files.download = None;
                }
            }
            Err(e) => self.message = e,
        }
    }
    fn cancel(&mut self) {
        if let Some(job) = self.running.take() {
            let _ = job.stop.send(());
            self.rows.extend(job.rows.try_iter());
            if self.site && !self.rows.is_empty() {
                let addr = if self.demo == 0 {
                    self.req.expand(&self.req.url).unwrap_or_default()
                } else {
                    String::new()
                };
                self.summary = Some(Summary {
                    target: if self.demo == 0 {
                        model::masked(&addr)
                    } else {
                        format!("Demo {}", self.demo)
                    },
                    profile: measure::profile(&self.req.plan, &addr, self.demo),
                    stamp: std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_secs(),
                    reason: tr!("Cancelled", "İptal edildi").into(),
                    steps: vec![],
                });
            }
            self.message = tr!("Stopped · partial results", "Durduruldu · kısmi sonuçlar").into();
        }
    }
    fn poll(&mut self, ctx: &Context) -> Option<String> {
        let job = self.running.as_ref()?;
        ctx.request_repaint_after(Duration::from_millis(90));
        self.rows.extend(job.rows.try_iter());
        let result = match job.end.try_recv() {
            Ok(v) => v,
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(_) => Err(tr!("Worker stopped", "İşlem durdu").into()),
        };
        self.rows.extend(job.rows.try_iter());
        self.running = None;
        match result {
            Ok(Answer::Api(reply)) => {
                let history = format!(
                    "{}   {}   {} · {} ms",
                    self.req.method,
                    model::masked(&self.req.expand(&self.req.url).unwrap_or_default()),
                    reply.code,
                    reply.ms
                );
                self.previous = self.reply.replace(reply);
                self.show = 0;
                return Some(history);
            }
            Ok(Answer::Report(summary)) => self.summary = Some(summary),
            Err(e) => self.message = e,
        }
        None
    }
}
impl RustdownApp {
    pub(crate) fn api_keys(&mut self, ctx: &Context) -> bool {
        if self.dialog_open()
            || egui::Popup::is_any_open(ctx)
            || ctx.memory(|m| m.top_modal_layer().is_some())
        {
            return false;
        }
        let id = self.tab().id;
        let Some(p) = self.remote.api.tabs.get_mut(&id) else {
            return false;
        };
        let key = |key| {
            ctx.input_mut(|input| {
                let fresh = input.events.iter().any(|v| {
                    matches!(v,egui::Event::Key {
                    key:k,repeat:false,pressed:true,modifiers,..
                } if *k==key && modifiers.matches_exact(Modifiers::CTRL))
                });
                fresh && input.consume_key(Modifiers::CTRL, key)
            })
        };
        if key(Key::Enter) {
            p.send = !p.site && !p.confirm && p.running.is_none();
            return true;
        }
        if key(Key::S) {
            p.save = true;
            return true;
        }
        if key(Key::F) {
            p.search = true;
            p.focus_find = true;
            return true;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            if p.running.is_some() {
                p.cancel();
            } else {
                p.search = false;
                p.confirm = false;
            }
            return true;
        }
        false
    }
    fn api_open(&mut self, mut page: Page, preview: bool) {
        if let Some((&id, _)) = self
            .remote
            .api
            .tabs
            .iter()
            .find(|(_, p)| p.req.id == page.req.id)
            && let Some(idx) = self.tab_index(id)
        {
            self.activate_tab(idx);
            if !preview {
                self.remote.api.preview = None;
            }
            return;
        }
        let tab = Tab {
            connection: Some(page.title()),
            ..Tab::default()
        };
        let id = tab.id;
        let replace = self
            .remote
            .api
            .preview
            .filter(|k| {
                self.remote
                    .api
                    .tabs
                    .get(k)
                    .is_some_and(|p| !p.dirty() && p.running.is_none())
            })
            .and_then(|k| self.tab_index(k));
        if preview && let Some(i) = replace {
            self.remote.api.closed(self.tabs[i].id);
            self.tabs[i] = tab;
            self.activate_tab(i);
        } else {
            self.tabs.push(tab);
            self.activate_tab(self.tabs.len() - 1);
        }
        if preview {
            self.remote.api.preview = Some(id);
        }
        page.last_summary = self.remote.work.book.api.reports.first().cloned();
        self.remote.api.tabs.insert(id, page);
        self.focus_editor = false;
    }
    pub(crate) fn api_frame(&mut self, ctx: &Context) {
        let modal = self.dialog_open();
        let input = ctx.data_mut(|d| d.remove_temp::<(String, bool)>(Id::new("api-open")));
        if let Some((s, site)) = input {
            let mut page = match Request::import(&s) {
                Ok(r) => Page::new(r),
                Err(e) => Page {
                    message: e,
                    edit: 6,
                    import: s,
                    ..Page::new(Request::default())
                },
            };
            page.site = site;
            self.show_sidebar_page(SidebarPage::Api);
            self.api_open(page, false);
        } else if let Some(id) = self.remote.api.measure.take()
            && let Some(req) = self
                .remote
                .work
                .book
                .api
                .entries
                .iter()
                .find(|r| r.id == id)
                .cloned()
        {
            self.api_open(Page::new(req), false);
            let current = self.tab().id;
            if let Some(page) = self.remote.api.tabs.get_mut(&current)
                && page.running.is_none()
            {
                page.site = true;
            }
        } else if let Some(req) = self.remote.api.new.take() {
            self.api_open(Page::new(req), false);
        } else if let Some(id) = self.remote.api.open.take()
            && let Some(req) = self
                .remote
                .work
                .book
                .api
                .entries
                .iter()
                .find(|r| r.id == id)
                .cloned()
        {
            let preview = std::mem::take(&mut self.remote.api.preview_requested);
            self.api_open(Page::new(req), preview);
        } else if self.page_open(SidebarPage::Api)
            && self.remote.api.tabs.is_empty()
            && !self.remote.api.was_open
            && !modal
        {
            self.api_open(Page::new(Request::default()), false);
        }
        self.remote.api.was_open = self.page_open(SidebarPage::Api);
        let active = self.tab().id;
        let mut changed = false;
        let r = &mut self.remote;
        r.api
            .tabs
            .retain(|id, _| self.tabs.iter().any(|t| t.id == *id));
        let lib = &mut r.work.book.api;
        for page in r.api.tabs.values_mut() {
            if let Some(rec) = lib.entries.iter().find(|v| v.id == page.req.id) {
                page.req.group.clone_from(&rec.group);
                page.base.group.clone_from(&rec.group);
            }
            if let Some(h) = page.poll(ctx) {
                lib.history.insert(0, h);
                lib.history.truncate(50);
                changed = true;
            }
        }
        if changed {
            r.work.mark_api_dirty();
        }
        if let Some(p) = r.api.tabs.get_mut(&active) {
            egui::CentralPanel::default().show(ctx, |ui| {
                if modal {
                    ui.disable();
                }
                ui.push_id(active, |ui| p.draw(ui));
            });
            if p.send {
                p.start(ctx);
            }
            if p.dirty() && r.api.preview == Some(active) {
                r.api.preview = None;
            }
            if p.save_report {
                p.save_report = false;
                if let Some(summary) = p.summary.clone() {
                    r.work.book.api.reports.insert(0, summary);
                    r.work.book.api.reports.truncate(50);
                    r.work.mark_api_dirty();
                    p.message = tr!("Summary saved", "Özet kaydedildi").into();
                }
            }
            self.tabs[self.active].connection = Some(p.title());
            let save = std::mem::take(&mut p.save);
            let doc = p.doc.take();
            if save {
                self.remote.save_api(active);
            }
            if let Some(text) = doc {
                self.new_tab();
                self.replace_text_undoable(ctx, 0..0, &text, 0..0);
            }
        }
        if let Some(id) = self.remote.api.close {
            use crate::dialog::{self, Role};
            let action = match dialog::show(
                ctx,
                "api-unsaved",
                tr!("Save request?", "İstek kaydedilsin mi?"),
                |ui| {
                    ui.label(tr!(
                        "You have unsaved changes.",
                        "Bu istekte kaydedilmemiş değişiklikler var."
                    ));
                },
                &[
                    (tr!("Save", "Kaydet"), Role::Primary),
                    (tr!("Discard", "Kaydetmeden kapat"), Role::Destructive),
                    (tr!("Cancel", "Vazgeç"), Role::Secondary),
                ],
                Some(2),
            ) {
                Some(0) => 3,
                Some(1) => 2,
                Some(_) => 1,
                None => 0,
            };
            if action > 0 {
                self.remote.api.close = None;
            }
            if action >= 2
                && let Some(i) = self.tab_index(id)
            {
                self.activate_tab(i);
                if action == 2 || self.remote.save_api(id) {
                    self.close_tab_now(i);
                }
            }
        }
    }
}
