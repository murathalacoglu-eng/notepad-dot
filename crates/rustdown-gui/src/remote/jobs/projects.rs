mod panel;
mod sync;
#[cfg(test)]
mod tests;
use super::{
    Center, DateTime, Event, FILE, Log, Outcome, Result, Tab, lock, now_local, root, runner,
    schedule::Repeat, script, stamp,
};
use egui::Context;
pub(crate) use panel::git_icon;
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::atomic::Ordering,
};

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Collection {
    pub(super) projects: Vec<Project>,
    pub(super) enabled: bool,
    repeat: Repeat,
    hour: u32,
    minute: u32,
    last: String,
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Project {
    label: String,
    repo: String,
    branch: String,
    folder: String,
    group: String,
    paused: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    tasks: Option<Box<Tasks>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    group_ids: Vec<String>,
    last: Option<Log>,
}
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Clock {
    enabled: bool,
    repeat: Repeat,
    hour: u32,
    minute: u32,
    last: String,
}
impl Clock {
    fn due(&self, now: DateTime) -> bool {
        self.enabled && self.repeat.due(self.hour, self.minute, &self.last, now)
    }
    fn overlaps(&self, other: &Self) -> bool {
        match (self.repeat, other.repeat) {
            (Repeat::Weekly(a), Repeat::Weekly(b)) if a != b => return false,
            (Repeat::Weekdays, Repeat::Weekly(5..)) | (Repeat::Weekly(5..), Repeat::Weekdays) => {
                return false;
            }
            _ => {}
        }
        let a = self.repeat.period();
        let b = other.repeat.period();
        let first = (self.hour * 60 + self.minute) % a;
        let second = (other.hour * 60 + other.minute) % b;
        (first..1440).step_by(a as usize).any(|t| t % b == second)
    }
    fn label(&self, action: &str) -> String {
        format!(
            "{action} · {}",
            self.repeat.summary(true, self.hour, self.minute)
        )
    }
}

#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Tasks {
    download: Clock,
    upload: Clock,
}
impl Tasks {
    const fn enabled(&self) -> bool {
        self.download.enabled || self.upload.enabled
    }
    fn validate(&self) -> Result<()> {
        for clock in [&self.download, &self.upload] {
            if clock.hour > 23
                || clock.minute > 59
                || matches!(clock.repeat, Repeat::Weekly(d) if d>6)
            {
                return Err("Git görev saati veya günü geçersiz.".into());
            }
        }
        if self.download.enabled && self.upload.enabled && self.download.overlaps(&self.upload) {
            return Err("İndir ve Gönder için farklı zamanlar seçin.".into());
        }
        Ok(())
    }
}
impl Project {
    fn blank() -> Self {
        Self {
            branch: "main".into(),
            ..Self::default()
        }
    }
    fn same_fields(&self, other: &Self) -> bool {
        self.repo == other.repo
            && self.branch == other.branch
            && self.group == other.group
            && self.label == other.label
            && self.paused == other.paused
            && self.tasks == other.tasks
            && self.folder == other.folder
    }
    fn validate(&self) -> Result<()> {
        if let Some(tasks) = &self.tasks {
            tasks.validate()?;
        }
        if !runner::git_valid(&self.repo, &self.branch)
            || self.branch.ends_with('.')
            || self.branch.split('/').any(|s| {
                s.rsplit_once('.')
                    .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("lock"))
            })
        {
            return Err("GitHub hesabı/depo ve dal adını kontrol edin.".into());
        }
        let path = Path::new(&self.folder);
        if !path.is_absolute()
            || path.parent().is_none()
            || self.folder.starts_with(r"\\")
            || self.folder.contains(['"', '\0', '\r', '\n', '%'])
            || path
                .components()
                .any(|c| c == std::path::Component::ParentDir)
        {
            return Err("Tam bir yerel klasör yolu seçin.".into());
        }
        Ok(())
    }
    fn failed(&self) -> bool {
        self.last.as_ref().is_some_and(|l| !l.success)
    }
    fn in_batch(&self) -> bool {
        !self.paused && self.tasks.as_ref().is_none_or(|t| t.download.enabled)
    }
    fn manual(&self) -> bool {
        self.paused || self.tasks.as_ref().is_some_and(|t| !t.enabled())
    }
    fn set_tasks(&mut self, tasks: Tasks) {
        self.paused = !tasks.enabled();
        self.tasks = Some(Box::new(tasks));
    }
    fn url(&self) -> String {
        format!("https://github.com/{}.git", self.repo)
    }
    fn name(&self) -> &str {
        if self.label.is_empty() {
            self.repo.split_once('/').map_or(&self.repo, |(_, n)| n)
        } else {
            &self.label
        }
    }
    fn key(&self) -> String {
        self.folder
            .replace('/', r"\")
            .trim_end_matches('\\')
            .to_lowercase()
    }
}
impl Collection {
    fn duplicate(&self, source: usize) -> Project {
        let original = &self.projects[source];
        let mut copy = Project {
            last: None,
            paused: true,
            tasks: None,
            ..original.clone()
        };
        let used: std::collections::HashSet<_> = self.projects.iter().map(Project::key).collect();
        let base = original.folder.trim_end_matches(['/', '\\']);
        for n in 1..=used.len() + 1 {
            let suffix = if n == 1 {
                "Kopya".to_owned()
            } else {
                format!("Kopya {n}")
            };
            copy.folder = format!("{base} - {suffix}");
            if !used.contains(&copy.key()) {
                copy.label = format!("{} · {suffix}", original.name());
                break;
            }
        }
        copy
    }
    pub(super) fn validate(&self) -> Result<()> {
        if self.projects.len() > 1000 || self.hour > 23 || self.minute > 59 {
            return Err("Git proje sayısı veya saat geçersiz.".into());
        }
        let mut paths = std::collections::HashSet::new();
        for p in &self.projects {
            p.validate()?;
            if !paths.insert(p.key()) {
                return Err(format!("Klasör zaten kayıtlı · {}", p.folder));
            }
        }
        Ok(())
    }
    pub(super) fn has_errors(&self) -> bool {
        self.projects.iter().any(Project::failed)
    }
    fn timers(&self, p: &Project) -> Tasks {
        if let Some(tasks) = &p.tasks {
            return (**tasks).clone();
        }
        // Older profiles have one download timer for the whole collection.
        Tasks {
            download: Clock {
                enabled: self.enabled && !p.paused,
                repeat: self.repeat,
                hour: self.hour,
                minute: self.minute,
                last: self.last.clone(),
            },
            upload: Clock {
                hour: 18,
                ..Default::default()
            },
        }
    }
    pub(super) fn active(&self) -> bool {
        self.projects
            .iter()
            .any(|p| !p.paused && p.tasks.as_ref().map_or(self.enabled, |t| t.enabled()))
    }
    pub(super) fn due(&self, now: DateTime) -> bool {
        self.projects.iter().any(|p| {
            !p.paused
                && p.tasks.as_ref().map_or_else(
                    || self.enabled && self.repeat.due(self.hour, self.minute, &self.last, now),
                    |t| t.download.due(now) || t.upload.due(now),
                )
        })
    }
    pub(super) fn stop_timers(&mut self) {
        self.enabled = false;
        for p in &mut self.projects {
            if let Some(t) = &mut p.tasks {
                t.download.enabled = false;
                t.upload.enabled = false;
                p.paused = true;
            }
        }
    }
    fn take_due(&mut self, now: DateTime) -> Vec<(usize, bool)> {
        let legacy = self.enabled && self.repeat.due(self.hour, self.minute, &self.last, now);
        let mut run = Vec::new();
        for (i, p) in self.projects.iter_mut().enumerate() {
            if p.paused {
                continue;
            }
            if let Some(t) = &mut p.tasks {
                for (clock, upload) in [(&mut t.download, false), (&mut t.upload, true)] {
                    if clock.due(now) {
                        clock.last = clock.repeat.slot(now);
                        run.push((i, upload));
                    }
                }
            } else if legacy {
                run.push((i, false));
            }
        }
        if legacy {
            self.last = self.repeat.slot(now);
        }
        run
    }
    fn targets(&self, only: Option<usize>) -> Vec<usize> {
        self.projects
            .iter()
            .enumerate()
            .filter(|(i, p)| only.map_or_else(|| p.in_batch(), |index| index == *i))
            .map(|(i, _)| i)
            .collect()
    }
}

