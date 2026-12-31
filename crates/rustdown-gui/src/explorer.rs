//! Explorer side panel (folder / file tree) on the left.
//!
//! - `explorer_fs.rs`: pure helpers (sorting, filters, listing, names, paths).
//! - `explorer_tree.rs`: the lazy tree model, background listing, watcher.
//! - `explorer_ui.rs`: drawing (header, rows, icons, context menus).
//!
//! This module holds the commands, the app-level state and the glue with
//! tabs, menus and preferences.

use std::{
    path::{Path, PathBuf},
    time::Instant,
};

use eframe::egui::{self, Key, KeyboardShortcut, Modifiers, panel::Side};
use serde::{Deserialize, Serialize};

use crate::{
    RustdownApp,
    commands::AppCommand,
    explorer_fs::{check_text_file, display_path, normalize_root, reveal_in_file_explorer},
    explorer_tree::ExplorerTree,
    explorer_ui,
    tab::TabId,
};

const PANEL_DEFAULT_WIDTH: f32 = 240.0;
const PANEL_MIN_WIDTH: f32 = 160.0;
const PANEL_MAX_WIDTH: f32 = 600.0;

/// Folder tree commands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ExplorerCommand {
    Link(crate::remote::links::Command),
    Handled,
    SaveView,
    Manage(crate::remote::desktop::Request),
    Expand(PathBuf),
    ScrollTo(PathBuf),
    /// File → Open folder… (folder picker).
    OpenFolderDialog,
    SearchInFolder(Option<PathBuf>),
    /// File → Close folder.
    CloseFolder,
    /// View → Explorer.
    TogglePanel,
    ToggleTab(SidebarPage),
    ClearRecent,
    NewNote,
    #[cfg(windows)]
    NewSheet,
    TogglePin,
    /// Show every file, not just Markdown.
    ToggleShowAllFiles,
    ToggleClickPreview,
    /// Re-read every shown folder.
    Refresh,
    CollapseAll,
    ExpandBranch(PathBuf),
    CollapseBranch(PathBuf),
    StopExpansion,
    /// Expand or collapse a folder row.
    ToggleExpanded(PathBuf),
    /// Open a file in a tab (or focus its tab).
    OpenFile(PathBuf),
    /// Reuse a transient tab for single clicks in a file list.
    PreviewFile(PathBuf),
    Download(std::sync::Arc<crate::remote::RemoteItem>, PathBuf),
    Take(std::sync::Arc<crate::remote::RemoteItem>, PathBuf),
    FileAction(PathBuf, FileAction),
    CopyPath(PathBuf),
    CopyFiles(Vec<PathBuf>, bool),
    RevealInFileExplorer(PathBuf),
    RevealTab(TabId),
    /// Re-read one folder.
    RefreshFolder(PathBuf),
}

/// Key bindings for [`ExplorerCommand`]; merged into `commands::shortcut_table`.
pub(crate) fn explorer_shortcuts() -> Vec<(KeyboardShortcut, AppCommand)> {
    vec![(
        KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::E),
        AppCommand::Explorer(ExplorerCommand::TogglePanel),
    )]
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SidebarPage {
    #[default]
    Folders,
    Recent,
    Drafts,
    Notes,
    #[cfg(windows)]
    Ssh,
    #[cfg(windows)]
    Rdp,
    #[cfg(windows)]
    Vnc,
    #[cfg(windows)]
    Browser,
    #[cfg(windows)]
    Database,
    #[cfg(windows)]
    Git,
    #[cfg(windows)]
    Api,
}

impl SidebarPage {
    #[cfg(not(windows))]
    pub(crate) const ALL: [Self; 4] = [Self::Folders, Self::Recent, Self::Drafts, Self::Notes];
    #[cfg(windows)]
    pub(crate) const ALL: [Self; 11] = [
        Self::Folders,
        Self::Recent,
        Self::Drafts,
        Self::Notes,
        Self::Ssh,
        Self::Rdp,
        Self::Vnc,
        Self::Browser,
        Self::Database,
        Self::Git,
        Self::Api,
    ];

    pub(crate) fn rail_title(self) -> &'static str {
        match self {
            Self::Recent => tr!("HISTORY", "GEÇMİŞ"),
            Self::Drafts => tr!("DRAFTS", "TASLAKLAR"),
            Self::Notes => tr!("NOTES", "NOTLAR"),
            Self::Folders => tr!("FOLDERS", "KLASÖRLER"),
            #[cfg(windows)]
            Self::Database => "DB",
            #[cfg(windows)]
            _ => self.title(),
        }
    }
    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Folders => tr!("Folder tree", explorer_ui::PANEL_TITLE),
            Self::Recent => tr!("Recent files", "Son dosyalar"),
            Self::Drafts => tr!("Drafts", "Taslaklar"),
            Self::Notes => tr!("Notes", "Notlar"),
            #[cfg(windows)]
            Self::Ssh => "SSH",
            #[cfg(windows)]
            Self::Rdp => "RDP",
            #[cfg(windows)]
            Self::Vnc => "VNC",
            #[cfg(windows)]
            Self::Browser => tr!("BROWSER", "TARAYICI"),
            #[cfg(windows)]
            Self::Database => tr!("DATABASE", "VERİTABANI"),
            #[cfg(windows)]
            Self::Git => "GIT",
            #[cfg(windows)]
            Self::Api => "API",
        }
    }
}

/// FTP owns its own view, but participates in the same ordering as local pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SidebarTab {
    Page(SidebarPage),
    Ftp,
}

impl SidebarTab {
    pub(crate) const fn key(self) -> &'static str {
        match self {
            Self::Page(SidebarPage::Folders) => "folders",
            Self::Page(SidebarPage::Recent) => "recent",
            Self::Page(SidebarPage::Drafts) => "drafts",
            Self::Page(SidebarPage::Notes) => "notes",
            #[cfg(windows)]
            Self::Page(SidebarPage::Ssh) => "ssh",
            #[cfg(windows)]
            Self::Page(SidebarPage::Rdp) => "rdp",
            #[cfg(windows)]
            Self::Page(SidebarPage::Vnc) => "vnc",
            #[cfg(windows)]
            Self::Page(SidebarPage::Browser) => "browser",
            #[cfg(windows)]
            Self::Page(SidebarPage::Database) => "database",
            #[cfg(windows)]
            Self::Page(SidebarPage::Git) => "git",
            #[cfg(windows)]
            Self::Page(SidebarPage::Api) => "api",
            Self::Ftp => "ftp",
        }
    }

    fn visible(self, hidden: &[SidebarPage], has_remote: bool) -> bool {
        match self {
            Self::Page(page) => !hidden.contains(&page),
            Self::Ftp => has_remote,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "StoredOrder", into = "StoredOrder")]
pub(crate) struct SidebarOrder {
    left: Vec<SidebarTab>,
    right: Vec<SidebarTab>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct StoredOrder {
    left: Vec<String>,
    right: Vec<String>,
}

impl Default for SidebarOrder {
    fn default() -> Self {
        Self {
            left: vec![
                SidebarTab::Page(SidebarPage::Folders),
                SidebarTab::Page(SidebarPage::Recent),
                SidebarTab::Page(SidebarPage::Drafts),
                SidebarTab::Page(SidebarPage::Notes),
            ],
            right: vec![
                SidebarTab::Ftp,
                #[cfg(windows)]
                SidebarTab::Page(SidebarPage::Ssh),
                #[cfg(windows)]
                SidebarTab::Page(SidebarPage::Rdp),
                #[cfg(windows)]
                SidebarTab::Page(SidebarPage::Vnc),
                #[cfg(windows)]
                SidebarTab::Page(SidebarPage::Browser),
                #[cfg(windows)]
                SidebarTab::Page(SidebarPage::Database),
                #[cfg(windows)]
                SidebarTab::Page(SidebarPage::Api),
                #[cfg(windows)]
                SidebarTab::Page(SidebarPage::Git),
            ],
        }
    }
}

impl From<StoredOrder> for SidebarOrder {
    fn from(saved: StoredOrder) -> Self {
        // Respect saved positions on either side. Only missing tabs use their default side.
        let mut remaining = Self::default();
        let mut take = |keys: Vec<String>| {
            keys.into_iter()
                .filter_map(|key| {
                    [&mut remaining.left, &mut remaining.right]
                        .into_iter()
                        .find_map(|tabs| {
                            let index = tabs.iter().position(|tab| tab.key() == key)?;
                            Some(tabs.remove(index))
                        })
                })
                .collect::<Vec<_>>()
        };
        let mut left = take(saved.left);
        let mut right = take(saved.right);
        let notes = SidebarTab::Page(SidebarPage::Notes);
        let missing_notes = remaining.left.contains(&notes);
        remaining.left.retain(|t| *t != notes);
        left.extend(remaining.left);
        if missing_notes {
            for tabs in [&mut left, &mut right] {
                if let Some(pos) = tabs
                    .iter()
                    .position(|t| *t == SidebarTab::Page(SidebarPage::Drafts))
                {
                    tabs.insert(pos + 1, notes);
                    break;
                }
            }
        }
        right.extend(remaining.right);
        Self { left, right }
    }
}

impl From<SidebarOrder> for StoredOrder {
    fn from(order: SidebarOrder) -> Self {
        let keys =
            |tabs: Vec<SidebarTab>| tabs.into_iter().map(|tab| tab.key().to_owned()).collect();
        Self {
            left: keys(order.left),
            right: keys(order.right),
        }
    }
}

impl SidebarOrder {
    fn side(&self, tab: SidebarTab) -> Side {
        if self.right.contains(&tab) {
            Side::Right
        } else {
            Side::Left
        }
    }

    const fn tabs_mut(&mut self, side: Side) -> &mut Vec<SidebarTab> {
        match side {
            Side::Left => &mut self.left,
            Side::Right => &mut self.right,
        }
    }

    fn move_visible(
        &mut self,
        tab: SidebarTab,
        side: Side,
        to: usize,
        hidden: &[SidebarPage],
        has_remote: bool,
    ) -> bool {
        let from = self.side(tab);
        let source = self.tabs_mut(from);
        let Some(index) = source.iter().position(|t| *t == tab) else {
            return false;
        };
        if !tab.visible(hidden, has_remote) {
            return false;
        }
        if from == side {
            // Keep hidden tabs in their slots while reordering the visible ones.
            let mut visible: Vec<_> = source
                .iter()
                .copied()
                .filter(|t| t.visible(hidden, has_remote))
                .collect();
            let Some(old) = visible.iter().position(|t| *t == tab) else {
                return false;
            };
            if old == to || to >= visible.len() {
                return false;
            }
            visible.remove(old);
            visible.insert(to, tab);
            for (slot, value) in source
                .iter_mut()
                .filter(|t| t.visible(hidden, has_remote))
                .zip(visible)
            {
                *slot = value;
            }
        } else {
            source.remove(index);
            let target = self.tabs_mut(side);
            let at = target
                .iter()
                .enumerate()
                .filter(|(_, t)| t.visible(hidden, has_remote))
                .nth(to)
                .map_or(target.len(), |(i, _)| i);
            target.insert(at, tab);
        }
        true
    }
}

pub(crate) enum SidebarEvent {
    Select(SidebarTab),
    Move(SidebarTab, Side, usize),
}

/// Explorer settings persisted in `settings.toml` (`[explorer]` table).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[allow(clippy::struct_excessive_bools)] // Independent settings in the existing TOML table.
pub struct ExplorerPreferences {
    pub(crate) places: crate::remote::desktop::Places,
    pub(crate) note_groups: crate::groups::Groups,
    /// The panel is shown (View → Explorer).
    pub visible: bool,
    pub(crate) page: SidebarPage,
    pub(crate) hidden_tabs: Vec<SidebarPage>,
    pub(crate) tab_order: SidebarOrder,
    pub(crate) other_page: Option<SidebarPage>,
    pub(crate) ftp_visible: bool,
    pub(crate) panel_widths: [u16; 2],
    pub pinned: bool,
    /// The open folder; restored at startup if it still exists.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub root: Option<PathBuf>,
    /// The old `show_all_files=false` was the implicit Markdown-only default.
    /// Persist explicit filter choices separately after this one-time migration.
    #[serde(rename = "include_all_files")]
    pub show_all_files: bool,
    pub click_preview: bool,
}

impl Default for ExplorerPreferences {
    fn default() -> Self {
        Self {
            places: crate::remote::desktop::Places::default(),
            note_groups: crate::groups::Groups::default(),
            visible: false,
            page: SidebarPage::Folders,
            hidden_tabs: Vec::new(),
            tab_order: SidebarOrder::default(),
            other_page: None,
            ftp_visible: false,
            panel_widths: [PANEL_DEFAULT_WIDTH as u16; 2],
            pinned: false,
            root: None,
            click_preview: false,
            show_all_files: true,
        }
    }
}

/// App-level explorer state (the panel's visibility is
/// `RustdownApp::show_explorer`).
#[derive(Default)]
#[allow(clippy::struct_excessive_bools)] // Independent folder panel preferences.
pub(crate) struct ExplorerState {
    #[cfg(windows)]
    pub(crate) icons: crate::shell_icons::Icons,
    /// The open folder's tree; `None` when no folder is open.
    pub(crate) tree: Option<ExplorerTree>,
    pub(crate) nav: explorer_ui::navigation::Navigator,
    file_prompt: Option<FilePrompt>,
    pub(crate) show_all_files: bool,
    pub(crate) click_preview: bool,
    pub(crate) pinned: bool,
    pub(crate) page: SidebarPage,
    pub(crate) hidden_tabs: Vec<SidebarPage>,
    tab_order: SidebarOrder,
    other_page: Option<SidebarPage>,
    panel_widths: [u16; 2],
    pub(crate) search: crate::folder_search::Search,
    pub(crate) drafts: FileList<PathBuf>,
    pub(crate) notes: FileList<crate::notes::Entry>,
    pub(crate) note_query: String,
    pub(crate) note_groups: crate::groups::Groups,
    pub(crate) note_panel: crate::groups::Panel,
    collapsed: bool,
    hide_at: Option<f64>,
    /// Active tab (id and path) the tree last revealed; the tree re-syncs
    /// when either changes.
    synced: Option<(TabId, Option<PathBuf>)>,
    /// Keep an explicit reveal visible until the next interaction, even when unpinned.
    revealed: Option<TabId>,
}

#[derive(Default)]
pub(crate) struct FileList<T> {
    pub(crate) files: std::sync::Arc<Vec<T>>,
    pub(crate) error: Option<std::io::Error>,
    pending: Option<std::sync::mpsc::Receiver<std::io::Result<Vec<T>>>>,
    pub(crate) loaded: bool,
    next_scan: Option<Instant>,
}

impl<T: Send + Sync + 'static> FileList<T> {
    pub(crate) const fn refresh(&mut self) {
        self.next_scan = None;
    }

