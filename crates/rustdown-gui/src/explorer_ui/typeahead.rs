//! Windows-style navigation over the already listed rows, including virtualized rows.
use eframe::egui::{self, Event, Id, Ui};

#[derive(Clone, Default)]
struct Prefix {
    text: String,
    time: f64,
    index: usize,
}

pub(crate) enum Start {
    Top,
    Row(usize),
}

fn starts_with(name: &str, prefix: &str) -> bool {
    if name.is_ascii() {
        return name
            .as_bytes()
            .get(..prefix.len())
            .is_some_and(|part| part.eq_ignore_ascii_case(prefix.as_bytes()));
    }
    let mut chars = super::folded_chars(name);
    prefix.chars().all(|c| chars.next() == Some(c))
}

pub(crate) fn pick<'a>(
    ui: &Ui,
    scope: Id,
    count: usize,
    start: impl FnOnce(Id) -> Option<Start>,
    name: impl Fn(usize) -> Option<&'a str>,
) -> Option<usize> {
    let key = scope.with("folder_typeahead");
    if !ui.is_enabled() || count == 0 {
        return None;
    }
    let (reset, typed, time) = ui.input(|i| {
        let m = i.modifiers;
        (
            !i.focused || i.pointer.any_pressed() || m.ctrl || m.command || m.alt || m.mac_cmd,
            i.events.iter().any(|e| matches!(e, Event::Text(_))),
            i.time,
        )
    });
    if reset {
        ui.data_mut(|d| d.remove::<Prefix>(key));
        return None;
    }
    if !typed || egui::Popup::is_any_open(ui.ctx()) {
        return None;
    }
    let focus = ui.memory(|m| m.focused().filter(|_| m.top_modal_layer().is_none()))?;
    let current = match start(focus)? {
        Start::Top => None,
        Start::Row(i) => Some(i),
    };
    let mut input = String::new();
    ui.input_mut(|i| {
        i.events.retain(|event| {
            if let Event::Text(s) = event
                && s.chars().all(|c| !c.is_control() && !c.is_whitespace())
            {
                input.push_str(s);
                return false;
            }
            true
        });
    });
    if input.is_empty() {
        return None;
    }
    let mut previous = ui
        .data_mut(|d| d.remove_temp::<Prefix>(key))
        .filter(|p| time - p.time < 1.0 && current == Some(p.index));
    let mut index = current;
    let mut matched = None;
    for c in super::folded_chars(&input) {
        let mut text = previous.take().map_or_else(String::new, |p| p.text);
        // Repeating a single letter cycles. An extended prefix can still
        // match the current row (e.g. "app" after "ap").
        let extend = !text.is_empty() && !text.chars().eq([c]);
        if !extend {
            text.clear();
        }
        text.push(c);
        let first = index.map_or(0, |i| i + usize::from(!extend));
        let Some(hit) = (first..count)
            .chain(0..first)
            .find(|&i| name(i).is_some_and(|n| starts_with(n, &text)))
        else {
            continue;
        };
        matched = Some(hit);
        index = matched;
        previous = Some(Prefix {
            text,
            time,
            index: hit,
        });
    }
    if let Some(prefix) = previous {
        ui.data_mut(|d| d.insert_temp(key, prefix));
    }
    matched
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typeahead_uses_display_order_and_ignores_placeholders() {
        let rows = [
            None,
            Some("9"),
            Some("Arşiv"),
            Some("app"),
            Some("apple"),
            Some("9a"),
        ];
        let ctx = egui::Context::default();
        let mut current = None;
        let mut send = |time, events, expected| {
            let input = egui::RawInput {
                time: Some(time),
                events,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let row = ui.button("row");
                    row.request_focus();
                    let hit = pick(
                        ui,
                        Id::new("test-pane"),
                        rows.len(),
                        |_| Some(current.map_or(Start::Top, Start::Row)),
                        |i| rows[i],
                    );
                    assert_eq!(hit, expected);
                    current = hit.or(current);
                });
            });
        };
        send(0.0, vec![Event::Text("9".into())], Some(1));
        send(0.1, vec![Event::Text("9".into())], Some(5));
        send(0.2, vec![Event::Text("9".into())], Some(1));
        send(1.3, vec![Event::Text("app".into())], Some(3));
        send(1.4, vec![Event::Text("l".into())], Some(4));
        send(1.5, vec![Event::Text("z".into())], None);
        send(1.6, vec![Event::Paste("a".into())], None);
        send(1.7, vec![Event::Text("A".into())], Some(2));
    }
}
