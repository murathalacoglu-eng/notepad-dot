mod backups;
#[cfg(test)]
pub(super) use backups::exercise_backup;
mod cmd;
mod commands;
mod projects;
pub(crate) use projects::git_icon;
mod overview;
mod runner;
mod schedule;
mod script;
mod transfer;
mod ui;
use super::{Result, err, vault};
use crate::{
    RustdownApp,
    edit_ops::{DateTime, now_local},
    tab::Tab,
};
use egui::Context;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
use zeroize::Zeroizing;

const FILE: &str = "daily-jobs.bin";
pub(crate) fn title() -> &'static str {
    tr!("TASKS", "GÖREVLER")
}
fn root() -> Result<PathBuf> {
    crate::app_identity::local_data_dir().ok_or_else(|| "Veri klasörü bulunamadı.".into())
}
fn lock(dir: &Path) -> Result<fs::File> {
    fs::create_dir_all(dir).map_err(err)?;
    let f = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(dir.join("jobs.lock"))
        .map_err(err)?;
    f.try_lock()
        .map_err(|_| "Başka bir bakım işlemi sürüyor.")?;
    Ok(f)
}
pub(crate) fn restore_on_start() -> Option<Result<String>> {
    transfer::launch()
}
#[derive(Default, Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
enum Kind {
    #[default]
    Database,
    Git,
    Command,
    Custom,
}

