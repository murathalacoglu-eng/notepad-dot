//! File management is isolated from editor undo and from the FTP dispatcher.
use super::{
    Hash, Progress, Result, RustdownApp, err, local_name,
    server::{
        Decision,
        batch::{existing_local, linked, local_hash},
        conflict::{backup, local_time, numbered},
        windows_component,
    },
};
use eframe::egui;
use std::{
    fs,
    io::Seek as _,
    path::{Path, PathBuf},
    sync::{Arc, atomic::Ordering::Relaxed, mpsc},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Copy,
    Move,
    Link,
    Choose,
    Upload,
    Download,
    Invalid,
}
impl Kind {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Copy => tr!("Copy", "Kopyala"),
            Self::Move => tr!("Move", "Taşı"),
            Self::Link => tr!("Create shortcut", "Kısayol oluştur"),
            Self::Choose => tr!("Choose action", "İşlem seç"),
            Self::Upload => tr!("Upload", "Yükle"),
            Self::Download => tr!("Download", "İndir"),
            Self::Invalid => tr!("Invalid target", "Geçersiz hedef"),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Task {
    pub paths: Vec<PathBuf>,
    pub dir: PathBuf,
    pub kind: Kind,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Request {
    Transfer(Task),
    Create(PathBuf, bool),
    #[cfg(windows)]
    NewTable(PathBuf, Option<String>),
    Created(PathBuf, Option<String>),
    Remove(Vec<PathBuf>, bool),
    Properties(PathBuf),
    Navigate(PathBuf),
    History(bool),
    Undo(bool),
    Favorite(PathBuf),
    Terminal(PathBuf),
}
#[derive(Clone, Default, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(crate) struct Places {
    pub links: Vec<super::links::Link>,
    pub favorites: Vec<PathBuf>,
    pub view: crate::explorer_ui::navigation::View,
    pub delay_ms: u16,
    pub remote: std::collections::HashMap<String, Vec<String>>,
    pub remote_tags:
        std::collections::HashMap<String, std::collections::HashMap<String, FavoriteInfo>>,
    pub expanded: Vec<PathBuf>,
    pub recent: Vec<PathBuf>,
    pub sessions: std::collections::HashMap<String, Location>,
    pub account: Option<String>,
}
#[derive(Clone, Default, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(crate) struct FavoriteInfo {
    pub label: String,
    pub group: String,
    pub pinned: bool,
}
#[derive(Clone, Default, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(crate) struct Location {
    pub dir: String,
    pub expanded: Vec<String>,
    pub selected: Option<String>,
    pub offset: u32,
}

pub(crate) fn delay(ms: u16) -> u16 {
    if ms == 0 { 700 } else { ms.clamp(250, 2000) }
}
pub(crate) fn same_drive(a: &Path, b: &Path) -> bool {
    a.components()
        .next()
        .zip(b.components().next())
        .is_some_and(|(a, b)| a.as_os_str().eq_ignore_ascii_case(b.as_os_str()))
}
pub(crate) fn drag_kind(path: &Path, dir: &Path, m: egui::Modifiers, right: bool) -> Kind {
    if dir.starts_with(path) {
        Kind::Invalid
    } else if right {
        Kind::Choose
    } else if m.alt {
        Kind::Link
    } else if m.ctrl || (!m.shift && !same_drive(path, dir)) {
        Kind::Copy
    } else if path.parent() == Some(dir) {
        Kind::Invalid
    } else {
        Kind::Move
    }
}
fn unique(path: &Path) -> Result<PathBuf> {
    let name = local_name(path)?;
    (2..=10000)
        .map(|n| path.with_file_name(numbered(name, n)))
        .find(|p| matches!(p.try_exists(), Ok(false)))
        .ok_or_else(|| name.to_owned())
}
fn guard(src: &Path, dir: &Path) -> Result<()> {
    if !src.is_absolute()
        || !dir.is_absolute()
        || !existing_local(dir, true)?
        || linked(&fs::symlink_metadata(src).map_err(err)?)
    {
        return Err(src.display().to_string());
    }
    let real = fs::canonicalize(src).map_err(err)?;
    let folder = fs::canonicalize(dir).map_err(err)?;
    if folder.starts_with(&real)
        || folder
            .to_string_lossy()
            .to_lowercase()
            .starts_with(&format!("{}\\", real.to_string_lossy().to_lowercase()))
        || real
            .to_string_lossy()
            .eq_ignore_ascii_case(&folder.to_string_lossy())
    {
        return Err(Kind::Invalid.label().into());
    }
    Ok(())
}