    fn poll(
        &mut self,
        ctx: &egui::Context,
        scan: impl FnOnce(&[T]) -> std::io::Result<Vec<T>> + Send + 'static,
    ) {
        use std::{sync::mpsc, time::Duration};
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(Ok(files)) => {
                    self.files = std::sync::Arc::new(files);
                    self.error = None;
                }
                Ok(Err(err)) => self.error = Some(err),
                Err(mpsc::TryRecvError::Empty) => return,
                Err(err) => self.error = Some(std::io::Error::other(err)),
            }
            self.pending = None;
            self.loaded = true;
        }
        let now = Instant::now();
        if let Some(next) = self.next_scan
            && next > now
        {
            ctx.request_repaint_after(next - now);
            return;
        }
        // Scan only while the pane is open. A slow temp drive must not block typing.
        let interval = Duration::from_secs(3);
        self.next_scan = Some(now + interval);
        ctx.request_repaint_after(interval);
        let (tx, rx) = mpsc::channel();
        let repaint = ctx.clone();
        let previous = self.files.clone();
        match std::thread::Builder::new().spawn(move || {
            let _ = tx.send(scan(&previous));
            repaint.request_repaint();
        }) {
            Ok(_) => self.pending = Some(rx),
            Err(err) => self.error = Some(err),
        }
    }
}

fn list_drafts(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    Ok(list_modified(dir)?
        .into_iter()
        .map(|(_, path)| path)
        .collect())
}

type ModifiedPath = (std::cmp::Reverse<Option<std::time::SystemTime>>, PathBuf);

pub(crate) fn list_modified(dir: &Path) -> std::io::Result<Vec<ModifiedPath>> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(err),
    };
    let mut files = Vec::new();
    for entry in entries {
        let entry = entry?;
        let metadata = match entry.metadata() {
            Ok(meta) => meta,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
            Err(err) => return Err(err),
        };
        if metadata.is_file() {
            files.push((std::cmp::Reverse(metadata.modified().ok()), entry.path()));
        }
    }
    files.sort_unstable();
    Ok(files)
}

impl ExplorerState {
    pub(crate) fn initial() -> Self {
        Self {
            panel_widths: [PANEL_DEFAULT_WIDTH as u16; 2],
            show_all_files: true,
            ..Self::default()
        }
    }
    pub(crate) const fn expand_panel(&mut self) {
        self.collapsed = false;
        self.hide_at = None;
    }

    fn update_auto_hide(&mut self, now: f64, keep_open: bool) -> Option<std::time::Duration> {
        if self.pinned || keep_open {
            self.expand_panel();
            return None;
        }
        let deadline = *self.hide_at.get_or_insert(now + 0.45);
        if now >= deadline {
            self.collapsed = true;
            return Some(std::time::Duration::ZERO);
        }
        Some(std::time::Duration::from_secs_f64(deadline - now))
    }
}

impl RustdownApp {
    /// Run an [`ExplorerCommand`].
    pub(crate) fn execute_explorer(&mut self, cmd: ExplorerCommand, ctx: &egui::Context) {
        match cmd {
            ExplorerCommand::Handled => (),
            ExplorerCommand::SaveView => self.save_preferences(),
            ExplorerCommand::CopyFiles(paths, cut) => explorer_ui::manager::copy(ctx, &paths, cut),
            ExplorerCommand::Link(cmd) => self.link_command(cmd),
            ExplorerCommand::Manage(req) => self.manage(ctx, req),
            ExplorerCommand::Expand(dir) => {
                if let Some(tree) = self.explorer.tree.as_mut() {
                    tree.expand(&dir);
                }
            }
            ExplorerCommand::ScrollTo(path) => {
                if let Some(tree) = self.explorer.tree.as_mut() {
                    tree.scroll_row(path);
                }
            }
            ExplorerCommand::SearchInFolder(scope) => self.begin_folder_search(ctx, scope),
            ExplorerCommand::OpenFolderDialog => {
                let mut dialog = rfd::FileDialog::new();
                if let Some(start) = self.folder_dialog_start() {
                    dialog = dialog.set_directory(start);
                }
                if let Some(dir) = dialog.pick_folder() {
                    self.explorer.nav.request(ctx, dir, None);
                }
            }
            ExplorerCommand::CloseFolder => {
                self.close_folder();
                self.save_preferences();
            }
            ExplorerCommand::ToggleTab(page) => {
                if self.explorer.hidden_tabs.contains(&page) {
                    self.explorer.hidden_tabs.retain(|&p| p != page);
                    self.select_sidebar_page(page);
                } else {
                    self.explorer.hidden_tabs.push(page);
                    if self.page_open(page) {
                        self.hide_sidebar_tab(SidebarTab::Page(page));
                    }
                    self.save_preferences();
                }
            }
            ExplorerCommand::TogglePanel => {
                self.explorer
                    .hidden_tabs
                    .retain(|&p| p != SidebarPage::Folders);
                self.explorer.synced = None;
                self.select_sidebar_page(SidebarPage::Folders);
            }
            ExplorerCommand::ClearRecent => self.execute(AppCommand::ClearRecentFiles, ctx),
            #[cfg(windows)]
            ExplorerCommand::NewSheet => match crate::notes::directory().and_then(|dir| {
                std::fs::create_dir_all(&dir)?;
                Ok(dir)
            }) {
                Ok(dir) => self.manage(
                    ctx,
                    crate::remote::desktop::Request::NewTable(
                        dir,
                        Some(self.explorer.note_panel.selected.clone()),
                    ),
                ),
                Err(error) => self.notify(ctx, &error.to_string()),
            },
            ExplorerCommand::NewNote => match crate::notes::create() {
                Ok(path) => {
                    self.explorer.note_query.clear();
                    if let Some(key) = path.file_name().and_then(|n| n.to_str()) {
                        self.explorer
                            .note_groups
                            .assign(key, &self.explorer.note_panel.selected);
                        self.save_preferences();
                    }
                    self.explorer.notes.refresh();
                    self.open_path(path);
                    self.focus_editor = true;
                    ctx.request_repaint();
                }
                Err(err) => self.notify(
                    ctx,
                    &tr_format!([err], "Save failed: {err}", "Kaydedilemedi: {err}"),
                ),
            },
            ExplorerCommand::TogglePin => {
                self.explorer.pinned = !self.explorer.pinned;
                self.explorer.expand_panel();
                self.save_preferences();
            }
            ExplorerCommand::ToggleClickPreview => {
                self.explorer.click_preview = !self.explorer.click_preview;
                self.save_preferences();
            }
            ExplorerCommand::ToggleShowAllFiles => {
                self.explorer.show_all_files = !self.explorer.show_all_files;
                self.save_preferences();
            }
            ExplorerCommand::Refresh => {
                self.explorer.search.refresh();
                if let Some(tree) = self.explorer.tree.as_mut() {
                    tree.refresh_all();
                }
            }
            ExplorerCommand::ExpandBranch(path) => {
                if let Some(tree) = self.explorer.tree.as_mut() {
                    tree.expand_branch(&path);
                    ctx.request_repaint();
                }
            }
            ExplorerCommand::CollapseBranch(path) => {
                if let Some(tree) = self.explorer.tree.as_mut() {
                    tree.collapse_branch(&path);
                }
            }
            ExplorerCommand::StopExpansion => {
                if let Some(tree) = self.explorer.tree.as_mut() {
                    tree.stop_expansion();
                }
            }
            ExplorerCommand::CollapseAll => {
                if let Some(tree) = self.explorer.tree.as_mut() {
                    tree.collapse_all();
                }
            }
            ExplorerCommand::ToggleExpanded(dir) => {
                if let Some(tree) = self.explorer.tree.as_mut() {
                    if self.explorer.search.active() {
                        self.explorer.search.reset();
                        tree.expand(&dir);
                        tree.reveal(Some(dir));
                    } else {
                        tree.toggle_expanded(&dir);
                    }
                }
            }
            ExplorerCommand::OpenFile(path) => self.open_from_explorer(path),
            ExplorerCommand::PreviewFile(path) => self.open_sidebar_file(path, true),
            ExplorerCommand::Download(item, dir) => self.remote.download_into(&item, &dir),
            ExplorerCommand::Take(item, dir) => self.remote.download_to(&item, &dir, true),
            ExplorerCommand::FileAction(path, action) => {
                let name = path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                self.explorer.file_prompt = Some(FilePrompt {
                    path,
                    name,
                    action,
                    error: String::new(),
                    focus: true,
                });
            }
            ExplorerCommand::CopyPath(path) => ctx.copy_text(display_path(&path)),
            ExplorerCommand::RevealTab(id) => self.reveal_tab(id),
            ExplorerCommand::RevealInFileExplorer(path) => {
                if let Err(err) = reveal_in_file_explorer(&path) {
                    self.tab_mut().error = Some(tr_format!(
                        [err],
                        "Couldn't open File Explorer: {err}",
                        "Dosya Gezgini açılamadı: {err}"
                    ));
                }
            }
            ExplorerCommand::RefreshFolder(dir) => {
                self.explorer.search.refresh();
                if let Some(tree) = self.explorer.tree.as_mut() {
                    tree.refresh_dir(&dir);
                }
            }
        }
    }

    /// Open a launch / forwarded path: a folder becomes the explorer root,
    /// anything else opens in a tab (or focuses the tab that has it).
    pub(crate) fn open_path_or_folder(&mut self, path: PathBuf) {
        if path.is_dir() {
            self.open_folder(&path);
        } else {
            self.open_path(path);
        }
    }

    /// Show `dir` as the explorer root (and show the panel).
    pub(crate) fn open_folder(&mut self, dir: &Path) {
        let root = normalize_root(dir);
        if !root.is_dir() {
            self.tab_mut().error = Some(tr_format!(
                [],
                "Open folder failed: {} is not a folder",
                "Klasör açılamadı: {} bir klasör değil",
                display_path(&root)
            ));
            return;
        }
        self.explorer.nav.cancel();
        self.explorer.search.reset();
        self.explorer.tree = Some(ExplorerTree::new(root));
        self.explorer.synced = None;
        self.show_folder_tree();
    }

    fn show_folder_tree(&mut self) {
        self.show_sidebar_page(SidebarPage::Folders);
        self.explorer.search.reset();
    }

    fn reveal_tab(&mut self, id: TabId) {
        let Some(index) = self.tab_index(id) else {
            return;
        };
        self.activate_tab(index);
        let index = self.active;
        self.tabs[index].temporary = false;
        if let Some(origin) = &self.tabs[index].remote {
            // The local copy lives in a private download cache.
            if !self.remote.reveal_file(&origin.account, &origin.path) {
                self.tabs[index].error = Some(tr_format!(
                    [],
                    "{} no longer exists",
                    "{} artık mevcut değil",
                    origin.label
                ));
                return;
            }
            self.show_remote_sidebar();
        } else {
            let Some(file) = self.tabs[index].doc.path.as_deref().map(normalize_root) else {
                return;
            };
            if !file.is_file() {
                self.tab_mut().error = Some(tr_format!(
                    [],
                    "{} no longer exists",
                    "{} artık mevcut değil",
                    display_path(&file)
                ));
                return;
            }

            // Preserve the workspace and its expanded siblings when possible.
            let target = self
                .explorer
                .tree
                .as_ref()
                .filter(|tree| !tree.root_missing())
                .and_then(|tree| tree.tree_path_for(&file));
            let target = if let Some(target) = target {
                target
            } else {
                let Some(parent) = file.parent() else { return };
                self.explorer.tree = Some(ExplorerTree::new(parent.to_path_buf()));
                file
            };
            self.show_folder_tree();
            if let Some(tree) = self.explorer.tree.as_mut() {
                tree.reveal_explicit(target);
            }
            self.explorer.synced = Some((id, self.tabs[index].doc.path.clone()));
        }
        self.explorer.revealed = Some(id);
    }

