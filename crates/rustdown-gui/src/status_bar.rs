//! Notepad-style status bar:
//! `Ln X, Col Y | N characters … Transfers Edit Raw Split Preview | 100% | Windows (CRLF) | UTF-8`.
//!
//! Disk / error notices for the active tab show in the middle; they stay
//! visible (in a slim bar) even when View → Status bar is off.

use eframe::egui;

use crate::{
    AppCommand, Mode, RustdownApp, edit_ops::char_to_byte, line_ending::LineEnding, live_format,
    tab::TabId,
};

/// Per-document and per-caret values cached between frames so big files are
/// not rescanned every frame.
#[derive(Default)]
pub(crate) struct StatusCache {
    doc_key: Option<(TabId, u64)>,
    chars: usize,
    line_ending: Option<LineEnding>,
    caret_key: Option<(TabId, u64, usize)>,
    line_col: (usize, usize),
    caret_byte: usize,
}

impl StatusCache {
    // Reuse the previous position only within the same immutable revision.
    // For a long jump towards the start, scanning from zero is cheaper.
    fn locate(&mut self, text: &str, key: (TabId, u64, usize)) -> (usize, usize) {
        if self.caret_key == Some(key) {
            return self.line_col;
        }
        let caret = key.2;
        let (prev, byte, line) = self
            .caret_key
            .filter(|&(id, seq, c)| {
                (id, seq) == (key.0, key.1)
                    && self.caret_byte < text.len()
                    && c.abs_diff(caret) < caret
                    && c.saturating_sub(caret) < 4096
            })
            .map_or((0, 0, 1), |(_, _, c)| (c, self.caret_byte, self.line_col.0));
        let (end, row) = if caret >= prev {
            let end = byte + char_to_byte(&text[byte..], caret - prev);
            (
                end,
                line + crate::md::bytecount_newlines(&text.as_bytes()[byte..end]),
            )
        } else {
            let end = text[..byte]
                .char_indices()
                .rev()
                .nth(prev - caret - 1)
                .map_or(0, |(i, _)| i);
            (
                end,
                line - crate::md::bytecount_newlines(&text.as_bytes()[end..byte]),
            )
        };
        let col = if prev != 0 && line == row && end < text.len() {
            (self.line_col.1 + caret) - prev
        } else {
            let start = memchr::memrchr(b'\n', &text.as_bytes()[..end]).map_or(0, |i| i + 1);
            1 + text[start..end].chars().count()
        };
        self.line_col = (row, col);
        self.caret_byte = end;
        // A transient out-of-range selection must never become an anchor.
        self.caret_key = Some(key);
        self.line_col
    }
}

/// Status-bar hint shown left of the mode switch while Edit shows a large
/// document as raw text.
pub(crate) const LARGE_FILE_LABEL: &str = "Ham (büyük dosya)";

/// One frame's status-bar values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StatusInfo {
    /// 1-based caret line and column; `None` without an editor.
    pub(crate) line_col: Option<(usize, usize)>,
    /// Selected chars (0 without a selection).
    pub(crate) selected: usize,
    pub(crate) selections: usize,
    pub(crate) chars: usize,
    pub(crate) line_ending: LineEnding,
}

impl RustdownApp {
    /// Compute (or reuse) the status values for the active tab.  The text
    /// scan reruns once per edit, but waits for the stats debounce while
    /// the user is typing.
    pub(crate) fn status_info(&mut self, ctx: &egui::Context) -> StatusInfo {
        let selection = self.mode.uses_editor().then(|| {
            egui::TextEdit::load_state(ctx, self.tab().editor_id())
                .and_then(|state| state.cursor.char_range())
                .map_or((0, 0), |range| (range.primary.index, range.secondary.index))
        });
        let tab = &self.tabs[self.active];
        let text = tab.doc.text.as_str();
        let seq = tab.doc.edit_seq;
        let cache = &mut self.status_cache;

        let other_tab = cache.doc_key.is_none_or(|(id, _)| id != tab.id);
        if cache.doc_key != Some((tab.id, seq)) && (other_tab || !tab.doc.stats_dirty) {
            cache.chars = text.chars().count();
            cache.line_ending = LineEnding::detect(text);
            cache.doc_key = Some((tab.id, seq));
        }

        let line_col = selection.map(|(caret, _)| cache.locate(text, (tab.id, seq, caret)));
        StatusInfo {
            line_col,
            selections: if self.mode.uses_editor() {
                tab.multi.count()
            } else {
                0
            },
            selected: selection.map_or(0, |(caret, anchor)| caret.abs_diff(anchor)),
            chars: cache.chars,
            // Without line breaks: what Enter inserts in this document.
            line_ending: cache
                .line_ending
                .unwrap_or_else(|| tab.doc.line_ending.into()),
        }
    }