#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
struct Item {
    template: String,
    values: Vec<String>,
    sheet: usize,
    row: usize,
    name: String,
    kind: Kind,
    enabled: bool,
    path: String,
    source: String,
    source_host: String,
    source_port: u16,
    target: String,
    database: String,
    repo: String,
    branch: String,
    archive: bool,
    hash: String,
    last: Option<Log>,
}
#[derive(Clone, Serialize, Deserialize)]
struct Log {
    name: String,
    stamp: String,
    success: bool,
    detail: String,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
struct Sheet {
    repeat: schedule::Repeat,
    cmd: bool,
    folder: String,
    name: String,
    text: String,
    enabled: bool,
    hour: u32,
    minute: u32,
    last: String,
}
impl Default for Sheet {
    fn default() -> Self {
        Self {
            name: "Günlük işler".into(),
            repeat: schedule::Repeat::Daily,
            cmd: false,
            folder: String::new(),
            text: String::new(),
            enabled: false,
            hour: 12,
            minute: 0,
            last: String::new(),
        }
    }
}
#[derive(Default, Clone, Serialize, Deserialize)]
struct Plan {
    // Kept only in the protected plan, outside the editor and scheduler.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    retired_daily: Vec<(Sheet, Vec<Item>)>,
    #[serde(default)]
    git: projects::Collection,
    #[serde(default)]
    batches: Vec<backups::Batch>,
    #[serde(default)]
    commands: commands::Library,
    // Keep the original daily schedule at the root of existing protected files.
    #[serde(flatten)]
    first: Sheet,
    #[serde(default)]
    extra: Vec<Sheet>,
    items: Vec<Item>,
    history: Vec<Log>,
}
fn day(t: DateTime) -> String {
    format!("{:04}-{:02}-{:02}", t.year, t.month, t.day)
}
fn stamp(t: DateTime) -> String {
    format!("{} {:02}:{:02}", day(t), t.hour, t.minute)
}
impl Plan {
    fn retire_daily(&mut self) {
        for i in (0..=self.extra.len()).rev() {
            let sheet = if i == 0 {
                &self.first
            } else {
                &self.extra[i - 1]
            };
            let name = sheet.name.trim().replace('İ', "i").to_lowercase();
            if sheet.cmd || !matches!(name.as_str(), "günlük işler" | "günlük işlemler") {
                continue;
            }
            let mut sheet = sheet.clone();
            sheet.enabled = false;
            let items: Vec<_> = self
                .items
                .iter()
                .filter(|job| job.sheet == i)
                .cloned()
                .collect();
            if !sheet.text.is_empty() || !items.is_empty() {
                self.retired_daily.push((sheet, items));
            }
            self.remove_sheet(i);
        }
    }
    fn validate(&self) -> Result<()> {
        self.commands.validate()?;
        self.git.validate()?;
        for batch in &self.batches {
            batch.validate()?;
        }
        if self.batches.len() > 100
            || self.extra.len() >= 100
            || self
                .sheets()
                .any(|s| s.hour > 23 || s.minute > 59 || s.text.len() > 1_000_000)
            || self.items.len() > 1000
            || self.history.len() > 300
            || self.items.iter().any(|i| i.sheet > self.extra.len())
        {
            return Err("Görev planı veya saat geçersiz.".into());
        }
        Ok(())
    }
    fn save(&self, path: &Path) -> Result<()> {
        self.validate()?;
        let raw = Zeroizing::new(serde_json::to_vec(self).map_err(err)?);
        vault::write(
            path,
            &crate::win_ffi::protect_profile(&raw, true).map_err(err)?,
        )
    }
    fn load(path: &Path) -> Result<Self> {
        if !path.try_exists().map_err(err)? {
            return Ok(Self {
                first: Sheet::console("Komutlar".into()),
                ..Self::default()
            });
        }
        let raw = Zeroizing::new(
            crate::win_ffi::protect_profile(&fs::read(path).map_err(err)?, false).map_err(err)?,
        );
        let plan: Self = serde_json::from_slice(&raw).map_err(err)?;
        plan.validate()?;
        Ok(plan)
    }
    fn sheets(&self) -> impl Iterator<Item = &Sheet> {
        std::iter::once(&self.first).chain(&self.extra)
    }
    fn remove_sheet(&mut self, index: usize) {
        if index > self.extra.len() {
            return;
        }
        if index == 0 {
            self.first = if self.extra.is_empty() {
                Sheet::console("Komutlar".into())
            } else {
                self.extra.remove(0)
            };
        } else {
            self.extra.remove(index - 1);
        }
        self.items.retain(|job| job.sheet != index);
        for job in &mut self.items {
            if job.sheet > index {
                job.sheet -= 1;
            }
        }
    }
    fn scheduled(&self, now: DateTime) -> Vec<usize> {
        self.sheets()
            .enumerate()
            .filter(|(index, s)| {
                s.enabled
                    && s.repeat.due(s.hour, s.minute, &s.last, now)
                    && if s.cmd {
                        s.has_commands()
                    } else {
                        self.items.iter().any(|i| i.enabled && i.sheet == *index)
                    }
            })
            .map(|(i, _)| i)
            .collect()
    }
    fn select(&mut self, mode: Run, active: usize, now: DateTime) -> Vec<Work> {
        let due = self.scheduled(now);
        let mut todo = Vec::new();
        for (index, sheet) in self.sheets().enumerate() {
            let include = match mode {
                Run::Auto => due.contains(&index),
                _ => index == active,
            };
            if !include {
                continue;
            }
            if sheet.cmd {
                if sheet.has_commands() {
                    todo.push(Work::Cmd(index));
                }
            } else {
                for (i, item) in self.items.iter().enumerate() {
                    if item.enabled
                        && item.sheet == index
                        && !matches!(mode,Run::One(row) if row!=item.row)
                    {
                        todo.push(Work::Item(i));
                    }
                }
            }
        }
        for (index, s) in std::iter::once(&mut self.first)
            .chain(&mut self.extra)
            .enumerate()
        {
            if due.contains(&index)
                && (matches!(mode, Run::Auto) || matches!(mode, Run::All) && active == index)
            {
                s.last = s.repeat.slot(now);
            }
        }
        todo
    }
    fn record(&mut self, index: Option<usize>, log: Log) {
        if let Some(index) = index {
            self.items[index].last = Some(log.clone());
        }
        self.history.insert(0, log);
        self.history.truncate(300);
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Work {
    Item(usize),
    Cmd(usize),
}
enum Event {
    Backing(usize, usize, String),
    Saved(usize, usize, Box<backups::Database>),
    Progress(Option<usize>, String),
    Output(String),
    Recorded(Option<usize>, Log),
    Done(Result<Outcome>),
}
enum Outcome {
    Compare(projects::Review),
    Message(String),
    Preview(Box<transfer::Bundle>),
    Run(Box<Plan>, String),
    Staged,
}
struct Worker {
    rx: mpsc::Receiver<Event>,
    stop: Arc<AtomicBool>,
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}
#[derive(Default, PartialEq, Eq, Clone, Copy)]
enum Page {
    #[default]
    Jobs,
    Backup,
    Restore,
}
#[derive(Default)]
#[allow(clippy::struct_excessive_bools)]
pub(crate) struct Center {
    git: projects::State,
    tab: Option<u64>,
    plan: Plan,
    primary: bool,
    broken: bool,
    pending: bool,
    previous: bool,
    page: Page,
    editor: overview::Editor,
    dashboard: backups::Dashboard,
    backing: Option<(usize, usize)>,
    queue: std::collections::VecDeque<DateTime>,
    manager: Option<commands::Manager>,
    running: Option<usize>,
    output: String,
    worker: Option<Worker>,
    message: String,
    notice: Option<String>,
    tick: Option<Instant>,
    password: Zeroizing<String>,
    repeat: Zeroizing<String>,
    preview: Option<Box<transfer::Bundle>>,
    confirm: bool,
    resume_jobs: bool,
    restore_cmd: bool,
    open_web_accounts: bool,
    browser_csv: Option<std::path::PathBuf>,
}
#[derive(Clone, Copy)]
enum Run {
    All,
    One(usize),
    Auto,
}
impl Center {
    pub(crate) fn initialize(&mut self, primary: bool, restoration: Option<Result<String>>) {
        self.primary = primary;
        self.pending = transfer::pending();
        self.previous = transfer::previous();
        match root().and_then(|p| Plan::load(&p.join(FILE))) {
            Ok(mut p) => {
                p.retire_daily();
                self.plan = p;
            }
            Err(e) => {
                self.broken = true;
                self.message = format!("Görevler açılamadı · {e}");
                self.notice = Some(self.message.clone());
            }
        }
        if let Some(result) = restoration {
            self.message = result.unwrap_or_else(|e| format!("Geri yükleme hatası · {e}"));
            self.notice = Some(self.message.clone());
        }
    }
    pub(crate) fn active(&self, id: u64) -> bool {
        self.tab == Some(id)
    }
    pub(crate) fn input(&self, ctx: &Context, id: u64) -> bool {
        self.git_modal()
            || self.active(id)
                && (ctx.wants_keyboard_input()
                    || ctx.input(|i| {
                        i.key_pressed(egui::Key::F5)
                            || i.key_pressed(egui::Key::F9)
                            || i.modifiers.ctrl
                                && (i.key_pressed(egui::Key::S) || i.key_pressed(egui::Key::D))
                    }))
                && !ctx.input(|i| {
                    i.modifiers.ctrl
                        && [
                            egui::Key::W,
                            egui::Key::N,
                            egui::Key::O,
                            egui::Key::Tab,
                            egui::Key::T,
                        ]
                        .iter()
                        .any(|key| i.key_pressed(*key))
                })
    }
    fn store(&mut self, plan: Plan) -> bool {
        let result = root().and_then(|dir| {
            let _guard = lock(&dir)?;
            plan.save(&dir.join(FILE))
        });
        match result {
            Ok(()) => {
                self.plan = plan;
                self.message = "Görevler kaydedildi.".into();
                true
            }
            Err(e) => {
                self.message = e;
                false
            }
        }
    }
    fn start(
        &mut self,
        ctx: &Context,
        job: impl FnOnce(&AtomicBool, &dyn Fn(Event)) -> Result<Outcome> + Send + 'static,
    ) {
        if self.worker.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let cancel = stop.clone();
        let context = ctx.clone();
        let result = std::thread::Builder::new()
            .name("daily-maintenance".into())
            .spawn(move || {
                let finished = job(&cancel, &|s| {
                    let _ = tx.send(s);
                    context.request_repaint();
                });
                let _ = tx.send(Event::Done(finished));
                context.request_repaint();
            });
        match result {
            Ok(_) => {
                self.worker = Some(Worker { rx, stop });
                self.message = "İşleniyor…".into();
            }
            Err(e) => self.message = err(e),
        }
    }
    fn run(&mut self, ctx: &Context, mode: Run) {
        self.run_at(ctx, mode, now_local());
    }
    fn run_at(&mut self, ctx: &Context, mode: Run, at: DateTime) {
        let active = self.editor.active;
        let manual = if matches!(mode, Run::Auto) {
            None
        } else {
            self.editor.files.get(active).filter(|s| s.cmd).cloned()
        };
        let todo = if manual.is_some() && self.editor.dirty {
            vec![Work::Cmd(active)]
        } else {
            self.plan.select(mode, active, at)
        };
        let mut plan = self.plan.clone();
        if todo.is_empty() {
            self.message =
                "Etkin görev yok. Çalıştırmak istediğiniz satırın başındaki # işaretini kaldırın."
                    .into();
            return;
        }
        self.output.clear();
        self.start(ctx, move |stop, report| {
            let dir = root()?;
            let _guard = lock(&dir)?;
            let file = dir.join(FILE);
            plan.save(&file)?;
            let book = if todo
                .iter()
                .any(|task| matches!(*task,Work::Item(i) if plan.items[i].kind==Kind::Database))
            {
                vault::load_store(&super::vault_path()?)?.1.databases
            } else {
                super::database::Book::default()
            };
            let mut success = 0;
            let mut failed = 0;
            for (pos, &task) in todo.iter().enumerate() {
                if stop.load(Ordering::Acquire) {
                    break;
                }
                let (index, name, sheet) = match task {
                    Work::Item(i) => (Some(i), plan.items[i].name.clone(), None),
                    Work::Cmd(i) => {
                        let s = manual
                            .as_ref()
                            .or_else(|| plan.sheets().nth(i))
                            .ok_or("CMD listesi bulunamadı.")?;
                        (None, format!("CMD · {}", s.name), Some(s))
                    }
                };
                report(Event::Progress(
                    index,
                    format!("{} / {} · {name} çalışıyor…", pos + 1, todo.len()),
                ));
                let start = Instant::now();
                let result = if let Some(sheet) = sheet {
                    cmd::execute(sheet, mode, stop, &|event| {
                        if task == Work::Cmd(active) {
                            report(event);
                        }
                    })
                } else if let Some(i) = index {
                    plan.commands.execute(
                        &plan.items[i],
                        &book,
                        &stamp(now_local()).replace(':', "-").replace(' ', "_"),
                        stop,
                        &|event| {
                            if plan.items[i].sheet == active {
                                report(event);
                            }
                        },
                    )
                } else {
                    Err("Görev bulunamadı.".into())
                };
                let ok = result.is_ok();
                if ok {
                    success += 1;
                } else {
                    failed += 1;
                }
                let log = Log {
                    name,
                    stamp: stamp(now_local()),
                    success: ok,
                    detail: format!(
                        "{:.1} sn · {}",
                        start.elapsed().as_secs_f32(),
                        result.unwrap_or_else(|e| e)
                    ),
                };
                report(Event::Recorded(index, log.clone()));
                plan.record(index, log);
                plan.save(&file)?;
            }
            Ok(Outcome::Run(
                Box::new(plan),
                format!(
                    "{} başarılı · {} hata · {} atlandı",
                    success,
                    failed,
                    todo.len() - success - failed
                ),
            ))
        });
    }
    fn tick(&mut self, ctx: &Context) {
        while let Some(worker) = &self.worker {
            match worker.rx.try_recv() {
                Ok(Event::Backing(batch, db, s)) => {
                    self.backing = Some((batch, db));
                    self.message = s;
                }
                Ok(Event::Saved(index, i, db)) => {
                    self.plan.batches[index].databases[i] = *db;
                    self.backing = None;
                }
                Ok(Event::Progress(index, s)) => {
                    self.running = index;
                    self.message = s;
                }
                Ok(Event::Output(text)) => self.output.push_str(&text),
                Ok(Event::Recorded(index, log)) => {
                    self.running = None;
                    self.plan.record(index, log);
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(500));
                    break;
                }
                event => {
                    self.worker = None;
                    self.backing = None;
                    if !self.queue.is_empty() {
                        self.tick = None;
                    }
                    self.running = None;
                    self.message = match event {
                        Ok(Event::Done(Ok(Outcome::Compare(review)))) => {
                            self.git.review = Some(review);
                            self.message.clear();
                            continue;
                        }
                        Ok(Event::Done(Ok(Outcome::Run(p, s)))) => {
                            self.plan = *p;
                            s
                        }
                        Ok(Event::Done(Ok(Outcome::Preview(b)))) => {
                            self.preview = Some(b);
                            "İçerik doğrulandı. Yüklemeden önce hedefi kontrol edin.".into()
                        }
                        Ok(Event::Done(Ok(Outcome::Message(s)))) => s,
                        Ok(Event::Done(Ok(Outcome::Staged))) => {
                            self.pending = true;
                            "Tüm Notepad pencerelerini kapatıp programı yeniden açın.".into()
                        }
                        Ok(Event::Done(Err(e))) => e,
                        _ => "Görev tamamlanamadı.".into(),
                    };
                    self.notice = Some(self.message.clone());
                }
            }
        }
        if self.primary
            && !self.broken
            && !self.pending
            && (self.plan.git.active()
                || self.plan.sheets().any(|s| s.enabled)
                || self.plan.batches.iter().any(|b| b.enabled))
        {
            let now = Instant::now();
            if self.tick.is_none_or(|t| t <= now) {
                self.tick = Some(now + Duration::from_secs(10));
                let time = now_local();
                if self.queue.back().is_none_or(|t| stamp(*t) != stamp(time))
                    && (self.plan.git.due(time)
                        || self.plan.batches.iter().any(|b| b.due(time))
                        || !self.plan.scheduled(time).is_empty())
                {
                    self.queue.push_back(time);
                }
                while self.worker.is_none()
                    && let Some(at) = self.queue.front().copied()
                {
                    if !self.plan.scheduled(at).is_empty() {
                        self.run_at(ctx, Run::Auto, at);
                    } else if let Some(index) = self.plan.batches.iter().position(|b| b.due(at)) {
                        self.run_batch(ctx, index, None, at);
                    } else if self.plan.git.due(at) {
                        self.scheduled_git(ctx, at);
                    } else {
                        self.queue.pop_front();
                        continue;
                    }
                    if self.worker.is_none() {
                        self.queue.pop_front();
                    }
                    break;
                }
            }
            ctx.request_repaint_after(Duration::from_secs(10));
        }
    }
    fn clear_secrets(&mut self) {
        self.password = Zeroizing::default();
        self.repeat = Zeroizing::default();
        self.preview = None;
        self.confirm = false;
        self.resume_jobs = false;
        self.restore_cmd = false;
        self.browser_csv = None;
    }
}
impl RustdownApp {
    pub(crate) fn open_backup(&mut self) {
        self.open_jobs();
        self.jobs.page = Page::Backup;
        self.tab_mut().connection = Some("Yedekleme ve geri yükleme".into());
    }
    pub(crate) fn open_jobs(&mut self) {
        if self.jobs.page != Page::Jobs {
            self.jobs.clear_secrets();
            self.jobs.page = Page::Jobs;
            self.jobs.message.clear();
        }
        if let Some(i) = self.jobs.tab.and_then(|id| self.tab_index(id)) {
            self.activate_tab(i);
            self.tab_mut().connection = Some(title().into());
        } else {
            let t = Tab {
                connection: Some(title().into()),
                ..Tab::default()
            };
            self.jobs.tab = Some(t.id);
            self.tabs.push(t);
            self.activate_tab(self.tabs.len() - 1);
        }
        self.focus_editor = false;
    }
    pub(crate) fn jobs_frame(&mut self, ctx: &Context) {
        if self.jobs.tab.is_some_and(|id| self.tab_index(id).is_none()) {
            self.jobs.tab = None;
            self.jobs.output.clear();
            self.jobs.clear_secrets();
            self.jobs.page = Page::Jobs;
        }
        if self.jobs.plan.first.text.is_empty() && !self.jobs.plan.items.is_empty() {
            self.jobs.plan.prepare(&self.remote.work.book.databases);
        }
        if !self.jobs.plan.git.projects.is_empty() && self.jobs.worker.is_none() {
            self.jobs.git.protect(&self.tabs);
        }
        self.jobs.sync_git_groups(&mut self.remote);
        self.jobs.tick(ctx);
        if let Some(s) = self.jobs.notice.take() {
            self.notify(ctx, &s);
        }
        if !self.jobs.active(self.tab().id) {
            self.jobs.git_popup(ctx);
            return;
        }
        if self.jobs.page != Page::Jobs {
            self.jobs.git_popup(ctx);
        }
        let modal = self.dialog_open();
        let mut export = false;
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(crate::ui_style::fluent::CANVAS)
                    .inner_margin(14),
            )
            .show(ctx, |ui| {
                ui.style_mut().visuals = crate::ui_style::notepad_light_visuals();
                if modal {
                    ui.disable();
                }
                if self.jobs.page == Page::Jobs
                    && !self.jobs.pending
                    && ui.available_height() > 300.
                {
                    self.jobs.show(ui, &self.remote.work.book.databases);
                    return;
                }
                egui::ScrollArea::vertical()
                    .id_salt(("jobs_center", self.jobs.page as u8))
                    .show(ui, |ui| {
                        export = self.jobs.show(ui, &self.remote.work.book.databases);
                    });
            });
        if let Some(path) = self.jobs.git.folder.take() {
            if path.is_dir() {
                self.open_folder(&path);
            } else {
                self.jobs.message = "Klasör bulunamadı. Önce projeyi indirin.".into();
            }
        }
        if let Some((address, database)) = self.jobs.editor.add_server.take() {
            self.remote.db.add_task_server(&address, database);
        }
        if std::mem::take(&mut self.jobs.open_web_accounts) {
            self.remote
                .manage_accounts(super::profiles_text::Scope::Desktop(
                    super::work::Kind::Browser,
                ));
        }
        if export {
            if let Some(note) = self.tabs.iter_mut().find_map(|tab| {
                if !tab.is_note() && !tab.is_draft() {
                    return None;
                }
                tab.flush_draft();
                (tab.doc.dirty || tab.disk.awaits_answer() || tab.disk.reload_in_flight)
                    .then(|| tab.title().into_owned())
            }) {
                self.jobs.message =
                    format!("Yedek oluşturulmadı. Önce bu notu veya taslağı kaydedin · {note}");
                return;
            }
            match crate::session::backup::Snapshot::capture(
                &self.tabs,
                self.active,
                transfer::LIMIT as usize,
            ) {
                Ok(live) => self.jobs.export(ctx, self.preferences(), live),
                Err(_) => {
                    self.jobs.message =
                        "Açık metinler 128 MB sınırını aşıyor. Büyük dosyaları kaydedip kapatın."
                            .into();
                }
            }
        }
    }
}
#[cfg(test)]
mod tests;