    pub(crate) fn close_folder(&mut self) {
        self.explorer.search.reset();
        self.explorer.nav = explorer_ui::navigation::Navigator::default();
        self.explorer.tree = None;
        self.explorer.synced = None;
    }

    /// Startup: apply saved explorer settings.  A folder given on the
    /// command line wins over the saved root and shows the panel; the saved
    /// root is reopened only if it still exists.
    pub(crate) fn restore_explorer(&mut self, prefs: &ExplorerPreferences, folder: Option<&Path>) {
        self.remote.desktop.places.clone_from(&prefs.places);
        self.explorer.note_groups.clone_from(&prefs.note_groups);
        self.explorer.tab_order.clone_from(&prefs.tab_order);
        self.explorer.panel_widths = prefs
            .panel_widths
            .map(|w| w.clamp(PANEL_MIN_WIDTH as u16, PANEL_MAX_WIDTH as u16));
        self.explorer.pinned = prefs.pinned;
        self.explorer.click_preview = prefs.click_preview;
        self.explorer.show_all_files = prefs.show_all_files;
        self.show_explorer = prefs.visible;
        if let Some(folder) = folder {
            self.explorer.hidden_tabs.clone_from(&prefs.hidden_tabs);
            self.open_folder(folder);
        } else if let Some(root) = prefs.root.as_ref().filter(|root| root.is_dir()) {
            self.open_folder(root);
            self.show_explorer = prefs.visible;
        }
        if folder.is_none() {
            if let Some(tree) = &mut self.explorer.tree {
                for dir in &prefs.places.expanded {
                    if dir.starts_with(tree.root()) {
                        tree.expand(dir);
                    }
                }
            }
            self.explorer.page = prefs.page;
            self.explorer.hidden_tabs.clone_from(&prefs.hidden_tabs);
            self.explorer.other_page = prefs.other_page.filter(|p| !prefs.hidden_tabs.contains(p));
            if prefs.visible && prefs.ftp_visible {
                self.remote.resume_panel();
            } else {
                self.remote.leave_panel();
                self.show_explorer &= !prefs.hidden_tabs.contains(&prefs.page);
            }
        }
    }

    /// Current explorer settings, for `save_preferences`.
    pub(crate) fn explorer_preferences(&self) -> ExplorerPreferences {
        let mut places = self.remote.locations();
        places.expanded = self
            .explorer
            .tree
            .as_ref()
            .map(ExplorerTree::expanded_paths)
            .unwrap_or_default();
        ExplorerPreferences {
            places,
            note_groups: self.explorer.note_groups.clone(),
            visible: self.show_explorer,
            page: self.explorer.page,
            hidden_tabs: self.explorer.hidden_tabs.clone(),
            tab_order: self.explorer.tab_order.clone(),
            other_page: self.explorer.other_page,
            ftp_visible: self.show_explorer && self.remote.panel_open(),
            panel_widths: self.explorer.panel_widths,
            pinned: self.explorer.pinned,
            root: self
                .explorer
                .tree
                .as_ref()
                .map(|tree| tree.root().to_path_buf()),
            show_all_files: self.explorer.show_all_files,
            click_preview: self.explorer.click_preview,
        }
    }

    /// Where the folder picker starts: the open folder, else the active
    /// file's folder.
    fn folder_dialog_start(&self) -> Option<PathBuf> {
        self.explorer
            .tree
            .as_ref()
            .map(|tree| tree.root().to_path_buf())
            .or_else(|| {
                self.tab()
                    .doc
                    .path
                    .as_deref()
                    .and_then(Path::parent)
                    .map(Path::to_path_buf)
            })
    }

    /// Open a file clicked in the tree.  Markdown always opens; other files
    /// only if they look like text, otherwise
    /// the reason goes to the active tab's error banner.  A row whose file
    /// was deleted since the folder was read refreshes the folder instead
    /// of opening an empty document.
    pub(crate) fn open_from_explorer(&mut self, path: PathBuf) {
        self.open_sidebar_file(path, false);
    }

    fn open_sidebar_file(&mut self, path: PathBuf, preview: bool) {
        if !path.is_file() {
            self.tab_mut().error = Some(tr_format!(
                [],
                "{} no longer exists",
                "{} artık mevcut değil",
                path.file_name()
                    .map_or_else(|| display_path(&path), |n| n.to_string_lossy().into_owned())
            ));
            if let (Some(tree), Some(parent)) = (self.explorer.tree.as_mut(), path.parent()) {
                tree.refresh_dir(parent);
            }
            return;
        }
        if !crate::notes::is_table(&path)
            && !crate::is_markdown_path(&path)
            && !viewer_file(&path)
            && let Err(message) = check_text_file(&path)
        {
            self.tab_mut().error = Some(message);
            return;
        }
        // Clicking the already active file also replaces a folder selection.
        self.explorer.synced = None;
        self.open_path_as(path, preview);
    }

    /// Highlight the active tab's file in the tree (expanding its folders
    /// and scrolling to it) whenever the active tab or its path changes.
    fn sync_explorer_with_active_tab(&mut self) {
        let tab = &self.tabs[self.active];
        if let Some((id, path)) = &self.explorer.synced
            && *id == tab.id
            && path.as_deref() == tab.doc.path.as_deref()
        {
            return;
        }
        let path = tab.doc.path.clone();
        self.explorer.synced = Some((tab.id, path.clone()));
        if let Some(tree) = self.explorer.tree.as_mut() {
            let target = path.as_deref().and_then(|path| tree.tree_path_for(path));
            tree.reveal(target);
        }
    }

    /// Apply background listings / watcher events; runs every frame, also
    /// while the panel is hidden, so the cache stays fresh.
    fn poll_explorer(&mut self, ctx: &egui::Context) {
        if let Some(result) = self
            .explorer
            .nav
            .poll(self.explorer.tree.as_ref(), &mut self.remote.desktop.places)
        {
            match result {
                Ok(tree) => {
                    self.explorer.tree = Some(tree);
                    self.explorer.search.reset();
                    self.explorer.synced = None;
                    self.show_folder_tree();
                    self.save_preferences();
                }
                Err(Some(file)) => self.open_from_explorer(file),
                Err(None) => self.notify(
                    ctx,
                    tr!(
                        "Cannot open this location. Check the path and permissions.",
                        "Konum açılamadı. Yolu ve erişim iznini kontrol edin."
                    ),
                ),
            }
        }
        let Some(tree) = self.explorer.tree.as_mut() else {
            return;
        };
        // Folders can be renamed or deleted while the app is in the
        // background; Windows does not report that for the watched root.
        let regained_focus = ctx.input(|input| {
            input
                .events
                .iter()
                .any(|event| matches!(event, egui::Event::WindowFocused(true)))
        });
        if regained_focus {
            tree.check_root();
        }
        if let Some(wake) = tree.poll(Some(ctx), Instant::now()) {
            ctx.request_repaint_after(wake);
        }
    }

    /// File menu: "Open folder…" and "Close folder".
    pub(crate) fn explorer_file_menu_items(&mut self, ui: &mut egui::Ui) {
        self.menu_item(
            ui,
            tr!("Open folder…", "Klasör aç…"),
            AppCommand::Explorer(ExplorerCommand::OpenFolderDialog),
        );
        let has_folder = self.explorer.tree.is_some();
        ui.add_enabled_ui(has_folder, |ui| {
            self.menu_item(
                ui,
                tr!("Close folder", "Klasörü kapat"),
                AppCommand::Explorer(ExplorerCommand::CloseFolder),
            );
        });
    }

    /// View menu: the panel toggle and the "show all files" filter.
    pub(crate) fn explorer_view_menu_items(&mut self, ui: &mut egui::Ui) {
        self.menu_toggle(
            ui,
            tr!("Explorer", "Dosya gezgini"),
            self.page_open(SidebarPage::Folders),
            AppCommand::Explorer(ExplorerCommand::TogglePanel),
        );
        self.menu_toggle(
            ui,
            tr!(
                "Show all files in Explorer",
                "Gezginde tüm dosyaları göster"
            ),
            self.explorer.show_all_files,
            AppCommand::Explorer(ExplorerCommand::ToggleShowAllFiles),
        );
        self.menu_toggle(
            ui,
            tr!(
                "Preview files on single click",
                "Tek tıklamayla dosya önizleme"
            ),
            self.explorer.click_preview,
            AppCommand::Explorer(ExplorerCommand::ToggleClickPreview),
        );
        self.transfers_menu_item(ui);
        crate::menu::submenu(ui, tr!("Sidebar tabs", "Yan panel sekmeleri"), |ui| {
            for page in SidebarPage::ALL {
                self.menu_toggle(
                    ui,
                    page.title(),
                    !self.explorer.hidden_tabs.contains(&page),
                    AppCommand::Explorer(ExplorerCommand::ToggleTab(page)),
                );
            }
        });
    }

    #[cfg(windows)]
    pub(crate) fn reveal_ssh(&mut self) {
        self.show_sidebar_page(SidebarPage::Ssh);
        self.save_preferences();
    }

    fn sidebar_tabs_open(&self) -> [Option<SidebarTab>; 2] {
        if !self.show_explorer {
            return [None, None];
        }
        let primary = if self.remote.panel_open() {
            SidebarTab::Ftp
        } else {
            SidebarTab::Page(self.explorer.page)
        };
        let other =
            self.explorer.other_page.map(SidebarTab::Page).filter(|t| {
                self.explorer.tab_order.side(*t) != self.explorer.tab_order.side(primary)
            });
        [Some(primary), other]
    }

    pub(crate) fn page_open(&self, page: SidebarPage) -> bool {
        self.sidebar_tabs_open()
            .contains(&Some(SidebarTab::Page(page)))
    }

    fn display_sidebar_tabs(&mut self, first: Option<SidebarTab>, second: Option<SidebarTab>) {
        let tabs = [first, second];
        let ftp = tabs.contains(&Some(SidebarTab::Ftp));
        if ftp {
            self.remote.resume_panel();
        } else {
            self.remote.leave_panel();
        }
        let mut pages = tabs.into_iter().filter_map(|t| match t {
            Some(SidebarTab::Page(p)) => Some(p),
            _ => None,
        });
        let page = pages.next();
        if let Some(p) = page {
            self.explorer.page = p;
        }
        self.explorer.other_page = if ftp { page } else { pages.next() };
        self.show_explorer = ftp || page.is_some();
        self.explorer.expand_panel();
    }

    fn show_sidebar_tab(&mut self, tab: SidebarTab) {
        let side = self.explorer.tab_order.side(tab);
        let other = self
            .sidebar_tabs_open()
            .into_iter()
            .flatten()
            .find(|&t| t != tab && self.explorer.tab_order.side(t) != side);
        self.display_sidebar_tabs(Some(tab), other);
    }

    pub(crate) fn show_sidebar_page(&mut self, page: SidebarPage) {
        self.explorer.hidden_tabs.retain(|p| *p != page);
        self.show_sidebar_tab(SidebarTab::Page(page));
    }

    // Account dialogs and SSH may already have selected the account.
    pub(crate) fn show_remote_sidebar(&mut self) {
        let side = self.explorer.tab_order.side(SidebarTab::Ftp);
        let other = self
            .show_explorer
            .then(|| {
                self.explorer
                    .other_page
                    .into_iter()
                    .chain([self.explorer.page])
                    .map(SidebarTab::Page)
                    .find(|&p| {
                        self.explorer.tab_order.side(p) != side
                            && p.visible(&self.explorer.hidden_tabs, true)
                    })
            })
            .flatten();
        self.display_sidebar_tabs(Some(SidebarTab::Ftp), other);
    }

    fn hide_sidebar_tab(&mut self, tab: SidebarTab) {
        let other = self
            .sidebar_tabs_open()
            .into_iter()
            .flatten()
            .find(|&t| t != tab);
        self.display_sidebar_tabs(other, None);
    }

    pub(crate) fn hide_remote_sidebar(&mut self) {
        self.hide_sidebar_tab(SidebarTab::Ftp);
    }

    fn select_sidebar_page(&mut self, page: SidebarPage) {
        if self.page_open(page) && !self.explorer.collapsed {
            self.hide_sidebar_tab(SidebarTab::Page(page));
        } else {
            self.show_sidebar_page(page);
        }
        if page == SidebarPage::Drafts {
            self.explorer.drafts.refresh();
        } else if page == SidebarPage::Notes {
            self.explorer.notes.refresh();
        }
        self.save_preferences();
    }

