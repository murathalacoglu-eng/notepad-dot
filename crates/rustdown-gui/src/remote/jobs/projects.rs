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
    last: Option<Log>,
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
            && self.folder == other.folder
    }
    fn validate(&self) -> Result<()> {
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
    pub(super) fn due(&self, now: DateTime) -> bool {
        self.enabled
            && self.projects.iter().any(|p| !p.paused)
            && self.repeat.due(self.hour, self.minute, &self.last, now)
    }
    fn schedule(&self) -> String {
        self.repeat.summary(self.enabled, self.hour, self.minute)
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

#[derive(Default)]
pub(super) struct State {
    pub(super) folder: Option<PathBuf>,
    collapsed: std::collections::BTreeSet<String>,
    pub(super) shown: bool,
    selected: usize,
    filter: String,
    search: String,
    errors: bool,
    form: Option<Form>,
    pending: Option<panel::Action>,
    pub(super) review: Option<Review>,
    dirty: Vec<PathBuf>,
    history: bool,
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
enum Form {
    Rename {
        index: usize,
        name: String,
        focus: bool,
    },
    Edit(Option<usize>, Project),
    Import {
        owner: String,
        group: String,
        text: String,
    },
    Schedule(Repeat, bool, u32, u32),
    Remove(usize),
}
#[derive(Clone)]
pub(super) struct Review {
    index: usize,
    head: String,
    remote: String,
    status: String,
    fingerprints: Vec<String>,
    summary: String,
    message: String,
    blocked: Option<String>,
}
enum Op {
    Download,
    Inspect,
    Send(Review),
}

impl Center {
    pub(super) fn download_git(&mut self, ctx: &Context, only: Option<usize>, now: DateTime) {
        self.git_job(ctx, only, Op::Download, now);
    }
    fn git_job(&mut self, ctx: &Context, only: Option<usize>, op: Op, now: DateTime) {
        if !self.primary || self.broken || self.pending || self.worker.is_some() {
            return;
        }
        let mut plan = self.plan.clone();
        let dirty = self.git.dirty.clone();
        let selected: Vec<_> = plan
            .git
            .projects
            .iter()
            .enumerate()
            .filter(|(i, p)| only.map_or(!p.paused, |index| index == *i))
            .map(|(i, _)| i)
            .collect();
        if selected.is_empty() {
            self.message = "Etkin proje yok.".into();
            return;
        }
        if only.is_none() && plan.git.due(now) {
            plan.git.last = plan.git.repeat.slot(now);
            self.plan.git.last.clone_from(&plan.git.last);
        }
        self.start(ctx, move |stop, report| {
            let dir = root()?;
            let _guard = lock(&dir)?;
            let file = dir.join(FILE);
            plan.save(&file)?;
            let mut failed = 0;
            let mut success = 0;
            for (n, &index) in selected.iter().enumerate() {
                if stop.load(Ordering::Acquire) {
                    break;
                }
                let p = &plan.git.projects[index];
                report(Event::Progress(
                    None,
                    format!("Git · {} / {} · {}", n + 1, selected.len(), p.repo),
                ));
                let path = Path::new(&p.folder.to_lowercase()).to_owned();
                let result = if dirty
                    .iter()
                    .any(|f| Path::new(&f.to_string_lossy().to_lowercase()).starts_with(&path))
                {
                    Err("Önce Notepad. içindeki değişiklikleri kaydedin.".into())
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
                    name: format!("Git · {} · {}", p.repo, p.branch),
                    stamp: stamp(now_local()),
                    success: ok,
                    detail,
                };
                plan.git.projects[index].last = Some(log.clone());
                plan.record(None, log);
                plan.save(&file)?;
            }
            let message = if selected.len() == 1 && success + failed == 1 {
                plan.git.projects[selected[0]]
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
