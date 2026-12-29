//! Folder navigation shared by the local tree and remote file panes.
use eframe::egui::{self, Id, Key, Ui};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    Previous,
    Next,
    Into,
    Parent,
    Loaded,
}

// A listing can arrive many frames later. Only the row that requested it
// can move focus to a child, and only while the user is still on that row.
pub(crate) fn wait(ui: &Ui, scope: Id, row: Id) {
    ui.data_mut(|d| d.insert_temp(scope, row));
}

pub(crate) fn take(ui: &Ui, scope: Id, row: impl FnOnce() -> Option<Id>) -> Option<Step> {
    let pending = ui.data(|d| d.get_temp::<Id>(scope));
    let arrow = ui.input(|i| {
        if i.modifiers.is_none() {
            [
                (Key::ArrowRight, Step::Into),
                (Key::ArrowLeft, Step::Parent),
                (Key::ArrowUp, Step::Previous),
                (Key::ArrowDown, Step::Next),
            ]
            .into_iter()
            .find(|(key, _)| i.key_pressed(*key))
        } else {
            None
        }
    });
    if pending.is_some() {
        ui.data_mut(|d| d.remove::<Id>(scope));
    } else if arrow.is_none() {
        return None;
    }
    if !ui.is_enabled()
        || ui.input(|i| !i.focused || i.pointer.any_pressed())
        || egui::Popup::is_any_open(ui.ctx())
    {
        return None;
    }
    let id = row()?;
    if !ui.memory(|m| m.has_focus(id) && m.top_modal_layer().is_none()) {
        return None;
    }
    if let Some((key, step)) = arrow {
        ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key));
        // egui has already scheduled a directional jump to another widget.
        ui.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
        return Some(step);
    }
    (pending == Some(id)
        && !ui.input(|i| {
            i.events.iter().any(|e| {
                matches!(
                    e,
                    egui::Event::Text(_) | egui::Event::Key { pressed: true, .. }
                )
            })
        }))
    .then_some(Step::Loaded)
}