    pub(crate) fn refresh_folder_shortcut(&mut self, ctx: &egui::Context) -> bool {
        if self.focus_mode || !self.show_explorer || self.explorer.collapsed {
            return false;
        }
        if self.page_open(SidebarPage::Folders)
            && self.explorer.tree.is_some()
            && !egui::Popup::is_any_open(ctx)
            && (explorer_ui::manager::focused(ctx)
                || crate::folder_search::input_focused(ctx)
                || explorer_ui::navigation::focused(ctx))
        {
            if ctx.input_mut(|i| i.consume_key(Modifiers::ALT, Key::D)) {
                if let Some(tree) = &self.explorer.tree {
                    self.explorer.nav.edit(tree.root());
                }
                return true;
            }
            for (key, back) in [
                (Key::ArrowLeft, Some(true)),
                (Key::ArrowRight, Some(false)),
                (Key::ArrowUp, None),
            ] {
                if ctx.input_mut(|i| i.consume_key(Modifiers::ALT, key)) {
                    if let Some(b) = back {
                        self.explorer.nav.history(ctx, b);
                    } else if let Some(p) =
                        self.explorer.tree.as_ref().and_then(|t| t.root().parent())
                    {
                        self.explorer.nav.request(ctx, p.to_owned(), None);
                    }
                    return true;
                }
            }
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F5)) {
                self.execute_explorer(ExplorerCommand::Refresh, ctx);
                return true;
            }
        }
        let Some(target) = explorer_ui::f5_target(ctx) else {
            return false;
        };
        match target {
            explorer_ui::RefreshTarget::Local(path) => {
                if self.page_open(SidebarPage::Folders)
                    && let Some(tree) = self.explorer.tree.as_mut()
                    && path.starts_with(tree.root())
                {
                    if path == tree.root() && tree.root_missing() {
                        tree.refresh_all();
                    } else {
                        tree.refresh_dir(&path);
                    }
                }
            }
            explorer_ui::RefreshTarget::Remote(id, path) => self.remote.refresh_folder(&id, path),
        }
        true
    }

    fn sidebar_contents(
        &mut self,
        ui: &mut egui::Ui,
        tab: SidebarTab,
        commands: &mut Vec<ExplorerCommand>,
    ) {
        match tab {
            SidebarTab::Ftp => {
                ui.horizontal(|ui| {
                    ui.add_space(3.);
                    explorer_ui::pin_button(ui, self.explorer.pinned, commands);
                    self.remote.connection_header(ui, tab);
                });
                #[cfg(windows)]
                if self.remote.directory_bar(ui, tab) {
                    return;
                }
                self.remote.panel(ui);
            }
            SidebarTab::Page(SidebarPage::Folders) => {
                explorer_ui::panel_contents(
                    ui,
                    &mut self.explorer,
                    &mut self.remote.desktop.places,
                    commands,
                );
            }
            #[cfg(windows)]
            SidebarTab::Page(SidebarPage::Api) => {
                ui.horizontal(|ui| {
                    explorer_ui::pin_button(ui, self.explorer.pinned, commands);
                    self.remote.api_tools(ui, tab);
                });
                if !self.remote.directory_bar(ui, tab) {
                    self.remote.api_sidebar(ui);
                }
            }
            #[cfg(windows)]
            SidebarTab::Page(SidebarPage::Git) => {
                ui.horizontal(|ui| {
                    explorer_ui::pin_button(ui, self.explorer.pinned, commands);
                    ui.strong("GIT");
                });
                self.git_sidebar(ui);
            }
            #[cfg(windows)]
            SidebarTab::Page(SidebarPage::Database) => {
                ui.horizontal(|ui| {
                    let standard = &mut self.remote.db.standard_dock;
                    if ui
                        .selectable_label(!*standard, "◧")
                        .on_hover_text(tr!(
                            "Classic DB layout · explorer on the left while editing",
                            "Klasik DB düzeni · düzenlerken gezgin solda"
                        ))
                        .clicked()
                    {
                        *standard = !*standard;
                    }

                    explorer_ui::pin_button(ui, self.explorer.pinned, commands);
                    self.remote.connection_header(ui, tab);
                });
                #[cfg(windows)]
                if self.remote.directory_bar(ui, tab) {
                    return;
                }
                self.remote.database_panel(ui);
            }
            #[cfg(windows)]
            SidebarTab::Page(SidebarPage::Ssh) => {
                ui.horizontal(|ui| {
                    ui.add_space(3.);
                    explorer_ui::pin_button(ui, self.explorer.pinned, commands);
                    self.remote.connection_header(ui, tab);
                });
                #[cfg(windows)]
                if self.remote.directory_bar(ui, tab) {
                    return;
                }
                self.remote.ssh_panel(ui);
            }
            #[cfg(windows)]
            SidebarTab::Page(
                page @ (SidebarPage::Rdp | SidebarPage::Vnc | SidebarPage::Browser),
            ) => {
                ui.horizontal(|ui| {
                    explorer_ui::pin_button(ui, self.explorer.pinned, commands);
                    self.remote.connection_header(ui, tab);
                });
                #[cfg(windows)]
                if self.remote.directory_bar(ui, tab) {
                    return;
                }
                self.remote.work.panel(ui, page);
            }
            SidebarTab::Page(page) => explorer_ui::file_list_panel(
                ui,
                &mut self.explorer,
                page,
                &self.recent_files,
                self.tabs[self.active].doc.path.as_deref(),
                commands,
            ),
        }
    }

    fn sidebar_rails(&mut self, ctx: &egui::Context) -> [egui::Rect; 2] {
        let has_remote = self.remote.has_tab();
        let opened = self.sidebar_tabs_open();
        let active = if self.explorer.collapsed {
            [None, None]
        } else {
            opened
        };
        let mut event = None;
        let mut rails = [egui::Rect::NOTHING; 2];
        let area = ctx.available_rect();
        let order = &self.explorer.tab_order;
        for (index, (side, items)) in [(Side::Left, &order.left), (Side::Right, &order.right)]
            .into_iter()
            .enumerate()
        {
            let tabs = items
                .iter()
                .copied()
                .filter(|t| t.visible(&self.explorer.hidden_tabs, has_remote));
            let count = tabs.clone().count();
            if count == 0 {
                continue;
            }
            let rail = egui::SidePanel::new(side, egui::Id::new(("explorer_rail", index)))
                .resizable(false)
                .exact_width(38.)
                .frame(explorer_ui::panel_frame(&ctx.style()))
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical()
                        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                        .show(ui, |ui| {
                            explorer_ui::sidebar_tabs(
                                ui,
                                side,
                                active,
                                tabs,
                                count,
                                &mut self.remote,
                            )
                        })
                        .inner
                });
            rails[index] = rail.response.rect;
            event = event.or(rail.inner);
        }
        // Paint an empty edge as an overlay. Starting a drag must not shift the editor.
        if let Some(tab) = egui::DragAndDrop::payload::<SidebarTab>(ctx) {
            ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
            for (i, side) in [Side::Left, Side::Right].into_iter().enumerate() {
                if rails[i].is_positive() {
                    continue;
                }
                let mut edge = area;
                if side == Side::Left {
                    edge.max.x = edge.min.x + 42.;
                } else {
                    edge.min.x = edge.max.x - 42.;
                }
                let over = ctx.pointer_interact_pos().is_some_and(|p| edge.contains(p));
                let painter = ctx.layer_painter(egui::LayerId::new(
                    egui::Order::Foreground,
                    egui::Id::new("sidebar_drop"),
                ));
                let accent = crate::ui_style::accent_fill(&ctx.style().visuals);
                painter.rect_filled(
                    edge.shrink(2.),
                    6.,
                    accent.gamma_multiply(if over { 0.32 } else { 0.12 }),
                );
                painter.rect_stroke(
                    edge.shrink(2.),
                    6.,
                    egui::Stroke::new(1.5, accent),
                    egui::StrokeKind::Inside,
                );
                painter.text(
                    edge.center(),
                    egui::Align2::CENTER_CENTER,
                    "+",
                    egui::FontId::proportional(24.),
                    accent,
                );
                if over && ctx.input(|input| input.pointer.primary_released()) {
                    event = Some(SidebarEvent::Move(*tab, side, 0));
                }
            }
        }
        match event {
            Some(SidebarEvent::Select(SidebarTab::Ftp)) => {
                if active.contains(&Some(SidebarTab::Ftp)) {
                    self.hide_remote_sidebar();
                } else {
                    self.show_sidebar_tab(SidebarTab::Ftp);
                }
                self.save_preferences();
            }
            Some(SidebarEvent::Select(SidebarTab::Page(page))) => self.select_sidebar_page(page),
            Some(SidebarEvent::Move(tab, side, to)) => {
                let crossing = order.side(tab) != side;
                if self.explorer.tab_order.move_visible(
                    tab,
                    side,
                    to,
                    &self.explorer.hidden_tabs,
                    has_remote,
                ) {
                    if crossing {
                        let other = opened
                            .into_iter()
                            .flatten()
                            .find(|&t| t != tab && self.explorer.tab_order.side(t) != side);
                        self.display_sidebar_tabs(Some(tab), other);
                    }
                    self.save_preferences();
                    ctx.request_repaint();
                }
            }
            None => {}
        }
        rails
    }

    /// The narrow tab strip remains available when the pane is closed.
    pub(crate) fn show_explorer_panel(&mut self, ctx: &egui::Context) {
        crate::remote::drag::begin(ctx, self.remote.desktop.places.delay_ms);
        explorer_ui::manager::external_position(ctx, self.remote.drag_pos);
        self.desktop_frame(ctx);
        if std::mem::take(&mut self.remote.folder_prefs_changed) {
            self.save_preferences();
        }
        explorer_ui::clear_folder_rows(ctx);
        if let Some(id) = self.explorer.revealed
            && (id != self.tab().id
                || ctx.input(|i| {
                    (i.pointer.any_pressed() && !i.pointer.any_released())
                        || i.events
                            .iter()
                            .any(|e| matches!(e, egui::Event::Key { pressed: true, .. }))
                }))
        {
            self.explorer.revealed = None;
        }
        self.poll_explorer(ctx);
        let rails = self.sidebar_rails(ctx);
        if !self.show_explorer || self.explorer.collapsed {
            return;
        }
        if self.page_open(SidebarPage::Folders) {
            self.sync_explorer_with_active_tab();
        }
        if self.page_open(SidebarPage::Drafts) {
            self.explorer
                .drafts
                .poll(ctx, |_| list_drafts(&crate::tab::draft_dir()));
        }
        if self.page_open(SidebarPage::Notes) {
            let dir = crate::notes::directory();
            self.explorer
                .notes
                .poll(ctx, move |old| crate::notes::scan(&dir?, old));
        }
        let mut commands = Vec::new();
        let mut open = self.sidebar_tabs_open();
        #[cfg(windows)]
        let classic = self.remote.db.classic_layout(self.tab().id)
            && open.contains(&Some(SidebarTab::Page(SidebarPage::Database)));
        #[cfg(not(windows))]
        let classic = false;
        if classic {
            open = [Some(SidebarTab::Page(SidebarPage::Database)), None];
        }
        let available = ctx.available_rect().width();
        let count = if open[1].is_some() { 2. } else { 1. };
        let max_width = ((available - 120.) / count).clamp(PANEL_MIN_WIDTH, PANEL_MAX_WIDTH);
        let mut panels = [egui::Rect::NOTHING; 2];
        for tab in open.into_iter().flatten() {
            if !tab.visible(&self.explorer.hidden_tabs, self.remote.has_tab()) {
                continue;
            }
            let side = if classic {
                Side::Left
            } else {
                self.explorer.tab_order.side(tab)
            };
            let index = usize::from(side == Side::Right);
            let width =
                f32::from(self.explorer.panel_widths[index]).clamp(PANEL_MIN_WIDTH, max_width);
            let panel = egui::SidePanel::new(side, egui::Id::new(("explorer", index)))
                .resizable(false)
                .show_separator_line(false)
                .exact_width(width)
                .frame(explorer_ui::panel_frame(&ctx.style()))
                .show(ctx, |ui| {
                    let (body, changed) =
                        panel_grip(ui, side, max_width, &mut self.explorer.panel_widths[index]);
                    // The scroll area and text must never expand into the resize strip.
                    let mut child =
                        ui.new_child(egui::UiBuilder::new().id_salt(tab.key()).max_rect(body));
                    child.set_clip_rect(body.intersect(ui.clip_rect()));
                    self.sidebar_contents(&mut child, tab, &mut commands);
                    changed
                });
            panels[index] = panel.response.rect;
            if panel.inner {
                self.save_preferences();
            }
        }
        let (now, interacting) = ctx.input(|i| {
            (
                i.time,
                i.pointer.any_down()
                    || !i.raw.hovered_files.is_empty()
                    || i.pointer.hover_pos().is_some_and(|p| {
                        panels
                            .iter()
                            .chain(&rails)
                            .any(|r| r.expand(5.).contains(p))
                    }),
            )
        });
        if let Some(delay) = self.explorer.update_auto_hide(
            now,
            interacting
                || explorer_ui::row_focused(ctx)
                || classic
                || self.explorer.revealed.is_some()
                || (self.page_open(SidebarPage::Folders)
                    && (self.explorer.nav.editing()
                        || self.explorer.search.active()
                        || crate::folder_search::input_focused(ctx)))
                || self.remote.active.as_ref().is_some_and(|id| {
                    ctx.memory(|m| {
                        m.has_focus(egui::Id::new(("ftp_search", id)))
                            || m.has_focus(egui::Id::new(("ftp_path_edit", id)))
                    })
                })
                || self.remote.dialog_open()
                || egui::Popup::is_any_open(ctx),
        ) {
            ctx.request_repaint_after(delay);
        }
        for cmd in commands {
            let row_open = matches!(
                cmd,
                ExplorerCommand::OpenFile(_) | ExplorerCommand::PreviewFile(_)
            );
            self.execute_explorer(cmd, ctx);
            if row_open && explorer_ui::row_focused(ctx) {
                self.focus_editor = false;
            }
        }
    }
}

