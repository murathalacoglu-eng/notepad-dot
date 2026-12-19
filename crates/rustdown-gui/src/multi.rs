//! One ordered set of byte ranges, one undo transaction per input event.
//! The first selection uses egui's cursor; the rest share the same galley.
use crate::{
    edit_history::{History, Snapshot},
    edit_ops::{char_to_byte, paint_inactive_selection},
    line_ending::{self, EndOfLine},
};
use eframe::egui::{
    self, Event, Key,
    text::{CCursor, CCursorRange},
};
use std::{
    ops::Range,
    sync::{Arc, Weak},
    time::Duration,
};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Default)]
pub(crate) struct Multi {
    ranges: Vec<Range<usize>>,
    cursors: Vec<CCursorRange>,
    source: Weak<String>,
    additions: Vec<usize>,
    pub(crate) notice: Option<&'static str>,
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

#[test]
fn formatting_ranges_require_the_original_buffer() {
    let mut multi = Multi::default();
    let text = Arc::new("a b".to_owned());
    let ranges = vec![(0..1, true), (2..3, false)];
    multi.set_directed(
        &egui::Context::default(),
        egui::Id::NULL,
        &text,
        ranges.clone(),
    );
    assert_eq!(multi.directed_selections(&text), ranges);
    assert!(
        multi
            .directed_selections(&Arc::new("a b".to_owned()))
            .is_empty()
    );
}

enum Input {
    Insert(String),
    Paste(String),
    Tab(bool),
    Newline,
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
        self.additions.clear();
        self.ranges.clear();
        self.cursors.clear();
        self.source = Weak::new();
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

    pub(crate) fn directed_selections(&self, text: &Arc<String>) -> Vec<(Range<usize>, bool)> {
        if !self.source.ptr_eq(&Arc::downgrade(text)) {
            return Vec::new();
        }
        self.ranges
            .iter()
            .cloned()
            .zip(
                self.cursors
                    .iter()
                    .map(|c| c.primary.index < c.secondary.index),
            )
            .collect()
    }

