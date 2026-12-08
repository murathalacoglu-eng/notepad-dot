//! One ordered set of byte ranges, one undo transaction per input event.
//! The first selection uses egui's cursor; the rest share the same galley.
use crate::{
    edit_ops::{char_to_byte, paint_inactive_selection},
    line_ending::{self, EndOfLine},
};
use eframe::egui::{
    self, Event, Key,
    text::{CCursor, CCursorRange},
};
use std::{
    collections::VecDeque,
    ops::Range,
    sync::{Arc, Weak},
    time::Duration,
};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Default)]
pub(crate) struct Multi {
    history: History,
    ranges: Vec<Range<usize>>,
    cursors: Vec<CCursorRange>,
    source: Weak<String>,
    pub(crate) notice: Option<&'static str>,
}

// TextEdit owns text history. Keep only the companion selections here, keyed
// by the text transition and the primary selection restored by TextEdit.
#[derive(Default)]
struct History {
    entries: VecDeque<[Snapshot; 2]>,
    position: usize,
    pending: Option<(bool, egui::Id)>,
}

struct Snapshot {
    revision: egui::Id,
    primary: (usize, usize),
    selections: Vec<(Range<usize>, bool)>,
}

impl History {
    fn record(&mut self, before: Snapshot, after: Snapshot) {
        self.entries.truncate(self.position);
        self.entries.push_back([before, after]);
        // Match egui's default undo limit. No document copies are retained.
        if self.entries.len() > 100 {
            self.entries.pop_front();
        }
        self.position = self.entries.len();
    }

    fn restored(&mut self, id: egui::Id, text: &str, cursor: CCursorRange) -> Option<&Snapshot> {
        let (redo, from) = self.pending.take()?;
        let index = if redo {
            self.position
        } else {
            self.position.checked_sub(1)?
        };
        let pair = self.entries.get(index)?;
        let target = &pair[usize::from(redo)];
        if pair[usize::from(!redo)].revision != from
            || target.revision != egui::Id::new((id, text))
            || target.primary != (cursor.primary.index, cursor.secondary.index)
        {
            return None;
        }
        self.position = index + usize::from(redo);
        Some(target)
    }
}

fn bytes(text: &str, range: CCursorRange) -> Range<usize> {
    let [a, b] = range.sorted_cursors();
    char_to_byte(text, a.index)..char_to_byte(text, b.index)
}

fn selections(text: &str, selection: Range<usize>, lines: bool) -> Vec<Range<usize>> {
    if lines {
        let mut start = text[..selection.start].rfind('\n').map_or(0, |n| n + 1);
        let mut result = Vec::new();
        loop {
            let end = text[start..].find('\n').map_or(text.len(), |n| n + start);
            let at = if text[..end].ends_with('\r') {
                end - 1
            } else {
                end
            };
            result.push(at..at);
            if end + 1 >= selection.end || result.len() > MAX_CURSORS {
                break;
            }
            start = end + 1;
        }
        return result;
    }
    let mut a = selection.start;
    let mut b = selection.end;
    if a == b {
        let word = |c: char| c.is_alphanumeric() || c == '_';
        for c in text[..a].chars().rev().take_while(|c| word(*c)) {
            a -= c.len_utf8();
        }
        for c in text[b..].chars().take_while(|c| word(*c)) {
            b += c.len_utf8();
        }
    }
    let needle = &text[a..b];
    if needle.is_empty() {
        return Vec::new();
    }
    text.match_indices(needle)
        .take(MAX_CURSORS + 1)
        .map(|(n, _)| n..n + needle.len())
        .collect()
}

const MAX_CURSORS: usize = 10_000;

enum Input {
    Insert(String),
    Back,
    Delete,
    Copy,
    Cut,
    Move(Key, egui::Modifiers),
    Exit,
}

