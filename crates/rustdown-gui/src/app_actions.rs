use std::path::{Path, PathBuf};

use eframe::egui;

use super::{
    BundledDoc, CloseChoice, ClosePrompt, Mode, RustdownApp, clamped_zoom_factor,
    open_files_dialog, zoom_with_factor, zoom_with_step,
};
use crate::{
    cli::LaunchOptions,
    live_format, nav, preferences,
    tab::{Tab, TabId, canonical_path},
    ui_style,
};

/// Window title suffix, Notepad style: `*notes.md - <app name>`.
pub(crate) const TITLE_SUFFIX: &str = concat!(" - ", crate::app_identity::app_name!());

impl RustdownApp {
    pub(crate) fn from_launch_options(options: LaunchOptions) -> Self {
        let prefs = preferences::UserPreferences::load();
        prefs.language.apply();
        Self::from_launch_options_and_preferences(options, &prefs)
    }

    /// The app for `options`, with the settings in `prefs`.
    pub(crate) fn from_launch_options_and_preferences(
        mut options: LaunchOptions,
        prefs: &preferences::UserPreferences,
    ) -> Self {
        // A folder argument opens it in the Explorer instead of a tab.
        let folder = options.path.take_if(|path| path.is_dir());

        let mut app = Self {
            chosen_mode: Mode::from_str_lossy(&prefs.mode).unwrap_or_default(),
            new_files_mode: Mode::from_str_lossy(&prefs.new_files_mode),
            heading_color_mode: prefs.heading_color_mode,
            side_by_side_scroll_sync: prefs.side_by_side_scroll_sync,
            auto_save: prefs.auto_save,
            language: prefs.language,
            shortcuts: crate::shortcuts::Shortcuts::load(&prefs.shortcuts),
            theme: ui_style::ThemeChoice::from_str_lossy(&prefs.theme).unwrap_or_default(),
            word_wrap: prefs.word_wrap,
            status_bar_visible: prefs.show_status_bar,
            #[cfg(windows)]
            close_to_tray: prefs.close_to_tray,
            #[cfg(windows)]
            quick_access: crate::quick_access::Launcher::new(prefs.quick_access.clone()),
            #[cfg(windows)]
            desktop: crate::desktop_tools::Panel::new(prefs.desktop_tools.clone()),
            show_format_toolbar: prefs.show_format_toolbar,
            paper: prefs.paper,
            close_window_with_last_tab: prefs.close_window_with_last_tab,
            window: crate::window_state::WindowState::from_preferences(prefs),
            recent_files: prefs
                .recent_files
                .iter()
                .take(Self::RECENT_FILES)
                .map(PathBuf::from)
                .collect(),
            zoom: clamped_zoom_factor(prefs.zoom_factor),
            ..Self::default()
        };
        app.code.settings.clone_from(&prefs.code_settings);
        app.desk.prefs = prefs.editor_options;
        app.set_spell_languages(prefs.spell_languages, prefs.spell_check);
        app.remote.hide_transfers = prefs.hide_transfers;
        app.remote.show_queue = prefs.expand_transfers;
        app.restore_explorer(&prefs.explorer, folder.as_deref());
        // The start tab and the file opened take Settings → New files open
        // in; a mode flag on the command line wins.
        let untitled = app.untitled_mode();
        app.mode = untitled;
        app.tab_mut().mode = untitled;
        if let Some(path) = options.path {
            app.open_path(path);
        }
        if options.mode_explicit {
            app.mode = options.mode;
            app.tab_mut().mode = options.mode;
        }
        app
    }

    // ── Tabs ────────────────────────────────────────────────────────────

    /// The active tab.
    pub(crate) fn tab(&self) -> &Tab {
        &self.tabs[self.active]
    }