    pub(crate) fn set_directed(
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

    pub(crate) fn count(&self) -> usize {
        self.ranges.len().max(1)
    }
    pub(crate) fn extra(
        &mut self,
        ctx: &egui::Context,
        id: egui::Id,
        text: &Arc<String>,
        c: CCursorRange,
        tool: crate::editing::Tool,
    ) {
        use crate::editing::Tool;
        let mut ranges = if self.active() && self.source.ptr_eq(&Arc::downgrade(text)) {
            self.ranges.clone()
        } else {
            vec![bytes(text, c)]
        };
        let count = ranges.len();
        let mut additions = std::mem::take(&mut self.additions);
        match tool {
            Tool::MoreUp | Tool::MoreDown => {
                let up = tool == Tool::MoreUp;
                let at = if up {
                    ranges[0].start
                } else {
                    ranges.last().map_or(0, |r| r.end)
                };
                let pos = advance(
                    text,
                    at,
                    if up { Key::ArrowUp } else { Key::ArrowDown },
                    false,
                );
                if at != pos && text[at.min(pos)..at.max(pos)].contains('\n') {
                    ranges.push(pos..pos);
                }
            }
            Tool::Less if ranges.len() > 1 => {
                let last = additions.pop().unwrap_or(ranges.len() - 1);
                ranges.remove(last.min(ranges.len() - 1));
            }
            Tool::Next => {
                let candidates = selections(text, ranges[0].clone(), false);
                let last = ranges.last().map_or(0, |r| r.end);
                if ranges[0].is_empty() {
                    ranges = candidates
                        .into_iter()
                        .find(|r| r.start <= last && last <= r.end)
                        .into_iter()
                        .collect();
                } else if let Some(new) = candidates
                    .iter()
                    .filter(|r| r.start >= last)
                    .chain(&candidates)
                    .find(|r| ranges.binary_search_by_key(&r.start, |v| v.start).is_err())
                {
                    ranges.push(new.clone());
                }
            }
            _ => return,
        }
        if ranges.len() > count {
            let start = ranges[count].start;
            additions.push(ranges[..count].partition_point(|r| r.start < start));
        }
        let expected = ranges.len();
        self.set(ctx, id, text, ranges);
        if self.ranges.len() == expected {
            self.additions = additions;
        }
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

    // Transform each touched row once. Remap both ends, including reversed
    // selections and a selection ending at column zero on the following row.
    fn indent_rows(
        &self,
        text: &str,
        indent: crate::editing::Indent,
        back: bool,
    ) -> (String, Vec<(Range<usize>, bool)>) {
        let mut out = String::with_capacity(text.len());
        let mut offsets = Vec::with_capacity(self.ranges.len() * 2);
        let mut index = 0;
        let mut origin = 0;
        for row in text.split_inclusive('\n') {
            let end = origin + row.len();
            while index < self.ranges.len() && self.ranges[index].end < origin {
                index += 1;
            }
            let first = index
                + usize::from(
                    self.ranges
                        .get(index)
                        .is_some_and(|r| !r.is_empty() && r.end == origin),
                );
            let touched = self.ranges.get(first).is_some_and(|r| r.start < end);
            let prefix = crate::editing::leading(row);
            let remove = if touched && back {
                indent.less(prefix)
            } else {
                0
            };
            let pad = if touched && !back {
                indent.step(prefix)
            } else {
                String::new()
            };
            let at = prefix.len() - remove;
            while let Some(r) = self.ranges.get(offsets.len() / 2) {
                let old = if offsets.len() % 2 == 0 {
                    r.start
                } else {
                    r.end
                };
                if old >= end {
                    break;
                }
                let col = old - origin;
                offsets.push(
                    out.len()
                        + if col < at {
                            col
                        } else {
                            col - remove.min(col - at) + pad.len()
                        },
                );
            }
            out.push_str(&row[..at]);
            out.push_str(&pad);
            out.push_str(&row[prefix.len()..]);
            origin = end;
        }
        offsets.resize(self.ranges.len() * 2, out.len());
        let next = offsets
            .chunks_exact(2)
            .zip(&self.cursors)
            .map(|(p, c)| (p[0]..p[1], c.primary.index < c.secondary.index))
            .collect();
        (out, next)
    }

    #[allow(clippy::too_many_arguments)]
    fn replace(
        &mut self,
        ctx: &egui::Context,
        id: egui::Id,
        text: &mut Arc<String>,
        input: &Input,
        eol: EndOfLine,
        history: &mut History,
        indent: crate::editing::Indent,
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
        if let Input::Tab(back) = input
            && (*back || self.ranges.iter().any(|r| !r.is_empty()))
        {
            let (out, next) = self.indent_rows(text, indent, *back);
            if out != **text
                && let Some(&first) = self.cursors.first()
            {
                let before = Snapshot::multiple(text, first, self);
                *text = Arc::new(out);
                self.set_directed(ctx, id, text, next);
                let primary = egui::TextEdit::load_state(ctx, id)
                    .and_then(|s| s.cursor.char_range())
                    .unwrap_or_default();
                history.record(before, Snapshot::multiple(text, primary, self), None);
            }
            return;
        }
        let inserted = match input {
            Input::Insert(s) | Input::Paste(s) => line_ending::normalize(s, eol),
            _ => "".into(),
        };
        let parts: Vec<_> = if matches!(input, Input::Paste(_)) {
            inserted
                .split(eol.as_str())
                .take(self.ranges.len() + 1)
                .collect()
        } else {
            Vec::new()
        };
        let split = parts.len() == self.ranges.len();
        if !split && inserted.len().saturating_mul(self.ranges.len()) > 32 * 1024 * 1024 {
            self.notice = Some(tr!("Paste too large", "Yapıştırılacak metin çok büyük"));
            return;
        }
        let mut out = String::with_capacity(text.len());
        let mut last = 0;
        let mut next = Vec::with_capacity(self.ranges.len());
        for (i, r) in self.ranges.iter().enumerate() {
            let mut range = r.clone();
            let part = if matches!(input, Input::Tab(_) | Input::Newline) {
                let prefix = text[..r.start].rsplit('\n').next().unwrap_or_default();
                if matches!(input, Input::Newline) {
                    format!("{}{}", eol.as_str(), crate::editing::leading(prefix))
                } else {
                    indent.step(prefix)
                }
            } else if split {
                parts[i].to_owned()
            } else {
                inserted.to_string()
            };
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
            out.push_str(&part);
            next.push(out.len()..out.len());
            last = last.max(range.end);
        }
        out.push_str(&text[last..]);
        let Some(&first) = self.cursors.first() else {
            return;
        };
        let before = Snapshot::multiple(text, first, self);
        *text = Arc::new(out);
        self.set(ctx, id, text, next);
        let primary = egui::TextEdit::load_state(ctx, id)
            .and_then(|s| s.cursor.char_range())
            .unwrap_or_default();
        history.record(before, Snapshot::multiple(text, primary, self), None);
    }

    pub(crate) fn input(
        &mut self,
        ctx: &egui::Context,
        id: egui::Id,
        text: &mut Arc<String>,
        eol: EndOfLine,
        history: &mut History,
        indent: crate::editing::Indent,
    ) -> bool {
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
                    Event::Text(s) if !s.is_empty() => Input::Insert(s.clone()),
                    Event::Paste(s) if !s.is_empty() => Input::Paste(s.clone()),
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
                        Key::Enter => Input::Newline,
                        Key::Tab => Input::Tab(modifiers.shift),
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
                self.replace(ctx, id, text, &event, eol, history, indent);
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
        if ui.input(|i| i.modifiers.alt && i.modifiers.shift && i.pointer.primary_down())
            && edit.response.dragged()
            && let Some((a, b)) =
                ui.input(|i| i.pointer.press_origin().zip(i.pointer.interact_pos()))
        {
            let point = |p: egui::Pos2| edit.galley.cursor_from_pos(p - edit.galley_pos).index;
            let (y1, x1) = crate::edit_ops::line_col(text, point(a));
            let (y2, x2) = crate::edit_ops::line_col(text, point(b));
            let mut offset = 0;
            let mut spans = Vec::new();
            for (i, line) in text.split_inclusive('\n').enumerate().take(y1.max(y2)) {
                if i + 1 >= y1.min(y2) {
                    let row = line.trim_end_matches(['\r', '\n']);
                    spans.push(
                        offset + char_to_byte(row, x1.min(x2) - 1)
                            ..offset + char_to_byte(row, x1.max(x2) - 1),
                    );
                    if spans.len() > MAX_CURSORS {
                        break;
                    }
                }
                offset += line.len();
            }
            self.set(ctx, edit.response.id, text, spans);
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
