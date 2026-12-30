//! Command seam: every user action — menu item, toolbar button, keyboard
//! shortcut — is an [`AppCommand`] run through [`RustdownApp::execute`].
//!
//! To add a command: add a variant, handle it in `execute`, and optionally
//! bind a key in [`shortcut_table`].  Menu items show the bound shortcut
//! automatically via [`AppCommand::shortcut`].

use std::path::PathBuf;

use eframe::egui::{self, Key, KeyboardShortcut, Modifiers};

use crate::{
    BundledDoc, Mode, RustdownApp, ZOOM_STEP, edit_ops, explorer::ExplorerCommand,
    format_toolbar::FormatCommand, tab::TabId, ui_style::ThemeChoice,
    windows_integration::WindowsCommand,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum AppCommand {
    // ── File ──
    /// Append an empty Untitled tab.
    NewTab,
    /// Show the Open dialog.
    OpenDialog,
    Help,
    ToggleNumbers,
    /// Open a file in a tab (or focus the tab that already has it).
    OpenPath(PathBuf),
    Tool(crate::editing::Tool),
    Save,
    SaveAs,
    SaveToServer(TabId),
    /// Save every dirty tab.
    SaveAll,
    /// File → Print… (in the browser's print dialog).
    Print,
    /// File → Save as PDF….
    ExportPdf,
    /// Close the active tab (prompts if dirty).
    CloseActiveTab,
    /// Close a specific tab (prompts if dirty).
    CloseTab(TabId),
    /// Close the window (prompts for every dirty tab).
    Exit,

    // ── Tabs ──
    NextTab,
    PrevTab,
    ActivateTab(TabId),
    #[cfg(windows)]
    ToggleDesktopButton(TabId),

    // ── Edit ──
    // Undo … Select all act on the active editor; see `edit_ops`.
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    Delete,
    SelectAll,
    /// Insert the local time and date at the caret (F5).
    InsertTimeDate,
    Duplicate,
    SelectOccurrences,
    LineCursors,
    Find,
    /// Select the next / previous match of the find-bar query (F3 / Shift+F3).
    FindNext,
    FindPrevious,
    Replace,
    CloseSearch,
    /// Show the "Go to line" dialog.
    GoToLine,
    FormatDocument,

    // ── View ──
    SetMode(Mode),
    CycleMode,
    /// Settings → New files open in (`None`: Last used).
    SetNewFilesMode(Option<Mode>),
    ReopenClosedTab,
    #[cfg(windows)]
    QuickAccess,
    #[cfg(windows)]
    ToggleTerminal,
    #[cfg(windows)]
    ToggleSsh,
    #[cfg(windows)]
    SshFolder(String, String),
    ZoomIn,
    ZoomOut,
    ZoomReset,
    ToggleHeadingColors,
    ToggleLinkedScrolling,
    ToggleStatusBar,
    ToggleWordWrap,
    /// View → Spell check.
    ToggleSpellCheck,
    ToggleFormatToolbar,
    ToggleCloseWindowWithLastTab,
    /// View → Focus mode (F11).
    ToggleFocusMode,
    /// Edit → Copy as formatted text (Ctrl+Shift+C).
    CopyFormatted,
    /// Edit → Paste image.
    PasteImage,
    /// File → Recent files → Clear recent files.
    ClearRecentFiles,
    /// Drag a tab: move tab `id` to position `to`.
    MoveTab {
        id: TabId,
        to: usize,
    },
    /// File → Quick open (Ctrl+P).
    QuickOpen,
    SetTheme(ThemeChoice),
    SetLanguage(crate::i18n::Language),

    // ── Window (custom title bar) ──
    /// Minimise the window (caption button).
    MinimizeWindow,
    /// Maximise the window, or restore it when maximised (caption button,
    /// title-bar double-click).
    ToggleMaximizeWindow,

    // ── Settings menu (gear) ──
    OpenBundled(BundledDoc),
    ShowAbout,

    // ── Feature groups, each owned by its own module ──
    /// Markdown formatting (`format_toolbar.rs`).
    Format(FormatCommand),
    /// Folder tree (`explorer.rs`).
    Explorer(ExplorerCommand),
    /// Windows shell integration (`windows_integration.rs`).
    Windows(WindowsCommand),
}

const CMD: Modifiers = Modifiers::COMMAND;
const CMD_SHIFT: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);
const CMD_ALT: Modifiers = Modifiers::COMMAND.plus(Modifiers::ALT);