    /// Bottom status bar (see the module docs).
    pub(crate) fn show_status_bar(&mut self, ctx: &egui::Context) {
        #[cfg(windows)]
        {
            self.quick_access.button = None;
        }
        let has_notice = self.tab().error.is_some();
        let show_stats = self.status_bar_visible && self.tab().text_editor();
        if !self.status_bar_visible && !has_notice {
            return;
        }
        let info = show_stats.then(|| self.status_info(ctx));
        let mode = self.mode;
        let large_file_hint = self.large_file_hint();
        let zoom = self.zoom;
        let stats = self.tab().doc.stats;

        let mut cmds = Vec::new();
        let mut clear_error = false;
        let mut open_transfers = false;
        #[cfg(windows)]
        let mut open_quick = false;
        #[cfg(windows)]
        let mut open_network = false;
        #[cfg(windows)]
        let mut open_jobs = false;
        let frame = egui::Frame::new()
            .fill(ctx.style().visuals.panel_fill)
            .inner_margin(egui::Margin::symmetric(10, 2));
        egui::TopBottomPanel::bottom("status")
            .frame(frame)
            .show(ctx, |ui| {
                ui.style_mut().override_text_style = Some(egui::TextStyle::Small);
                ui.horizontal(|ui| {
                    #[cfg(windows)]
                    if self.remote.db.busy_count() > 0 {
                        ui.spinner();
                        ui.small(format!("SQL · {}", self.remote.db.busy_count()));
                    }
                    if let Some(info) = info {
                        if let Some((line, col)) = info.line_col {
                            let position = if info.selections > 1 {
                                tr_format!(
                                    [line, col],
                                    "Ln {line}, Col {col} · {} selections",
                                    "Satır {line}, Sütun {col} · {} seçim",
                                    info.selections
                                )
                            } else if info.selected > 0 {
                                tr_format!(
                                    [line, col],
                                    "Ln {line}, Col {col}, {} selected",
                                    "Satır {line}, Sütun {col}, {} seçili",
                                    info.selected
                                )
                            } else {
                                tr_format!(
                                    [line, col],
                                    "Ln {line}, Col {col}",
                                    "Satır {line}, Sütun {col}"
                                )
                            };
                            ui.label(position);
                            ui.separator();
                        }
                        ui.label(tr_format!([], "{} characters", "{} karakter", info.chars))
                            .on_hover_text(tr_format!(
                                [],
                                "{} words · {} lines",
                                "{} sözcük · {} satır",
                                stats.words,
                                stats.lines
                            ));
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if let Some(info) = info {
                            self.language_picker(ui);
                            self.indent_picker(ui);
                            self.encoding_picker(ui);
                            ui.separator();
                            ui.label(info.line_ending.label());
                            ui.separator();
                            ui.label(format!("{:.0}%", zoom * 100.0)).on_hover_text(tr!(
                                "Zoom (Ctrl+Plus / Ctrl+Minus, Ctrl+0 to reset)",
                                "Yakınlaştırma (Ctrl++ / Ctrl+-, sıfırlamak için Ctrl+0)"
                            ));
                            ui.separator();
                            // Right to left: shows as Edit · Raw · Split · Preview.
                            for candidate in Mode::ALL.into_iter().rev() {
                                if ui
                                    .selectable_label(mode == candidate, candidate.short_label())
                                    .on_hover_text(candidate.tooltip())
                                    .clicked()
                                {
                                    cmds.push(AppCommand::SetMode(candidate));
                                }
                            }
                            if !self.remote.panel_visible() {
                                let label = tr!("Transfers", "Aktarımlar");
                                open_transfers = ui
                                    .selectable_label(false, label)
                                    .on_hover_text(tr!(
                                        "Open transfer history",
                                        "Aktarım geçmişini aç"
                                    ))
                                    .clicked();
                            }
                            #[cfg(windows)]
                            {
                                open_quick =
                                    self.quick_access.footer(ui, self.tabs[self.active].id);
                                open_network = self.network.footer(ui, self.tabs[self.active].id);
                                open_jobs = self.jobs.footer(ui, self.tabs[self.active].id);
                            }
                            ui.separator();
                            if let Some(hover) = &large_file_hint {
                                ui.weak(tr!("Raw (large file)", LARGE_FILE_LABEL))
                                    .on_hover_text(hover);
                                ui.separator();
                            }
                        }
                        #[cfg(windows)]
                        if info.is_none() && self.status_bar_visible {
                            if !self.remote.panel_visible() {
                                open_transfers = ui
                                    .selectable_label(false, tr!("Transfers", "Aktarımlar"))
                                    .clicked();
                            }
                            open_quick = self.quick_access.footer(ui, self.tabs[self.active].id);
                            open_network = self.network.footer(ui, self.tabs[self.active].id);
                            open_jobs = self.jobs.footer(ui, self.tabs[self.active].id);
                        }
                        self.status_notices(ui, &mut clear_error);
                    });
                });
            });