#[derive(Default)]
struct Report {
    created: Vec<(PathBuf, Option<Hash>)>,
    moved: Vec<(PathBuf, PathBuf)>,
    irreversible: bool,
}
#[cfg(windows)]
fn shell(src: &Path, dest: Option<&Path>) -> Result<()> {
    use std::os::windows::process::CommandExt as _;
    let mut cmd = std::process::Command::new("powershell.exe");
    cmd.creation_flags(0x0800_0000)
        .args(["-NoProfile", "-NonInteractive", "-Command"])
        .env("NP_SRC", src);
    if let Some(to) = dest {
        cmd.env("NP_DEST",to).arg("$ErrorActionPreference='Stop'; $l=(New-Object -ComObject WScript.Shell).CreateShortcut($env:NP_DEST); $l.TargetPath=$env:NP_SRC; $l.Save()");
    } else {
        cmd.arg("$ErrorActionPreference='Stop'; $f=Get-Item -LiteralPath $env:NP_SRC -Force; (New-Object -ComObject Shell.Application).Namespace((Split-Path -LiteralPath $f.FullName)).ParseName($f.Name).InvokeVerb('properties'); Start-Sleep -Seconds 2");
    }
    let output = cmd.output().map_err(err)?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).into_owned())
    }
}
#[cfg(not(windows))]
fn shell(_src: &Path, _dest: Option<&Path>) -> Result<()> {
    Err("Windows".into())
}