// Keep a fixed anchor per selection, including when the moving end crosses it.
fn advance(text: &str, at: usize, key: Key, ctrl: bool) -> usize {
    let left = &text[..at];
    let right = &text[at..];
    let start = || left.rfind('\n').map_or(0, |i| i + 1);
    let end = || {
        right.find('\n').map_or(text.len(), |i| {
            at + i - usize::from(right[..i].ends_with('\r'))
        })
    };
    match key {
        Key::Home if ctrl => 0,
        Key::End if ctrl => text.len(),
        Key::Home => start(),
        Key::End => end(),
        Key::ArrowUp | Key::ArrowDown => {
            let line = start();
            let target = if key == Key::ArrowUp {
                if line == 0 {
                    return 0;
                }
                text[..line - 1].rfind('\n').map_or(0, |i| i + 1)
            } else {
                let Some(n) = right.find('\n') else {
                    return text.len();
                };
                at + n + 1
            };
            let row = text[target..]
                .split('\n')
                .next()
                .unwrap_or_default()
                .trim_end_matches('\r');
            let col = text[line..at].graphemes(true).count();
            target
                + row
                    .grapheme_indices(true)
                    .nth(col)
                    .map_or(row.len(), |(i, _)| i)
        }
        Key::ArrowLeft if ctrl => left
            .split_word_bound_indices()
            .rev()
            .find(|(_, part)| !part.trim().is_empty())
            .map_or(0, |(i, _)| i),
        Key::ArrowRight if ctrl => {
            at + right
                .split_word_bound_indices()
                .find(|(_, part)| !part.trim().is_empty())
                .map_or(right.len(), |(i, part)| i + part.len())
        }
        Key::ArrowLeft => at - left.graphemes(true).next_back().map_or(0, str::len),
        _ => at + right.graphemes(true).next().map_or(0, str::len),
    }
}

impl Multi {
    pub(crate) const fn active(&self) -> bool {
        !self.ranges.is_empty()
    }

    fn clear_selection(&mut self) {
        self.ranges.clear();
        self.cursors.clear();
        self.source = Weak::new();
    }

    fn snapshot(&self, id: egui::Id, text: &str, first: CCursorRange) -> Snapshot {
        Snapshot {
            revision: egui::Id::new((id, text)),
            primary: (first.primary.index, first.secondary.index),
            selections: self
                .ranges
                .iter()
                .zip(&self.cursors)
                .map(|(r, c)| (r.clone(), c.primary.index < c.secondary.index))
                .collect(),
        }
    }

    fn set(
        &mut self,
        ctx: &egui::Context,
        id: egui::Id,
        text: &Arc<String>,
        ranges: Vec<Range<usize>>,
    ) {
        self.set_directed(
            ctx,
            id,
            text,
            ranges.into_iter().map(|r| (r, false)).collect(),
        );
    }

    fn set_directed(
        &mut self,
        ctx: &egui::Context,
        id: egui::Id,
        text: &Arc<String>,
        mut ranges: Vec<(Range<usize>, bool)>,
    ) {
        self.clear_selection();
        if ranges.len() > MAX_CURSORS {
            self.notice = Some(tr!(
                "Too many cursors (max 10,000)",
                "En fazla 10.000 imleç eklenebilir"
            ));
            return;
        }
        ranges.sort_unstable_by_key(|(r, _)| (r.start, r.end));
        // Union overlapping selections before applying a simultaneous edit.
        ranges.dedup_by(|(next, _), (prev, _)| {
            let has_caret = Range::is_empty(prev) || Range::is_empty(next);
            if next.start < prev.end || (next.start == prev.end && has_caret) {
                prev.end = prev.end.max(next.end);
                true
            } else {
                false
            }
        });
        let mut last = 0;
        let mut pos = 0;
        let mut cursors = Vec::with_capacity(ranges.len());
        for (r, reversed) in &ranges {
            pos += text[last..r.start].chars().count();
            let start = CCursor::new(pos);
            pos += text[r.clone()].chars().count();
            let end = CCursor::new(pos);
            cursors.push(CCursorRange {
                primary: if *reversed { start } else { end },
                secondary: if *reversed { end } else { start },
                h_pos: None,
            });
            last = r.end;
        }
        let Some(&first) = cursors.first() else {
            return;
        };
        let mut state = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
        state.cursor.set_char_range(Some(first));
        state.store(ctx, id);
        if ranges.len() > 1 {
            self.ranges = ranges.into_iter().map(|(r, _)| r).collect();
            self.cursors = cursors;
            self.source = Arc::downgrade(text);
        }
        ctx.request_repaint();
    }

    pub(crate) fn select(
        &mut self,
        ctx: &egui::Context,
        id: egui::Id,
        text: &Arc<String>,
        lines: bool,
    ) {
        let range = egui::TextEdit::load_state(ctx, id)
            .and_then(|s| s.cursor.char_range())
            .unwrap_or_default();
        let reverse = range.primary.index < range.secondary.index;
        let found = selections(text, bytes(text, range), lines);
        self.set_directed(
            ctx,
            id,
            text,
            found.into_iter().map(|r| (r, reverse)).collect(),
        );
        ctx.memory_mut(|m| m.request_focus(id));
    }