    /// The active tab, mutably.
    pub(crate) fn tab_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.active]
    }

    pub(crate) fn tab_index(&self, id: TabId) -> Option<usize> {
        self.tabs.iter().position(|tab| tab.id == id)
    }

    fn can_replace_preview(&self) -> bool {
        self.tab().is_preview_tab() && !self.remote.writing(self.tab().id)
    }

    /// The old preview can disappear, so use self.active after switching.
    pub(crate) fn activate_tab(&mut self, index: usize) {
        if index >= self.tabs.len() || index == self.active {
            return;
        }
        if self.can_replace_preview() {
            // Automatic dismissals don't displace explicitly closed tabs in Ctrl+Shift+T.
            self.tabs.remove(self.active);
            self.active = index - usize::from(self.active < index);
        } else {
            self.store_active_mode();
            self.tab_mut().temporary = false;
            self.active = index;
        }
        self.on_active_tab_changed();
    }

    /// Before the active tab changes: keep its mode in the tab.
    pub(crate) fn store_active_mode(&mut self) {
        #[cfg(windows)]
        if self.tab().sheet.is_some() {
            self.tab_mut().flush_draft();
        }
        let mode = self.mode;
        self.tab_mut().mode = mode;
    }

    /// After the active tab changed (call [`Self::store_active_mode`]
    /// before): the new active tab's mode, search and focus.
    pub(crate) fn on_active_tab_changed(&mut self) {
        // Each tab keeps its own mode (and the caches for it).
        self.mode = self.tab().mode;
        // `edit_seq` is per document, so a cached count may belong to another tab.
        self.search.invalidate_match_cache();
        self.scroll_to_active_tab = true;
        self.focus_editor = true;
    }

    /// Settings → New files open in, or the mode last chosen.
    fn new_files_mode(&self) -> Mode {
        self.new_files_mode.unwrap_or(self.chosen_mode)
    }

    /// The mode of a newly opened file: a plain text file (`.txt`) shows
    /// as plain text, others in [`Self::new_files_mode`].
    fn file_mode(&self, path: &Path) -> Mode {
        if crate::notes::contains(path) {
            self.untitled_mode()
        } else if crate::is_text_path(path) {
            Mode::Raw
        } else {
            self.new_files_mode()
        }
    }

    /// The mode of a new Untitled tab: never Preview, which would show
    /// nothing to type into.
    fn untitled_mode(&self) -> Mode {
        match self.new_files_mode() {
            Mode::Preview => Mode::Edit,
            mode => mode,
        }
    }

    /// Activate the next (`forward`) or previous tab, wrapping around.
    pub(crate) fn cycle_tab(&mut self, forward: bool) {
        let count = self.tabs.len();
        let next = if forward {
            (self.active + 1) % count
        } else {
            (self.active + count - 1) % count
        };
        self.activate_tab(next);
    }

    /// Append an empty Untitled tab and activate it.
    pub(crate) fn new_tab(&mut self) {
        let mut tab = Tab::default();
        tab.doc.line_ending = self.untitled_line_ending;
        tab.mode = self.untitled_mode();
        self.tabs.push(tab);
        self.activate_tab(self.tabs.len() - 1);
    }

    /// Add `tab` and activate it.  An untouched Untitled active tab is
    /// replaced instead of kept next to it (as Notepad does).
    pub(crate) fn add_tab(&mut self, tab: Tab) {
        self.store_active_mode();
        if self.tab().is_untouched() || self.can_replace_preview() {
            self.tabs[self.active] = tab;
            self.on_active_tab_changed();
        } else {
            self.tabs.push(tab);
            self.activate_tab(self.tabs.len() - 1);
        }
    }

    /// Open `path` in a tab.  Focuses the tab that already shows that file
    /// (compared by canonical path), otherwise loads it into a new tab.
    /// Every "open a file" entry point (dialog, drag & drop, CLI, explorer)
    /// goes through here.
    pub(crate) fn open_path(&mut self, path: PathBuf) {
        self.open_path_as(path, false);
    }

    pub(crate) fn open_path_as(&mut self, path: PathBuf, preview: bool) {
        if crate::explorer::viewer_file(&path) && path.is_file() {
            #[cfg(all(windows, not(test)))]
            if let Err(error) = crate::win_ffi::shell_open(&crate::explorer_fs::display_path(&path))
            {
                self.tab_mut().error = Some(error.to_string());
            }
            return;
        }
        let canonical = canonical_path(&path);
        // Leave an existing Recent Files row under the pointer for the second click.
        let update_recent = !preview
            || !self
                .recent_files
                .iter()
                .any(|p| same_file_name(p, &canonical));
        if let Some(index) = self.tabs.iter().position(|tab| tab.has_path(&canonical)) {
            // A click never demotes an already permanent tab.
            if !preview {
                self.tabs[index].temporary = false;
            }
            self.activate_tab(index);
            if update_recent {
                self.note_recent_file(&canonical);
            }
            return;
        }
        let mode = self.file_mode(&path);
        match Tab::from_path(path) {
            Ok(mut tab) => {
                tab.temporary = preview;
                tab.mode = if matches!(tab.syntax(&self.code.settings), "Markdown" | "Text") {
                    mode
                } else {
                    Mode::Raw
                };
                if update_recent {
                    self.note_recent_file(&canonical);
                }
                self.add_tab(tab);
            }
            Err(err) => {
                self.tab_mut().error.get_or_insert_with(|| {
                    tr_format!([err], "Open failed: {err}", "Dosya açılamadı: {err}")
                });
            }
        }
    }

    /// Most files kept in File → Recent files.
    const RECENT_FILES: usize = 50;

    /// Put `path` first in File → Recent files (and in Windows' recent
    /// documents: the taskbar icon's Jump List).
    pub(crate) fn note_recent_file(&mut self, path: &Path) {
        if crate::notes::contains(path) {
            return;
        }
        self.recent_files
            .retain(|known| !same_file_name(known, path));
        self.recent_files.insert(0, path.to_path_buf());
        self.recent_files.truncate(Self::RECENT_FILES);
        #[cfg(windows)]
        if !cfg!(test) {
            crate::win_ffi::add_to_recent_documents(path);
        }
        self.save_preferences();
    }

    /// After a save: the active tab's file goes first in Recent files
    /// (a new file gets there this way).
    pub(crate) fn note_saved_file(&mut self) {
        self.remember_tab_language(self.active);
        if let Some(path) = self.tab().doc.path.clone() {
            self.note_recent_file(&canonical_path(&path));
        }
    }

    /// Drag a tab: move tab `id` to position `to` (the active tab stays
    /// active).
    pub(crate) fn move_tab(&mut self, id: TabId, to: usize) {
        let Some(from) = self.tab_index(id) else {
            return;
        };
        let to = to.min(self.tabs.len() - 1);
        if from == to {
            return;
        }
        let active = self.tab().id;
        let tab = self.tabs.remove(from);
        self.tabs.insert(to, tab);
        self.active = self.tab_index(active).unwrap_or(to);
    }

    pub(crate) fn open_file_dialog(&mut self) {
        if let Some(paths) = open_files_dialog().pick_files() {
            for path in paths {
                self.open_drop(path);
            }
        }
    }

    pub(crate) fn open_bundled(&mut self, bundled: BundledDoc) {
        let mut tab = Tab::from_bundled(bundled);
        tab.mode = self.new_files_mode();
        self.add_tab(tab);
    }

    pub(crate) fn close_tab_shortcut(&mut self) {
        if self.editing_section() {
            return;
        }
        let remote = self.tab().remote.is_some() || self.remote.keep_window_open();
        #[cfg(windows)]
        let remote = remote
            || self.tab().connection.is_some()
            || self.page_open(crate::explorer::SidebarPage::Ssh);
        // Ctrl+W may close the document, but never tear down a remote workspace.
        self.request_tab_close_with_exit(self.tab().id, !remote && self.tabs.len() == 1);
    }

    /// Close tab `id`, asking "Save changes?" first if it is dirty.
    pub(crate) fn request_close_tab(&mut self, id: TabId) {
        self.request_tab_close_with_exit(id, self.close_window_with_last_tab);
    }

    fn request_tab_close_with_exit(&mut self, id: TabId, exit_if_last: bool) {
        #[cfg(windows)]
        if !self.remote.api.confirm(Some(id)) || !self.remote.db.confirm(Some(id)) {
            return;
        }
        if self.remote.writing(id) {
            if self.tabs.len() == 1 && exit_if_last {
                self.request_exit();
            }
            return;
        }
        let Some(index) = self.tab_index(id) else {
            return;
        };
        if self.tabs[index]
            .reader
            .as_ref()
            .is_some_and(crate::large_file::Reader::editing)
        {
            return;
        }
        self.tabs[index].flush_draft();
        if self.tabs[index].doc.dirty {
            self.activate_tab(index);
            self.close_prompt = Some(ClosePrompt {
                queue: vec![id],
                closing_window: false,
                exit_if_last,
            });
        } else {
            self.close_document(index, exit_if_last);
        }
    }

    /// Remove the tab at `index` without asking.  Closing the last tab
    /// closes the window instead (Notepad behaviour) or, with Settings →
    /// Close window with last tab off, leaves an empty Untitled tab, so
    /// `tabs` is never empty.
    pub(crate) fn close_tab_now(&mut self, index: usize) {
        self.close_document(index, self.close_window_with_last_tab);
    }

    fn close_document(&mut self, index: usize, exit_if_last: bool) {
        if index >= self.tabs.len() {
            return;
        }
        self.store_active_mode();
        #[cfg(windows)]
        self.remote.api.closed(self.tabs[index].id);
        self.closed_tabs.remember(&self.tabs[index], index);
        if self.tabs.len() == 1 {
            // An explicitly closed document must not return in the saved session.
            self.tab_mut().temporary = false;
            self.new_tab();
            self.tabs.remove(0);
            self.active = 0;
            self.closed_tabs.mark_placeholder(self.tabs[0].id);
            self.on_active_tab_changed();
            self.window_close_pending |= exit_if_last;
            return;
        }
        self.tabs.remove(index);
        if index < self.active {
            self.active -= 1;
        }
        self.active = self.active.min(self.tabs.len() - 1);
        self.on_active_tab_changed();
    }

    pub(crate) fn editing_section(&self) -> bool {
        self.tab()
            .reader
            .as_ref()
            .is_some_and(crate::large_file::Reader::editing)
    }

    // ── Closing: prompts and window close ───────────────────────────────

    /// `true` while a modal prompt (close prompt, Go to line, or the active
    /// tab's question about its changed file) is waiting for an answer; keyboard shortcuts are
    /// ignored.
    pub(crate) fn dialog_open(&self) -> bool {
        #[cfg(windows)]
        if self
            .tabs
            .get(self.active)
            .and_then(|t| t.sheet.as_ref())
            .is_some_and(|s| s.has_dialog())
            || self.desktop.open
            || self.jobs.git_modal()
            || self.remote.db.modal()
            || self.terminal.confirming_paste()
            || self.remote.work.modal()
        {
            return true;
        }
        self.editing_section()
            || self.remote.dialog_open()
            || self.explorer.file_prompt_open()
            || self.desk.page.is_some()
            || self.code.window.is_some()
            || self.spell.options.is_some()
            || self.shortcuts.open
            || self.close_prompt.is_some()
            || self.goto_dialog.is_some()
            || self.quick_open.is_some()
            || self.pending_image.is_some()
            || self.confirm_reset
            || self.tab().disk.awaits_answer()
    }

    /// Start closing the window.  Returns `true` when nothing is unsaved and
    /// the window may close now; otherwise queues a prompt for every dirty
    /// tab (activating the first) and returns `false`.
    pub(crate) fn begin_window_close(&mut self) -> bool {
        #[cfg(windows)]
        if !self.remote.api.confirm(None)
            || !self.remote.db.confirm(None)
            || !self.remote.work.confirm_exit()
        {
            return false;
        }
        if !self.remote.stop_for_exit() {
            return false;
        }
        if self.editing_section() {
            return false;
        }
        for tab in &mut self.tabs {
            tab.flush_draft();
        }
        if self.keeps_session()
            && !self.tabs.iter().any(|t| {
                let external = t.remote.is_some();
                #[cfg(windows)]
                let external = external || t.sheet.is_some();
                external && t.doc.dirty
            })
        {
            // Unsaved text is kept for the next start, so nothing to ask.
            self.save_session();
            return true;
        }
        let queue: Vec<TabId> = self
            .tabs
            .iter()
            .filter(|tab| tab.doc.dirty)
            .map(|tab| tab.id)
            .collect();
        let Some(&first) = queue.first() else {
            return true;
        };
        if let Some(index) = self.tab_index(first) {
            self.activate_tab(index);
        }
        self.close_prompt = Some(ClosePrompt {
            queue,
            closing_window: true,
            exit_if_last: false,
        });
        false
    }

    #[cfg(windows)]
    pub(crate) fn minimize_to_tray(&self) -> bool {
        if !self.close_to_tray || !crate::win_ffi::tray::hide(self.windows.parent_window()) {
            return false;
        }
        self.save_preferences();
        true
    }

    /// File → Exit: close the window, prompting for unsaved tabs first.
    pub(crate) fn request_exit(&mut self) {
        if self.begin_window_close() {
            self.window_close_pending = true;
        }
    }

    /// Intercept the OS close button / Alt+F4 so unsaved tabs are not lost.
    pub(crate) fn handle_close_request(&mut self, ctx: &egui::Context) {
        if self.allow_window_close || !ctx.input(|i| i.viewport().close_requested()) {
            return;
        }
        #[cfg(windows)]
        if !crate::win_ffi::tray::exiting(self.windows.parent_window()) && self.minimize_to_tray() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            return;
        }
        if self.begin_window_close() {
            self.allow_window_close = true;
            crate::startup_timing::close_started();
            // The window's place and size, and the tabs, for next time.
            self.save_preferences();
            self.save_session();
        } else {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
    }

    /// Send the deferred window close (last tab closed, Exit, or prompts done).
    pub(crate) fn flush_window_close(&mut self, ctx: &egui::Context) {
        if std::mem::take(&mut self.window_close_pending) {
            if !self.remote.stop_for_exit() {
                return;
            }
            self.allow_window_close = true;
            crate::startup_timing::close_started();
            self.save_preferences();
            self.save_session();
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    /// Apply the user's answer for the tab at the front of the close prompt.
    ///
    /// - Save: saves (Save As for Untitled); a cancelled dialog, failed write
    ///   or a question about the changed file cancels the whole close.
    /// - Don't save: discards that tab's changes.
    /// - Cancel: aborts; nothing is closed.
    ///
    /// For a single-tab close the tab is then closed.  For a window close
    /// tabs stay open while the queue is worked through (so Cancel part-way
    /// loses nothing) and the window closes once the queue is empty.
    pub(crate) fn resolve_close_prompt(&mut self, choice: CloseChoice) {
        let Some(ClosePrompt {
            mut queue,
            closing_window,
            exit_if_last,
        }) = self.close_prompt.take()
        else {
            return;
        };
        if choice == CloseChoice::Cancel || queue.is_empty() {
            return;
        }

        let id = queue.remove(0);
        if let Some(mut index) = self.tab_index(id) {
            if choice == CloseChoice::Save {
                self.activate_tab(index);
                index = self.active;
                if self.tabs[index].remote.is_some() {
                    self.remote_save(index);
                    return;
                }
                if !self.tabs[index].save_doc(false) {
                    return;
                }
                self.note_saved_file();
            }
            if !closing_window {
                self.close_document(index, exit_if_last);
            }
        }

        // Drop tabs that were closed or saved in the meantime.
        queue.retain(|id| {
            self.tab_index(*id)
                .is_some_and(|index| self.tabs[index].doc.dirty)
        });
        if let Some(&next) = queue.first() {
            if let Some(index) = self.tab_index(next) {
                self.activate_tab(index);
            }
            self.close_prompt = Some(ClosePrompt {
                queue,
                closing_window,
                exit_if_last,
            });
        } else if closing_window {
            self.window_close_pending = true;
        }
    }

    // ── Mode, preferences, zoom ─────────────────────────────────────────

    /// Show the active tab in `mode` (View menu, status bar, Ctrl+Enter);
    /// also the mode last chosen, for New files open in → Last used.
    pub(crate) fn set_mode(&mut self, mode: Mode, ctx: &egui::Context) {
        let newly_chosen = self.chosen_mode != mode;
        self.chosen_mode = mode;
        self.tab_mut().mode = mode;
        if self.mode == mode {
            if newly_chosen {
                self.save_preferences();
            }
            return;
        }

        // Capture the current scroll position as a byte offset before
        // switching modes, so the new mode can jump to the same location.
        let old_mode = self.mode;
        let scroll_byte = self.tab_mut().current_scroll_byte_offset(ctx, old_mode);

        self.mode = mode;
        let tab = self.tab_mut();
        tab.clear_side_by_side_scroll_state();
        if mode == Mode::Preview {
            // Preview doesn't render the editor; drop any cached galley to reduce memory.
            tab.doc.clear_editor_caches();
        }
        if mode != Mode::Edit {
            // Only Edit lays the text out formatted.
            tab.doc.formatted_analysis = None;
        }
        if matches!(mode, Mode::Edit | Mode::Raw) {
            // No preview in these modes; drop its cache to reduce memory.
            tab.doc.preview_cache.clear();
            tab.doc.preview_dirty = false;
            tab.doc.last_edit_at = None;
        }

        // Request a scroll to the same position in the new mode.
        if let Some(byte_offset) = scroll_byte {
            self.tab_mut().nav.pending_scroll =
                Some(nav::panel::NavScrollTarget::ByteOffset(byte_offset));
        }

        self.save_preferences();
    }

    /// Whether the active tab's editor shows the formatted view: Edit mode,
    /// and the document is not too large for it.  Otherwise (Raw, Split,
    /// or a large file in Edit) the editor shows the raw text.
    pub(crate) fn formatted_view(&self) -> bool {
        self.mode == Mode::Edit && self.language() == "Markdown" && !self.formatted_view_too_large()
    }

    /// The active document is over [`live_format::MAX_FORMATTED_BYTES`]:
    /// Edit shows it as raw text.
    pub(crate) fn formatted_view_too_large(&self) -> bool {
        self.tab().doc.text.len() > live_format::MAX_FORMATTED_BYTES
    }

    /// Persist the current preferences to disk.
    pub(crate) fn save_preferences(&self) {
        // Unit tests must not overwrite the developer's real settings file.
        if cfg!(test) {
            return;
        }
        self.preferences().save();
    }

    /// The current settings, as persisted.
    pub(crate) fn preferences(&self) -> preferences::UserPreferences {
        preferences::UserPreferences {
            nav_visible: self.nav_visible,
            heading_color_mode: self.heading_color_mode,
            side_by_side_scroll_sync: self.side_by_side_scroll_sync,
            zoom_factor: self.zoom,
            mode: self.chosen_mode.as_str().to_owned(),
            new_files_mode: self.new_files_mode.map_or("last", Mode::as_str).to_owned(),
            auto_save: self.auto_save,
            language: self.language,
            shortcuts: self.shortcuts.save(),
            theme: self.theme.as_str().to_owned(),
            word_wrap: self.word_wrap,
            code_settings: self.code.settings.clone(),
            editor_options: self.desk.prefs,
            spell_languages: self.spell.languages,
            spell_check: self.spell.enabled,
            show_status_bar: self.status_bar_visible,
            #[cfg(windows)]
            close_to_tray: self.close_to_tray,
            #[cfg(windows)]
            quick_access: self.quick_access.board.clone(),
            #[cfg(windows)]
            desktop_tools: self.desktop.settings.clone(),
            hide_transfers: self.remote.hide_transfers,
            expand_transfers: self.remote.show_queue,
            show_format_toolbar: self.show_format_toolbar,
            paper: self.paper,
            close_window_with_last_tab: self.close_window_with_last_tab,
            recent_files: self
                .recent_files
                .iter()
                .map(|path| path.to_string_lossy().into_owned())
                .collect(),
            window_position: self.window.position,
            window_size: self.window.size,
            window_maximized: self.window.maximized,
            explorer: self.explorer_preferences(),
            markdown_syntax: false,
        }
    }

    // Zoom scales the whole window: it is egui's zoom factor, applied by
    // `sync_zoom` each frame.  Sizes in points stay the same.

    /// Give egui the zoom (it takes effect from the next frame).
    pub(crate) fn sync_zoom(&self, ctx: &egui::Context) {
        if ctx.zoom_factor().to_bits() != self.zoom.to_bits() {
            ctx.set_zoom_factor(self.zoom);
        }
    }

    /// Zoom in or out by `delta` (Ctrl+Plus / Ctrl+Minus).
    pub(crate) fn adjust_zoom(&mut self, delta: f32) {
        self.set_zoom(zoom_with_step(self.zoom, delta));
    }

    /// Zoom by `factor` (Ctrl+wheel, pinch).
    pub(crate) fn adjust_zoom_factor(&mut self, factor: f32) {
        self.set_zoom(zoom_with_factor(self.zoom, factor));
    }

    /// Back to 100 % (Ctrl+0).
    pub(crate) fn reset_zoom(&mut self) {
        self.set_zoom(1.0);
    }

    /// Zoom to `zoom` (clamped to the zoom range), and save it.
    pub(crate) fn set_zoom(&mut self, zoom: f32) {
        let zoom = clamped_zoom_factor(zoom);
        if zoom.to_bits() != self.zoom.to_bits() {
            self.zoom = zoom;
            self.save_preferences();
        }
    }

    /// Notepad-style window title: `<tab title> - <app name>`, prefixed with
    /// `*` while the active tab has unsaved changes.
    pub(crate) fn update_viewport_title(&mut self, ctx: &egui::Context) {
        let tab = &self.tabs[self.active];
        let title = tab.title();
        let dirty_mark = if tab.doc.dirty { "*" } else { "" };

        // Avoid allocating when nothing changed.
        let last = &self.last_viewport_title;
        if last.len() == dirty_mark.len() + title.len() + TITLE_SUFFIX.len()
            && last.starts_with(dirty_mark)
            && last.ends_with(TITLE_SUFFIX)
            && last.get(dirty_mark.len()..dirty_mark.len() + title.len()) == Some(title.as_ref())
        {
            return;
        }

        self.last_viewport_title.clear();
        self.last_viewport_title.push_str(dirty_mark);
        self.last_viewport_title.push_str(&title);
        self.last_viewport_title.push_str(TITLE_SUFFIX);
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(
            self.last_viewport_title.clone(),
        ));
    }

    /// Auto-save every dirty, file-backed tab (not just the active one).
    pub(crate) fn tick_auto_save(&mut self, ctx: &egui::Context) {
        let enabled = self.auto_save;
        for index in 0..self.tabs.len() {
            let tab = &mut self.tabs[index];
            let dirty = tab.doc.dirty;
            tab.tick_auto_save(ctx, enabled);
            if dirty
                && !tab.doc.dirty
                && !tab.is_draft()
                && !tab.is_note()
                && let Some(path) = tab.doc.path.as_deref()
            {
                let saved = canonical_path(path);
                if self.recent_files.first() != Some(&saved) {
                    self.note_recent_file(&saved);
                }
            }
        }
    }

    // ── Search ──────────────────────────────────────────────────────────

    pub(crate) const fn open_search(&mut self, replace_mode: bool) {
        self.search.visible = true;
        self.search.replace_mode = replace_mode;
        self.search.last_replace_count = None;
        self.focus_editor = false;
        self.focus_search = true;
    }

    pub(crate) const fn close_search(&mut self) {
        self.search.visible = false;
        self.search.replace_mode = false;
        self.search.last_replace_count = None;
        self.focus_search = false;
        self.focus_editor = true;
    }

    /// Match count of the search query in the active tab (cached).
    pub(crate) fn active_match_count(&mut self) -> usize {
        let doc = &self.tabs[self.active].doc;
        self.search.match_count(doc.text.as_str(), doc.edit_seq)
    }

    /// Replace every match of the search query in the active tab.
    pub(crate) fn replace_all_matches(&mut self) -> usize {
        let tab = &mut self.tabs[self.active];
        tab.replace_all_matches(&self.search.query, &self.search.replacement)
    }
}

/// Whether `a` and `b` name the same file (ignoring case on Windows, as
/// its file system does).
fn same_file_name(a: &Path, b: &Path) -> bool {
    if cfg!(windows) {
        a.to_string_lossy()
            .eq_ignore_ascii_case(&b.to_string_lossy())
    } else {
        a == b
    }
}