fn rename(src: &Path, dst: &Path) -> Result<()> {
    #[cfg(windows)]
    return crate::win_ffi::explorer_operation(src, Some(dst)).map_err(err);
    #[cfg(not(windows))]
    if dst.try_exists().map_err(err)? {
        Err(dst.display().to_string())
    } else {
        fs::rename(src, dst).map_err(err)
    }
}
fn transfer(t: &Task, p: &Progress) -> Result<Report> {
    let mut report = Report::default();
    let mut stack = Vec::new();
    let mut dirs = Vec::new();
    let mut files = Vec::new();
    let moving = t.kind == Kind::Move;
    let mut targets = std::collections::HashSet::new();
    for src in &t.paths {
        p.check()?;
        guard(src, &t.dir)?;
        local_name(src)?;
    }
    for src in &t.paths {
        p.check()?;
        let mut dst = t.dir.join(local_name(src)?);
        if t.kind == Kind::Link {
            dst = t.dir.join(format!("{}.lnk", local_name(src)?));
            if dst.try_exists().map_err(err)? {
                dst = unique(&dst)?;
            }
            shell(src, Some(&dst))?;
            report
                .created
                .push((dst.clone(), Some(local_hash(&dst, p)?)));
            continue;
        }
        if src == &dst
            || src
                .parent()
                .is_some_and(|s| fs::canonicalize(s).ok() == fs::canonicalize(&t.dir).ok())
        {
            if moving {
                continue;
            }
            dst = unique(&dst)?;
        }
        if !targets.insert(dst.to_string_lossy().to_lowercase()) {
            return Err(dst.display().to_string());
        }
        if moving && same_drive(src, &dst) && !dst.try_exists().map_err(err)? {
            rename(src, &dst)?;
            report.moved.push((src.clone(), dst));
            continue;
        }
        stack.push((src.clone(), dst));
    }
    while let Some((src, dst)) = stack.pop() {
        p.check()?;
        let meta = fs::symlink_metadata(&src).map_err(err)?;
        if linked(&meta) {
            return Err(src.display().to_string());
        }
        if meta.is_dir() {
            p.conflicts.bulk.store(true, Relaxed);
            let exists = existing_local(&dst, true)?;
            for entry in fs::read_dir(&src).map_err(err)? {
                let child = entry.map_err(err)?;
                stack.push((child.path(), dst.join(child.file_name())));
            }
            dirs.push((src, dst, exists));
        } else if meta.is_file() {
            let exists = existing_local(&dst, false)?;
            if exists {
                p.conflicts.count.fetch_add(1, Relaxed);
            }
            files.push((src, dst, exists));
        }
    }
    p.total.store(files.len(), Relaxed);
    for (_, dir, exists) in &dirs {
        p.check()?;
        if !exists {
            fs::create_dir(dir).map_err(err)?;
            report.created.push((dir.clone(), None));
        }
    }
    for (src, mut dst, exists) in files {
        p.check()?;
        let mut choice = Decision::Replace;
        if exists {
            let len = |path: &Path| fs::metadata(path).ok().map(|m| m.len());
            choice = p.decide(
                &src.display().to_string(),
                &dst.display().to_string(),
                (local_time(&src), local_time(&dst)),
                (len(&src), len(&dst)),
            )?;
            if choice == Decision::Skip {
                p.completed.fetch_add(1, Relaxed);
                continue;
            }
            if choice == Decision::Both {
                dst = unique(&dst)?;
            }
        }
        let base = if exists && choice != Decision::Both {
            Some(local_hash(&dst, p)?)
        } else {
            None
        };
        let mut temp = tempfile::NamedTempFile::new_in(dst.parent().ok_or("path")?).map_err(err)?;
        let input = fs::File::open(&src).map_err(err)?;
        let stamp = input.metadata().map_err(err)?.modified().ok();
        let hash = p.copy(input, &mut temp)?;
        temp.as_file().sync_all().map_err(err)?;
        temp.as_file_mut().rewind().map_err(err)?;
        if p.copy(temp.as_file_mut(), std::io::sink())? != hash {
            return Err("SHA-256".into());
        }
        if let Some(time) = stamp {
            temp.as_file().set_modified(time).map_err(err)?;
        }
        if let Some(old) = base {
            if choice == Decision::Different && old == hash {
                p.skip();
                p.completed.fetch_add(1, Relaxed);
                continue;
            }
            if choice == Decision::Backup {
                backup(
                    fs::File::open(&dst).map_err(err)?,
                    &dst.display().to_string(),
                    p,
                )?;
            }
            if !existing_local(&dst, false)? || local_hash(&dst, p)? != old {
                return Err(dst.display().to_string());
            }
            temp.persist(&dst).map_err(err)?;
            report.irreversible = true;
        } else {
            temp.persist_noclobber(&dst).map_err(err)?;
            report.created.push((dst.clone(), Some(hash)));
        }
        if moving {
            report.irreversible = true;
            if local_hash(&src, p)? != hash || local_hash(&dst, p)? != hash {
                return Err("SHA-256".into());
            }
            fs::remove_file(&src).map_err(err)?;
            report.moved.push((src, dst));
        }
        p.completed.fetch_add(1, Relaxed);
    }
    if moving {
        for (dir, _, _) in dirs.into_iter().rev() {
            p.check()?;
            if let Err(e) = fs::remove_dir(dir)
                && e.kind() != std::io::ErrorKind::DirectoryNotEmpty
            {
                return Err(err(e));
            }
            report.irreversible = true;
        }
    }
    Ok(report)
}
fn undo(r: &Report, p: &Progress) -> Result<Report> {
    if r.irreversible {
        return Err(Kind::Invalid.label().into());
    }
    for (src, dst) in &r.moved {
        if src.try_exists().map_err(err)? || !dst.try_exists().map_err(err)? {
            return Err(src.display().to_string());
        }
    }
    for (path, hash) in &r.created {
        if let Some(hash) = hash
            && (!existing_local(path, false)? || local_hash(path, p)? != *hash)
        {
            return Err(format!(
                "{} · {}",
                tr!("File changed", "Dosya değişti"),
                path.display()
            ));
        }
    }
    let mut result = Report::default();
    for (src, dst) in r.moved.iter().rev() {
        rename(dst, src)?;
        result.moved.push((dst.clone(), src.clone()));
    }
    for (path, hash) in r.created.iter().rev() {
        if hash.is_some() {
            fs::remove_file(path)
        } else {
            fs::remove_dir(path)
        }
        .map_err(err)?;
    }
    Ok(result)
}
struct Worker {
    progress: Arc<Progress>,
    rx: mpsc::Receiver<Result<Report>>,
    task: Option<Task>,
    undo: bool,
}
#[derive(Default)]
pub(crate) struct Desktop {
    worker: Option<Worker>,
    undo: Vec<(Task, Report)>,
    redo: Vec<Task>,
    prompt: Option<Request>,
    name: String,
    name_focus: bool,
    name_error: String,
    pub places: Places,
    pub notice: Option<(String, std::time::Instant)>,
}
impl Desktop {
    pub(super) fn stopping(&self) -> bool {
        self.worker.as_ref().is_some_and(|w| {
            w.progress.stop();
            true
        })
    }
    pub(super) fn modal(&self) -> bool {
        self.prompt.is_some()
            || self.worker.as_ref().is_some_and(|w| {
                w.progress
                    .conflicts
                    .pending
                    .lock()
                    .is_ok_and(|p| p.is_some())
            })
    }
    fn launch(
        &mut self,
        ctx: &egui::Context,
        task: Option<Task>,
        is_undo: bool,
        run: impl FnOnce(&Progress) -> Result<Report> + Send + 'static,
    ) {
        let mut progress = Progress::default();
        progress.conflicts.ui = Some(ctx.clone());
        let p = Arc::new(progress);
        let progress = p.clone();
        let repaint = ctx.clone();
        let (tx, rx) = mpsc::channel();
        self.worker = Some(Worker {
            progress,
            rx,
            task,
            undo: is_undo,
        });
        std::thread::spawn(move || {
            let _ = tx.send(run(&p));
            repaint.request_repaint();
        });
    }
    pub(super) fn dialog(&mut self, ctx: &egui::Context) -> Option<Request> {
        if let Some(w) = &self.worker
            && super::ui::conflict_sheet(ctx, &w.progress, None)
        {
            return None;
        }
        let mut req = self.prompt.take()?;
        let create = match &req {
            Request::Create(dir, folder) => Some((dir, *folder, false, None)),
            #[cfg(windows)]
            Request::NewTable(dir, group) => Some((dir, false, true, group.clone())),
            _ => None,
        };
        if let Some((dir, folder, table, group)) = create {
            let title = if table {
                tr!("New table", "Yeni tablo")
            } else if folder {
                tr!("New folder", "Yeni klasör")
            } else {
                tr!("New file", "Yeni dosya")
            };
            let mut enter = false;
            let choice = crate::dialog::show(
                ctx,
                "desktop_create",
                title,
                |ui| {
                    let target = crate::explorer_fs::display_path(dir);
                    let destination = group.as_ref().map_or(target, |g| {
                        let root = tr!("Notes", "Notlar");
                        if g.is_empty() {
                            root.to_owned()
                        } else {
                            format!("{root} / {g}")
                        }
                    });
                    crate::dialog::location(ui, &destination);
                    crate::dialog::field_label(
                        ui,
                        if table {
                            tr!("Table name", "Tablo adı")
                        } else if folder {
                            tr!("Folder name", "Klasör adı")
                        } else {
                            tr!("File name", "Dosya adı")
                        },
                    );
                    enter = crate::explorer_ui::name_input(
                        ui,
                        &mut self.name,
                        std::mem::take(&mut self.name_focus),
                    );
                    if !self.name_error.is_empty() {
                        ui.colored_label(ui.visuals().error_fg_color, &self.name_error);
                    }
                },
                &[
                    (tr!("Create", "Oluştur"), crate::dialog::Role::Primary),
                    (tr!("Cancel", "İptal"), crate::dialog::Role::Secondary),
                ],
                Some(1),
            );
            if choice == Some(1) {
                return None;
            }
            if enter || choice == Some(0) {
                match create_entry(dir, &self.name, folder, table) {
                    Ok(path) => return Some(Request::Created(path, group)),
                    Err(msg) => {
                        self.name_error = msg;
                        self.name_focus = true;
                    }
                }
            }
            self.prompt = Some(req);
            return None;
        }
        use crate::dialog::{self, Role};
        match &mut req {
            Request::Transfer(t) => {
                let choice = dialog::show(
                    ctx,
                    "desktop_transfer",
                    tr!("Drop here", "Buraya bırak"),
                    |ui| {
                        dialog::location(ui, &crate::explorer_fs::display_path(&t.dir));
                    },
                    &[
                        (Kind::Move.label(), Role::Secondary),
                        (Kind::Copy.label(), Role::Secondary),
                        (Kind::Link.label(), Role::Secondary),
                        (tr!("Cancel", "İptal"), Role::Secondary),
                    ],
                    Some(3),
                );
                if let Some(i) = choice {
                    t.kind = *[Kind::Move, Kind::Copy, Kind::Link].get(i)?;
                    return Some(req);
                }
            }
            Request::Remove(paths, permanent) => {
                let title = if *permanent {
                    tr!("Delete permanently?", "Kalıcı olarak silinsin mi?")
                } else {
                    tr!(
                        "Move to Recycle Bin?",
                        "Geri Dönüşüm Kutusu’na taşınsın mı?"
                    )
                };
                let choice = dialog::show(
                    ctx,
                    "desktop_remove",
                    title,
                    |ui| {
                        ui.strong(format!("{} {}", paths.len(), tr!("items", "öğe")));
                        egui::ScrollArea::vertical()
                            .max_height(140.)
                            .show(ui, |ui| {
                                for p in paths.iter() {
                                    ui.add(
                                        egui::Label::new(crate::explorer_fs::display_path(p))
                                            .truncate(),
                                    )
                                    .on_hover_text(p.display().to_string());
                                }
                            });
                    },
                    &[
                        (tr!("Delete", "Sil"), Role::Destructive),
                        (tr!("Cancel", "İptal"), Role::Secondary),
                    ],
                    Some(1),
                );
                if let Some(action) = choice {
                    if action == 0 {
                        let paths = paths.clone();
                        let permanent = *permanent;
                        self.launch(ctx, None, false, move |p| {
                            for file in paths {
                                p.check()?;
                                if permanent {
                                    if file.file_name().is_none() || !file.is_absolute() {
                                        return Err("path".into());
                                    }
                                    if fs::symlink_metadata(&file).map_err(err)?.is_dir() {
                                        fs::remove_dir_all(file)
                                    } else {
                                        fs::remove_file(file)
                                    }
                                    .map_err(err)?;
                                } else {
                                    #[cfg(windows)]
                                    crate::win_ffi::explorer_operation(&file, None).map_err(err)?;
                                }
                            }
                            Ok(Report::default())
                        });
                    }
                    return None;
                }
            }
            _ => return None,
        }
        self.prompt = Some(req);
        None
    }
}
#[test]
#[cfg(windows)]
fn local_creation_checks_names_and_formats() -> Result<()> {
    let tmp = tempfile::tempdir().map_err(err)?;
    let dir = tmp.path();
    let a = create_entry(dir, "Ornek", false, true)?;
    assert_eq!(a, dir.join("Ornek.table"));
    assert_eq!(suggestion(dir, "Ornek", ".table", false), "Ornek (2)");
    assert!(crate::tab::Tab::from_path(a).map_err(err)?.sheet.is_some());
    assert!(create_entry(dir, "Ornek.table", false, true).is_err());
    assert!(create_entry(dir, "../test", false, false).is_err());
    let b = create_entry(dir, "Yeni.txt", false, false)?;
    assert!(b.is_file());
    assert!(create_entry(dir, "Yeni.txt", false, false).is_err());
    Ok(())
}
fn suggestion(dir: &Path, stem: &str, ext: &str, show_ext: bool) -> String {
    let mut name = stem.to_string();
    for n in 2..=1000 {
        if !dir.join(format!("{name}{ext}")).exists() {
            break;
        }
        name = format!("{stem} ({n})");
    }
    if show_ext {
        name.push_str(ext);
    }
    name
}
fn create_entry(dir: &Path, name: &str, folder: bool, table: bool) -> Result<PathBuf> {
    if !windows_component(name) {
        return Err(tr!("Invalid file name", "Geçersiz dosya adı").into());
    }
    let mut path = dir.join(name);
    if table
        && !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("table"))
    {
        path = dir.join(format!("{name}.table"));
    }
    if path.try_exists().map_err(err)? {
        return Err(tr!(
            "This name is already in use.",
            "Bu ad zaten kullanılıyor. Başka bir ad girin."
        )
        .into());
    }
    #[cfg(windows)]
    if !folder && crate::notes::is_table(&path) {
        if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("nptab"))
        {
            return Err("Yeni tablolar için .table kullanın.".into());
        }
        crate::sheets::create_at(&path)?;
        return Ok(path);
    }
    crate::explorer_fs::create_named(&path, folder).map_err(err)?;
    Ok(path)
}
impl RustdownApp {
    pub(crate) fn manage(&mut self, ctx: &egui::Context, req: Request) {
        let d = &mut self.remote.desktop;
        if d.worker.is_some() {
            self.tab_mut().error = Some(tr!("Transfer in progress", "Aktarım sürüyor").into());
            return;
        }
        match req {
            Request::Created(path, group) => {
                if let Some(tree) = &mut self.explorer.tree {
                    tree.refresh_all();
                }
                if path.is_dir() {
                    self.explorer.nav.request(ctx, path, None);
                } else {
                    if crate::notes::contains(&path) {
                        self.explorer.note_query.clear();
                        if let Some(g) = group
                            && let Some(key) = path.file_name().and_then(|n| n.to_str())
                        {
                            self.explorer.note_groups.assign(key, &g);
                            self.save_preferences();
                        }
                        self.explorer.notes.refresh();
                    }
                    self.open_path(path);
                    ctx.request_repaint();
                }
            }
            Request::Navigate(dir) => self.explorer.nav.request(ctx, dir, None),
            Request::History(back) => self.explorer.nav.history(ctx, back),
            Request::Favorite(path) => {
                crate::explorer_ui::navigation::toggle(&mut d.places, path);
                self.save_preferences();
            }
            Request::Terminal(dir) => {
                #[cfg(windows)]
                self.open_terminal_in(ctx, dir);
                #[cfg(not(windows))]
                drop(dir);
            }
            Request::Properties(src) => {
                std::thread::spawn(move || {
                    let _ = shell(&src, None);
                });
            }
            Request::Undo(false) => {
                if let Some((task, r)) = d.undo.pop() {
                    d.launch(ctx, Some(task), true, move |p| undo(&r, p));
                }
            }
            Request::Undo(true) => {
                if let Some(t) = d.redo.pop() {
                    self.manage(ctx, Request::Transfer(t));
                }
            }
            Request::Transfer(t) if matches!(t.kind, Kind::Copy | Kind::Move | Kind::Link) => {
                if self.tabs.iter().any(|tab| {
                    tab.doc.path.as_ref().is_some_and(|path| {
                        (t.kind == Kind::Move
                            && t.paths.iter().any(|src| path.starts_with(src))
                            && (tab.doc.dirty || tab.reader.is_some() || tab.disk.awaits_answer()))
                            || (tab.doc.dirty
                                && t.paths.iter().any(|src| {
                                    src.file_name()
                                        .is_some_and(|n| path.starts_with(t.dir.join(n)))
                                }))
                    })
                }) {
                    self.tab_mut().error = Some(
                        tr!(
                            "Save or close affected documents first",
                            "Önce ilgili belgeleri kaydedin veya kapatın"
                        )
                        .into(),
                    );
                    return;
                }
                d.launch(ctx, Some(t.clone()), false, move |p| transfer(&t, p));
            }
            Request::Remove(ref files, _)
                if self.tabs.iter().any(|tab| {
                    tab.doc
                        .path
                        .as_ref()
                        .is_some_and(|p| files.iter().any(|f| p.starts_with(f)))
                }) =>
            {
                self.tab_mut().error = Some(
                    tr!(
                        "Close affected documents first",
                        "Önce ilgili belgeleri kapatın"
                    )
                    .into(),
                );
            }
            _ => {
                d.name_focus = true;
                d.name_error.clear();
                d.name = match &req {
                    Request::Create(dir, true) => {
                        suggestion(dir, tr!("New folder", "Yeni klasör"), "", false)
                    }
                    Request::Create(dir, false) => {
                        suggestion(dir, tr!("New file", "Yeni dosya"), ".txt", true)
                    }
                    #[cfg(windows)]
                    Request::NewTable(dir, _) => {
                        suggestion(dir, tr!("Table", "Tablo"), ".table", false)
                    }
                    _ => String::new(),
                };
                d.prompt = Some(req);
            }
        }
    }
    pub(crate) fn desktop_frame(&mut self, ctx: &egui::Context) {
        let d = &mut self.remote.desktop;
        if let Some((msg, start)) = &d.notice {
            if start.elapsed().as_secs() < 5 {
                egui::Area::new(egui::Id::new("local_summary"))
                    .anchor(egui::Align2::RIGHT_BOTTOM, [-16., -40.])
                    .show(ctx, |ui| {
                        egui::Frame::popup(ui.style()).show(ui, |ui| {
                            ui.label(msg);
                        });
                    });
                ctx.request_repaint_after(std::time::Duration::from_secs(1));
            } else {
                d.notice = None;
            }
        }
        let Some(w) = d.worker.take() else {
            return;
        };
        let result = match w.rx.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => {
                let progress = &w.progress;
                egui::Area::new(egui::Id::new("local_transfer"))
                    .anchor(egui::Align2::RIGHT_BOTTOM, [-16., -40.])
                    .show(ctx, |ui| {
                        egui::Frame::popup(ui.style()).show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(format!(
                                    "{}  {} / {}",
                                    tr!("Files", "Dosyalar"),
                                    progress.completed.load(Relaxed),
                                    progress.total.load(Relaxed)
                                ));
                                if ui
                                    .button(if progress.paused.load(Relaxed) {
                                        "▶"
                                    } else {
                                        "Ⅱ"
                                    })
                                    .clicked()
                                {
                                    progress.paused.fetch_xor(true, Relaxed);
                                }
                                if ui.button(tr!("Cancel", "İptal")).clicked() {
                                    progress.stop();
                                }
                            });
                        });
                    });
                d.worker = Some(w);
                ctx.request_repaint_after(std::time::Duration::from_millis(125));
                return;
            }
            Err(_) => Err(tr!("Operation failed", "İşlem başarısız").into()),
        };
        if let Some(t) = &mut self.explorer.tree {
            t.refresh_all();
        }
        match result {
            Err(e) => {
                self.tab_mut().error = Some(e);
            }
            Ok(report) => {
                for (from, to) in &report.moved {
                    for tab in &mut self.tabs {
                        if let Some(path) = &tab.doc.path
                            && let Ok(rest) = path.strip_prefix(from)
                        {
                            tab.doc.path = Some(if rest.as_os_str().is_empty() {
                                to.clone()
                            } else {
                                to.join(rest)
                            });
                            tab.doc.image_uri_scheme =
                                crate::default_image_uri_scheme(tab.doc.path.as_deref());
                            tab.reset_disk_sync_state();
                        }
                    }
                    for path in &mut self.recent_files {
                        if let Ok(rest) = path.strip_prefix(from) {
                            *path = if rest.as_os_str().is_empty() {
                                to.clone()
                            } else {
                                to.join(rest)
                            };
                        }
                    }
                }
                d.notice = Some((
                    format!(
                        "✓ {}  ·  {} {}",
                        tr!("Completed", "Tamamlandı"),
                        tr!("Skipped", "Atlandı"),
                        w.progress.conflicts.skipped.load(Relaxed)
                    ),
                    std::time::Instant::now(),
                ));
                if let Some(task) = w.task {
                    let recent = &mut d.places.recent;
                    recent.retain(|p| p != &task.dir);
                    recent.insert(0, task.dir.clone());
                    recent.truncate(8);
                    if w.undo {
                        d.redo.push(task);
                    } else {
                        if task.kind == Kind::Move {
                            crate::explorer_ui::manager::clear_cut(ctx);
                        }
                        d.redo.clear();
                        if report.irreversible {
                            d.undo.clear();
                        } else if !report.created.is_empty() || !report.moved.is_empty() {
                            if d.undo.len() >= 20 {
                                d.undo.remove(0);
                            }
                            d.undo.push((task, report));
                        }
                    }
                }
                self.save_preferences();
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn folder_merges_ignore_nested_duplicates_and_protect_newer_files() -> Result<()> {
        let root = tempfile::tempdir().map_err(err)?;
        let src = root.path().join("source");
        let dest = root.path().join("output");
        let child = dest.join("source");
        fs::create_dir_all(&src).map_err(err)?;
        fs::create_dir_all(&child).map_err(err)?;
        for dir in [&src, &child] {
            for i in 0..12 {
                fs::write(
                    dir.join(format!("{i}.txt")),
                    if dir == &src { "incoming" } else { "old" },
                )
                .map_err(err)?;
            }
        }
        fs::write(child.join("private"), "safe").map_err(err)?;
        let mut p = Progress::default();
        let t = Task {
            dir: dest,
            paths: vec![src.clone()],
            kind: Kind::Copy,
        };
        *p.conflicts.policy.get_mut().map_err(err)? = Some(Decision::Both);
        let report = transfer(&t, &p)?;
        assert_eq!(p.conflicts.count.load(Relaxed), 12);
        assert_eq!(
            fs::read(child.join("11 (2).txt")).map_err(err)?,
            b"incoming"
        );
        assert_eq!(fs::read(child.join("11.txt")).map_err(err)?, b"old");
        undo(&report, &p)?;
        assert!(!child.join("11 (2).txt").exists());
        *p.conflicts.policy.get_mut().map_err(err)? = Some(Decision::Replace);
        assert!(transfer(&t, &p)?.irreversible);
        *p.conflicts.policy.get_mut().map_err(err)? = Some(Decision::Different);
        transfer(&t, &p)?;
        assert_eq!(p.conflicts.skipped.load(Relaxed), 12);
        assert_eq!(fs::read(child.join("private")).map_err(err)?, b"safe");
        assert!(guard(&src, &src).is_err());
        Ok(())
    }
    #[test]
    fn local_move_copy_undo_and_edits() -> Result<()> {
        let root = tempfile::tempdir().map_err(err)?;
        let src = root.path().join("a.txt");
        let dest = root.path().join("out");
        fs::write(&src, "one").map_err(err)?;
        fs::create_dir(&dest).map_err(err)?;
        let p = Progress::default();
        let mut t = Task {
            dir: dest.clone(),
            paths: vec![src.clone()],
            kind: Kind::Move,
        };
        assert_eq!(
            drag_kind(&src, &dest, egui::Modifiers::NONE, false),
            Kind::Move
        );
        assert_eq!(
            drag_kind(&src, &dest, egui::Modifiers::CTRL, false),
            Kind::Copy
        );
        assert_eq!(
            drag_kind(&src, &dest, egui::Modifiers::ALT, false),
            Kind::Link
        );
        let r = transfer(&t, &p)?;
        assert!(!src.exists());
        undo(&r, &p)?;
        assert!(src.exists());
        t.kind = Kind::Copy;
        let r = transfer(&t, &p)?;
        fs::write(dest.join("a.txt"), "changed").map_err(err)?;
        assert!(undo(&r, &p).is_err());
        assert_eq!(fs::read(dest.join("a.txt")).map_err(err)?, b"changed");
        Ok(())
    }
    #[test]
    fn unknown_time_never_overwrites() -> Result<()> {
        let mut p = Progress::default();
        *p.conflicts.policy.get_mut().map_err(err)? = Some(Decision::Newer);
        for (input, want) in [
            ((None, Some(5)), Decision::Skip),
            ((Some(2), Some(2)), Decision::Skip),
            ((Some(4), Some(2)), Decision::Replace),
        ] {
            assert_eq!(p.decide("a", "b", input, (None, None))?, want);
        }
        Ok(())
    }
}