// Reserve the entire hit area so neither the scrollbar nor the editor competes for the pointer.
fn panel_grip(ui: &egui::Ui, side: Side, max_width: f32, width: &mut u16) -> (egui::Rect, bool) {
    let mut body = ui.max_rect();
    let mut hit = body;
    let sign = if side == Side::Left {
        body.max.x -= 12.;
        hit.min.x = body.max.x;
        1.
    } else {
        body.min.x += 12.;
        hit.max.x = body.min.x;
        -1.
    };
    let id = egui::Id::new(("sidebar_grip", side == Side::Right));
    let grip = ui.interact(hit, id, egui::Sense::click_and_drag());
    let end = grip.drag_stopped();
    if grip.double_clicked() {
        *width = PANEL_DEFAULT_WIDTH as u16;
        ui.ctx().request_repaint();
    } else if (grip.dragged() || end)
        && let Some(pos) = ui.ctx().pointer_interact_pos()
    {
        if grip.drag_started() {
            let origin = ui.input(|i| i.pointer.press_origin()).unwrap_or(pos);
            ui.data_mut(|data| data.insert_temp(id, (ui.max_rect().width(), origin.x)));
        }
        if let Some((start, x)) = ui.data(|d| d.get_temp::<(f32, f32)>(id)) {
            *width = (start + sign * (pos.x - x))
                .round()
                .clamp(PANEL_MIN_WIDTH, max_width) as u16;
            ui.ctx().request_repaint();
        }
    }
    let active = grip.hovered() || grip.is_pointer_button_down_on() || grip.dragged();
    let stroke = if active {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        egui::Stroke::new(2., crate::ui_style::accent_fill(ui.visuals()))
    } else {
        ui.visuals().widgets.noninteractive.bg_stroke
    };
    ui.painter().vline(hit.center().x, hit.y_range(), stroke);
    (body, end || grip.double_clicked())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FileAction {
    Delete,
    Rename,
}
impl FileAction {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Delete => tr!("Delete", "Sil"),
            Self::Rename => tr!("Rename", "Yeniden adlandır"),
        }
    }
}
struct FilePrompt {
    path: PathBuf,
    name: String,
    action: FileAction,
    error: String,
    focus: bool,
}
impl ExplorerState {
    pub(crate) const fn file_prompt_open(&self) -> bool {
        self.file_prompt.is_some() || self.nav.dialog_open() || self.note_panel.modal()
    }
}
impl RustdownApp {
    pub(crate) fn explorer_file_dialog(&mut self, ctx: &egui::Context) {
        use crate::dialog::{self, Role};
        if let Some((id, selected)) = self.remote.edit_favorite.take() {
            let title = self.remote.tab_tooltip(&id);
            self.explorer.nav.remote_library(
                &self.remote.desktop.places,
                id,
                title.lines().next().unwrap_or_default().to_owned(),
                selected.as_deref(),
            );
        }
        if self
            .explorer
            .nav
            .dialog(ctx, &mut self.remote.desktop.places)
        {
            self.save_preferences();
        }
        if let Some(groups) = self.explorer.note_panel.finish(
            ctx,
            &self.explorer.note_groups,
            crate::groups::Kind::Notes,
        ) {
            self.explorer.note_groups = groups;
            self.save_preferences();
        }
        let Some(mut prompt) = self.explorer.file_prompt.take() else {
            return;
        };
        let rename = prompt.action == FileAction::Rename;
        let title = prompt.action.label();
        let mut enter = false;
        let choice = dialog::show(
            ctx,
            "explorer_file_action",
            title,
            |ui| {
                if rename {
                    crate::dialog::location(ui, &display_path(&prompt.path));
                    crate::dialog::field_label(ui, tr!("New name", "Yeni ad"));
                } else {
                    ui.label(display_path(&prompt.path));
                }
                if rename {
                    let input = if crate::notes::contains(&prompt.path)
                        && !crate::notes::is_table(&prompt.path)
                    {
                        explorer_ui::label_input
                    } else {
                        explorer_ui::name_input
                    };
                    enter = input(ui, &mut prompt.name, std::mem::take(&mut prompt.focus));
                } else if prompt.path.is_dir() {
                    ui.colored_label(
                        ui.visuals().warn_fg_color,
                        tr!(
                            "This includes all files in the folder.",
                            "Klasörün içindeki tüm dosyalar da silinecek."
                        ),
                    );
                }
                if !prompt.error.is_empty() {
                    ui.colored_label(ui.visuals().error_fg_color, &prompt.error);
                }
            },
            &[
                (
                    title,
                    if rename {
                        Role::Primary
                    } else {
                        Role::Destructive
                    },
                ),
                (tr!("Cancel", "İptal"), Role::Secondary),
            ],
            Some(1),
        );
        if choice == Some(1) {
            return;
        }
        if choice == Some(0) || enter {
            match self.apply_file_action(&prompt) {
                Ok(()) => return,
                Err(e) => prompt.error = e,
            }
        }
        self.explorer.file_prompt = Some(prompt);
    }
    fn apply_file_action(&mut self, prompt: &FilePrompt) -> Result<(), String> {
        let path = &prompt.path;
        let note = crate::notes::contains(path);
        let mut name = prompt.name.clone();
        if note {
            if crate::notes::is_table(path) {
                if !crate::notes::is_table(Path::new(&name)) {
                    name.push_str(
                        if path
                            .extension()
                            .is_some_and(|e| e.eq_ignore_ascii_case("table"))
                        {
                            ".table"
                        } else {
                            ".nptab"
                        },
                    );
                }
            } else if prompt.action == FileAction::Rename
                && crate::notes::is_table(Path::new(&name))
            {
                return Err(tr!("Invalid file name", "Geçersiz dosya adı").into());
            }
            if prompt.action == FileAction::Rename && !crate::notes::valid_name(&name) {
                return Err(tr!("Invalid file name", "Geçersiz dosya adı").into());
            }
            for tab in &mut self.tabs {
                if tab.doc.path.as_ref() == Some(path) {
                    tab.flush_draft();
                }
            }
        }
        let target = if prompt.action == FileAction::Rename {
            if name.is_empty()
                || name.ends_with([' ', '.'])
                || name.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|'])
                || name.chars().any(char::is_control)
            {
                return Err(tr!("Invalid file name", "Geçersiz dosya adı").into());
            }
            let dest = path.with_file_name(name);
            if &dest == path {
                return Ok(());
            }
            Some(dest)
        } else {
            None
        };
        let canonical = crate::tab::canonical_path(path);
        let mut affected = Vec::new();
        for (idx, tab) in self.tabs.iter().enumerate() {
            if let Some(file) = &tab.doc.path
                && let Ok(suffix) = file
                    .strip_prefix(path)
                    .or_else(|_| file.strip_prefix(&canonical))
            {
                if tab.doc.dirty
                    || tab.reader.is_some()
                    || tab.disk.awaits_answer()
                    || tab.disk.reload_in_flight
                {
                    return Err(tr!(
                        "Close files and transfers first",
                        "Önce dosyaları ve aktarımları kapatın"
                    )
                    .into());
                }
                affected.push((idx, suffix.to_path_buf()));
            }
        }
        #[cfg(windows)]
        crate::win_ffi::explorer_operation(path, target.as_deref()).map_err(|e| e.to_string())?;
        #[cfg(not(windows))]
        if cfg!(not(windows)) {
            return Err("Windows".into());
        }
        for (idx, suffix) in affected.into_iter().rev() {
            if let Some(dest) = &target {
                let tab = &mut self.tabs[idx];
                tab.doc.path = Some(if suffix.as_os_str().is_empty() {
                    dest.clone()
                } else {
                    dest.join(&suffix)
                });
                if suffix.as_os_str().is_empty() {
                    tab.renamed_document(path, &mut self.code.settings);
                }
                tab.doc.image_uri_scheme = crate::default_image_uri_scheme(tab.doc.path.as_deref());
                tab.reset_disk_sync_state();
            } else {
                if self.tabs.len() == 1 {
                    self.new_tab();
                }
                self.close_tab_now(idx);
            }
        }
        if note {
            if let Some(old) = path.file_name().and_then(|n| n.to_str()) {
                self.explorer.note_groups.rekey(
                    old,
                    target
                        .as_deref()
                        .and_then(Path::file_name)
                        .and_then(|n| n.to_str()),
                );
            }
            self.explorer.notes.refresh();
        }
        let recent_target = target.as_deref().map(crate::tab::canonical_path);
        self.recent_files.retain_mut(|file| {
            if let Ok(suffix) = file
                .strip_prefix(&canonical)
                .or_else(|_| file.strip_prefix(path))
            {
                let Some(dest) = &recent_target else {
                    return false;
                };
                *file = if suffix.as_os_str().is_empty() {
                    dest.clone()
                } else {
                    dest.join(suffix)
                };
            }
            true
        });
        if let Some(tree) = &mut self.explorer.tree {
            tree.refresh_all();
        }
        self.save_preferences();
        Ok(())
    }
}
/// Only known, directly playable media. Playlists can load external URLs,
/// and .ts is a TypeScript source file in this editor.
pub(crate) fn playable_file(path: &Path) -> bool {
    const TYPES: &[&str] = &[
        "mp3", "wav", "flac", "ogg", "oga", "opus", "m4a", "aac", "wma", "aif", "aiff", "alac",
        "amr", "mp4", "m4v", "mkv", "webm", "avi", "mov", "wmv", "mpeg", "mpg", "ogv", "3gp",
        "m2ts",
    ];
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| TYPES.iter().any(|kind| ext.eq_ignore_ascii_case(kind)))
}

/// Only allowlisted local documents, images, audio and video reach the system viewer.
pub(crate) fn viewer_file(path: &Path) -> bool {
    if playable_file(path) {
        return true;
    }
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
        matches!(
            e.to_ascii_lowercase().as_str(),
            "pdf"
                | "png"
                | "jpg"
                | "jpeg"
                | "gif"
                | "webp"
                | "bmp"
                | "ico"
                | "tif"
                | "tiff"
                | "heic"
                | "heif"
                | "avif"
                | "jfif"
                | "jpe"
                | "jxl"
                | "svg"
                | "svgz"
        )
    })
}

#[cfg(test)]
mod tests {
    use std::{fs, sync::Arc, time::Duration};

    use super::*;
    use crate::{explorer_fs::test_temp_dir, explorer_tree::RowKind};

    fn run(app: &mut RustdownApp, cmd: ExplorerCommand) {
        let ctx = egui::Context::default();
        app.execute(AppCommand::Explorer(cmd), &ctx);
    }