/// All key bindings: the core table plus each feature group's table.
///
/// egui matches modifiers logically (extra Shift/Alt are ignored), so
/// `Ctrl+Shift+T` must be tried before `Ctrl+T`.  The stable sort by modifier
/// count guarantees that across groups and otherwise keeps table order.
pub(crate) fn shortcut_table() -> Vec<(KeyboardShortcut, AppCommand)> {
    let mut table = bound_shortcuts();
    table.sort_by_key(|(shortcut, _)| std::cmp::Reverse(modifier_count(shortcut.modifiers)));
    table
}

/// Every group's bindings in table order (core first), unsorted.
pub(crate) fn bound_shortcuts() -> Vec<(KeyboardShortcut, AppCommand)> {
    core_shortcuts()
        .into_iter()
        .chain([
            (
                KeyboardShortcut::new(Modifiers::ALT, Key::F6),
                AppCommand::FormatDocument,
            ),
            (
                KeyboardShortcut::new(Modifiers::SHIFT | Modifiers::ALT, Key::F),
                AppCommand::FormatDocument,
            ),
            (
                KeyboardShortcut::new(Modifiers::ALT, Key::F12),
                AppCommand::Tool(crate::editing::Tool::Peek),
            ),
            (
                KeyboardShortcut::new(CMD_ALT, Key::O),
                AppCommand::Tool(crate::editing::Tool::Symbols),
            ),
            (
                KeyboardShortcut::new(CMD_ALT, Key::T),
                AppCommand::Tool(crate::editing::Tool::Workspace),
            ),
            (
                KeyboardShortcut::new(Modifiers::SHIFT, Key::F12),
                AppCommand::Tool(crate::editing::Tool::References),
            ),
            (
                KeyboardShortcut::new(CMD_SHIFT, Key::M),
                AppCommand::Tool(crate::editing::Tool::Problems),
            ),
        ])
        .chain(crate::format_toolbar::format_shortcuts())
        .chain(crate::explorer::explorer_shortcuts())
        .chain(crate::windows_integration::windows_shortcuts())
        .chain(windows_tab_shortcuts())
        .chain(crate::editing::bindings())
        .collect()
}

#[cfg(windows)]
const fn windows_tab_shortcuts() -> [(KeyboardShortcut, AppCommand); 3] {
    [
        (crate::quick_access::SHORTCUT, AppCommand::QuickAccess),
        (
            KeyboardShortcut::new(CMD_SHIFT, Key::J),
            AppCommand::ToggleSsh,
        ),
        (
            KeyboardShortcut::new(CMD, Key::Quote),
            AppCommand::ToggleTerminal,
        ),
    ]
}
#[cfg(not(windows))]
const fn windows_tab_shortcuts() -> [(KeyboardShortcut, AppCommand); 0] {
    []
}

fn modifier_count(modifiers: Modifiers) -> u8 {
    u8::from(modifiers.alt)
        + u8::from(modifiers.shift)
        + u8::from(modifiers.command || modifiers.ctrl || modifiers.mac_cmd)
}

