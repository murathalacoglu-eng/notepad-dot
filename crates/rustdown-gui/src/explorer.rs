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

use eframe::egui::{self, Key, KeyboardShortcut, Modifiers};
use serde::{Deserialize, Serialize};

use crate::{
    RustdownApp,
    commands::AppCommand,
    explorer_fs::{
        check_text_file, create_untitled_markdown, display_path, normalize_root,
        reveal_in_file_explorer,
    },
    explorer_tree::ExplorerTree,
    explorer_ui, is_markdown_path,
    tab::TabId,
};

const PANEL_DEFAULT_WIDTH: f32 = 240.0;
const PANEL_MIN_WIDTH: f32 = 160.0;
const PANEL_MAX_WIDTH: f32 = 600.0;

/// Folder tree commands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ExplorerCommand {
    /// File → Open folder… (folder picker).
    OpenFolderDialog,
    SearchInFolder(Option<PathBuf>),
    SearchHit(PathBuf, std::ops::Range<usize>),
    WriteMatches(bool),
    /// File → Close folder.
    CloseFolder,
    /// View → Explorer.
    TogglePanel,
    ToggleTab(SidebarPage),
    ClearRecent,
    TogglePin,
    /// Show every file, not just Markdown.
    ToggleShowAllFiles,
    /// Re-read every shown folder.
    Refresh,
    CollapseAll,
    /// Expand or collapse a folder row.
    ToggleExpanded(PathBuf),
    /// Open a file in a tab (or focus its tab).
    OpenFile(PathBuf),
    FileAction(PathBuf, FileAction),
    /// Create `Adsız.md` (`Adsız 2.md`, …) in a folder and open it.
    NewMarkdownFile(PathBuf),
    CopyPath(PathBuf),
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
    #[cfg(windows)]
    Ssh,
}

impl SidebarPage {
    #[cfg(not(windows))]
    pub(crate) const ALL: [Self; 3] = [Self::Folders, Self::Recent, Self::Drafts];
    #[cfg(windows)]
    pub(crate) const ALL: [Self; 4] = [Self::Folders, Self::Recent, Self::Drafts, Self::Ssh];

    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Folders => tr!("Folder tree", explorer_ui::PANEL_TITLE),
            Self::Recent => tr!("Recent files", "Son dosyalar"),
            Self::Drafts => tr!("Drafts", "Taslaklar"),
            #[cfg(windows)]
            Self::Ssh => "SSH",
        }
    }
}

/// Explorer settings persisted in `settings.toml` (`[explorer]` table).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ExplorerPreferences {
    /// The panel is shown (View → Explorer).
    pub visible: bool,
    pub(crate) page: SidebarPage,
    pub(crate) hidden_tabs: Vec<SidebarPage>,
    pub pinned: bool,
    /// The open folder; restored at startup if it still exists.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub root: Option<PathBuf>,
    /// The old `show_all_files=false` was the implicit Markdown-only default.
    /// Persist explicit filter choices separately after this one-time migration.
    #[serde(rename = "include_all_files")]
    pub show_all_files: bool,
}

impl Default for ExplorerPreferences {
    fn default() -> Self {
        Self {
            visible: false,
            page: SidebarPage::Folders,
            hidden_tabs: Vec::new(),
            pinned: false,
            root: None,
            show_all_files: true,
        }
    }
}

/// App-level explorer state (the panel's visibility is
/// `RustdownApp::show_explorer`).
#[derive(Default)]
pub(crate) struct ExplorerState {
    #[cfg(windows)]
    pub(crate) icons: crate::shell_icons::Icons,
    /// The open folder's tree; `None` when no folder is open.
    pub(crate) tree: Option<ExplorerTree>,
    file_prompt: Option<FilePrompt>,
    pub(crate) show_all_files: bool,
    pub(crate) pinned: bool,
    pub(crate) page: SidebarPage,
    pub(crate) hidden_tabs: Vec<SidebarPage>,
    pub(crate) search: crate::folder_search::Search,
    pub(crate) drafts: DraftList,
    collapsed: bool,
    hide_at: Option<f64>,
    /// Active tab (id and path) the tree last revealed; the tree re-syncs
    /// when either changes.
    synced: Option<(TabId, Option<PathBuf>)>,
    /// Keep an explicit reveal visible until the next interaction, even when unpinned.
    revealed: Option<TabId>,
}

#[derive(Default)]
pub(crate) struct DraftList {
    pub(crate) files: Vec<PathBuf>,
    pub(crate) error: Option<std::io::Error>,
    pending: Option<std::sync::mpsc::Receiver<std::io::Result<Vec<PathBuf>>>>,
    pub(crate) loaded: bool,
    next_scan: Option<Instant>,
}

