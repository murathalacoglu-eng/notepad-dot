use super::{
    Files, Job, Running, TransferLog,
    egui::{self, Ui},
    navigation::display,
    panes::Cmd,
};
use crate::{menu::Symbol, remote::work::sessions::action, win_ffi};
use std::collections::VecDeque;
type Work = (String, Job);
struct Past {
    text: String,
    problem: bool,
    retry: Option<Work>,
    folder: Option<(bool, String)>,
}
#[derive(Default)]
pub(super) struct Queue {
    pub waiting: VecDeque<Work>,
    pub refresh: bool,
    pub expanded: bool,
    history: VecDeque<Past>,
}
fn route(dir: &str, job: &Job) -> String {
    match job {
        Job::Paste(p) => {
            let (op, src, target) = p.route();
            format!("{op} · {} → {}", display(&src), display(&target))
        }
        Job::Upload(paths) => format!(
            "{} → {}",
            super::summary(
                paths
                    .first()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default(),
                paths.len()
            ),
            display(dir)
        ),
        Job::Download(items, dest) => format!(
            "{} → {}",
            super::summary(
                display(&super::transfer::child(
                    dir,
                    items.first().map_or("", |e| e.name.as_str())
                )),
                items.len()
            ),
            dest.display()
        ),
        Job::Copy(..) => format!("{} → {}", display(dir), tr!("Clipboard", "Pano")),
        _ => display(dir),
    }
}
impl Queue {
    pub fn push(&mut self, dir: String, job: Job) {
        if !matches!(job, Job::List) {
            self.expanded = true;
        }
        self.waiting.push_back((dir, job));
    }
    pub fn record(&mut self, log: &TransferLog, r: &Running) {
        let problem = log.error.is_some();
        let text = format!(
            "{}    {} → {}   ·   {}",
            log.time,
            display(&log.source),
            display(&log.target),
            log.error.as_deref().unwrap_or_else(|| if log.skipped {
                tr!("Skipped", "Atlandı")
            } else {
                tr!("Done", "Tamamlandı")
            })
        );
        let folder = match &r.job {
            Job::Paste(p) => Some((p.right, p.target.clone())),
            Job::Upload(_) => Some((true, r.dir.clone())),
            Job::Download(_, dest) => Some((false, dest.display().to_string())),
            _ => None,
        };
        self.history.push_front(Past {
            text,
            problem,
            retry: (problem && matches!(r.job, Job::Upload(_) | Job::Download(..)))
                .then(|| (r.dir.clone(), r.job.clone())),
            folder,
        });
        self.history.truncate(80);
    }
}
impl Files {
    pub(super) fn footer(&mut self, ui: &mut Ui) -> Option<(bool, Cmd)> {
        let mut cmd = None;
        let right = self.browser.right;
        let (p, dest) = if right {
            (&self.browser.remote, &self.browser.local.path)
        } else {
            (&self.browser.local, &self.dir)
        };
        let ready = !p.selected.is_empty() && !dest.is_empty() && self.dir.len() > 1;
        let selected = p.selected.len();
        let source = p.path.clone();
        let tooltip = format!("{} → {}", display(&p.path), display(dest));
        let wide = ui.available_width() > 590.;
        let small = ui.available_width() < 420.;
        let free = self.active.is_none() && self.browser.inbox.is_none();
        ui.spacing_mut().item_spacing = egui::vec2(4., 2.);
        ui.horizontal(|ui| {
            if self.pending.is_empty() {
                let label = if right {
                    tr!("← Download", "← İndir")
                } else {
                    tr!("Send →", "Gönder →")
                };
                let label = if small {
                    label.to_owned()
                } else {
                    format!("{}   {}", label, Cmd::Transfer.shortcut(&self.keys))
                };
                let mut btn = egui::Button::new(egui::RichText::new(&label).color(if ready {
                    ui.visuals().selection.stroke.color
                } else {
                    ui.visuals().weak_text_color()
                }))
                .min_size(egui::vec2(if small { 65. } else { 119. }, 27.));
                if ready {
                    btn = btn.fill(ui.visuals().selection.bg_fill);
                }
                if ui.add_enabled(ready, btn).on_hover_text(tooltip).clicked() {
                    cmd = Some((right, Cmd::Transfer));
                }
                if !small {
                    if ui.available_width() > 640. && !source.is_empty() && source != "/" {
                        for c in [Cmd::Cut, Cmd::Copy, Cmd::Paste] {
                            let (label, icon) = c.label(right);
                            if action(
                                ui,
                                icon,
                                &format!("{}  {}", label, c.shortcut(&self.keys)),
                                c == Cmd::Paste || selected > 0,
                            )
                            .clicked()
                            {
                                cmd = Some((right, c));
                            }
                        }
                        ui.separator();
                    }
                    for (icon, text, c, on) in [
                        (
                            Symbol::NewFolder,
                            tr!("New folder", "Yeni klasör"),
                            Cmd::New,
                            true,
                        ),
                        (
                            Symbol::Rename,
                            tr!("Rename", "Adını değiştir"),
                            Cmd::Rename,
                            selected == 1,
                        ),
                        (
                            Symbol::Delete,
                            tr!("Delete", "Sil"),
                            Cmd::Delete,
                            selected > 0,
                        ),
                    ] {
                        if action(
                            ui,
                            icon,
                            &format!("{}  {}", text, c.shortcut(&self.keys)),
                            free && on && source != "/" && !source.is_empty(),
                        )
                        .clicked()
                        {
                            cmd = Some((right, c));
                        }
                    }
                    ui.separator();
                    if action(
                        ui,
                        Symbol::Duplicate,
                        tr!(
                            "Compare current folders by name, size and date",
                            "Ad, boyut ve tarihe göre karşılaştır"
                        ),
                        true,
                    )
                    .clicked()
                    {
                        self.browser.compare = !self.browser.compare;
                        self.browser.only = false;
                        self.browser.local.dirty = true;
                    }
                    if self.browser.compare && wide {
                        use crate::ui_style::controls::Controls as _;
                        if ui
                            .check(&mut self.browser.only, tr!("Differences", "Farklar"))
                            .changed()
                        {
                            self.browser.local.dirty = true;
                        }
                    }
                }
            } else {
                let label = format!(
                    "{} ({})",
                    tr!("Send here", "Buraya gönder"),
                    self.pending.len()
                );
                if ui
                    .add_enabled(self.dir.len() > 1, egui::Button::new(label))
                    .on_hover_text(display(&self.dir))
                    .clicked()
                {
                    let paths = std::mem::take(&mut self.pending);
                    self.start(self.dir.clone(), Job::Upload(paths));
                }
                if action(ui, Symbol::Close, tr!("Cancel", "Vazgeç"), true).clicked() {
                    self.pending.clear();
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let count = self.queue.waiting.len() + usize::from(self.busy());
                let title = format!(
                    "{}  {}  {}",
                    if self.queue.expanded { "▾" } else { "▴" },
                    tr!("Transfers", "Aktarımlar"),
                    count
                );
                if ui.selectable_label(self.queue.expanded, title).clicked() {
                    self.queue.expanded = !self.queue.expanded;
                }
                if wide
                    && !self.browser.copied.is_empty()
                    && self.browser.sequence == win_ffi::clipboard_sequence()
                    && ui
                        .add(
                            egui::Button::new(tr!("Drag to Windows", "Windows’a sürükle"))
                                .sense(egui::Sense::drag()),
                        )
                        .drag_started()
                    && let Err(e) = win_ffi::drag_staged_files(self.browser.sequence)
                {
                    self.notice = e.to_string();
                }
            });
        });
        if let Some(a) = &self.active
            && a.log.is_some()
        {
            self.status(ui, "");
        } else {
            ui.horizontal(|ui| {
                if self.browser.inbox.is_some() || self.active.is_some() {
                    ui.spinner();
                }
                if self.retry.is_some()
                    && free
                    && ui.button(tr!("Retry", "Yeniden dene")).clicked()
                    && let Some((dir, job)) = self.retry.take()
                {
                    self.dispatch(dir, job, true);
                }
                let text = if let Some(path) = self.pending.first() {
                    format!("{} → {}", path.display(), display(&self.dir))
                } else if !self.notice.is_empty() {
                    self.notice.clone()
                } else if self.dir == "/" {
                    tr!("Choose a remote drive", "Uzak sürücüyü seçin").into()
                } else {
                    let (a, b) = (&self.browser.local.path, &self.browser.remote.path);
                    let (a, b) = if right { (b, a) } else { (a, b) };
                    format!("{} → {}", display(a), display(b))
                };
                ui.add(egui::Label::new(egui::RichText::new(&text).size(12.)).truncate())
                    .on_hover_text(text);
            });
        }
        if self.queue.expanded {
            self.history(ui);
        }
        cmd
    }
    fn history(&mut self, ui: &mut Ui) {
        let mut cancel = None;
        let mut retry = None;
        let mut open = None;
        egui::ScrollArea::vertical()
            .id_salt("queue")
            .max_height(ui.available_height().max(12.))
            .show(ui, |ui| {
                for (n, (dir, job)) in self.queue.waiting.iter().enumerate() {
                    ui.horizontal(|ui| {
                        if action(
                            ui,
                            Symbol::Close,
                            tr!("Remove from queue", "Kuyruktan çıkar"),
                            true,
                        )
                        .clicked()
                        {
                            cancel = Some(n);
                        }
                        let path = route(dir, job);
                        ui.add(egui::Label::new(&path).truncate())
                            .on_hover_text(path);
                    });
                }
                if self.queue.history.is_empty() && self.queue.waiting.is_empty() {
                    ui.weak(tr!("No previous transfers", "Geçmiş aktarım yok"));
                }
                if !self.queue.history.is_empty()
                    && ui
                        .small_button(tr!("Clear completed", "Tamamlananları temizle"))
                        .clicked()
                {
                    self.queue.history.retain(|h| h.problem);
                }
                for h in &self.queue.history {
                    ui.horizontal(|ui| {
                        if h.retry.is_some()
                            && action(
                                ui,
                                Symbol::Refresh,
                                tr!("Retry", "Yeniden dene"),
                                self.active.is_none(),
                            )
                            .clicked()
                        {
                            retry.clone_from(&h.retry);
                        }
                        if h.folder.is_some()
                            && action(
                                ui,
                                Symbol::Folder,
                                tr!("Open destination", "Hedefi aç"),
                                self.active.is_none(),
                            )
                            .clicked()
                        {
                            open.clone_from(&h.folder);
                        }
                        let mut title = egui::RichText::new(&h.text).size(12.);
                        if h.problem {
                            title = title.color(ui.visuals().error_fg_color);
                        }
                        ui.add(egui::Label::new(title).truncate())
                            .on_hover_text(&h.text);
                    });
                }
            });
        if let Some(n) = cancel {
            self.queue.waiting.remove(n);
        }
        if let Some((dir, job)) = retry {
            self.dispatch(dir, job, true);
        }
        if let Some((remote, path)) = open {
            self.browser.right = remote;
            if remote {
                self.list(path);
            } else {
                self.browser.load(path, None);
            }
        }
    }
}
