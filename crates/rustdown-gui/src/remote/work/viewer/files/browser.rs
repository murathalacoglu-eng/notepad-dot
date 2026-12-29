use super::{BTreeSet, Entry, Instant, PathBuf, Result, egui, err, mpsc, transfer};
use std::{fs, path::Path};
#[derive(Clone)]
pub(super) enum Edit {
    Create(String),
    Rename(String, String),
    Delete(Vec<String>),
}
#[derive(Default)]
#[allow(clippy::struct_excessive_bools)] // Independent view and interaction flags.
pub(super) struct Pane {
    pub initial: Option<String>,
    pub view: super::settings::Location,
    pub mode: Option<bool>,
    pub focus_edit: bool,
    pub cursor: Option<usize>,
    pub seek: Option<usize>,
    pub typing: String,
    pub typed: Option<Instant>,
    pub different: BTreeSet<usize>,
    pub differences_only: bool,
    pub dirty: bool,
    pub focus: Option<egui::Id>,
    pub path: String,
    pub address: String,
    pub filter: String,
    pub entries: Vec<Entry>,
    pub rows: Vec<usize>,
    pub selected: BTreeSet<usize>,
    pub anchor: Option<usize>,
    pub sort: usize,
    pub desc: bool,
    pub back: Vec<String>,
    pub forward: Vec<String>,
}
impl Pane {
    pub fn enter(&mut self, path: &str) {
        if self.path != path {
            if !self.path.is_empty() {
                if self.back.last().is_some_and(|s| s == path) {
                    self.back.pop();
                    self.forward.push(self.path.clone());
                } else {
                    if self.forward.last().is_some_and(|s| s == path) {
                        self.forward.pop();
                    } else {
                        self.forward.clear();
                    }
                    self.back.push(self.path.clone());
                }
            }
            self.selected.clear();
            self.cursor = None;
            self.seek = None;
            self.mode = None;
            self.path = path.into();
            self.view.recent.retain(|s| s != path);
            self.view.recent.insert(0, path.into());
            self.view.recent.truncate(10);
            self.filter.clear();
        }
        self.address = super::navigation::display(path);
    }
    pub fn replace(&mut self, entries: Vec<Entry>) {
        let names = self
            .selected
            .iter()
            .map(|i| self.entries[*i].name.clone())
            .collect::<std::collections::HashSet<_>>();
        self.entries = entries;
        self.selected = self
            .entries
            .iter()
            .enumerate()
            .filter_map(|(i, e)| names.contains(&e.name).then_some(i))
            .collect();
        self.different.clear();
        self.dirty = true;
        self.order();
    }
    pub fn order(&mut self) {
        self.anchor = None;
        self.cursor = None;
        self.seek = None;
        let by = self.sort;
        let desc = self.desc;
        let filter = fold(&self.filter);
        let pattern = filter
            .contains(['*', '?'])
            .then(|| filter.chars().collect::<Vec<_>>());
        self.rows = (0..self.entries.len())
            .filter(|i| {
                let e = &self.entries[*i];
                (self.view.hidden || !(e.hidden || e.name.starts_with('.')))
                    && (!self.differences_only || self.different.contains(i))
                    && (filter.is_empty() || {
                        let s = fold(&e.name);
                        pattern
                            .as_ref()
                            .map_or_else(|| s.contains(&filter), |p| wildcard(p, &s))
                    })
            })
            .collect();
        let visible = self
            .rows
            .iter()
            .copied()
            .collect::<std::collections::HashSet<_>>();
        self.selected.retain(|n| visible.contains(n));
        self.rows.sort_by_cached_key(|i| {
            let e = &self.entries[*i];
            (
                !e.dir,
                match by {
                    1 => e.size,
                    3 => e.modified,
                    _ => 0,
                },
                if by == 2 { e.kind() } else { String::new() },
                e.name.to_lowercase(),
            )
        });
        if desc {
            let n = self.rows.partition_point(|i| self.entries[*i].dir);
            self.rows[..n].reverse();
            self.rows[n..].reverse();
        }
    }
    pub fn select(&mut self, pos: usize, m: egui::Modifiers) {
        self.cursor = Some(pos);
        if !m.command && !m.ctrl {
            self.selected.clear();
        }
        if m.shift
            && let Some(a) = self.anchor
        {
            self.selected
                .extend(self.rows[a.min(pos)..=a.max(pos)].iter().copied());
        } else {
            self.anchor = Some(pos);
            if !self.selected.insert(self.rows[pos]) {
                self.selected.remove(&self.rows[pos]);
            }
        }
    }
    pub fn chosen(&self) -> Vec<Entry> {
        self.selected
            .iter()
            .map(|i| self.entries[*i].clone())
            .collect()
    }
    pub fn local_paths(&self) -> Vec<PathBuf> {
        self.selected
            .iter()
            .map(|i| Path::new(&self.path).join(&self.entries[*i].name))
            .collect()
    }
    pub fn parent(&self, remote: bool) -> Option<String> {
        if remote {
            if self.path.len() < 2 {
                return None;
            }
            let path = self.path.rsplit_once('/')?.0;
            Some(if path.is_empty() {
                "/".into()
            } else {
                path.into()
            })
        } else {
            Path::new(&self.path)
                .parent()
                .map(|p| p.display().to_string())
        }
    }
}
impl Entry {
    pub fn kind(&self) -> String {
        if self.dir {
            return tr!("Folder", "Klasör").into();
        }
        Path::new(&self.name)
            .extension()
            .and_then(|v| v.to_str())
            .unwrap_or_else(|| tr!("File", "Dosya"))
            .to_uppercase()
    }
}
type LocalResult = mpsc::Receiver<Result<(String, Vec<Entry>)>>;
#[allow(clippy::struct_excessive_bools)] // Focus, comparison and editor state are independent.
pub(super) struct Browser {
    pub local: Pane,
    pub remote: Pane,
    pub right: bool,
    pub compare: bool,
    pub only: bool,
    pub density: i8,
    pub props: Option<String>,
    pub edit_focus: bool,
    pub edit_done: Option<bool>,
    pub fraction: f32,
    pub icons: crate::shell_icons::Icons,
    pub dialog: Option<(bool, Edit)>,
    pub hover: Option<(bool, usize, Instant)>,
    pub inbox: Option<LocalResult>,
    pub cut: Option<super::paste::Cut>,
    pub copied: Vec<Entry>,
    pub copied_from: String,
    pub sequence: u32,
}
impl Default for Browser {
    fn default() -> Self {
        Self {
            local: Pane::default(),
            remote: Pane::default(),
            right: true,
            compare: false,
            only: false,
            density: 0,
            props: None,
            edit_focus: false,
            edit_done: None,
            fraction: 0.5,
            icons: crate::shell_icons::Icons::types(),
            dialog: None,
            hover: None,
            inbox: None,
            cut: None,
            copied: Vec::new(),
            copied_from: String::new(),
            sequence: 0,
        }
    }
}
fn edit_local(dir: &Path, edit: Edit) -> Result<()> {
    let path = |name: &str| -> Result<PathBuf> {
        transfer::validate(name)?;
        Ok(dir.join(name))
    };
    match edit {
        Edit::Create(name) => fs::create_dir(path(&name)?).map_err(err)?,
        Edit::Rename(from, to) => {
            let dest = path(&to)?;
            if dest.try_exists().map_err(err)? {
                return Err(tr!("Already exists", "Zaten var").into());
            }
            fs::rename(path(&from)?, dest).map_err(err)?;
        }
        Edit::Delete(names) => {
            for name in names {
                let file = path(&name)?;
                if transfer::check_local(&file)?.is_dir() {
                    fs::remove_dir(file)
                } else {
                    fs::remove_file(file)
                }
                .map_err(err)?;
            }
        }
    }
    Ok(())
}
fn local(path: String, edit: Option<Edit>) -> Result<(String, Vec<Entry>)> {
    let dir = Path::new(&path);
    if !dir.is_absolute() || path.starts_with(r"\\.\") {
        return Err(tr!("Use an absolute path", "Tam yol girin").into());
    }
    if let Some(edit) = edit {
        edit_local(dir, edit)?;
    }
    let mut entries = Vec::new();
    for row in fs::read_dir(dir).map_err(err)? {
        let row = row.map_err(err)?;
        let Ok(meta) = row.metadata() else {
            continue;
        };
        let Ok(name) = row.file_name().into_string() else {
            continue;
        };
        entries.push(Entry {
            name,
            dir: meta.is_dir(),
            size: meta.len(),
            modified: transfer::modified(&meta),
            hidden: std::os::windows::fs::MetadataExt::file_attributes(&meta) & 2 != 0,
        });
    }
    Ok((path, entries))
}
impl Browser {
    pub fn ensure(&mut self) {
        if self.local.path.is_empty() && self.inbox.is_none() {
            if let Some(path) = self.local.initial.take() {
                self.load(path, None);
                return;
            }
            let path = dirs::desktop_dir()
                .or_else(dirs::home_dir)
                .unwrap_or_else(|| PathBuf::from("C:\\"));
            self.load(path.display().to_string(), None);
        }
    }
    pub fn refresh(&mut self) {
        if !self.local.path.is_empty() {
            self.load(self.local.path.clone(), None);
        }
    }
    pub fn load(&mut self, path: String, edit: Option<Edit>) {
        if self.inbox.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.inbox = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(local(path, edit));
        });
    }
    pub fn poll(&mut self, ctx: &egui::Context) -> Result<()> {
        let Some(rx) = &self.inbox else {
            return Ok(());
        };
        let result = rx.try_recv();
        if matches!(result, Err(mpsc::TryRecvError::Empty)) {
            ctx.request_repaint_after(std::time::Duration::from_millis(60));
            return Ok(());
        }
        self.inbox = None;
        let (path, entries) = result.map_err(err)??;
        self.local.enter(&path);
        self.local.replace(entries);
        Ok(())
    }
}
pub(super) fn fold(s: &str) -> String {
    s.replace(['İ', 'ı'], "i").to_lowercase()
}
fn wildcard(pattern: &[char], s: &str) -> bool {
    let chars: Vec<_> = s.chars().collect();
    let (mut i, mut j, mut resume, mut star) = (0, 0, 0, None);
    while i < chars.len() {
        match pattern.get(j) {
            Some('*') => {
                j += 1;
                star = Some(j);
                resume = i;
            }
            Some(c) if *c == '?' || *c == chars[i] => {
                i += 1;
                j += 1;
            }
            _ => {
                let Some(next) = star else { return false };
                resume += 1;
                i = resume;
                j = next;
            }
        }
    }
    pattern[j..].iter().all(|c| *c == '*')
}
impl Browser {
    pub fn reconcile(&mut self) {
        if !self.local.dirty && !self.remote.dirty {
            return;
        }
        self.local.dirty = false;
        self.remote.dirty = false;
        compute(&mut self.local, &self.remote, self.compare, self.only);
        compute(&mut self.remote, &self.local, self.compare, self.only);
    }
}
fn compute(p: &mut Pane, other: &Pane, compare: bool, only: bool) {
    p.different.clear();
    if compare {
        let names: std::collections::HashMap<_, _> = other
            .entries
            .iter()
            .map(|e| (e.name.to_lowercase(), e))
            .collect();
        for (i, e) in p.entries.iter().enumerate() {
            if names.get(&e.name.to_lowercase()).is_none_or(|o| {
                e.dir != o.dir
                    || (!e.dir && (e.size != o.size || e.modified.abs_diff(o.modified) > 2000))
            }) {
                p.different.insert(i);
            }
        }
    }
    if p.differences_only || only {
        p.differences_only = compare && only;
        p.order();
    }
}