        #[cfg(windows)]
        if open_quick {
            self.open_quick_access();
        }
        #[cfg(windows)]
        if open_network {
            self.open_network();
        }
        #[cfg(windows)]
        if open_jobs {
            self.open_jobs();
        }
        if open_transfers {
            self.remote.hide_transfers = false;
            self.remote.show_queue = true;
            self.save_preferences();
        }
        if clear_error {
            self.tab_mut().error = None;
        }
        for cmd in cmds {
            self.execute(cmd, ctx);
        }
    }

    /// The hover text of the [`tr!("Raw (large file)", LARGE_FILE_LABEL)`] hint, while Edit shows
    /// the active document as raw text because it is too large for the
    /// formatted view; `None` otherwise.
    pub(crate) fn large_file_hint(&self) -> Option<String> {
        (self.mode == Mode::Edit && self.formatted_view_too_large()).then(|| {
            tr_format!([], "Files over {} show as raw text in Edit: the formatted view would slow typing down", "Yazmayı yavaşlatmamak için {} üzerindeki dosyalar Düzenle modunda ham metin olarak gösterilir",
                live_format::MAX_FORMATTED_LABEL
            )
        })
    }

    /// The active tab's error notice (right-to-left layout).
    fn status_notices(&self, ui: &mut egui::Ui, clear_error: &mut bool) {
        if let Some(error) = self.tab().error.as_deref() {
            if ui
                .small_button("×")
                .on_hover_text(tr!("Close", "Kapat"))
                .clicked()
            {
                *clear_error = true;
            }
            ui.add(
                egui::Label::new(egui::RichText::new(error).color(ui.visuals().error_fg_color))
                    .truncate(),
            )
            .on_hover_text(error);
        }
    }
}

#[cfg(test)]
mod app_tests {
    use std::sync::Arc;

    use eframe::egui::text::{CCursor, CCursorRange};

    use super::*;

    fn set_selection(ctx: &egui::Context, app: &RustdownApp, caret: usize, anchor: usize) {
        let id = app.tab().editor_id();
        let mut state = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
        state.cursor.set_char_range(Some(CCursorRange {
            primary: CCursor::new(caret),
            secondary: CCursor::new(anchor),
            h_pos: None,
        }));
        state.store(ctx, id);
    }

    #[test]
    fn status_caret_tracks_jumps_across_unicode_lines_and_revisions() {
        let mut cache = StatusCache::default();
        let id = RustdownApp::default().tab().id;
        for (seq, text) in [(1, "İ\r\n💻abc\n def\n"), (2, "a\nbcç\r\n\n 🎈şxyz")] {
            for caret in (0..=text.len())
                .chain((0..=text.len()).rev())
                .chain([9, 8, 10, 1, 5, 4])
            {
                assert_eq!(
                    cache.locate(text, (id, seq, caret)),
                    crate::edit_ops::line_col(text, caret)
                );
            }
        }
    }
    #[test]
    fn status_info_reports_caret_selection_chars_and_line_ending() {
        let ctx = egui::Context::default();
        let mut app = RustdownApp::default();
        app.tab_mut().doc.text = Arc::new("héllo\r\nwörld\r\n".to_owned());

        let info = app.status_info(&ctx);
        assert_eq!(info.line_col, Some((1, 1)), "before the editor was shown");
        assert_eq!(info.chars, 14);
        assert_eq!(info.line_ending, LineEnding::Crlf);
        assert_eq!(info.selected, 0);

        set_selection(&ctx, &app, 10, 7);
        let info = app.status_info(&ctx);
        assert_eq!(info.line_col, Some((2, 4)));
        assert_eq!(info.selected, 3);

        // Preview: no caret.
        app.mode = Mode::Preview;
        let info = app.status_info(&ctx);
        assert_eq!(info.line_col, None);
        assert_eq!(info.selected, 0);
    }