    fn wait_for_tree(app: &mut RustdownApp) {
        let deadline = Instant::now() + Duration::from_secs(5);
        let show_all = app.explorer.show_all_files;
        if let Some(tree) = app.explorer.tree.as_mut() {
            loop {
                let _ = tree.poll(None, Instant::now());
                tree.prepare_rows(show_all);
                if !tree.is_loading() || Instant::now() > deadline {
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }

    fn row_names(app: &RustdownApp) -> Vec<String> {
        app.explorer
            .tree
            .as_ref()
            .map(|tree| tree.rows().iter().map(|row| row.name.clone()).collect())
            .unwrap_or_default()
    }

    fn sample_dir(name: &str) -> PathBuf {
        let dir = test_temp_dir(name);
        let _ = fs::create_dir_all(dir.join("docs"));
        let _ = fs::write(dir.join("a.md"), "# A\n");
        let _ = fs::write(dir.join("docs").join("b.md"), "# B\n");
        let _ = fs::write(dir.join("notes.txt"), "plain\n");
        let _ = fs::write(dir.join("image.png"), [0x89, b'P', b'N', b'G', 0, 0]);
        dir
    }

    #[cfg(windows)]
    #[test]
    fn code_note_rename_retains_exact_name_group_content_and_language()
    -> Result<(), Box<dyn std::error::Error>> {
        let folder = crate::notes::directory()?;
        fs::create_dir_all(&folder)?;
        let old = folder.join("TatilUygula.gs.md");
        let script = "function onOpen() { SpreadsheetApp.getUi(); }";
        fs::write(&old, script)?;
        let outside = tempfile::tempdir()?;
        let mut app = RustdownApp::default();
        app.open_path(outside.path().join("TatilUygula.gs.md"));
        assert_eq!(app.language(), "Markdown");
        app.explorer.note_groups = toml::from_str("folders = ['Alden']")?;
        app.explorer
            .note_groups
            .assign("TatilUygula.gs.md", "Alden");
        app.open_path(old);
        assert_eq!(app.language(), "Google Apps Script");
        for (name, lang) in [
            ("TatilUygula.gs", "Google Apps Script"),
            ("Örnek.html", "HTML"),
            ("Belge.md", "Markdown"),
            ("Belge", "Text"),
        ] {
            let path = app.tab().doc.path.clone().ok_or("missing note")?;
            app.apply_file_action(&FilePrompt {
                path: path.clone(),
                name: name.into(),
                action: FileAction::Rename,
                error: String::new(),
                focus: false,
            })?;
            assert!(!path.exists());
            assert!(app.tab().is_note());
            assert_eq!(app.tab().title(), name);
            assert_eq!(app.language(), lang);
            assert_eq!(app.explorer.note_groups.group(name), "Alden");
            assert_eq!(fs::read_to_string(folder.join(name))?, script);
            let list = crate::notes::scan(&folder, &[])?;
            assert!(list.iter().any(|item| item.key() == name));
            app.request_close_tab(app.tab().id);
            app.open_path(folder.join(name));
            assert_eq!(app.language(), lang);
        }
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    fn keyboard_note_delete_enter_and_escape_keep_the_note()
    -> Result<(), Box<dyn std::error::Error>> {
        use crate::test_harness::{Harness, SCREEN, find_text};
        use egui::{Event, Key, Modifiers};
        let path = crate::notes::create()?;
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or("note name")?;
        let mut h = Harness::with_sidebars();
        let mut app = RustdownApp::default();
        app.explorer.pinned = true;
        app.show_sidebar_page(SidebarPage::Notes);
        let draw = |app: &mut RustdownApp, ctx: &egui::Context, k: Option<Key>| {
            let events = k
                .into_iter()
                .flat_map(|key| {
                    [true, false].map(move |pressed| Event::Key {
                        key,
                        physical_key: None,
                        pressed,
                        modifiers: Modifiers::NONE,
                        repeat: false,
                    })
                })
                .collect();
            let _ = ctx.run(
                egui::RawInput {
                    events,
                    screen_rect: Some(SCREEN),
                    ..Default::default()
                },
                |ctx| {
                    app.show_explorer_panel(ctx);
                    app.show_content_panels(ctx);
                    app.explorer_file_dialog(ctx);
                },
            );
        };
        for key in [Key::Escape, Key::Enter] {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
            let pos = loop {
                // The tab now has exactly the same filename as the notes row.
                let mut output = h.settle(&mut app);
                if let Some(header) = find_text(&output, SidebarPage::Notes.title()) {
                    output
                        .shapes
                        .retain(|s| s.shape.visual_bounding_rect().center().y > header.bottom());
                }
                if let Some(rect) = find_text(&output, name) {
                    break rect.center();
                }
                if std::time::Instant::now() >= deadline {
                    return Err("note row".into());
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            };
            h.click(&mut app, pos);
            draw(&mut app, &h.ctx, Some(Key::Delete));
            assert!(app.explorer.file_prompt.is_some());
            assert!(path.exists());
            draw(&mut app, &h.ctx, Some(key));
            assert!(app.explorer.file_prompt.is_none());
            assert!(path.exists());
            h.wait(0.6);
        }
        Ok(())
    }

    #[test]
    fn notes_panel_creates_edits_saves_and_reopens_without_history_pollution()
    -> Result<(), Box<dyn std::error::Error>> {
        use crate::test_harness::{Harness, find_text};
        let mut h = Harness::with_sidebars();
        let mut app = RustdownApp {
            auto_save: false,
            ..Default::default()
        };
        app.explorer.pinned = true;
        app.show_sidebar_page(SidebarPage::Notes);
        app.explorer.note_groups = toml::from_str("folders = ['Ofis', 'Ofis/Belgeler']")?;
        app.explorer.note_panel.selected = "Ofis/Belgeler".into();
        app.explorer.note_query = "test".to_owned();
        let output = h.settle(&mut app);
        let header =
            find_text(&output, SidebarPage::Notes.title()).ok_or("missing notes header")?;
        let plus = output
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Rect(button)
                    if button.fill == crate::ui_style::accent_fill(&h.ctx.style().visuals)
                        && button.rect.size() == egui::Vec2::splat(24.)
                        && (button.rect.center().y - header.center().y).abs() < 8. =>
                {
                    Some(button.rect.center())
                }
                _ => None,
            })
            .ok_or("missing new note button")?;
        h.click(&mut app, plus);
        let output = h.settle(&mut app);
        let note = find_text(&output, tr!("New note", "Yeni not")).ok_or("missing note menu")?;
        h.click(&mut app, note.center());
        h.settle(&mut app);
        assert!(app.explorer.note_query.is_empty());
        assert!(app.tab().is_note());
        let first = app.tab().doc.path.clone().ok_or("missing note")?;
        assert_eq!(
            app.explorer.note_groups.group(
                first
                    .file_name()
                    .and_then(|n| n.to_str())
                    .ok_or("filename")?
            ),
            "Ofis/Belgeler"
        );
        assert!(app.focus_editor);
        for events in [Vec::new(), vec![egui::Event::Text("İzmir çiçek".into())]] {
            let _ = h.ctx.run(
                egui::RawInput {
                    events,
                    screen_rect: Some(crate::test_harness::SCREEN),
                    ..Default::default()
                },
                |ctx| {
                    app.show_explorer_panel(ctx);
                    app.show_content_panels(ctx);
                },
            );
        }
        assert_eq!(app.tab().doc.text.as_str(), "İzmir çiçek");
        app.tab_mut().auto_save_due_at = Some(Instant::now());
        app.tick_auto_save(&h.ctx);
        assert_eq!(fs::read_to_string(&first)?, "İzmir çiçek");
        run(&mut app, ExplorerCommand::NewNote);
        let second = app.tab().doc.path.clone().ok_or("missing second note")?;
        assert_ne!(first, second);
        app.tab_mut().doc.text = "ikinci".to_owned().into();
        app.tab_mut().note_text_changed(false);
        app.request_close_tab(app.tab().id);
        assert_eq!(fs::read_to_string(&second)?, "ikinci");
        assert!(app.close_prompt.is_none());
        let dir = crate::notes::directory()?;
        let entries = crate::notes::scan(&dir, &[])?;
        assert_eq!(entries.len(), 2);
        assert_eq!(entries.iter().filter(|e| e.matches("izmir")).count(), 1);
        let mut restored = RustdownApp::default();
        restored.restore_explorer(&app.explorer_preferences(), None);
        run(&mut restored, ExplorerCommand::OpenFile(first.clone()));
        run(&mut restored, ExplorerCommand::OpenFile(first.clone()));
        assert_eq!(restored.tabs.len(), 1);
        assert_eq!(restored.tab().doc.text.as_str(), "İzmir çiçek");
        assert!(restored.recent_files.is_empty());
        #[cfg(windows)]
        {
            restored.apply_file_action(&FilePrompt {
                path: first,
                name: "Toplantı".into(),
                action: FileAction::Rename,
                error: String::new(),
                focus: false,
            })?;
            assert_eq!(
                restored.tab().doc.path.as_ref(),
                Some(&dir.join("Toplantı"))
            );
            assert_eq!(fs::read_to_string(dir.join("Toplantı"))?, "İzmir çiçek");
            assert_eq!(
                restored.explorer.note_groups.group("Toplantı"),
                "Ofis/Belgeler"
            );
        }
        Ok(())
    }

    #[test]
    fn drafts_include_all_files_without_a_recent_history_limit() -> std::io::Result<()> {
        let dir = test_temp_dir("all-drafts");
        assert!(list_drafts(&dir.join("absent"))?.is_empty());
        fs::create_dir_all(dir.join("folder"))?;
        for n in 0..52 {
            fs::write(dir.join(format!("{n}.txt")), "text")?;
        }
        let newest = dir.join("taslak");
        let file = fs::File::create_new(&newest)?;
        file.set_modified(std::time::SystemTime::now() + Duration::from_secs(30))?;
        drop(file);
        let files = list_drafts(&dir)?;
        assert_eq!(files.len(), 53);
        assert_eq!(files.first(), Some(&newest));
        assert!(!files.contains(&dir.join("folder")));
        fs::remove_file(&newest)?;
        assert_eq!(list_drafts(&dir)?.len(), 52);
        fs::remove_dir_all(dir)
    }

    #[test]
    fn sidebar_tabs_can_all_be_hidden_and_restored_individually() {
        let mut app = RustdownApp::default();
        app.select_sidebar_page(SidebarPage::Drafts);
        for page in SidebarPage::ALL {
            run(&mut app, ExplorerCommand::ToggleTab(page));
            assert_eq!(
                app.show_explorer,
                !app.explorer.hidden_tabs.contains(&SidebarPage::Drafts)
            );
        }
        let saved = app.explorer_preferences();
        assert_eq!(saved.hidden_tabs, SidebarPage::ALL);
        let mut restored = RustdownApp::default();
        restored.restore_explorer(&saved, None);
        assert_eq!(restored.explorer_preferences(), saved);
        run(
            &mut restored,
            ExplorerCommand::ToggleTab(SidebarPage::Drafts),
        );
        assert!(restored.show_explorer);
        assert_eq!(restored.explorer.page, SidebarPage::Drafts);
        assert_eq!(
            restored.explorer.hidden_tabs,
            SidebarPage::ALL
                .into_iter()
                .filter(|p| *p != SidebarPage::Drafts)
                .collect::<Vec<_>>()
        );
        run(&mut restored, ExplorerCommand::TogglePanel);
        assert_eq!(
            restored.explorer.hidden_tabs,
            SidebarPage::ALL
                .into_iter()
                .filter(|p| !matches!(p, SidebarPage::Folders | SidebarPage::Drafts))
                .collect::<Vec<_>>()
        );
        assert_eq!(restored.explorer.page, SidebarPage::Folders);
    }

    #[test]
    fn new_layout_keeps_remote_tabs_on_the_right_and_respects_saved_positions()
    -> Result<(), Box<dyn std::error::Error>> {
        let fresh: ExplorerPreferences = toml::from_str("")?;
        assert_eq!(fresh.tab_order.side(SidebarTab::Ftp), Side::Right);
        #[cfg(windows)]
        assert_eq!(
            fresh.tab_order.side(SidebarTab::Page(SidebarPage::Ssh)),
            Side::Right
        );
        #[cfg(windows)]
        {
            assert_eq!(SidebarPage::Database.rail_title(), "DB");
            let prior: SidebarOrder = toml::from_str(r#"left = ["browser","ftp"]"#)?;
            assert_eq!(
                prior.right.last(),
                Some(&SidebarTab::Page(SidebarPage::Git))
            );
            assert_eq!(prior.left[0], SidebarTab::Page(SidebarPage::Browser));
        }
        let moved: SidebarOrder = toml::from_str(r#"right = ["drafts","ftp"]"#)?;
        assert_eq!(moved.right[1], SidebarTab::Page(SidebarPage::Notes));
        let custom: SidebarOrder = toml::from_str(
            r#"left = ["ftp", "drafts"]
               right = ["folders", "ftp"]"#,
        )?;
        assert_eq!(
            custom.left,
            [
                SidebarTab::Ftp,
                SidebarTab::Page(SidebarPage::Drafts),
                SidebarTab::Page(SidebarPage::Notes),
                SidebarTab::Page(SidebarPage::Recent),
            ]
        );
        assert_eq!(custom.right[0], SidebarTab::Page(SidebarPage::Folders));
        #[cfg(windows)]
        assert_eq!(custom.right[1], SidebarTab::Page(SidebarPage::Ssh));
        let restored: SidebarOrder = toml::from_str(&toml::to_string(&custom)?)?;
        assert_eq!(restored, custom);
        Ok(())
    }

    #[test]
    fn sidebar_drag_resize_and_restore() -> Result<(), Box<dyn std::error::Error>> {
        let mut h = crate::test_harness::Harness::with_sidebars();
        let mut app = RustdownApp::default();
        // Exercise the original all-left layout and a drop on an empty edge.
        app.explorer.tab_order = toml::from_str(
            r#"left = ["folders", "recent", "drafts", "ssh", "ftp", "rdp", "vnc", "browser", "database", "api", "git"]"#,
        )?;
        app.explorer.pinned = true;
        app.show_sidebar_page(SidebarPage::Folders);
        h.settle(&mut app);
        let tab = |ctx: &egui::Context, name: &str| {
            ctx.read_response(egui::Id::new(("sidebar_tab", name)))
                .map(|r| r.rect.center())
                .ok_or("missing tab")
        };
        let ftp = tab(&h.ctx, "ftp")?;
        let top = tab(&h.ctx, "folders")? - egui::vec2(0., 10.);
        h.drag(&mut app, ftp, top - ftp);
        h.settle(&mut app);
        assert_eq!(app.explorer.tab_order.left[0], SidebarTab::Ftp);
        assert!(!app.remote.panel_open());
        let ftp = tab(&h.ctx, "ftp")?;
        h.drag(&mut app, ftp, egui::pos2(1008., 130.) - ftp);
        h.settle(&mut app);
        assert_eq!(app.explorer.tab_order.right, [SidebarTab::Ftp]);
        assert!(app.remote.panel_open() && app.page_open(SidebarPage::Folders));
        for (right, dx) in [(false, 45.), (true, -55.)] {
            let id = egui::Id::new(("sidebar_grip", right));
            let center = h.ctx.read_response(id).ok_or("missing grip")?.rect.center();
            for offset in [-4.5, 0., 4.5] {
                let pos = center + egui::vec2(offset, 0.);
                for _ in 0..3 {
                    let out = h.hover(&mut app, pos);
                    assert_eq!(
                        out.platform_output.cursor_icon,
                        egui::CursorIcon::ResizeHorizontal
                    );
                }
            }
            let from = center + egui::vec2(if right { 4.5 } else { -4.5 }, 0.);
            h.drag(&mut app, from, egui::vec2(dx, 0.));
            h.settle(&mut app);
            let end = h.ctx.read_response(id).ok_or("lost grip")?.rect.center();
            assert!((end.x - center.x - dx).abs() < 1., "{center:?} {end:?}");
        }
        let saved = app.explorer_preferences();
        let mut restored = RustdownApp::default();
        restored.restore_explorer(&toml::from_str(&toml::to_string(&saved)?)?, None);
        assert_eq!(restored.explorer_preferences(), saved);
        assert!(restored.remote.panel_open() && restored.page_open(SidebarPage::Folders));
        Ok(())
    }

    #[test]
    fn sidebar_switches_on_click_and_reuses_open_tabs() {
        let ctx = egui::Context::default();
        assert!(crate::ui_style::configure_fonts(&ctx).is_ok());
        let dir = sample_dir("sidebar-clicks");
        let mut app = RustdownApp::default();
        app.explorer.pinned = true;
        app.open_folder(&dir);
        app.open_path(dir.join("a.md"));
        app.open_path(dir.join("notes.txt"));
        let frame = |app: &mut RustdownApp, events| {
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(crate::test_harness::SCREEN),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    app.show_explorer_panel(ctx);
                    egui::CentralPanel::default().show(ctx, |_| {});
                },
            );
        };
        let click = |app: &mut RustdownApp, pos| {
            frame(app, vec![egui::Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                frame(
                    app,
                    vec![egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    }],
                );
            }
        };
        frame(&mut app, vec![]);
        app.explorer.collapsed = true;
        for _ in 0..36 {
            frame(
                &mut app,
                vec![egui::Event::PointerMoved(egui::pos2(15.0, 30.0))],
            );
        }
        assert!(app.explorer.collapsed, "hovering must not reopen the pane");
        click(&mut app, egui::pos2(15.0, 124.0));
        assert_eq!(app.explorer.page, SidebarPage::Recent);
        assert!(app.show_explorer && app.explorer.pinned);
        let saved = app.explorer_preferences();
        assert_eq!(saved.page, SidebarPage::Recent);
        run(&mut app, ExplorerCommand::OpenFile(dir.join("a.md")));
        assert_eq!(app.tabs.len(), 2);
        assert_eq!(app.recent_files.len(), 2);
        assert!(app.recent_files[0].ends_with("a.md"));
        click(&mut app, egui::pos2(15.0, 30.0));
        assert_eq!(app.explorer.page, SidebarPage::Folders);
        assert!(app.explorer.tree.is_some());
        click(&mut app, egui::pos2(15.0, 30.0));
        assert!(!app.show_explorer);
        app.restore_explorer(&saved, None);
        assert!(app.show_explorer && app.explorer.pinned);
        assert_eq!(app.explorer.page, SidebarPage::Recent);
        run(&mut app, ExplorerCommand::ClearRecent);
        assert!(app.recent_files.is_empty() && dir.join("a.md").is_file());
        frame(&mut app, vec![]);
        let _ = fs::remove_dir_all(dir);
    }

    #[cfg(windows)]
    #[test]
    fn local_rename_tracks_the_open_tab_and_does_not_replace_another_file() -> Result<(), String> {
        let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
        let original = tmp.path().join("before.txt");
        let renamed = tmp.path().join("after.txt");
        let other = tmp.path().join("other.txt");
        fs::write(&original, b"before").map_err(|e| e.to_string())?;
        fs::write(&other, b"keep").map_err(|e| e.to_string())?;
        let mut app = RustdownApp::default();
        app.open_path(original.clone());
        let mut prompt = FilePrompt {
            path: original.clone(),
            name: "other.txt".to_owned(),
            action: FileAction::Rename,
            error: String::new(),
            focus: false,
        };
        assert!(app.apply_file_action(&prompt).is_err());
        assert_eq!(fs::read(&other).map_err(|e| e.to_string())?, b"keep");
        prompt.name = "after.txt".into();
        app.apply_file_action(&prompt)?;
        assert!(renamed.is_file() && !original.exists());
        assert_eq!(app.tab().doc.path.as_ref(), Some(&renamed));
        prompt.path = renamed.clone();
        prompt.action = FileAction::Delete;
        app.tab_mut().doc.dirty = true;
        assert!(app.apply_file_action(&prompt).is_err());
        assert!(renamed.is_file());
        Ok(())
    }

    #[test]
    fn f5_refreshes_the_hovered_folder_without_inserting_the_time() -> std::io::Result<()> {
        let dir = sample_dir("folder-f5");
        let docs = dir.join("docs");
        let mut app = RustdownApp {
            mode: crate::Mode::Raw,
            ..Default::default()
        };
        app.explorer.pinned = true;
        app.open_folder(&dir);
        run(&mut app, ExplorerCommand::ToggleExpanded(docs.clone()));
        wait_for_tree(&mut app);
        let ctx = egui::Context::default();
        assert!(crate::ui_style::configure_fonts(&ctx).is_ok());
        let draw = |app: &mut RustdownApp, events| {
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(crate::test_harness::SCREEN),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    app.handle_keyboard_shortcuts(ctx);
                    app.show_explorer_panel(ctx);
                    app.show_content_panels(ctx);
                },
            );
        };
        draw(&mut app, Vec::new());
        ctx.memory_mut(|m| m.request_focus(app.tab().editor_id()));
        draw(&mut app, Vec::new());
        let folder = egui::Id::new(("explorer_row", true, &docs));
        let pos = ctx
            .read_response(folder)
            .ok_or_else(|| std::io::Error::other("missing folder"))?
            .rect
            .center();
        let before = app.tab().doc.text.clone();
        fs::write(docs.join("new.php"), "<?php echo 1;")?;
        let f5 = egui::Event::Key {
            key: Key::F5,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        draw(&mut app, vec![egui::Event::PointerMoved(pos), f5.clone()]);
        wait_for_tree(&mut app);
        assert!(row_names(&app).iter().any(|name| name == "new.php"));
        assert_eq!(app.tab().doc.text, before);

        // Moving back to the document restores the editor shortcut.
        let mut release = f5.clone();
        if let egui::Event::Key { pressed, .. } = &mut release {
            *pressed = false;
        }
        draw(
            &mut app,
            vec![release, egui::Event::PointerMoved(egui::pos2(800., 250.))],
        );
        ctx.memory_mut(|m| m.request_focus(app.tab().editor_id()));
        draw(&mut app, vec![f5]);
        // Menu commands inject their event once the editor has focus.
        draw(&mut app, Vec::new());
        assert_ne!(app.tab().doc.text, before);
        Ok(())
    }

    #[test]
    fn shortcut_toggles_the_panel() {
        let cmd = AppCommand::Explorer(ExplorerCommand::TogglePanel);
        let shortcut = cmd.shortcut();
        assert_eq!(
            shortcut,
            Some(KeyboardShortcut::new(
                Modifiers::COMMAND.plus(Modifiers::SHIFT),
                Key::E
            ))
        );
        let mut app = RustdownApp::default();
        assert!(!app.show_explorer);
        run(&mut app, ExplorerCommand::TogglePanel);
        assert!(app.show_explorer);
        run(&mut app, ExplorerCommand::TogglePanel);
        assert!(!app.show_explorer);
    }

    #[test]
    fn open_and_close_folder() {
        let dir = sample_dir("app-open");
        let mut app = RustdownApp::default();
        app.open_folder(&dir);
        assert!(app.show_explorer, "opening a folder shows the panel");
        assert_eq!(
            app.explorer
                .tree
                .as_ref()
                .map(|tree| tree.root().to_path_buf()),
            Some(dir.clone())
        );
        wait_for_tree(&mut app);
        assert_eq!(row_names(&app), ["docs", "a.md", "image.png", "notes.txt"]);
        assert_eq!(app.explorer_preferences().root, Some(dir.clone()));

        run(&mut app, ExplorerCommand::ToggleShowAllFiles);
        wait_for_tree(&mut app);
        assert_eq!(row_names(&app), ["docs", "a.md", "notes.txt"]);

        run(&mut app, ExplorerCommand::CloseFolder);
        assert!(app.explorer.tree.is_none());
        assert_eq!(app.explorer_preferences().root, None);

        // Not a folder: error banner, nothing opened.
        app.open_folder(&dir.join("a.md"));
        assert!(app.explorer.tree.is_none());
        assert!(
            app.tab()
                .error
                .as_deref()
                .is_some_and(|e| e.contains("bir klasör değil"))
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn migrate_old_folder_filter() -> Result<(), Box<dyn std::error::Error>> {
        let mut prefs: ExplorerPreferences = toml::from_str("show_all_files = false")?;
        assert!(prefs.show_all_files && RustdownApp::default().explorer.show_all_files);
        prefs.show_all_files = false;
        let roundtrip: ExplorerPreferences = toml::from_str(&toml::to_string(&prefs)?)?;
        assert!(!roundtrip.show_all_files);
        Ok(())
    }
    #[test]
    fn file_preview_clicks_reuse_then_keep_the_same_tab() -> Result<(), &'static str> {
        let dir = sample_dir("preview-clicks");
        let mut app = RustdownApp::default();
        app.explorer.click_preview = true;
        let mut h = crate::test_harness::Harness::with_sidebars();
        app.explorer.pinned = true;
        app.open_folder(&dir);
        wait_for_tree(&mut app);
        h.settle(&mut app);
        let row = |path: &Path| egui::Id::new(("explorer_row", true, path));
        let a = h
            .ctx
            .read_response(row(&dir.join("a.md")))
            .ok_or("markdown row")?
            .rect
            .center();
        let b = h
            .ctx
            .read_response(row(&dir.join("notes.txt")))
            .ok_or("text row")?
            .rect
            .center();
        h.click(&mut app, a);
        assert!(app.tab().is_preview_tab());
        h.click(&mut app, b);
        assert_eq!(app.tabs.len(), 1);
        assert!(app.tab().is_preview_tab());
        assert!(
            app.tab()
                .doc
                .path
                .as_ref()
                .is_some_and(|p| p.ends_with("notes.txt"))
        );
        let kept = app.tab().id;
        h.wait(0.5);
        h.click(&mut app, b);
        h.click(&mut app, b);
        assert_eq!(app.tab().id, kept);
        assert!(!app.tab().is_preview_tab());
        h.wait(0.5);
        h.click(&mut app, a);
        assert_eq!(app.tabs.len(), 2);
        assert!(app.tab().is_preview_tab());
        app.cycle_tab(false);
        assert_eq!(app.tabs.len(), 1);
        assert_eq!(app.tab().id, kept);
        app.reopen_closed_tab();
        assert_eq!(app.tabs.len(), 1);
        Ok(())
    }

    #[test]
    fn file_preview_protects_edits_and_explicit_opens() {
        let dir = sample_dir("preview-edits");
        let mut app = RustdownApp::default();
        let preview = |app: &mut RustdownApp, file: &str| {
            run(app, ExplorerCommand::PreviewFile(dir.join(file)));
        };
        preview(&mut app, "a.md");
        let first = app.tab().id;
        preview(&mut app, "missing.txt");
        assert_eq!(app.tab().id, first);
        app.tab_mut().doc.text = Arc::new("changed".into());
        app.tab_mut().note_text_changed(false);
        app.tab_mut().doc.text = app.tab().doc.base_text.clone();
        app.tab_mut().note_text_changed(false);
        assert!(!app.tab().doc.dirty && !app.tab().is_preview_tab());
        preview(&mut app, "notes.txt");
        assert_eq!(app.tabs.len(), 2);
        run(&mut app, ExplorerCommand::OpenFile(dir.join("notes.txt")));
        preview(&mut app, "notes.txt");
        assert!(!app.tab().is_preview_tab());
        preview(&mut app, "docs/b.md");
        assert_eq!(app.tabs.len(), 3);
        let temp = app.tab().id;
        app.move_tab(temp, 0);
        app.activate_tab(1);
        assert_eq!(app.tab().id, first);
        assert_eq!(app.tabs.len(), 2);
        preview(&mut app, "docs/b.md");
        app.new_tab();
        assert_eq!(app.tabs.len(), 3);
        assert!(app.tab().is_untouched());
    }

    #[test]
    fn file_preview_close_and_reopen_keep_explicit_tabs() -> std::io::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("sample.txt");
        fs::write(&path, "sample")?;
        let mut app = RustdownApp {
            close_window_with_last_tab: false,
            ..RustdownApp::default()
        };
        run(&mut app, ExplorerCommand::PreviewFile(path));
        app.request_close_tab(app.tab().id);
        assert!(app.tab().is_untouched());
        let second = dir.path().join("other.txt");
        fs::write(&second, "other")?;
        run(&mut app, ExplorerCommand::PreviewFile(second));
        app.reopen_closed_tab();
        assert_eq!(app.tabs.len(), 1);
        assert!(!app.tab().is_preview_tab());
        assert_eq!(app.tab().doc.text.as_str(), "sample");
        Ok(())
    }

    #[test]
    fn clicking_files_opens_tabs_with_text_checks() -> std::io::Result<()> {
        let dir = sample_dir("app-files");
        let mut app = RustdownApp::default();
        app.open_folder(&dir);

        run(&mut app, ExplorerCommand::OpenFile(dir.join("a.md")));
        assert_eq!(app.tabs.len(), 1, "replaces the untouched Untitled tab");
        assert_eq!(app.tab().doc.text.as_str(), "# A\n");

        run(&mut app, ExplorerCommand::OpenFile(dir.join("notes.txt")));
        assert_eq!(app.tabs.len(), 2);
        assert_eq!(app.tab().doc.text.as_str(), "plain\n");

        // Opening an already-open file focuses its tab.
        run(&mut app, ExplorerCommand::OpenFile(dir.join("a.md")));
        assert_eq!((app.tabs.len(), app.active), (2, 0));

        // Viewer documents must never be decoded into editable text tabs.
        for name in [
            "image.png",
            "test.PDF",
            "photo.JpG",
            "şarkı.MP3",
            "video.mp4",
            "film.MkV",
            "ses.flac",
        ] {
            let file = dir.join(name);
            std::fs::write(&file, [0, 1, 2])?;
            assert!(viewer_file(&file));
            run(&mut app, ExplorerCommand::OpenFile(file));
            assert!(app.tab().error.is_none());
            assert_eq!(app.tabs.len(), 2);
        }
        for name in [
            "app.ts",
            "video.mp4.exe",
            "track.mp3.cmd",
            "index.m3u8",
            "audio.url",
            "music.mp3.lnk",
        ] {
            assert!(!viewer_file(&dir.join(name)));
        }
        let binary = dir.join("image.png.exe");
        assert!(!viewer_file(&binary));
        std::fs::write(&binary, [0, 1, 2, 0, 0])?;
        run(&mut app, ExplorerCommand::OpenFile(binary));
        assert_eq!(app.tabs.len(), 2);
        assert!(
            app.tab()
                .error
                .as_deref()
                .is_some_and(|e| e.contains("image.png")),
            "{:?}",
            app.tab().error
        );

        // A file deleted since the listing: no empty document is created.
        run(&mut app, ExplorerCommand::OpenFile(dir.join("deleted.md")));
        assert_eq!(app.tabs.len(), 2);
        assert!(
            app.tab()
                .error
                .as_deref()
                .is_some_and(|e| e.contains("deleted.md artık mevcut değil"))
        );
        let _ = fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn favorites_track_the_selected_folder_and_parent_of_a_file() -> std::io::Result<()> {
        use crate::explorer_ui::manager::favorite_dir;
        let tmp = tempfile::tempdir()?;
        let docs = tmp.path().join("docs");
        fs::create_dir(&docs)?;
        let file = docs.join("file.md");
        fs::write(&file, "")?;
        let mut app = RustdownApp::default();
        app.open_folder(tmp.path());
        wait_for_tree(&mut app);
        run(&mut app, ExplorerCommand::ToggleExpanded(docs.clone()));
        wait_for_tree(&mut app);
        let tree = app
            .explorer
            .tree
            .as_ref()
            .ok_or_else(|| std::io::Error::other("missing tree"))?;
        assert_eq!(favorite_dir(tree, None), docs);
        assert_eq!(favorite_dir(tree, Some(&file)), docs);
        Ok(())
    }

    #[test]
    fn auto_hide_waits_for_exit_and_respects_pin() {
        let mut state = ExplorerState::default();
        assert!(state.update_auto_hide(1.0, false).is_some());
        assert!(!state.collapsed);
        assert!(state.update_auto_hide(1.3, true).is_none());
        assert!(state.update_auto_hide(2.0, false).is_some());
        assert!(state.update_auto_hide(2.5, false).is_some());
        assert!(state.collapsed);
        state.expand_panel();
        state.pinned = true;
        assert!(state.update_auto_hide(3.0, false).is_none());
        assert!(state.update_auto_hide(10.0, false).is_none());
        assert!(!state.collapsed);
    }

    #[test]
    fn explicit_reveal_reopens_a_collapsed_branch_and_switches_roots_only_if_needed() {
        let dir = sample_dir("explicit-reveal");
        let mut app = RustdownApp::default();
        app.open_folder(&dir);
        let nested = dir.join("docs").join("b.md");
        app.open_path(nested.clone());
        let id = app.tab().id;
        app.sync_explorer_with_active_tab();
        if let Some(tree) = app.explorer.tree.as_mut() {
            tree.collapse_all();
        }
        app.explorer.page = SidebarPage::Recent;
        app.explorer.hidden_tabs.push(SidebarPage::Folders);
        app.explorer.collapsed = true;
        app.show_explorer = false;
        run(&mut app, ExplorerCommand::RevealTab(id));
        wait_for_tree(&mut app);
        assert!(app.show_explorer && !app.explorer.collapsed);
        assert_eq!(app.explorer.page, SidebarPage::Folders);
        assert!(!app.explorer.hidden_tabs.contains(&SidebarPage::Folders));
        assert!(app.explorer.tree.as_mut().is_some_and(|tree| {
            tree.root() == dir
                && tree.is_expanded(&dir.join("docs"))
                && tree.selected() == Some(nested.as_path())
                && tree.take_scroll_index().is_some()
        }));

        let other = sample_dir("explicit-outside");
        let path = other.join("a.md");
        app.open_path(path.clone());
        let id = app.tab().id;
        run(&mut app, ExplorerCommand::RevealTab(id));
        assert!(app.explorer.tree.as_ref().is_some_and(|tree| {
            tree.root() == other && tree.selected() == Some(path.as_path())
        }));
    }

    #[test]
    fn explicit_reveal_does_not_change_the_file_filter() {
        let dir = sample_dir("explicit-filter");
        let mut app = RustdownApp::default();
        app.open_folder(&dir);
        app.explorer.show_all_files = false;
        let image = dir.join("image.png");
        if let Some(tree) = app.explorer.tree.as_mut() {
            tree.reveal_explicit(image);
        }
        wait_for_tree(&mut app);
        assert!(row_names(&app).iter().any(|name| name == "image.png"));
        assert!(!app.explorer.show_all_files);
        if let Some(tree) = app.explorer.tree.as_mut() {
            tree.reveal(None);
        }
        wait_for_tree(&mut app);
        assert!(!row_names(&app).iter().any(|name| name == "image.png"));
    }

    #[test]
    fn active_tab_is_highlighted_and_revealed() {
        let dir = sample_dir("app-reveal");
        let ctx = egui::Context::default();
        assert!(crate::ui_style::configure_fonts(&ctx).is_ok());
        let mut app = RustdownApp::default();
        app.open_folder(&dir);
        let nested = dir.join("docs").join("b.md");
        app.open_path(nested.clone());

        let frame = |app: &mut RustdownApp| {
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                app.show_explorer_panel(ctx);
                egui::CentralPanel::default().show(ctx, |_| {});
            });
        };
        frame(&mut app);
        wait_for_tree(&mut app);
        frame(&mut app);
        let tree = app.explorer.tree.as_ref();
        assert!(tree.is_some_and(|tree| tree.is_expanded(&dir.join("docs"))));
        assert_eq!(
            tree.and_then(ExplorerTree::selected),
            Some(nested.as_path())
        );
        let rows: Vec<(String, RowKind)> = tree
            .map(|tree| {
                tree.rows()
                    .iter()
                    .map(|r| (r.name.clone(), r.kind.clone()))
                    .collect()
            })
            .unwrap_or_default();
        assert_eq!(
            rows[0],
            ("docs".to_owned(), RowKind::Folder { expanded: true })
        );
        assert_eq!(rows[1].0, "b.md");

        // Switching to a tab outside the root clears the highlight.
        app.new_tab();
        app.tab_mut().doc.text = Arc::new("x".to_owned());
        frame(&mut app);
        assert_eq!(
            app.explorer.tree.as_ref().and_then(ExplorerTree::selected),
            None
        );

        // The panel also renders with no folder and with a missing root.
        run(&mut app, ExplorerCommand::CloseFolder);
        frame(&mut app);
        app.open_folder(&dir);
        let _ = fs::remove_dir_all(&dir);
        if let Some(tree) = app.explorer.tree.as_mut() {
            tree.check_root();
        }
        assert!(
            app.explorer
                .tree
                .as_ref()
                .is_some_and(ExplorerTree::root_missing)
        );
        frame(&mut app);
    }

    #[test]
    fn preferences_restore_root_only_if_it_exists() {
        let dir = sample_dir("app-prefs");
        let prefs = ExplorerPreferences {
            note_groups: crate::groups::Groups::default(),
            places: crate::remote::desktop::Places::default(),
            visible: false,
            page: SidebarPage::Recent,
            hidden_tabs: vec![SidebarPage::Drafts],
            tab_order: SidebarOrder::default(),
            other_page: None,
            ftp_visible: false,
            panel_widths: [PANEL_DEFAULT_WIDTH as u16; 2],
            pinned: true,
            root: Some(dir.clone()),
            click_preview: true,
            show_all_files: true,
        };
        let mut app = RustdownApp::default();
        app.restore_explorer(&prefs, None);
        assert!(app.explorer.tree.is_some());
        assert!(!app.show_explorer, "a hidden panel stays hidden");
        assert!(app.explorer.show_all_files);
        assert_eq!(app.explorer_preferences(), prefs);

        let gone = ExplorerPreferences {
            note_groups: crate::groups::Groups::default(),
            places: crate::remote::desktop::Places::default(),
            visible: true,
            page: SidebarPage::Folders,
            hidden_tabs: Vec::new(),
            tab_order: SidebarOrder::default(),
            other_page: None,
            ftp_visible: false,
            panel_widths: [PANEL_DEFAULT_WIDTH as u16; 2],
            pinned: false,
            root: Some(dir.join("gone")),
            click_preview: false,
            show_all_files: false,
        };
        let mut app = RustdownApp::default();
        app.restore_explorer(&gone, None);
        assert!(app.explorer.tree.is_none());
        assert!(app.show_explorer);

        // A folder from the command line wins and shows the panel.
        let mut app = RustdownApp::default();
        app.restore_explorer(&gone, Some(&dir.join("docs")));
        assert_eq!(
            app.explorer
                .tree
                .as_ref()
                .map(|tree| tree.root().to_path_buf()),
            Some(dir.join("docs"))
        );
        assert!(app.show_explorer);

        let toml = toml::to_string(&prefs).unwrap_or_default();
        let back: ExplorerPreferences = toml::from_str(&toml).unwrap_or_default();
        assert_eq!(back, prefs);
        let empty: ExplorerPreferences = toml::from_str("").unwrap_or_default();
        assert_eq!(empty, ExplorerPreferences::default());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn folder_argument_opens_the_explorer_in_edit_mode() {
        let dir = sample_dir("app-cli");
        let options = crate::cli::parse_launch_options([dir.as_os_str().to_owned()]);
        assert_eq!(
            options.mode,
            crate::Mode::Edit,
            "a folder is not a document"
        );
        let app = RustdownApp::from_launch_options(options);
        assert_eq!(
            app.explorer
                .tree
                .as_ref()
                .map(|tree| tree.root().to_path_buf()),
            Some(dir.clone())
        );
        assert!(app.show_explorer);
        assert!(app.tab().doc.path.is_none(), "no tab for the folder");
        assert!(app.tab().error.is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn copy_path_and_reveal_do_not_touch_tabs() {
        let dir = sample_dir("app-copy");
        let mut app = RustdownApp::default();
        let ctx = egui::Context::default();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            app.execute(
                AppCommand::Explorer(ExplorerCommand::CopyPath(dir.join("a.md"))),
                ctx,
            );
        });
        run(
            &mut app,
            ExplorerCommand::RevealInFileExplorer(dir.join("a.md")),
        );
        assert!(app.tab().error.is_none());
        assert_eq!(app.tabs.len(), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn launch_paths_route_folders_to_explorer_and_files_to_tabs() {
        let dir = sample_dir("app-route");
        let mut app = RustdownApp::default();
        app.open_path_or_folder(dir.clone());
        assert!(app.show_explorer, "a folder opens the explorer");
        assert_eq!(app.explorer_preferences().root, Some(dir.clone()));
        assert_eq!(app.tabs.len(), 1, "a folder does not open a tab");

        app.open_path_or_folder(dir.join("a.md"));
        assert!(app.tab().doc.path.as_deref() == Some(dir.join("a.md").as_path()));
        let _ = fs::remove_dir_all(&dir);
    }
}
