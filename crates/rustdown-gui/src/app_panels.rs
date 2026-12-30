use std::{cell::Cell, sync::Arc};

use crate::md::{MarkdownStyle, MarkdownViewer};
use eframe::egui;

use super::{
    AppCommand, CloseChoice, DEBOUNCE, Mode, PANEL_EDGE_PADDING, RustdownApp,
    SCROLL_WHEEL_MULTIPLIER, dropped_text_paths,
};
use crate::{
    disk::sync::DiskChangeChoice,
    document::{self, Document, EditorView, TrackedTextBuffer},
    edit_ops, editor, live_format,
    tab::Tab,
    ui_style,
};
use eframe::egui::text::{CCursor, CCursorRange};

#[derive(Clone)]
struct DropLayout {
    id: egui::Id,
    seq: u64,
    rect: egui::Rect,
    origin: egui::Pos2,
    galley: std::sync::Weak<egui::Galley>,
}

/// Whether `reveal` already shows the marks of all of `lines`.
const fn reveal_covers(reveal: live_format::Reveal, lines: live_format::Reveal) -> bool {
    match (reveal, lines) {
        (Some((first, last)), Some((a, b))) => first <= a && b <= last,
        _ => false,
    }
}

/// Make the formatted view's task checkboxes clickable; returns the byte
/// to toggle when one was clicked.
fn task_checkbox_clicked(
    ui: &egui::Ui,
    editor_id: egui::Id,
    overlays: &[live_format::Overlay],
    origin: egui::Pos2,
    style: &live_format::FormatStyle,
) -> Option<usize> {
    let clip = ui.clip_rect();
    let mut clicked = None;
    for overlay in overlays {
        let live_format::OverlayKind::Checkbox { toggle_byte, .. } = overlay.kind else {
            continue;
        };
        let rect = live_format::checkbox_square(overlay.rect.translate(origin.to_vec2()), style)
            .expand(2.0);
        if !rect.intersects(clip) {
            continue;
        }
        // Senses drags too, so a press on it does not reach the editor
        // below (which would move the caret there).
        let response = ui
            .interact(
                rect,
                editor_id.with(("task", toggle_byte)),
                egui::Sense::click_and_drag(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if response.clicked() {
            clicked = Some(toggle_byte);
        }
    }
    clicked
}

impl RustdownApp {
    /// Read keyboard/mouse input and dispatch the matching commands (open,
    /// save, tabs, zoom, search, format, mode-cycle, etc.).  Skipped when a
    /// dialog is open so that shortcuts do not fire behind modal windows.
    pub(crate) fn handle_keyboard_shortcuts(&mut self, ctx: &egui::Context) {
        if self.editing_section() || self.rename_tab.is_some() {
            return;
        }
        if self.shortcuts.open {
            self.shortcuts.capture(ctx);
            return;
        }
        self.shortcuts.sync(ctx);
        let dialog_open = self.dialog_open();
        if !dialog_open && ctx.input(|i| !i.raw.dropped_files.is_empty()) {
            if let Some(req) = crate::explorer_ui::manager::external_drop(ctx, self.remote.drag_pos)
            {
                self.manage(ctx, req);
            } else if !self.remote.dropped(ctx) {
                let paths = ctx.input(|i| {
                    dropped_text_paths(i.raw.dropped_files.iter().filter_map(|f| f.path.as_deref()))
                });
                if !self.insert_dropped_paths(ctx, &paths, true) {
                    for path in paths {
                        self.execute(AppCommand::OpenPath(path), ctx);
                    }
                }
            }
            return;
        }
        if !dialog_open && self.refresh_folder_shortcut(ctx) {
            return;
        }
        if !dialog_open
            && self.show_explorer
            && let Some(tree) = &self.explorer.tree
            && let Some(cmd) = crate::explorer_ui::manager::keys(ctx, tree, &self.explorer.search)
        {
            self.execute_explorer(cmd, ctx);
            return;
        }
        #[cfg(windows)]
        if !dialog_open && self.terminal_keys(ctx) {
            return;
        }
        if self.remote.panel_open()
            && crate::explorer_ui::row_focused(ctx)
            && ctx.input(|i| i.events.iter().any(crate::remote::clipboard_event))
        {
            return;
        }

        // Leave plain file keys for the focused row or text input. Global
        // editor commands must not delete text behind a dialog or a sidebar.
        let file_key = ctx.input(|i| {
            i.modifiers.is_none()
                && (i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::F2))
        });
        if dialog_open
            || (file_key
                && ctx.memory(|m| m.focused().is_some_and(|id| id != self.tab().editor_id())))
        {
            return;
        }
        // Leave text editing shortcuts (including clipboard and undo) in the sidebar field.
        if crate::folder_search::input_focused(ctx) {
            return;
        }
        if self.code_keys(ctx) {
            return;
        }
        let shortcut_cmds = Self::consume_shortcuts(ctx);
        // Ctrl+Shift+C reaches egui as a copy (not a key): taken from the
        // editor, it copies as formatted text instead.
        let formatted_copy = ctx.input_mut(|input| {
            if !(input.modifiers.command && input.modifiers.shift) {
                return false;
            }
            let before = input.events.len();
            input
                .events
                .retain(|event| !matches!(event, egui::Event::Copy));
            input.events.len() != before
        });
        let (zoom_delta, escape) =
            ctx.input(|i| (i.zoom_delta(), i.key_pressed(egui::Key::Escape)));

        let mut cmds = shortcut_cmds;
        #[cfg(windows)]
        if self.take_bold_key(ctx) {
            cmds.push(AppCommand::Format(crate::md_commands::MdCommand::Bold));
        }
        if formatted_copy {
            cmds.push(AppCommand::CopyFormatted);
        }
        if escape && self.search.visible {
            cmds.push(AppCommand::CloseSearch);
        } else if escape && self.focus_mode && !self.tab().multi.active() {
            cmds.push(AppCommand::ToggleFocusMode);
        }
        for cmd in cmds {
            if cmd == AppCommand::CloseActiveTab {
                self.close_tab_shortcut();
                continue;
            }
            if matches!(cmd, AppCommand::Tool(_))
                && ctx.memory(|m| m.focused().is_some_and(|id| id != self.tab().editor_id()))
            {
                continue;
            }
            if cmd == AppCommand::Tool(crate::editing::Tool::Rename)
                && self.tab().text_editor()
                && !self.coding()
            {
                self.rename_document(ctx, self.tab().id);
                continue;
            }
            if cmd == AppCommand::Duplicate
                && ctx.memory(|m| m.focused().is_some_and(|id| id != self.tab().editor_id()))
            {
                continue;
            }
            self.execute(cmd, ctx);
        }
        // Ctrl+scroll / pinch zoom is continuous, so it is not a command.
        if (zoom_delta - 1.0).abs() > f32::EPSILON {
            self.adjust_zoom_factor(zoom_delta);
        }
    }

    /// Render the search/replace bar and execute a pending replace-all after
    /// the panel closure finishes (so the `&mut self` borrow is released).
    pub(crate) fn show_search_bar(&mut self, ctx: &egui::Context) {
        let mut run_replace_all = false;
        let mut find = None;
        let id = egui::Id::new(edit_ops::FIND_QUERY_ID);
        if std::mem::take(&mut self.focus_search) {
            crate::search::focus_query(ctx, id, &self.search.query);
        }
        egui::TopBottomPanel::top("search").show(ctx, |ui| {
            crate::search::right_row(ui, |ui| {
                if ui.button(tr!("Close", "Kapat")).clicked() {
                    self.close_search();
                }
                let can_find = self.mode.uses_editor() && self.active_match_count() > 0;
                for (text, hover, cmd) in [
                    (
                        "↓",
                        tr!("Find next (F3)", "Sonrakini bul (F3)"),
                        AppCommand::FindNext,
                    ),
                    (
                        "↑",
                        tr!("Find previous (Shift+F3)", "Öncekini bul (Shift+F3)"),
                        AppCommand::FindPrevious,
                    ),
                ] {
                    if ui
                        .add_enabled(can_find, egui::Button::new(text))
                        .on_hover_text(hover)
                        .clicked()
                    {
                        find = Some(cmd);
                    }
                }
                if ui
                    .button("⋯")
                    .on_hover_text(crate::editing::Tool::Advanced.label())
                    .clicked()
                {
                    find = Some(AppCommand::Tool(crate::editing::Tool::Advanced));
                }
                let response = ui.add(
                    egui::TextEdit::singleline(&mut self.search.query)
                        .hint_text(tr!("Search", "Ara"))
                        .desired_width(220.0)
                        .id(id),
                );
                if response.changed() {
                    self.search.last_replace_count = None;
                }
                if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    find = Some(if ui.input(|i| i.modifiers.shift) {
                        AppCommand::FindPrevious
                    } else {
                        AppCommand::FindNext
                    });
                }
                ui.label(tr!("Find:", "Bul"));
                let matches = self.active_match_count();
                ui.label(tr_format!(
                    [matches],
                    "{matches} matches",
                    "{matches} eşleşme"
                ));
            });
            if self.search.replace_mode {
                crate::search::right_row(ui, |ui| {
                    run_replace_all = ui
                        .add_enabled(
                            !self.search.query.is_empty(),
                            egui::Button::new(tr!("Replace all", "Tümünü değiştir")),
                        )
                        .clicked();
                    let response = ui.add(
                        egui::TextEdit::singleline(&mut self.search.replacement)
                            .hint_text(tr!("Replace with", "Yeni metin"))
                            .desired_width(220.0),
                    );
                    if response.changed() {
                        self.search.last_replace_count = None;
                    }
                    ui.label(tr!("Replace:", "Değiştir"));
                    if let Some(count) = self.search.last_replace_count {
                        ui.label(tr_format!(
                            [count],
                            "replaced {count}",
                            "{count} değişiklik"
                        ));
                    }
                });
            }
        });
        if run_replace_all {
            let replaced = self.replace_all_matches();
            self.search.last_replace_count = Some(replaced);
        }
        if let Some(cmd) = find {
            // Like Notepad's Find dialog: stay in the find bar, so Enter
            // again finds the next match (the match shows as an inactive
            // selection in the editor).
            let navigate = matches!(cmd, AppCommand::FindNext | AppCommand::FindPrevious);
            self.execute(cmd, ctx);
            if navigate {
                self.focus_editor = false;
                ctx.memory_mut(|m| m.request_focus(id));
            }
        }
    }

    /// Render the nav panel, side-by-side preview panel, central panel, and
    /// process any pending nav-scroll actions.  Extracted so the debug harness
    /// can reuse the same layout sequence.
    #[allow(clippy::cast_possible_truncation)] // PANEL_EDGE_PADDING=8.0, fits in i8
    /// Opacity of the document after a switch of mode or tab: it fades in
    /// from `SWITCH_FADE_FROM` over `SWITCH_FADE_TIME`, so the change
    /// reads as one soft step instead of a jump.
    fn content_opacity(&mut self, ctx: &egui::Context) -> f32 {
        /// Opacity right after the switch.
        const SWITCH_FADE_FROM: f32 = 0.25;
        /// Length of the fade, in seconds.
        const SWITCH_FADE_TIME: f32 = 0.16;

        let now = ctx.input(|input| input.time);
        let shown = (self.mode, self.tab().id);
        if self
            .last_shown
            .replace(shown)
            .is_some_and(|was| was != shown)
        {
            self.switched_at = Some(now);
        }
        let Some(switched_at) = self.switched_at.filter(|_| ui_style::motion()) else {
            return 1.0;
        };
        let t = (now - switched_at) as f32 / SWITCH_FADE_TIME;
        if t >= 1.0 {
            self.switched_at = None;
            return 1.0;
        }
        ctx.request_repaint();
        egui::emath::easing::cubic_out(t.max(0.0)).mul_add(1.0 - SWITCH_FADE_FROM, SWITCH_FADE_FROM)
    }

    pub(crate) fn open_drop(&mut self, path: std::path::PathBuf) {
        if path.is_dir() {
            self.open_folder(&path);
        } else {
            self.open_from_explorer(path);
            self.focus_editor = true;
        }
    }

    fn insert_dropped_paths(
        &mut self,
        ctx: &egui::Context,
        paths: &[std::path::PathBuf],
        local: bool,
    ) -> bool {
        if paths.is_empty()
            || !self.coding()
            || !self.mode.uses_editor()
            || self.remote.writing(self.tab().id)
        {
            return false;
        }
        let id = self.tab().editor_id();
        let Some(pos) = self.remote.drag_pos.or_else(|| ctx.pointer_latest_pos()) else {
            return false;
        };
        let Some(target) = ctx.data(|d| d.get_temp::<DropLayout>(egui::Id::new("code_drop")))
        else {
            return false;
        };
        if target.id != id || !target.rect.contains(pos) || target.seq != self.tab().doc.edit_seq {
            return false;
        }
        let Some(galley) = target.galley.upgrade() else {
            return false;
        };
        if local && paths.iter().any(|path| path.is_dir()) {
            return false;
        }
        let text = paths
            .iter()
            .map(|path| {
                if local {
                    crate::explorer_fs::display_path(
                        &std::path::absolute(path).unwrap_or_else(|_| path.clone()),
                    )
                } else {
                    path.to_string_lossy().into_owned()
                }
            })
            .collect::<Vec<_>>()
            .join(self.tab().doc.line_ending.as_str());
        let at = edit_ops::char_to_byte(
            &self.tab().doc.text,
            galley.cursor_from_pos(pos - target.origin).index,
        );
        let end = at + text.len();
        self.tab_mut().multi = crate::multi::Multi::default();
        self.replace_text_undoable(ctx, at..at, &text, end..end);
        self.focus_editor = true;
        true
    }

    // Internal drags carry egui payloads instead of native dropped files.
    fn drop_on_document(&mut self, response: &egui::Response) {
        if self.dialog_open() || self.editing_section() || self.rename_tab.is_some() {
            return;
        }
        if egui::DragAndDrop::has_payload_of_type::<std::path::PathBuf>(&response.ctx)
            && let Some(path) = response.dnd_release_payload::<std::path::PathBuf>()
        {
            if !self.insert_dropped_paths(&response.ctx, std::slice::from_ref(path.as_ref()), true)
            {
                self.open_drop((*path).clone());
            }
        } else if egui::DragAndDrop::has_payload_of_type::<crate::remote::RemoteItem>(&response.ctx)
            && let Some(remote) = response.dnd_release_payload::<crate::remote::RemoteItem>()
            && remote.count() == 1
            && !self.insert_dropped_paths(&response.ctx, &[remote.path.clone().into()], false)
            && !remote.dir
        {
            self.open_remote(&remote.account, remote.path.clone());
        }
    }

    /// The central panel's view for `mode`.
    fn show_document(&mut self, ui: &mut egui::Ui, mode: Mode) {
        match mode {
            Mode::Edit | Mode::Raw | Mode::SideBySide => self.show_editor(ui),
            Mode::Preview => self.show_preview(ui),
        }
    }

    pub(crate) fn show_content_panels(&mut self, ctx: &egui::Context) {
        #[cfg(windows)]
        if self.sheet_panel(ctx) {
            return;
        }
        let paper = if self.tab().text_editor() && !self.coding() {
            self.paper
        } else {
            crate::md::Ink::default()
        };
        let tint = |ui: &mut egui::Ui| {
            if let Some([r, g, b]) = paper.text {
                ui.visuals_mut().override_text_color = Some(egui::Color32::from_rgb(r, g, b));
            }
        };
        let panel_frame = egui::Frame::new()
            .fill(paper.background.map_or_else(
                || ui_style::content_background(&ctx.style().visuals),
                |[r, g, b]| egui::Color32::from_rgb(r, g, b),
            ))
            .inner_margin(PANEL_EDGE_PADDING as i8);
        let wrap = self.word_wrap;
        let writing = self.remote.writing(self.tab().id);
        let tab = self.tab_mut();
        if let (Some(media), Some(path), Some(origin)) =
            (&mut tab.media, tab.doc.path.as_deref(), &tab.remote)
        {
            let panel = egui::CentralPanel::default()
                .frame(panel_frame)
                .show(ctx, |ui| {
                    media.show(ui, path, &origin.folder, &origin.path, tab.id);
                });
            self.drop_on_document(&panel.response);
            return;
        }
        if let (Some(reader), Some(path)) = (&mut tab.reader, tab.doc.path.as_deref()) {
            let panel = egui::CentralPanel::default()
                .frame(panel_frame)
                .show(ctx, |ui| {
                    if writing {
                        ui.disable();
                    }
                    reader.show(ui, path, tab.id, wrap);
                });
            let saved = std::mem::take(&mut reader.saved);
            if saved || reader.editing() {
                tab.temporary = false;
            }
            if saved && tab.remote.is_some() {
                tab.doc.dirty = true;
                self.remote_save(self.active);
            }
            self.drop_on_document(&panel.response);
            return;
        }
        let mode = self.mode;
        let opacity = self.content_opacity(ctx);
        // Focus mode shows only the document.
        let nav_visible = self.nav_visible && !self.focus_mode;
        let focus_mode = self.focus_mode;
        let heading_color_mode = self.heading_color_mode;
        let linked_scrolling = self.side_by_side_scroll_sync;

        {
            let tab = self.tab_mut();
            // Resolve any pending nav target to a y-pixel value *before* the
            // scroll areas render, so the smooth-scroll request is consumed on
            // this same frame (no 1-frame delay).
            tab.resolve_nav_scroll_target(ctx, mode);

            tab.nav.visible = nav_visible;
            if nav_visible {
                tab.nav.heading_color_mode = heading_color_mode;
                tab.nav.refresh_outline(&tab.doc.text, tab.doc.edit_seq);
            }
            tab.nav.show(ctx);
        }
        // The outline's hide button.
        if std::mem::take(&mut self.tab_mut().nav.hide_requested) {
            self.nav_visible = false;
        }

        // Split: the raw editor (central panel) and the preview on the right.
        if !focus_mode && matches!(mode, Mode::Raw | Mode::Edit) && self.code.pair_visible() {
            self.show_code_pair(ctx, panel_frame);
        }
        if mode == Mode::SideBySide {
            let split = crate::split::remember(ctx, "preview");
            egui::SidePanel::right(split.id)
                .resizable(true)
                .min_width(240.0)
                .default_width(420.0)
                .frame(panel_frame)
                .show(ctx, |ui| {
                    tint(ui);
                    ui.multiply_opacity(opacity);
                    self.show_preview(ui);
                });
        }

        let panel = egui::CentralPanel::default()
            .frame(panel_frame)
            .show(ctx, |ui| {
                tint(ui);
                ui.multiply_opacity(opacity);
                if focus_mode {
                    // The text in a centred column.
                    let column = Self::focus_column(ui.max_rect());
                    ui.scope_builder(egui::UiBuilder::new().max_rect(column), |ui| {
                        self.show_document(ui, mode);
                    });
                } else {
                    self.show_document(ui, mode);
                }
            });

        let tab = self.tab_mut();
        // Sync the active heading highlight from the current scroll position.
        if nav_visible {
            tab.sync_nav_active_heading(ctx, mode);
        }

        // In SideBySide, sync the preview scroll to match the editor position.
        if mode == Mode::SideBySide && linked_scrolling {
            tab.sync_side_by_side_scroll(ctx, linked_scrolling);
            tab.animate_side_by_side_scroll(ctx);
        }
        self.drop_on_document(&panel.response);
    }

    /// The editor, in `ui` (a document panel, at the base text sizes).
    pub(crate) fn show_editor(&mut self, ui: &mut egui::Ui) {
        ui_style::TextSizes::base().apply(ui.style_mut());
        self.refresh_marks(ui.ctx());
        let formatted = self.formatted_view() && self.tab().local.folds.is_empty();
        let mut params = editor::LayoutParams {
            seq: 0,
            view: EditorView::Raw,
            heading_color_mode: self.heading_color_mode,
            nav_visible: self.nav_visible,
            word_wrap: self.word_wrap,
        };
        let (editor_id, tab_id) = (self.tab().editor_id(), self.tab().id);
        let coding = self.coding();
        let spell_active = self.spell.active() && !coding;
        // Edit-menu commands queue input events for the editor; they need
        // it focused, which may take one more frame.
        let focus_later = self.inject_pending_editor_events(ui.ctx(), editor_id, tab_id);
        let indentation = self.tab().local.indent(self.desk.prefs);
        let tab = self.tab_mut();
        let restored =
            tab.history
                .apply_keys(ui.ctx(), editor_id, &mut tab.doc.text, &mut tab.multi);
        if tab.multi.input(
            ui.ctx(),
            editor_id,
            &mut tab.doc.text,
            tab.doc.line_ending,
            &mut tab.history,
            indentation,
        ) || restored
        {
            tab.bump_edit_seq();
            tab.note_text_changed(true);
        }
        if let Some(message) = tab.multi.notice.take() {
            tab.error = Some(message.to_owned());
        }
        let focus_editor = std::mem::take(&mut self.focus_editor) || focus_later;
        let scroll_to_cursor = std::mem::take(&mut self.editor_ops.scroll_to_cursor) || restored;
        let cursor_before = egui::TextEdit::load_state(ui.ctx(), editor_id)
            .and_then(|state| state.cursor.char_range());
        // Lists continue themselves: Enter on a list line, before the
        // editor reads the key.
        // Tables take Tab, Shift+Tab and Enter (`table_edit`); lists
        // continue themselves on Enter.  Both before the editor reads keys.
        if !self.tab().multi.active()
            && ui.ctx().memory(|memory| memory.has_focus(editor_id))
            && let Some(range) = cursor_before
        {
            let text = self.tab().doc.text.clone();
            if coding || !self.table_keys(ui, &text, range.primary.index) {
                if !coding
                    && self.desk.prefs.lists
                    && range.primary.index == range.secondary.index
                    && ui.input(|i| i.key_pressed(egui::Key::Enter))
                {
                    crate::list_continue::handle_enter(ui, &text, range.primary.index);
                }
                self.smart_input(ui.ctx(), range);
            }
        }
        let cursor_before = egui::TextEdit::load_state(ui.ctx(), editor_id)
            .and_then(|state| state.cursor.char_range());
        let focus_editor = std::mem::take(&mut self.focus_editor) || focus_editor;
        let mut fold_click = None;
        let mut decorations = self.desk.prefs;
        let mark_identifier = decorations.occurrences
            && !self.search.visible
            && self.desk.page != Some(crate::editing::Tool::Advanced)
            && !self.tab().multi.active();
        if coding {
            decorations.numbers = !self.code.settings.hide_numbers;
        }
        let mut pointer = None;
        let mut anchor = None;
        let report = self
            .tab()
            .code
            .report
            .clone()
            .filter(|s| coding && s.lang == self.language());
        let service_errors = self.service_errors();
        let tab = self.tab_mut();
        // Formatted view: the lines holding the caret show their marks.
        let reveal = formatted.then(|| {
            cursor_before.and_then(|range| {
                tab.doc
                    .formatted_analysis()
                    .reveal_for(range.primary.index, range.secondary.index)
            })
        });
        params.view = reveal.map_or(EditorView::Raw, EditorView::Formatted);
        // Spell check: the last check's marks, moved onto this text.
        let squiggles = spell_active.then(|| {
            tab.spelling.refresh(&tab.doc.text, tab.doc.edit_seq);
            tab.doc.edit_seq
        });
        let before_text = tab.doc.text.clone();
        let (response, menu_char, changed, next_seq, task_toggle, discarded, cursor_after) = {
            let seq = Cell::new(tab.doc.edit_seq);
            let spelling = &tab.spelling;
            let Document {
                text,
                line_ending,
                stats,
                editor_galley_cache,
                formatted_analysis,
                ..
            } = &mut tab.doc;

            let mut buffer = TrackedTextBuffer {
                text,
                seq: &seq,
                line_ending: *line_ending,
            };

            let mut gutter = if decorations.numbers {
                let digits = (stats.lines.max(1).ilog10() + 1).max(2);
                let cell = ui.fonts_mut(|f| f.glyph_width(&egui::FontId::monospace(11.), '0'));
                (digits as f32).mul_add(cell, 21.).ceil()
            } else {
                0.
            };
            if coding {
                gutter += crate::editing::FOLD_WIDTH + if decorations.numbers { 0. } else { 8. };
            }
            let right = if decorations.minimap { 46. } else { 0. };
            let mut editor_size = ui.available_size();
            editor_size.x = (editor_size.x - gutter - right).max(1.);
            let scroll_to = tab.nav.pending_editor_scroll_y.take();
            let mut scroll_area = egui::ScrollArea::both()
                .id_salt(("editor_scroll", tab_id))
                .animated(!ui.ctx().is_being_dragged(editor_id))
                .auto_shrink([false; 2])
                .wheel_scroll_multiplier(egui::vec2(1.0, SCROLL_WHEEL_MULTIPLIER));
            if let Some(y) = scroll_to {
                scroll_area = scroll_area.vertical_scroll_offset(y);
            }
            let output = scroll_area.show(ui, |ui| {
                // Code-block backgrounds go under the text.
                let backdrop = ui.painter().add(egui::Shape::Noop);
                let mut layouter =
                    |ui: &egui::Ui, text_buf: &dyn egui::TextBuffer, wrap_width: f32| {
                        let params = editor::LayoutParams {
                            seq: seq.get(),
                            ..params
                        };
                        editor::editor_galley(
                            ui,
                            text_buf.as_str(),
                            wrap_width,
                            &params,
                            editor_galley_cache,
                            formatted_analysis,
                            &tab.local.folds,
                            report.as_deref(),
                            coding.then_some(&mut tab.code.chunks),
                        )
                    };
                let editor = egui::TextEdit::multiline(&mut buffer)
                    .desired_width(f32::INFINITY)
                    .font(if formatted {
                        egui::TextStyle::Body
                    } else {
                        egui::TextStyle::Monospace
                    })
                    .frame(false)
                    .id(editor_id)
                    // Tab types a tab (Notepad) instead of moving the focus.
                    .lock_focus(true)
                    .layouter(&mut layouter);
                // Anchor oversized lines at the scroll origin. Centering would put
                // their leading half outside the scrollable content.
                let layout = egui::Layout::top_down(egui::Align::Min);
                let mut edit = ui
                    .allocate_ui_with_layout(editor_size, layout, |ui| {
                        egui::Frame::NONE
                            .inner_margin(egui::Margin {
                                left: gutter as i8,
                                right: right as i8,
                                ..Default::default()
                            })
                            .show(ui, |ui| editor.min_size(editor_size).show(ui))
                            .inner
                    })
                    .inner;
                // TextEdit starts a new selection on *any* button press.
                // Restore both ends before the context menu reads the cursor.
                if let Some(range) = cursor_before.filter(|range| !range.is_empty())
                    && !edit.response.changed()
                    && edit.state.cursor.char_range() != Some(range)
                    && ui.input(|i| i.pointer.secondary_pressed() || i.pointer.secondary_down())
                    && (edit.response.hovered() || edit.response.is_pointer_button_down_on())
                {
                    edit.state.cursor.set_char_range(Some(range));
                    edit.state.clone().store(ui.ctx(), editor_id);
                    edit.cursor_range = Some(range);
                    if edit.response.has_focus() {
                        edit_ops::paint_inactive_selection(
                            ui,
                            &edit.galley,
                            edit.galley_pos,
                            range,
                        );
                    }
                }
                if coding {
                    let target = DropLayout {
                        id: editor_id,
                        seq: seq.get(),
                        rect: ui.clip_rect().intersect(edit.response.rect),
                        origin: edit.galley_pos,
                        galley: Arc::downgrade(&edit.galley),
                    };
                    ui.ctx()
                        .data_mut(|d| d.insert_temp(egui::Id::new("code_drop"), target));
                }
                // TextEdit also tracks cursor-only changes. Keep one history,
                // owned by this tab, shared by typing and editor commands.
                edit.state.clear_undoer();
                if coding {
                    if let Some(r) = &report
                        && std::sync::Arc::ptr_eq(&r.source, buffer.text)
                    {
                        pointer = crate::code::input::paint(
                            ui,
                            &mut edit,
                            r,
                            &service_errors,
                            mark_identifier,
                        );
                    }
                    if let Some(cursor) = edit.state.cursor.char_range() {
                        anchor = Some(
                            edit.galley
                                .pos_from_cursor(cursor.primary)
                                .translate(edit.galley_pos.to_vec2())
                                .left_bottom(),
                        );
                    }
                }
                tab.multi.paint(ui, &edit, buffer.text, cursor_before);
                fold_click = tab.local.paint(
                    ui,
                    &edit,
                    buffer.text,
                    decorations,
                    gutter,
                    report
                        .as_deref()
                        .filter(|r| Arc::ptr_eq(&r.source, buffer.text)),
                    coding,
                );
                // Diagram pictures (Mermaid blocks off the caret).
                if let Some(cache) = editor_galley_cache.as_ref() {
                    for (rect, uri) in &cache.pictures {
                        let rect = rect.translate(edit.galley_pos.to_vec2());
                        if ui.is_rect_visible(rect) {
                            egui::Image::new(uri.as_str()).paint_at(ui, rect);
                        }
                    }
                }
                let task_toggle = editor_galley_cache.as_ref().and_then(|cache| {
                    let style = cache.format_style.as_ref()?;
                    let width = edit.response.rect.right() - edit.galley_pos.x;
                    live_format::paint_overlays(
                        ui.painter(),
                        backdrop,
                        &cache.overlays,
                        edit.galley_pos,
                        width,
                        style,
                    );
                    task_checkbox_clicked(ui, editor_id, &cache.overlays, edit.galley_pos, style)
                });
                if !edit.response.has_focus()
                    && let Some(range) = edit.state.cursor.char_range()
                {
                    edit_ops::paint_inactive_selection(ui, &edit.galley, edit.galley_pos, range);
                }
                // Not on the frame the text changed: the marks are for the
                // text before.
                if squiggles == Some(seq.get()) {
                    crate::spell::paint_squiggles(
                        ui.painter(),
                        &edit.galley,
                        edit.galley_pos,
                        &spelling.shown_chars,
                        ui.visuals().error_fg_color,
                    );
                }
                // A right-click: the char under the pointer, for the menu.
                let menu_char = if edit.response.secondary_clicked() {
                    edit.response
                        .interact_pointer_pos()
                        .map(|pos| edit.galley.cursor_from_pos(pos - edit.galley_pos).index)
                } else {
                    None
                };
                if edit.response.dragged_by(egui::PointerButton::Primary) {
                    crate::app_scroll::scroll_selection(ui, &edit.response);
                } else if scroll_to_cursor && let Some(range) = edit.state.cursor.char_range() {
                    let caret = edit
                        .galley
                        .pos_from_cursor(range.primary)
                        .translate(edit.galley_pos.to_vec2());
                    // Jump like Notepad (no smooth-scroll animation).
                    ui.scroll_to_rect_animation(
                        caret,
                        Some(egui::Align::Center),
                        egui::style::ScrollAnimation::none(),
                    );
                }
                let pressed = edit.response.clicked()
                    || (edit.response.is_pointer_button_down_on()
                        && ui.input(|i| i.pointer.primary_pressed()));
                (
                    edit.response,
                    edit.state.cursor.char_range(),
                    pressed,
                    task_toggle,
                    menu_char,
                )
            });
            tab.editor_scroll_id = Some(output.id);
            let (response, mut cursor, pressed, task_toggle, menu_char) = output.inner;
            // Keep the caret out of `\r\n` pairs (checked only when it moved).
            let right_pressed = ui.input(|i| i.key_pressed(egui::Key::ArrowRight));
            let mut snapped = None;
            if let Some(range) = cursor
                && Some(range) != cursor_before
            {
                snapped = edit_ops::cursor_out_of_crlf(
                    buffer.text.as_str(),
                    range,
                    cursor_before,
                    right_pressed,
                );
                // A click in the hidden marks at the start of a line
                // (`## `, `> `, `- `) lands before the text after them.
                if pressed
                    && range.is_empty()
                    && let Some(reveal) = reveal
                {
                    let analysis = document::formatted_analysis(
                        formatted_analysis,
                        seq.get(),
                        buffer.text.as_str(),
                    );
                    let line = analysis.reveal_for(range.primary.index, range.primary.index);
                    if !reveal_covers(reveal, line)
                        && let Some(after) = analysis.after_line_prefix(range.primary.index)
                    {
                        snapped = Some(CCursorRange::one(CCursor::new(after)));
                    }
                }
            }
            if let Some(snapped) = snapped {
                let mut state = egui::TextEdit::load_state(ui.ctx(), editor_id).unwrap_or_default();
                state.cursor.set_char_range(Some(snapped));
                state.store(ui.ctx(), editor_id);
                cursor = Some(snapped);
            }
            // The caret moved to other lines: lay out again with their
            // marks shown before anything is painted.
            let mut discarded = false;
            if let (Some(reveal), Some(range)) = (reveal, cursor) {
                let analysis = document::formatted_analysis(
                    formatted_analysis,
                    seq.get(),
                    buffer.text.as_str(),
                );
                if analysis.reveal_for(range.primary.index, range.secondary.index) != reveal {
                    ui.ctx()
                        .request_discard("formatted view: the caret moved to another line");
                    discarded = true;
                }
            }
            // A Tab in the first focused frame can still trigger egui focus traversal.
            // Do not reset the widget's keyboard filter on an already focused editor.
            if focus_editor && !response.has_focus() {
                response.request_focus();
            }
            let changed = response.changed();
            (
                response,
                menu_char,
                changed,
                seq.get(),
                task_toggle,
                discarded,
                cursor,
            )
        };

        tab.doc.edit_seq = next_seq;
        if changed {
            if !tab.local.folds.is_empty() {
                tab.doc.editor_galley_cache = None;
            }
            tab.code.track_fields(&before_text, &tab.doc.text);
            tab.local
                .after_input(&before_text, &tab.doc.text, cursor_after);
            tab.history.record_input(
                ui.ctx(),
                &before_text,
                cursor_before,
                &tab.doc.text,
                cursor_after,
            );
            tab.note_text_changed(true);
        }
        if !changed && let Some(header) = fold_click {
            self.toggle_fold(ui.ctx(), header, false);
        }
        if discarded && scroll_to_cursor {
            // The scroll request of the discarded pass is lost.
            self.editor_ops.scroll_to_cursor = true;
        }
        if let Some(byte) = task_toggle {
            self.toggle_task(ui.ctx(), byte);
        }
        self.editor_context_menu(ui.ctx(), &response, menu_char);
        if coding {
            self.code_input(ui.ctx(), pointer, anchor, changed, &response);
        }
    }

    /// Tick or untick the task checkbox whose state char (between the
    /// brackets) is at `byte`, as one undoable edit.
    pub(crate) fn toggle_task(&mut self, ctx: &egui::Context, byte: usize) {
        let tab = self.tab_mut();
        let replacement = match tab.doc.text.as_bytes().get(byte) {
            Some(b' ') => "x",
            Some(b'x' | b'X') => " ",
            _ => return,
        };
        let id = tab.editor_id();
        let cursor = egui::TextEdit::load_state(ctx, id)
            .and_then(|s| s.cursor.char_range())
            .unwrap_or_default();
        let before = crate::edit_history::Snapshot::new(&tab.doc.text, cursor);
        Arc::make_mut(&mut tab.doc.text).replace_range(byte..=byte, replacement);
        tab.history.record(
            before,
            crate::edit_history::Snapshot::new(&tab.doc.text, cursor),
            None,
        );
        tab.bump_edit_seq();
        tab.note_text_changed(false);
    }

    /// The preview, in `ui` (a document panel, at the base text sizes).
    pub(crate) fn show_preview(&mut self, ui: &mut egui::Ui) {
        ui_style::TextSizes::base().apply(ui.style_mut());
        let mode = self.mode;
        let heading_color_mode = self.heading_color_mode;
        let tab = self.tab_mut();
        if mode == Mode::SideBySide
            && let Some(remaining) = tab.doc.debounce_remaining(DEBOUNCE)
        {
            ui.ctx().request_repaint_after(remaining);
            return;
        }

        tab.doc.consume_preview_dirty();

        tab.ensure_preview_style(ui.visuals(), heading_color_mode);

        // Consume any pending nav-scroll target and pass it directly to the
        // ScrollArea, avoiding the ID-mismatch problem with external state lookup.
        let scroll_y = tab.nav.pending_preview_scroll_y.take();

        if let Some(ref style) = tab.preview_style_cache.style {
            // Salt with the tab id so each tab keeps its own preview scroll offset.
            ui.push_id(tab.id, |ui| {
                MarkdownViewer::new("preview_markdown").show_scrollable(
                    ui,
                    &mut tab.doc.preview_cache,
                    style,
                    tab.doc.text.as_str(),
                    scroll_y,
                );
            });
        }
    }

    /// Notepad-style "Do you want to save changes to <name>?" modal for the
    /// tab at the front of the close prompt.
    pub(crate) fn show_close_prompt(&mut self, ctx: &egui::Context) {
        let Some(prompt) = &self.close_prompt else {
            return;
        };
        let remaining = prompt.queue.len().saturating_sub(1);
        let Some(index) = prompt.queue.first().and_then(|id| self.tab_index(*id)) else {
            self.close_prompt = None;
            return;
        };
        let name = self.tabs[index].title().into_owned();

        const CHOICES: [CloseChoice; 3] = [
            CloseChoice::Save,
            CloseChoice::DontSave,
            CloseChoice::Cancel,
        ];
        let answer = crate::dialog::show(
            ctx,
            "close_prompt",
            crate::app_identity::APP_NAME,
            |ui| {
                ui.label(tr_format!(
                    [name],
                    "Do you want to save changes to {name}?",
                    "{name} dosyasındaki değişiklikler kaydedilsin mi?"
                ));
                if remaining > 0 {
                    ui.weak(tr_format!(
                        [remaining],
                        "{remaining} more unsaved after this one.",
                        "Kaydedilmemiş {remaining} belge daha var."
                    ));
                }
            },
            &[
                (tr!("Save", "Kaydet"), crate::dialog::Role::Primary),
                (
                    tr!("Don't save", "Kaydetme"),
                    crate::dialog::Role::Secondary,
                ),
                (tr!("Cancel", "İptal"), crate::dialog::Role::Secondary),
            ],
            Some(2),
        );
        let choice = answer.and_then(|index| CHOICES.get(index).copied());
        if let Some(choice) = choice {
            self.resolve_close_prompt(choice);
        }
    }

    /// The active tab's file was changed by another program while it has
    /// unsaved edits: ask what to do (a background tab's question waits,
    /// marked `⚠` in the tab strip, until the user switches to it).  Closing
    /// the dialog is Ignore.
    pub(crate) fn show_disk_change_dialog(&mut self, ctx: &egui::Context) {
        use crate::dialog::Role;

        const CHOICES: [DiskChangeChoice; 3] = [
            DiskChangeChoice::SaveAs,
            DiskChangeChoice::Ignore,
            DiskChangeChoice::Reload,
        ];
        let tab = self.tab_mut();
        if tab.disk.pending_change.is_none() {
            return;
        }
        let title = tr_format!(
            [],
            "“{}” was changed by another program",
            "“{}” başka bir program tarafından değiştirildi",
            tab.title()
        );
        let answer = crate::dialog::show(
            ctx,
            "disk_change",
            &title,
            |ui| {
                ui.label(tr!(
                    "You have unsaved edits in this file.",
                    "Bu dosyada kaydedilmemiş değişiklikleriniz var."
                ));
                ui.label(
                    tr!("Save as saves the text in a new file.\nIgnore keeps your changes and overwrites the file on your next save.\nReload discards your edits and opens the version on disk.", "Farklı kaydet ile metni yeni bir dosyaya kaydedebilirsiniz.\n\
                     Yoksay ile düzenlemeleriniz korunur. Kaydettiğinizde diskteki dosyanın üzerine yazılır.\n\
                     Yeniden yükle ile diskteki sürüm açılır ve düzenlemeleriniz kaybolur."),
                );
            },
            &[
                (tr!("Save as…", "Farklı kaydet…"), Role::Primary),
                (tr!("Ignore", "Yoksay"), Role::Secondary),
                (tr!("Reload", "Yeniden yükle"), Role::Destructive),
            ],
            Some(1),
        );
        if let Some(choice) = answer.and_then(|index| CHOICES.get(index).copied()) {
            tab.apply_disk_change_choice(choice);
        }
    }
}

impl Tab {
    /// Rebuild the cached `MarkdownStyle` when the theme, colour mode, or
    /// image URI changes; otherwise reuse the previous value.
    pub(crate) fn ensure_preview_style(&mut self, visuals: &egui::Visuals, colored: bool) {
        let dark = visuals.dark_mode;
        let uri = &self.doc.image_uri_scheme;
        let c = &self.preview_style_cache;

        if c.style.is_some() && c.dark_mode == dark && c.colored == colored && c.image_uri == *uri {
            return;
        }

        let mut style = if colored {
            MarkdownStyle::colored(visuals)
        } else {
            MarkdownStyle::from_visuals(visuals)
        };
        style.image_base_uri.clone_from(uri);
        style.centered_column = true;
        let c = &mut self.preview_style_cache;
        c.dark_mode = dark;
        c.colored = colored;
        c.image_uri.clone_from(uri);
        c.style = Some(style);
    }
}