    fn move_all(
        &mut self,
        ctx: &egui::Context,
        id: egui::Id,
        text: &Arc<String>,
        key: Key,
        mods: egui::Modifiers,
    ) {
        let ranges = self
            .ranges
            .iter()
            .zip(&self.cursors)
            .map(|(r, cursor)| {
                let (anchor, head) = if cursor.primary.index < cursor.secondary.index {
                    (r.end, r.start)
                } else {
                    (r.start, r.end)
                };
                let next = match key {
                    Key::ArrowLeft if !mods.shift && !mods.command && !r.is_empty() => r.start,
                    Key::ArrowRight if !mods.shift && !mods.command && !r.is_empty() => r.end,
                    _ => advance(text, head, key, mods.command),
                };
                let fixed = if mods.shift { anchor } else { next };
                (fixed.min(next)..fixed.max(next), next < fixed)
            })
            .collect();
        self.set_directed(ctx, id, text, ranges);
    }

    fn replace(
        &mut self,
        ctx: &egui::Context,
        id: egui::Id,
        text: &mut Arc<String>,
        input: &Input,
        eol: EndOfLine,
    ) {
        if matches!(input, Input::Copy | Input::Cut) {
            let parts: Vec<_> = self
                .ranges
                .iter()
                .filter(|r| !r.is_empty())
                .map(|r| &text[r.clone()])
                .collect();
            if !parts.is_empty() {
                ctx.copy_text(parts.join(eol.as_str()));
            }
            if matches!(input, Input::Copy) {
                return;
            }
        }
        let inserted = match input {
            Input::Insert(s) => line_ending::normalize(s, eol),
            _ => "".into(),
        };
        if inserted.len().saturating_mul(self.ranges.len()) > 32 * 1024 * 1024 {
            self.notice = Some(tr!("Paste too large", "Yapıştırılacak metin çok büyük"));
            return;
        }
        let mut out = String::with_capacity(text.len());
        let mut last = 0;
        let mut next = Vec::with_capacity(self.ranges.len());
        for r in &self.ranges {
            let mut range = r.clone();
            if range.is_empty() {
                if matches!(input, Input::Back) {
                    let before = &text[..range.start];
                    range.start -= if before.ends_with("\r\n") {
                        2
                    } else {
                        before.chars().next_back().map_or(0, char::len_utf8)
                    };
                } else if matches!(input, Input::Delete) {
                    let after = &text[range.end..];
                    range.end += if after.starts_with("\r\n") {
                        2
                    } else {
                        after.chars().next().map_or(0, char::len_utf8)
                    };
                }
            }
            if range.start > last {
                out.push_str(&text[last..range.start]);
            }
            out.push_str(&inserted);
            next.push(out.len()..out.len());
            last = last.max(range.end);
        }
        out.push_str(&text[last..]);
        let Some(&first) = self.cursors.first() else {
            return;
        };
        let state = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
        let mut undo = state.undoer();
        let before = self.snapshot(id, text, first);
        undo.add_undo(&(first, text.as_str().to_owned()));
        *text = Arc::new(out);
        self.set(ctx, id, text, next);
        let mut state = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
        let primary = state.cursor.char_range().unwrap_or_default();
        let after = self.snapshot(id, text, primary);
        if before.revision != after.revision || before.primary != after.primary {
            self.history.record(before, after);
        }
        let current = (primary, text.as_str().to_owned());
        // A new edit after undo must also invalidate TextEdit's redo branch.
        undo.feed_state(ctx.input(|i| i.time), &current);
        undo.add_undo(&current);
        state.set_undoer(undo);
        state.store(ctx, id);
    }