impl DraftList {
    fn poll(&mut self, ctx: &egui::Context) {
        use std::{sync::mpsc, time::Duration};
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(Ok(files)) => {
                    self.files = files;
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
        match std::thread::Builder::new().spawn(move || {
            let _ = tx.send(list_drafts(&crate::tab::draft_dir()));
            repaint.request_repaint();
        }) {
            Ok(_) => self.pending = Some(rx),
            Err(err) => self.error = Some(err),
        }
    }
}

fn list_drafts(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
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
    Ok(files.into_iter().map(|(_, path)| path).collect())
}

impl ExplorerState {
    pub(crate) fn initial() -> Self {
        Self {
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
            ExplorerCommand::SearchInFolder(scope) => self.begin_folder_search(ctx, scope),
            ExplorerCommand::WriteMatches(undo) => self.write_folder_matches(ctx, undo),
            ExplorerCommand::SearchHit(path, span) => {
                self.open_from_explorer(path.clone());
                if self.tab().has_path(&crate::tab::canonical_path(&path))
                    && self.tab().text_editor()
                    && self.tab().doc.text.get(span.clone()).is_some()
                {
                    self.select_span(ctx, span, false);
                }
            }
            ExplorerCommand::OpenFolderDialog => {
                let mut dialog = rfd::FileDialog::new();
                if let Some(start) = self.folder_dialog_start() {
                    dialog = dialog.set_directory(start);
                }
                if let Some(dir) = dialog.pick_folder() {
                    self.open_folder(&dir);
                    self.save_preferences();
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
                    if !self.remote.panel_open() && self.explorer.page == page {
                        self.show_explorer = false;
                    }
                    self.save_preferences();
                }
            }
            ExplorerCommand::TogglePanel => {
                self.explorer
                    .hidden_tabs
                    .retain(|&p| p != SidebarPage::Folders);
                self.show_explorer = self.remote.leave_panel()
                    || !self.show_explorer
                    || self.explorer.collapsed
                    || self.explorer.page != SidebarPage::Folders;
                self.explorer.page = SidebarPage::Folders;
                self.explorer.expand_panel();
                self.explorer.synced = None;
                self.save_preferences();
            }
            ExplorerCommand::ClearRecent => self.execute(AppCommand::ClearRecentFiles, ctx),
            ExplorerCommand::TogglePin => {
                self.explorer.pinned = !self.explorer.pinned;
                self.explorer.expand_panel();
                self.save_preferences();
            }
            ExplorerCommand::ToggleShowAllFiles => {
                self.explorer.show_all_files = !self.explorer.show_all_files;
                self.save_preferences();
            }
            ExplorerCommand::Refresh => {
                if let Some(tree) = self.explorer.tree.as_mut() {
                    tree.refresh_all();
                }
            }
            ExplorerCommand::CollapseAll => {
                if let Some(tree) = self.explorer.tree.as_mut() {
                    tree.collapse_all();
                }
            }
            ExplorerCommand::ToggleExpanded(dir) => {
                if let Some(tree) = self.explorer.tree.as_mut() {
                    tree.toggle_expanded(&dir);
                }
            }
            ExplorerCommand::OpenFile(path) => self.open_from_explorer(path),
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
            ExplorerCommand::NewMarkdownFile(dir) => self.new_markdown_file(&dir),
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
        self.explorer.tree = Some(ExplorerTree::new(root));
        self.explorer.synced = None;
        self.show_folder_tree();
    }

    fn show_folder_tree(&mut self) {
        self.remote.leave_panel();
        self.explorer.page = SidebarPage::Folders;
        self.explorer
            .hidden_tabs
            .retain(|&p| p != SidebarPage::Folders);
        self.explorer.search.reset();
        self.explorer.expand_panel();
        self.show_explorer = true;
    }

    fn reveal_tab(&mut self, id: TabId) {
        let Some(index) = self.tab_index(id) else {
            return;
        };
        self.activate_tab(index);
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
            self.show_explorer = true;
            self.explorer.expand_panel();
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
        self.explorer.tree = None;
        self.explorer.synced = None;
    }

    /// Startup: apply saved explorer settings.  A folder given on the
    /// command line wins over the saved root and shows the panel; the saved
    /// root is reopened only if it still exists.
    pub(crate) fn restore_explorer(&mut self, prefs: &ExplorerPreferences, folder: Option<&Path>) {
        self.explorer.pinned = prefs.pinned;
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
            self.explorer.page = prefs.page;
            self.explorer.hidden_tabs.clone_from(&prefs.hidden_tabs);
            self.show_explorer &= !prefs.hidden_tabs.contains(&prefs.page);
        }
    }

