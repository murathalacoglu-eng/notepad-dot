//! Per-tab text transactions. Navigation changes the selection, never the
//! history position. Adjacent transactions share the same Arc<String>.
use crate::multi::Multi;
use eframe::egui::{self, Event, Key, text::CCursorRange};
use std::{collections::VecDeque, sync::Arc};

#[derive(Clone)]
pub(crate) struct Snapshot {
    text: Arc<String>,
    cursor: CCursorRange,
    multi: Option<Box<Multi>>,
}

impl Snapshot {
    pub(crate) fn new(text: &Arc<String>, cursor: CCursorRange) -> Self {
        Self {
            text: text.clone(),
            cursor,
            multi: None,
        }
    }

    pub(crate) fn multiple(text: &Arc<String>, cursor: CCursorRange, multi: &Multi) -> Self {
        Self {
            text: text.clone(),
            cursor,
            multi: multi.active().then(|| Box::new(multi.clone())),
        }
    }
}

#[derive(Default)]
pub(crate) struct History {
    entries: VecDeque<[Snapshot; 2]>,
    position: usize,
    typing: Option<(f64, f64)>,
    deferred: Vec<Event>,
}

impl History {
    pub(crate) fn available(&self) -> (bool, bool) {
        (self.position > 0, self.position < self.entries.len())
    }

    pub(crate) fn record(&mut self, before: Snapshot, after: Snapshot, typed_at: Option<f64>) {
        if before.text == after.text {
            return;
        }
        self.entries.truncate(self.position);
        // Group consecutive keystrokes. A paste, command, moved caret or
        // pause starts another transaction even when no idle frame ran.
        if let Some(now) = typed_at
            && let Some((start, last)) = self.typing
            && now - last <= 0.6
            && now - start <= 3.0
            && let Some(previous) = self.entries.back_mut()
            && previous[1].cursor == before.cursor
            && Arc::ptr_eq(&previous[1].text, &before.text)
        {
            previous[1] = after;
            self.typing = Some((start, now));
            return;
        }
        self.typing = typed_at.map(|t| (t, t));
        self.entries.push_back([before, after]);
        let limit = (64 * 1024 * 1024 / self.entries.back().map_or(1, |e| e[1].text.len().max(1)))
            .clamp(2, 100);
        while self.entries.len() > limit {
            self.entries.pop_front();
        }
        self.position = self.entries.len();
    }

    fn step(&mut self, redo: bool) -> Option<Snapshot> {
        self.typing = None;
        let index = if redo {
            self.position
        } else {
            self.position.checked_sub(1)?
        };
        let target = &self.entries.get(index)?[usize::from(redo)];
        self.position = index + usize::from(redo);
        Some(target.clone())
    }
}

fn direction(event: &Event) -> Option<bool> {
    match event {
        Event::Key {
            key: key @ (Key::Z | Key::Y),
            pressed: true,
            modifiers,
            ..
        } if modifiers.command && !modifiers.alt => Some(*key == Key::Y || modifiers.shift),
        _ => None,
    }
}

impl History {
    pub(crate) fn record_input(
        &mut self,
        ctx: &egui::Context,
        old: &Arc<String>,
        before: Option<CCursorRange>,
        text: &Arc<String>,
        after: Option<CCursorRange>,
    ) {
        let first = before
            .unwrap_or_else(|| CCursorRange::one(egui::text::CCursor::new(old.chars().count())));
        let typed_at = ctx.input(|i| {
            i.events
                .iter()
                .any(|e| matches!(e, Event::Text(_)))
                .then_some(i.time)
        });
        self.record(
            Snapshot::new(old, first),
            Snapshot::new(text, after.unwrap_or_default()),
            typed_at,
        );
    }

    pub(crate) fn apply_keys(
        &mut self,
        ctx: &egui::Context,
        id: egui::Id,
        text: &mut Arc<String>,
        multi: &mut Multi,
    ) -> bool {
        if !ctx.memory(|m| m.has_focus(id)) {
            return false;
        }
        if !self.deferred.is_empty() {
            ctx.input_mut(|i| {
                self.deferred.append(&mut i.events);
                i.events = std::mem::take(&mut self.deferred);
            });
        }
        if !ctx.input(|i| i.events.iter().any(|e| direction(e).is_some())) {
            return false;
        }
        let mut steps = Vec::new();
        let mut deferred = Vec::new();
        ctx.input_mut(|input| {
            let mut edit = false;
            for event in std::mem::take(&mut input.events) {
                if let Some(redo) = direction(&event) {
                    if edit {
                        deferred.push(event);
                    } else {
                        steps.push(redo);
                    }
                } else if matches!(
                    event,
                    Event::Text(_)
                        | Event::Cut
                        | Event::Paste(_)
                        | Event::Ime(_)
                        | Event::Key {
                            pressed: true,
                            key: Key::Backspace | Key::Delete | Key::Enter | Key::Tab,
                            ..
                        }
                ) {
                    edit = true;
                    if deferred.is_empty() {
                        input.events.push(event);
                    } else {
                        deferred.push(event);
                    }
                } else {
                    input.events.push(event);
                }
            }
        });
        // Text and Ctrl+Z may arrive together. Render the text first so that
        // undo can capture it and a later redo restores the last keystroke.
        if !deferred.is_empty() {
            self.deferred = deferred;
            ctx.request_repaint();
        }
        let mut changed = false;
        for redo in steps {
            if let Some(target) = self.step(redo) {
                *text = target.text;
                *multi = target.multi.map_or_else(Multi::default, |m| *m);
                let mut state = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
                state.cursor.set_char_range(Some(target.cursor));
                state.store(ctx, id);
                changed = true;
            }
        }
        changed
    }
}