    #[test]
    fn status_scan_is_cached_per_edit_and_debounced_while_typing() {
        let ctx = egui::Context::default();
        let mut app = RustdownApp::default();
        app.tab_mut().doc.text = Arc::new("a\nb".to_owned());
        assert_eq!(app.status_info(&ctx).line_ending, LineEnding::Lf);

        // Typing: text changed but the stats debounce has not fired yet.
        let tab = app.tab_mut();
        tab.doc.text = Arc::new("a\r\nb\r\n".to_owned());
        tab.bump_edit_seq();
        tab.note_text_changed(true);
        let info = app.status_info(&ctx);
        assert_eq!(info.line_ending, LineEnding::Lf, "stale until the debounce");
        assert_eq!(info.chars, 3);

        app.tab_mut().refresh_stats_now();
        let info = app.status_info(&ctx);
        assert_eq!(info.line_ending, LineEnding::Crlf);
        assert_eq!(info.chars, 6);

        // Another tab is scanned straight away.
        let mut other = crate::tab::Tab::default();
        other.doc.text = Arc::new("x\ry".to_owned());
        other.doc.stats_dirty = true;
        app.tabs.push(other);
        app.activate_tab(1);
        assert_eq!(app.status_info(&ctx).line_ending, LineEnding::Cr);

        // No line breaks: what Enter inserts (a new document's style, which
        // is CRLF on Windows).
        app.tab_mut().doc.text = Arc::new("x".to_owned());
        app.tab_mut().bump_edit_seq();
        app.tab_mut().refresh_stats_now();
        let new_doc = if cfg!(windows) {
            LineEnding::Crlf
        } else {
            LineEnding::Lf
        };
        assert_eq!(app.status_info(&ctx).line_ending, new_doc);
    }

    #[test]
    fn transfers_button_left_of_edit_reopens_the_full_log() -> Result<(), &'static str> {
        let driver = crate::test_harness::Harness::new();
        let mut app = RustdownApp::default();
        app.remote.hide_transfers = true;
        let frame = |app: &mut RustdownApp, events| {
            let mut raw = crate::diagnostics::diagnostics_raw_input();
            raw.events = events;
            driver.ctx.run(raw, |ctx| app.show_status_bar(ctx))
        };
        let _ = frame(&mut app, vec![]);
        let out = frame(&mut app, vec![]);
        let name = tr!("Transfers", "Aktarımlar");
        let button = crate::test_harness::find_text(&out, name).ok_or("no transfer button")?;
        let edit = crate::test_harness::find_text(&out, Mode::Edit.short_label())
            .ok_or("no edit button")?;
        assert!(button.right() < edit.left());
        let pos = button.center();
        let _ = frame(&mut app, vec![egui::Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            let _ = frame(
                &mut app,
                vec![egui::Event::PointerButton {
                    pos,
                    pressed,
                    button: egui::PointerButton::Primary,
                    modifiers: egui::Modifiers::NONE,
                }],
            );
        }
        assert!(app.remote.panel_visible() && app.remote.show_queue);
        let out = frame(&mut app, vec![]);
        assert!(crate::test_harness::find_text(&out, name).is_none());
        Ok(())
    }
    #[test]
    fn status_bar_renders_and_hides_but_keeps_notices() {
        let ctx = egui::Context::default();
        assert!(crate::ui_style::configure_fonts(&ctx).is_ok());
        let mut app = RustdownApp::default();
        let frame = |app: &mut RustdownApp| {
            let _ = ctx.run(egui::RawInput::default(), |ctx| app.show_status_bar(ctx));
            ctx.memory(|m| m.area_rect(egui::Id::new("status")).is_some())
                || egui::containers::panel::PanelState::load(&ctx, egui::Id::new("status"))
                    .is_some()
        };
        assert!(frame(&mut app));
        app.execute(AppCommand::ToggleStatusBar, &ctx);
        assert!(!app.status_bar_visible);
        let ctx2 = egui::Context::default();
        let _ = ctx2.run(egui::RawInput::default(), |ctx| app.show_status_bar(ctx));
        assert!(
            egui::containers::panel::PanelState::load(&ctx2, egui::Id::new("status")).is_none(),
            "hidden"
        );
        app.tab_mut().error = Some("Save failed: disk full".to_owned());
        let _ = ctx2.run(egui::RawInput::default(), |ctx| app.show_status_bar(ctx));
        assert!(
            egui::containers::panel::PanelState::load(&ctx2, egui::Id::new("status")).is_some(),
            "notices stay visible"
        );
    }
}