    /// Current explorer settings, for `save_preferences`.
    pub(crate) fn explorer_preferences(&self) -> ExplorerPreferences {
        ExplorerPreferences {
            visible: self.show_explorer,
            page: self.explorer.page,
            hidden_tabs: self.explorer.hidden_tabs.clone(),
            pinned: self.explorer.pinned,
            root: self
                .explorer
                .tree
                .as_ref()
                .map(|tree| tree.root().to_path_buf()),
            show_all_files: self.explorer.show_all_files,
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
        if !is_markdown_path(&path)
            && !viewer_file(&path)
            && let Err(message) = check_text_file(&path)
        {
            self.tab_mut().error = Some(message);
            return;
        }
        self.open_path(path);
    }

    fn new_markdown_file(&mut self, dir: &Path) {
        match create_untitled_markdown(dir) {
            Ok(path) => {
                if let Some(tree) = self.explorer.tree.as_mut() {
                    tree.expand(dir);
                    tree.refresh_dir(dir);
                }
                self.open_path(path);
            }
            Err(err) => {
                self.tab_mut().error = Some(tr_format!(
                    [err],
                    "Couldn't create a file in {}: {err}",
                    "Dosya oluşturulamadı ({}): {err}",
                    display_path(dir)
                ));
            }
        }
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
            !self.remote.panel_open()
                && self.show_explorer
                && self.explorer.page == SidebarPage::Folders,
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
        self.transfers_menu_item(ui);
        crate::menu::submenu(ui, tr!("Sidebar tabs", "Sol panel sekmeleri"), |ui| {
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
        self.remote.leave_panel();
        self.explorer.hidden_tabs.retain(|p| *p != SidebarPage::Ssh);
        self.explorer.page = SidebarPage::Ssh;
        self.show_explorer = true;
        self.explorer.expand_panel();
        self.save_preferences();
    }
    fn select_sidebar_page(&mut self, page: SidebarPage) {
        let was_open = !self.remote.leave_panel()
            && self.show_explorer
            && !self.explorer.collapsed
            && self.explorer.page == page;
        self.show_explorer = !was_open;
        self.explorer.page = page;
        if page == SidebarPage::Drafts {
            self.explorer.drafts.next_scan = None;
        }
        self.explorer.expand_panel();
        self.save_preferences();
    }

    pub(crate) fn refresh_folder_shortcut(&mut self, ctx: &egui::Context) -> bool {
        if self.focus_mode || !self.show_explorer || self.explorer.collapsed {
            return false;
        }
        let Some(target) = explorer_ui::f5_target(ctx) else {
            return false;
        };
        match target {
            explorer_ui::RefreshTarget::Local(path) => {
                if !self.remote.panel_open()
                    && self.explorer.page == SidebarPage::Folders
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

    /// The narrow tab strip remains available when the pane is closed.
    pub(crate) fn show_explorer_panel(&mut self, ctx: &egui::Context) {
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
        self.explorer.search.poll();
        self.poll_explorer(ctx);
        let active = (self.show_explorer && !self.explorer.collapsed).then_some(self.explorer.page);
        let tabs = SidebarPage::ALL
            .into_iter()
            .filter(|p| !self.explorer.hidden_tabs.contains(p));
        let has_remote = self.remote.has_tab();
        let count = tabs.clone().count() + usize::from(has_remote);
        if count == 0 {
            return;
        }
        let rail = egui::SidePanel::left("explorer_rail")
            .resizable(false)
            .exact_width(38.0)
            .frame(explorer_ui::panel_frame(&ctx.style()))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .show(ui, |ui| {
                        explorer_ui::sidebar_tabs(
                            ui,
                            active,
                            tabs,
                            count,
                            &mut self.remote,
                            has_remote,
                        )
                    })
                    .inner
            });
        if std::mem::take(&mut self.remote.picked) {
            let close = self.remote.panel_open() && self.show_explorer && !self.explorer.collapsed;
            self.show_explorer = !close;
            if close {
                self.remote.disconnect_all();
                self.remote.leave_panel();
            } else {
                self.remote.accounts_panel = true;
            }
            self.explorer.expand_panel();
        }
        if let Some(page) = rail.inner {
            self.select_sidebar_page(page);
        }
        if !self.show_explorer || self.explorer.collapsed {
            return;
        }
        if !self.remote.panel_open() && self.explorer.page == SidebarPage::Folders {
            self.sync_explorer_with_active_tab();
        } else if self.explorer.page == SidebarPage::Drafts {
            self.explorer.drafts.poll(ctx);
        }
        let mut commands = Vec::new();
        let panel = egui::SidePanel::left("explorer")
            .resizable(true)
            .default_width(PANEL_DEFAULT_WIDTH)
            .width_range(PANEL_MIN_WIDTH..=PANEL_MAX_WIDTH)
            .frame(explorer_ui::panel_frame(&ctx.style()))
            .show(ctx, |ui| {
                if self.remote.panel_open() {
                    ui.horizontal(|ui| {
                        ui.add_space(3.);
                        explorer_ui::pin_button(ui, self.explorer.pinned, &mut commands);
                        self.remote.panel_header(ui);
                    });
                    self.remote.panel(ui);
                    return;
                }
                match self.explorer.page {
                    SidebarPage::Folders => {
                        explorer_ui::panel_contents(ui, &mut self.explorer, &mut commands);
                    }
                    #[cfg(windows)]
                    SidebarPage::Ssh => {
                        ui.horizontal(|ui| {
                            ui.add_space(3.);
                            explorer_ui::pin_button(ui, self.explorer.pinned, &mut commands);
                            self.remote.ssh_header(ui);
                        });
                        self.remote.ssh_panel(ui);
                    }
                    SidebarPage::Recent | SidebarPage::Drafts => explorer_ui::file_list_panel(
                        ui,
                        &mut self.explorer,
                        &self.recent_files,
                        self.tabs[self.active].doc.path.as_deref(),
                        &mut commands,
                    ),
                }
            });
        let (now, interacting) = ctx.input(|i| {
            (
                i.time,
                i.pointer.any_down()
                    || !i.raw.hovered_files.is_empty()
                    || i.pointer.hover_pos().is_some_and(|p| {
                        panel
                            .response
                            .rect
                            .union(rail.response.rect)
                            .expand(5.0)
                            .contains(p)
                    }),
            )
        });
        if let Some(delay) = self.explorer.update_auto_hide(
            now,
            interacting
                || self.explorer.revealed.is_some()
                || (self.explorer.page == SidebarPage::Folders
                    && !self.remote.panel_open()
                    && self.explorer.search.active())
                || self.remote.dialog_open()
                || egui::Popup::is_any_open(ctx),
        ) {
            ctx.request_repaint_after(delay);
        }
        for cmd in commands {
            let row_open = matches!(cmd, ExplorerCommand::OpenFile(_));
            self.execute_explorer(cmd, ctx);
            if row_open && explorer_ui::row_focused(ctx) {
                self.focus_editor = false;
            }
        }
    }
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
        self.file_prompt.is_some()
    }
}
impl RustdownApp {
    pub(crate) fn explorer_file_dialog(&mut self, ctx: &egui::Context) {
        use crate::dialog::{self, Role};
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
                ui.label(display_path(&prompt.path));
                if rename {
                    enter = explorer_ui::name_input(
                        ui,
                        &mut prompt.name,
                        std::mem::take(&mut prompt.focus),
                    );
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
        let name = &prompt.name;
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
                    dest.join(suffix)
                });
                tab.doc.image_uri_scheme = crate::default_image_uri_scheme(tab.doc.path.as_deref());
                tab.reset_disk_sync_state();
            } else {
                if self.tabs.len() == 1 {
                    self.new_tab();
                }
                self.close_tab_now(idx);
            }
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
    fn new_markdown_file_creates_unique_names_and_opens_them() {
        let dir = sample_dir("app-new");
        let mut app = RustdownApp::default();
        app.open_folder(&dir);
        wait_for_tree(&mut app);
        let docs = dir.join("docs");
        run(&mut app, ExplorerCommand::NewMarkdownFile(docs.clone()));
        run(&mut app, ExplorerCommand::NewMarkdownFile(docs.clone()));
        assert!(docs.join("Adsız.md").is_file());
        assert!(docs.join("Adsız 2.md").is_file());
        assert_eq!(
            app.tab().doc.path.as_deref(),
            Some(docs.join("Adsız 2.md").as_path())
        );
        assert!(
            app.explorer
                .tree
                .as_ref()
                .is_some_and(|tree| tree.is_expanded(&docs))
        );
        wait_for_tree(&mut app);
        let names = row_names(&app);
        assert!(names.contains(&"Adsız 2.md".to_owned()), "{names:?}");

        run(
            &mut app,
            ExplorerCommand::NewMarkdownFile(dir.join("missing")),
        );
        assert!(
            app.tab()
                .error
                .as_deref()
                .is_some_and(|e| e.contains("Dosya oluşturulamadı"))
        );
        let _ = fs::remove_dir_all(&dir);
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
            visible: false,
            page: SidebarPage::Recent,
            hidden_tabs: vec![SidebarPage::Drafts],
            pinned: true,
            root: Some(dir.clone()),
            show_all_files: true,
        };
        let mut app = RustdownApp::default();
        app.restore_explorer(&prefs, None);
        assert!(app.explorer.tree.is_some());
        assert!(!app.show_explorer, "a hidden panel stays hidden");
        assert!(app.explorer.show_all_files);
        assert_eq!(app.explorer_preferences(), prefs);

        let gone = ExplorerPreferences {
            visible: true,
            page: SidebarPage::Folders,
            hidden_tabs: Vec::new(),
            pinned: false,
            root: Some(dir.join("gone")),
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