fn repository(value: &str, owner: &str) -> String {
    let value = value.trim().trim_end_matches('/');
    let repo = value
        .strip_prefix("https://github.com/")
        .or_else(|| value.strip_prefix("git@github.com:"))
        .unwrap_or(value)
        .trim_end_matches(".git");
    if repo.contains('/') || owner.trim().is_empty() {
        repo.into()
    } else {
        format!("{}/{repo}", owner.trim())
    }
}

// Read only literal project declarations. Never interpret BAT instructions, variables or shell code.
fn parse(text: &str, owner: &str, group: &str) -> Result<Vec<Project>> {
    let mut list = Collection::default();
    for (i, line) in text.lines().enumerate() {
        let mut tokens = line.split_whitespace();
        let command = tokens.next().unwrap_or_default();
        let bat = command.eq_ignore_ascii_case("call")
            && tokens
                .next()
                .is_some_and(|s| s.eq_ignore_ascii_case(":GitIndir"));
        let literal =
            command.eq_ignore_ascii_case("git") && tokens.next().is_some_and(|v| v.contains('/'));
        if !(bat || literal) {
            continue;
        }
        let parts = script::words(line)?;
        let (repo, branch, folder) = match parts.as_slice() {
            [_, _, folder, repo, branch] if bat => (repo, branch, folder),
            [_, repo, branch, folder] if !bat => (repo, branch, folder),
            _ if !bat => continue,
            _ => return Err(format!("{}. satırı kontrol edin.", i + 1)),
        };
        let p = Project {
            repo: repository(repo, owner),
            branch: branch.clone(),
            folder: folder.clone(),
            group: group.trim().into(),
            ..Project::default()
        };
        p.validate()
            .map_err(|e| format!("{}. satır · {e}", i + 1))?;
        list.projects.push(p);
    }
    if list.projects.is_empty() {
        return Err("call :GitIndir veya GIT proje satırı bulunamadı.".into());
    }
    list.validate()?;
    Ok(list.projects)
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
enum ProjectFilter {
    #[default]
    Batch,
    Manual,
    All,
    Failed,
}
impl ProjectFilter {
    fn includes(self, project: &Project) -> bool {
        match self {
            Self::Batch => !project.manual(),
            Self::Manual => project.manual(),
            Self::All => true,
            Self::Failed => project.failed(),
        }
    }
}

#[derive(Default)]
pub(super) struct State {
    pub(super) folder: Option<PathBuf>,
    collapsed: std::collections::BTreeSet<String>,
    task_closed: std::collections::BTreeSet<String>,
    folders: std::collections::BTreeMap<String, String>,
    revision: Option<u64>,
    group: String,
    pub(super) shown: bool,
    selected: usize,
    filter: String,
    search: String,
    scope: ProjectFilter,
    form: Option<Form>,
    pending: Option<panel::Action>,
    pub(super) review: Option<Review>,
    dirty: Vec<PathBuf>,
    history: bool,
}
impl State {
    fn bind(&self, p: &mut Project) {
        p.group_ids.clear();
        let mut g = p.group.as_str();
        while !g.is_empty() {
            if let Some(id) = self.folders.get(g) {
                p.group_ids.push(id.clone());
            }
            g = g.rsplit_once('/').map_or("", |v| v.0);
        }
    }
    fn reconcile(&self, p: &mut Project) -> bool {
        let before = (&p.group, &p.group_ids);
        let mut next = p.clone();
        if !p.group_ids.is_empty() {
            next.group = p
                .group_ids
                .iter()
                .find_map(|id| {
                    self.folders
                        .iter()
                        .find(|(_, v)| *v == id)
                        .map(|(k, _)| k.clone())
                })
                .unwrap_or_default();
        } else if !p.group.is_empty()
            && !self.folders.contains_key(&p.group)
            && let Some(key) = self
                .folders
                .keys()
                .find(|k| crate::notes::fold(k) == crate::notes::fold(&p.group))
        {
            next.group.clone_from(key);
        }
        self.bind(&mut next);
        if before == (&next.group, &next.group_ids) {
            return false;
        }
        *p = next;
        true
    }
}
impl Center {
    pub(super) fn sync_git_groups(&mut self, remote: &mut crate::remote::Remote) {
        if !self.primary
            || self.pending
            || self.broken
            || self.worker.is_some()
            || !remote.checked
            || remote.store_error.is_some()
            || self.git.revision == Some(remote.work.organizer.revision)
        {
            return;
        }
        let legacy: Vec<_> = self
            .plan
            .git
            .projects
            .iter()
            .filter(|p| p.group_ids.is_empty() && !p.group.is_empty())
            .map(|p| p.group.clone())
            .collect();
        self.git.revision = Some(remote.work.organizer.revision);
        match remote.git_groups(&legacy) {
            Ok(paths) => self.git.folders = paths,
            Err(e) => {
                self.message = e;
                return;
            }
        }
        self.git.revision = Some(remote.work.organizer.revision);
        if !self.git.folders.contains_key(&self.git.group) {
            self.git.group.clear();
        }
        if let Some(mut form) = self.git.form.take() {
            if let Form::Edit(_, p) = &mut form {
                self.git.reconcile(p);
            }
            self.git.form = Some(form);
        }
        let mut list = self.plan.git.clone();
        let mut changed = false;
        for p in &mut list.projects {
            changed |= self.git.reconcile(p);
        }
        if changed {
            let mut plan = self.plan.clone();
            plan.git = list;
            let old = std::mem::take(&mut self.message);
            if self.store(plan) {
                self.message = old;
            }
        }
    }
}
impl State {
    pub(super) const fn editing(&self) -> bool {
        self.form.is_some()
    }
    pub(super) fn protect(&mut self, tabs: &[Tab]) {
        self.dirty.clear();
        self.dirty.extend(
            tabs.iter()
                .filter(|t| t.doc.dirty && t.remote.is_none())
                .filter_map(|t| t.doc.path.clone()),
        );
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum ProjectSource {
    New,
    Saved(usize),
    CopyOf(usize),
}
impl ProjectSource {
    fn initial(self, list: &Collection) -> Project {
        match self {
            Self::New => Project {
                paused: true,
                ..Project::blank()
            },
            Self::Saved(i) => list.projects[i].clone(),
            Self::CopyOf(i) => list.duplicate(i),
        }
    }
}
enum Form {
    Rename {
        index: usize,
        name: String,
        focus: bool,
    },
    Edit(ProjectSource, Project),
    Import {
        owner: String,
        group: String,
        text: String,
    },
    Schedule(usize, Tasks),
    Remove(usize),
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Setup {
    InstallGit,
    Init,
    Remote,
}
#[derive(Clone, Default)]
pub(super) struct Review {
    index: usize,
    setup: Option<Setup>,
    head: Option<String>,
    remote: Option<String>,
    staged: Option<Box<str>>,
    use_disk: bool,
    status: String,
    fingerprints: Vec<String>,
    summary: String,
    message: String,
    blocked: Option<String>,
}
enum Op {
    Download,
    Scheduled,
    Inspect,
    Init,
    Send(Review),
}

impl Center {
    pub(super) fn scheduled_git(&mut self, ctx: &Context, now: DateTime) {
        self.git_job(ctx, None, Op::Scheduled, now);
    }
    pub(super) fn download_git(&mut self, ctx: &Context, only: Option<usize>, now: DateTime) {
        self.git_job(ctx, only, Op::Download, now);
    }
    fn git_job(&mut self, ctx: &Context, only: Option<usize>, op: Op, now: DateTime) {
        if !self.primary || self.broken || self.pending || self.worker.is_some() {
            return;
        }
        let mut plan = self.plan.clone();
        let dirty = self.git.dirty.clone();
        let selected = if matches!(op, Op::Scheduled) {
            let targets = plan.git.take_due(now);
            self.plan.git.clone_from(&plan.git);
            targets
        } else {
            plan.git
                .targets(only)
                .into_iter()
                .map(|i| (i, false))
                .collect()
        };
        if selected.is_empty() {
            self.message = "Etkin proje yok.".into();
            return;
        }
        self.start(ctx, move |stop, report| {
            let dir = root()?;
            let _guard = lock(&dir)?;
            let file = dir.join(FILE);
            plan.save(&file)?;
            let mut failed = 0;
            let mut success = 0;
            for (n, &(index, upload)) in selected.iter().enumerate() {
                let direction = if upload || matches!(op, Op::Send(_) | Op::Inspect | Op::Init) {
                    "Gönder"
                } else {
                    "İndir"
                };
                if stop.load(Ordering::Acquire) {
                    break;
                }
                let p = &plan.git.projects[index];
                report(Event::Progress(
                    None,
                    format!(
                        "Git · {direction} · {} / {} · {}",
                        n + 1,
                        selected.len(),
                        p.repo
                    ),
                ));
                let path = Path::new(&p.folder.to_lowercase()).to_owned();
                let result = if dirty
                    .iter()
                    .any(|f| Path::new(&f.to_string_lossy().to_lowercase()).starts_with(&path))
                {
                    Err("Önce Notepad. içindeki değişiklikleri kaydedin.".into())
                } else if upload {
                    sync::scheduled_send(p, index, stop)
                } else if matches!(op, Op::Scheduled) {
                    sync::execute(p, index, &Op::Download, stop)
                } else {
                    sync::execute(p, index, &op, stop)
                };
                let ok = result.is_ok();
                let detail = match result {
                    Ok(sync::Report::Review(view)) => return Ok(Outcome::Compare(view)),
                    Ok(sync::Report::Done(s)) => {
                        success += 1;
                        s
                    }
                    Err(e) => {
                        failed += 1;
                        e
                    }
                };
                let log = Log {
                    name: format!("Git · {direction} · {} · {}", p.repo, p.branch),
                    stamp: stamp(now_local()),
                    success: ok,
                    detail,
                };
                plan.git.projects[index].last = Some(log.clone());
                plan.record(None, log);
                plan.save(&file)?;
            }
            let message = if selected.len() == 1 && success + failed == 1 {
                plan.git.projects[selected[0].0]
                    .last
                    .as_ref()
                    .map(|l| l.detail.clone())
                    .unwrap_or_default()
            } else {
                format!(
                    "Git · {success} başarılı · {failed} hata · {} atlandı",
                    selected.len() - failed - success
                )
            };
            Ok(Outcome::Run(Box::new(plan), message))
        });
    }
}