/// Core key bindings (file, tabs, edit, view, settings).
///
/// Ctrl+B / Ctrl+I / Ctrl+K / Ctrl+E / Ctrl+1–6 and Ctrl+Shift+letters are
/// left free for the formatting group.
const fn core_shortcuts() -> [(KeyboardShortcut, AppCommand); 35] {
    let key = KeyboardShortcut::new;
    [
        (key(CMD_SHIFT, Key::S), AppCommand::SaveAs),
        (key(CMD_ALT, Key::S), AppCommand::SaveAll),
        (key(CMD_SHIFT, Key::T), AppCommand::ReopenClosedTab),
        (key(CMD_SHIFT, Key::Tab), AppCommand::PrevTab),
        (key(CMD, Key::H), AppCommand::Replace),
        (
            key(CMD_SHIFT, Key::F),
            AppCommand::Explorer(ExplorerCommand::SearchInFolder(None)),
        ),
        (key(CMD_ALT, Key::F), AppCommand::FormatDocument),
        (
            key(CMD_SHIFT, Key::F11),
            AppCommand::OpenBundled(BundledDoc::Demo),
        ),
        (
            key(CMD_SHIFT, Key::F12),
            AppCommand::OpenBundled(BundledDoc::Verification),
        ),
        (key(Modifiers::SHIFT, Key::F3), AppCommand::FindPrevious),
        (key(CMD, Key::N), AppCommand::NewTab),
        (key(CMD, Key::T), AppCommand::NewTab),
        (key(CMD, Key::O), AppCommand::OpenDialog),
        (key(Modifiers::NONE, Key::F1), AppCommand::Help),
        (key(CMD, Key::P), AppCommand::QuickOpen),
        (key(Modifiers::ALT, Key::Z), AppCommand::ToggleWordWrap),
        (key(Modifiers::NONE, Key::F11), AppCommand::ToggleFocusMode),
        (key(CMD, Key::S), AppCommand::Save),
        (key(CMD, Key::W), AppCommand::CloseActiveTab),
        (key(CMD, Key::Tab), AppCommand::NextTab),
        (key(CMD, Key::PageDown), AppCommand::NextTab),
        (key(CMD, Key::PageUp), AppCommand::PrevTab),
        (key(CMD, Key::F), AppCommand::Find),
        (key(CMD, Key::D), AppCommand::Duplicate),
        (key(CMD, Key::F2), AppCommand::SelectOccurrences),
        (key(CMD_SHIFT, Key::L), AppCommand::SelectOccurrences),
        (
            key(Modifiers::ALT.plus(Modifiers::SHIFT), Key::I),
            AppCommand::LineCursors,
        ),
        (key(CMD, Key::G), AppCommand::GoToLine),
        (key(CMD, Key::Enter), AppCommand::CycleMode),
        (key(CMD, Key::Plus), AppCommand::ZoomIn),
        (key(CMD, Key::Equals), AppCommand::ZoomIn),
        (key(CMD, Key::Minus), AppCommand::ZoomOut),
        (key(CMD, Key::Num0), AppCommand::ZoomReset),
        (key(Modifiers::NONE, Key::F3), AppCommand::FindNext),
        (key(Modifiers::NONE, Key::F5), AppCommand::InsertTimeDate),
    ]
}

/// Shortcuts shown in menus but not bound here: the editor (egui's
/// `TextEdit`) already handles these keys itself while it has focus, and
/// consuming them would also break them in the find bar's text fields.
pub(crate) const fn editor_handled_shortcuts() -> [(KeyboardShortcut, AppCommand); 8] {
    let key = KeyboardShortcut::new;
    [
        (key(CMD, Key::Z), AppCommand::Undo),
        (key(CMD, Key::Y), AppCommand::Redo),
        (key(CMD, Key::X), AppCommand::Cut),
        (key(CMD, Key::C), AppCommand::Copy),
        (key(CMD, Key::V), AppCommand::Paste),
        (key(Modifiers::NONE, Key::Delete), AppCommand::Delete),
        (key(CMD, Key::A), AppCommand::SelectAll),
        // Ctrl+Shift+C reaches egui as a copy, not a key; see
        // `handle_keyboard_shortcuts`.
        (key(CMD_SHIFT, Key::C), AppCommand::CopyFormatted),
    ]
}

impl AppCommand {
    pub(crate) const fn blocked_in_preview(&self) -> bool {
        self.requires_document() || matches!(self, Self::Find | Self::FindNext | Self::FindPrevious)
    }
    pub(crate) const fn requires_document(&self) -> bool {
        matches!(
            self,
            Self::Save
                | Self::SaveAs
                | Self::Print
                | Self::ExportPdf
                | Self::Undo
                | Self::Redo
                | Self::Cut
                | Self::Copy
                | Self::Paste
                | Self::Delete
                | Self::SelectAll
                | Self::InsertTimeDate
                | Self::Duplicate
                | Self::SelectOccurrences
                | Self::LineCursors
                | Self::Replace
                | Self::GoToLine
                | Self::FormatDocument
                | Self::SetMode(_)
                | Self::CycleMode
                | Self::CopyFormatted
                | Self::PasteImage
                | Self::Format(_)
        )
    }