    pub(crate) fn input(
        &mut self,
        ctx: &egui::Context,
        id: egui::Id,
        text: &mut Arc<String>,
        eol: EndOfLine,
    ) -> bool {
        self.history.pending = None;
        if !self.history.entries.is_empty() && ctx.memory(|m| m.has_focus(id)) {
            let direction = ctx.input(|i| {
                i.events.iter().find_map(|event| match event {
                    Event::Key {
                        key: key @ (Key::Z | Key::Y),
                        pressed: true,
                        modifiers,
                        ..
                    } if modifiers.command && !modifiers.alt => {
                        Some(*key == Key::Y || modifiers.shift)
                    }
                    _ => None,
                })
            });
            if let Some(redo) = direction {
                self.history.pending = Some((redo, egui::Id::new((id, text.as_str()))));
                // Let TextEdit apply its own undo/redo, then restore in paint.
                return false;
            }
        }
        if !self.active() {
            return false;
        }
        if !self.source.ptr_eq(&Arc::downgrade(text)) {
            self.clear_selection();
            return false;
        }
        // egui can clear keyboard focus before the editor sees Escape.
        if ctx.memory(|m| m.focused().is_none_or(|focused| focused == id))
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape))
        {
            self.clear_selection();
            ctx.memory_mut(|m| m.request_focus(id));
            return false;
        }
        if !ctx.memory(|m| m.has_focus(id)) {
            return false;
        }
        let mut events = Vec::new();
        ctx.input_mut(|i| {
            i.events.retain(|event| {
                let action = match event {
                    Event::Text(s) | Event::Paste(s) if !s.is_empty() => Input::Insert(s.clone()),
                    Event::Copy => Input::Copy,
                    Event::Cut => Input::Cut,
                    Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } => match key {
                        Key::Backspace => Input::Back,
                        Key::Delete => Input::Delete,
                        Key::Enter => Input::Insert(eol.as_str().to_owned()),
                        Key::Tab => Input::Insert("\t".to_owned()),
                        Key::Escape => Input::Exit,
                        Key::ArrowUp
                        | Key::ArrowDown
                        | Key::ArrowLeft
                        | Key::ArrowRight
                        | Key::Home
                        | Key::End => Input::Move(*key, *modifiers),
                        Key::PageUp | Key::PageDown => {
                            events.push(Input::Exit);
                            return true;
                        }
                        Key::A if modifiers.command => {
                            events.push(Input::Exit);
                            return true;
                        }
                        _ => return true,
                    },
                    _ => return true,
                };
                events.push(action);
                false
            });
        });
        let initial = Arc::downgrade(text);
        for event in events {
            if matches!(event, Input::Exit) {
                self.clear_selection();
                break;
            }
            if let Input::Move(key, mods) = event {
                self.move_all(ctx, id, text, key, mods);
            } else {
                self.replace(ctx, id, text, &event, eol);
            }
        }
        !initial.ptr_eq(&Arc::downgrade(text))
    }

    pub(crate) fn paint(
        &mut self,
        ui: &egui::Ui,
        edit: &egui::text_edit::TextEditOutput,
        text: &Arc<String>,
        before: Option<CCursorRange>,
    ) {
        let ctx = ui.ctx();
        if self.history.pending.is_some() && edit.response.changed() {
            self.clear_selection();
            if let Some(primary) = edit.state.cursor.char_range()
                && let Some(snapshot) = self.history.restored(edit.response.id, text, primary)
                && !snapshot.selections.is_empty()
            {
                let selections = snapshot.selections.clone();
                if selections
                    .iter()
                    .all(|(r, _)| text.get(r.clone()).is_some())
                {
                    self.set_directed(ctx, edit.response.id, text, selections);
                }
            }
        }
        if edit.response.is_pointer_button_down_on()
            && ui.input(|i| i.pointer.button_pressed(egui::PointerButton::Primary))
        {
            if ui.input(|i| i.modifiers.alt)
                && let Some(pos) = edit.response.interact_pointer_pos()
            {
                let char_index = edit.galley.cursor_from_pos(pos - edit.galley_pos).index;
                let mut at = char_to_byte(text, char_index);
                if line_ending::inside_crlf(text, at) {
                    at -= 1;
                }
                let mut ranges = std::mem::take(&mut self.ranges);
                if ranges.is_empty()
                    && let Some(old) = before
                {
                    ranges.push(bytes(text, old));
                }
                if let Some(i) = ranges.iter().position(|r| r.start <= at && at <= r.end) {
                    if ranges.len() > 1 {
                        ranges.remove(i);
                    }
                } else {
                    ranges.push(at..at);
                }
                self.set(ctx, edit.response.id, text, ranges);
            } else {
                self.clear_selection();
            }
        }
        if !self.active() {
            return;
        }
        let blink = ui.input(|i| i.time.rem_euclid(1.0) < 0.6);
        let focused = edit.response.has_focus();
        if focused {
            ctx.request_repaint_after(Duration::from_millis(150));
        }
        for cursor in self.cursors.iter().skip(1) {
            paint_inactive_selection(ui, &edit.galley, edit.galley_pos, *cursor);
            if focused && blink {
                let rect = edit
                    .galley
                    .pos_from_cursor(cursor.primary)
                    .translate(edit.galley_pos.to_vec2());
                ui.painter().line_segment(
                    [rect.left_top(), rect.left_bottom()],
                    egui::Stroke::new(1.6, ui.visuals().strong_text_color()),
                );
            }
        }
    }
}