    /// The primary key binding of this command, for display in menus: the
    /// first one in table order (core table first).
    pub(crate) fn shortcut(&self) -> Option<KeyboardShortcut> {
        bound_shortcuts()
            .into_iter()
            .chain(editor_handled_shortcuts())
            .find_map(|(shortcut, cmd)| (cmd == *self).then_some(shortcut))
    }
}

impl RustdownApp {
    /// Consume the bound shortcuts pressed this frame, in table order.
    /// Consuming keeps them away from the editor (Ctrl+Tab would insert a
    /// tab character) and from egui's built-in keyboard zoom (which would
    /// apply a second zoom step).
    pub(crate) fn consume_shortcuts(ctx: &egui::Context) -> Vec<AppCommand> {
        let mut table = shortcut_table();
        crate::shortcuts::map_table(ctx, &mut table);
        table.sort_by_key(|(key, _)| std::cmp::Reverse(modifier_count(key.modifiers)));
        ctx.input_mut(|input| {
            table
                .into_iter()
                .filter_map(|(shortcut, cmd)| input.consume_shortcut(&shortcut).then_some(cmd))
                .collect()
        })
    }

    /// Run one command against the app / active tab.
    pub(crate) fn execute(&mut self, cmd: AppCommand, ctx: &egui::Context) {
        #[cfg(windows)]
        if self.tab().sheet.is_some()
            && (cmd.blocked_in_preview() || matches!(cmd, AppCommand::Tool(_)))
        {
            let tab = self.tab_mut();
            if matches!(cmd, AppCommand::Save | AppCommand::SaveAs) {
                self.save_table(cmd == AppCommand::SaveAs);
            } else if let Some(sheet) = &mut tab.sheet {
                sheet.command(
                    &cmd,
                    tab.doc
                        .path
                        .as_deref()
                        .unwrap_or_else(|| std::path::Path::new("")),
                    ctx,
                );
            }
            return;
        }
        if let Some(media) = self.tab_mut().media.as_mut() {
            match cmd {
                AppCommand::ZoomIn => return media.adjust(1.25),
                AppCommand::ZoomOut => return media.adjust(0.8),
                AppCommand::ZoomReset => return media.adjust(0.),
                _ if cmd.blocked_in_preview() => return,
                _ => {}
            }
        }
        let remote_document = self.tab().remote.is_some();
        if let Some(reader) = self.tab_mut().reader.as_mut() {
            match cmd {
                AppCommand::Save if remote_document && !reader.editing() => {}
                AppCommand::Find => return reader.search.request(None),
                AppCommand::FindNext => return reader.search.request(Some(true)),
                AppCommand::FindPrevious => return reader.search.request(Some(false)),
                _ if cmd.requires_document() => return,
                _ => {}
            }
        }
        match cmd {
            #[cfg(windows)]
            AppCommand::QuickAccess => self.open_quick_access(),
            #[cfg(windows)]
            AppCommand::ToggleTerminal => self.toggle_terminal(ctx),
            #[cfg(windows)]
            AppCommand::ToggleSsh => self.toggle_ssh(ctx),
            #[cfg(windows)]
            AppCommand::SshFolder(id, path) => self.remote.ssh.open(&id, Some(path), true),
            AppCommand::Help => self.open_help(),
            AppCommand::ToggleNumbers => {
                if self.coding() {
                    self.code.settings.hide_numbers ^= true;
                } else {
                    self.desk.prefs.numbers ^= true;
                }
                self.save_preferences();
            }
            AppCommand::NewTab => self.new_tab(),
            AppCommand::OpenDialog => self.open_file_dialog(),
            AppCommand::Tool(tool) => self.run_tool(ctx, tool),
            AppCommand::OpenPath(path) => self.open_drop(path),
            AppCommand::Save if self.format_before_save(ctx) => {}
            AppCommand::Save if self.tab().remote.is_some() => self.remote_save(self.active),
            AppCommand::Save => {
                if self.tab_mut().save_doc(false) {
                    self.note_saved_file();
                }
            }
            AppCommand::SaveAs if self.remote.writing(self.tab().id) => {}
            AppCommand::SaveAs => {
                if self.tab_mut().save_doc(true) {
                    self.note_saved_file();
                }
            }
            AppCommand::SaveAll => self.save_all(),
            AppCommand::SaveToServer(id) => self.choose_server_target(id),
            AppCommand::Print => self.print_document(ctx),
            AppCommand::ExportPdf => self.export_pdf(ctx),
            AppCommand::CloseActiveTab => self.request_close_tab(self.tab().id),
            AppCommand::CloseTab(id) => self.request_close_tab(id),
            AppCommand::Exit => self.request_exit(),
            AppCommand::NextTab => self.cycle_tab(true),
            AppCommand::PrevTab => self.cycle_tab(false),
            #[cfg(windows)]
            AppCommand::ToggleDesktopButton(id) => {
                self.remote.work.toggle_taskbar(id);
            }
            AppCommand::ActivateTab(id) => {
                if let Some(index) = self.tab_index(id) {
                    self.activate_tab(index);
                }
            }
            AppCommand::Undo
            | AppCommand::Redo
            | AppCommand::Cut
            | AppCommand::Copy
            | AppCommand::Delete
            | AppCommand::SelectAll
            | AppCommand::InsertTimeDate => {
                if let Some(event) = edit_ops::editor_event_for(&cmd) {
                    self.queue_editor_event(ctx, event);
                }
            }
            AppCommand::Duplicate => self.duplicate(ctx),
            AppCommand::SelectOccurrences | AppCommand::LineCursors => {
                if self.mode.uses_editor() {
                    let tab = self.tab_mut();
                    let id = tab.editor_id();
                    tab.multi
                        .select(ctx, id, &tab.doc.text, cmd == AppCommand::LineCursors);
                    self.focus_editor = true;
                }
            }
            AppCommand::Paste => self.paste_into_editor(ctx),
            AppCommand::Find | AppCommand::Replace => {
                let r = self.editor_selection(ctx);
                if !r.is_empty()
                    && r.len() <= 1024
                    && !ctx.memory(|m| m.has_focus(egui::Id::new(crate::edit_ops::FIND_QUERY_ID)))
                {
                    let selected = self
                        .tab()
                        .doc
                        .text
                        .chars()
                        .skip(r.start)
                        .take(r.len())
                        .collect::<String>();
                    if !selected.contains('\n') {
                        self.search.query = selected;
                    }
                }
                self.open_search(cmd == AppCommand::Replace);
            }
            AppCommand::FindNext => self.find_in_editor(ctx, true),
            AppCommand::FindPrevious => self.find_in_editor(ctx, false),
            AppCommand::CloseSearch => self.close_search(),
            AppCommand::GoToLine => self.open_goto_dialog(ctx),
            AppCommand::FormatDocument => self.smart_format(ctx, false),
            AppCommand::SetMode(mode) => self.set_mode(mode, ctx),
            AppCommand::CycleMode => self.set_mode(self.mode.cycle(), ctx),
            AppCommand::ReopenClosedTab => self.reopen_closed_tab(),
            AppCommand::ZoomIn => self.adjust_zoom(ZOOM_STEP),
            AppCommand::ZoomOut => self.adjust_zoom(-ZOOM_STEP),
            AppCommand::ZoomReset => self.reset_zoom(),
            AppCommand::ToggleHeadingColors => {
                self.heading_color_mode = !self.heading_color_mode;
                for tab in &mut self.tabs {
                    tab.doc.editor_galley_cache = None;
                    tab.doc.preview_cache.clear();
                }
                self.save_preferences();
            }
            AppCommand::ToggleLinkedScrolling => {
                self.side_by_side_scroll_sync = !self.side_by_side_scroll_sync;
                self.tab_mut().clear_side_by_side_scroll_state();
                self.save_preferences();
            }
            AppCommand::ToggleStatusBar => {
                self.status_bar_visible = !self.status_bar_visible;
                self.save_preferences();
            }
            AppCommand::ToggleWordWrap => {
                self.word_wrap = !self.word_wrap;
                self.save_preferences();
            }
            AppCommand::ToggleSpellCheck => self.toggle_spell_check(ctx),
            AppCommand::ToggleFocusMode => self.toggle_focus_mode(ctx),
            AppCommand::CopyFormatted => self.copy_formatted(ctx),
            AppCommand::PasteImage => self.paste_image(ctx, true),
            AppCommand::ClearRecentFiles => {
                self.recent_files.clear();
                self.save_preferences();
            }
            AppCommand::MoveTab { id, to } => self.move_tab(id, to),
            AppCommand::QuickOpen => self.open_quick_open(ctx),
            AppCommand::ToggleCloseWindowWithLastTab => {
                self.close_window_with_last_tab = !self.close_window_with_last_tab;
                self.save_preferences();
            }
            AppCommand::ToggleFormatToolbar => {
                self.show_format_toolbar = !self.show_format_toolbar;
                self.save_preferences();
            }
            AppCommand::SetNewFilesMode(mode) => {
                self.new_files_mode = mode;
                self.save_preferences();
            }
            AppCommand::SetLanguage(language) => {
                self.language = language;
                language.apply();
                self.save_preferences();
                ctx.request_repaint();
            }
            AppCommand::SetTheme(theme) => {
                self.theme = theme;
                self.apply_theme(ctx);
                self.save_preferences();
            }
            AppCommand::MinimizeWindow => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            }
            AppCommand::ToggleMaximizeWindow => {
                let maximized = ctx.input(|input| input.viewport().maximized);
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(
                    !maximized.unwrap_or(false),
                ));
            }
            AppCommand::OpenBundled(bundled) => self.open_bundled(bundled),
            AppCommand::ShowAbout => {
                self.show_about = true;
                self.legal_text = None;
            }
            AppCommand::Format(cmd) => self.execute_format(cmd, ctx),
            AppCommand::Explorer(cmd) => self.execute_explorer(cmd, ctx),
            AppCommand::Windows(cmd) => self.execute_windows(cmd, ctx),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(key: Key, modifiers: Modifiers) -> egui::RawInput {
        egui::RawInput {
            modifiers,
            events: vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            }],
            ..Default::default()
        }
    }

    fn consumed(input: egui::RawInput) -> Vec<AppCommand> {
        let ctx = egui::Context::default();
        let mut cmds = Vec::new();
        let _ = ctx.run(input, |ctx| cmds = RustdownApp::consume_shortcuts(ctx));
        cmds
    }

    #[test]
    fn menus_show_notepad_shortcuts() {
        let shortcut = |modifiers, key| Some(KeyboardShortcut::new(modifiers, key));
        for (cmd, expected) in [
            (AppCommand::Undo, shortcut(CMD, Key::Z)),
            (AppCommand::ToggleWordWrap, shortcut(Modifiers::ALT, Key::Z)),
            (AppCommand::Redo, shortcut(CMD, Key::Y)),
            (AppCommand::Cut, shortcut(CMD, Key::X)),
            (AppCommand::Copy, shortcut(CMD, Key::C)),
            (AppCommand::Paste, shortcut(CMD, Key::V)),
            (AppCommand::Delete, shortcut(Modifiers::NONE, Key::Delete)),
            (AppCommand::SelectAll, shortcut(CMD, Key::A)),
            (AppCommand::Find, shortcut(CMD, Key::F)),
            (AppCommand::FindNext, shortcut(Modifiers::NONE, Key::F3)),
            (
                AppCommand::FindPrevious,
                shortcut(Modifiers::SHIFT, Key::F3),
            ),
            (AppCommand::Replace, shortcut(CMD, Key::H)),
            (AppCommand::GoToLine, shortcut(CMD, Key::G)),
            (
                AppCommand::InsertTimeDate,
                shortcut(Modifiers::NONE, Key::F5),
            ),
            (AppCommand::SaveAll, shortcut(CMD_ALT, Key::S)),
        ] {
            assert_eq!(cmd.shortcut(), expected, "{cmd:?}");
        }
    }

    #[test]
    #[cfg(windows)]
    fn alt_space_reuses_quick_access_and_leaves_completion_on_shift() {
        let mut app = RustdownApp::default();
        let ctx = egui::Context::default();
        let ctrl = CMD | Modifiers::CTRL;
        assert!(consumed(press(Key::Space, ctrl)).is_empty());
        assert_eq!(
            consumed(press(Key::Space, Modifiers::ALT)),
            [AppCommand::QuickAccess]
        );
        let _ = ctx.run(press(Key::Space, ctrl | Modifiers::SHIFT), |ctx| {
            assert!(!app.quick_access_shortcut(ctx));
            assert_eq!(
                RustdownApp::consume_shortcuts(ctx),
                [AppCommand::Tool(crate::editing::Tool::Complete)]
            );
        });
        app.shortcuts.open = true;
        let _ = ctx.run(press(Key::Space, Modifiers::ALT), |ctx| {
            assert!(!app.quick_access_shortcut(ctx));
        });
        app.shortcuts.open = false;
        let original = app.tab().id;
        for index in [0, 0, 1] {
            app.activate_tab(index);
            let _ = ctx.run(press(Key::Space, Modifiers::ALT), |ctx| {
                assert!(app.quick_access_shortcut(ctx));
                assert!(RustdownApp::consume_shortcuts(ctx).is_empty());
                app.quick_access_frame(ctx);
            });
            assert_eq!(app.tabs.len(), 2);
            assert_eq!(app.tabs[0].id, original);
            assert!(app.quick_access.active(app.tab().id));
            assert!(ctx.memory(|m| m.has_focus(egui::Id::new("access_filter"))));
        }
    }

    #[test]
    fn alt_z_toggles_wrap_without_editing_the_document() {
        let mut app = RustdownApp::default();
        let ctx = egui::Context::default();
        let before = app.word_wrap;
        for expected in [!before, before] {
            let _ = ctx.run(press(Key::Z, Modifiers::ALT), |ctx| {
                app.handle_keyboard_shortcuts(ctx);
            });
            assert_eq!(app.word_wrap, expected);
            assert_eq!(app.preferences().word_wrap, expected);
            assert!(app.tab().is_untouched());
        }
    }

    #[test]
    fn notepad_keys_dispatch_commands() {
        for (key, modifiers, expected) in [
            (Key::F3, Modifiers::NONE, AppCommand::FindNext),
            (Key::F3, Modifiers::SHIFT, AppCommand::FindPrevious),
            (Key::H, CMD, AppCommand::Replace),
            (
                Key::F,
                CMD_SHIFT,
                AppCommand::Explorer(ExplorerCommand::SearchInFolder(None)),
            ),
            (Key::D, CMD, AppCommand::Duplicate),
            (
                Key::D,
                CMD_SHIFT,
                AppCommand::Format(FormatCommand::Strikethrough),
            ),
            (Key::G, CMD, AppCommand::GoToLine),
            (Key::F5, Modifiers::NONE, AppCommand::InsertTimeDate),
            (Key::S, CMD_ALT, AppCommand::SaveAll),
            (Key::S, CMD_SHIFT, AppCommand::SaveAs),
            (Key::S, CMD, AppCommand::Save),
        ] {
            assert_eq!(
                consumed(press(key, modifiers)),
                [expected],
                "{key:?} {modifiers:?}"
            );
        }
    }

    #[test]
    fn editor_keys_are_left_to_the_editor() {
        // Binding these would steal them from the editor and the find bar.
        for (key, modifiers) in [
            (Key::Z, CMD),
            (Key::Y, CMD),
            (Key::X, CMD),
            (Key::C, CMD),
            (Key::V, CMD),
            (Key::A, CMD),
            (Key::Delete, Modifiers::NONE),
        ] {
            assert!(consumed(press(key, modifiers)).is_empty(), "{key:?}");
            assert!(
                !shortcut_table()
                    .iter()
                    .any(|(shortcut, _)| shortcut.logical_key == key
                        && shortcut.modifiers == modifiers),
                "{key:?} must not be bound"
            );
        }
    }

    #[test]
    fn formatting_keys_stay_free() {
        for (key, modifiers) in [
            (Key::B, CMD),
            (Key::I, CMD),
            (Key::K, CMD),
            (Key::E, CMD),
            (Key::Num1, CMD),
            (Key::Num6, CMD),
            (Key::B, CMD_SHIFT),
            (Key::X, CMD_SHIFT),
        ] {
            assert!(
                !core_shortcuts()
                    .iter()
                    .any(|(shortcut, _)| shortcut.logical_key == key
                        && shortcut.modifiers == modifiers),
                "{key:?} {modifiers:?} is reserved for formatting"
            );
        }
    }

    #[test]
    fn no_two_commands_share_a_key_combination() {
        let table = shortcut_table();
        for (i, (a, cmd_a)) in table.iter().enumerate() {
            for (b, cmd_b) in &table[i + 1..] {
                assert!(
                    a.modifiers != b.modifiers || a.logical_key != b.logical_key || cmd_a == cmd_b,
                    "{a:?} is bound to both {cmd_a:?} and {cmd_b:?}"
                );
            }
        }
    }
}
