//! Normalize only clipboard insertions into form controls. Never rewrite
//! the field itself, the system clipboard, or a non-text widget's paste.
use eframe::egui::{Context, Event, Id, Response, TextEdit};

#[derive(Clone, Copy)]
struct Literal(u64);

/// Code, documents and raw data keep their whitespace. Expire the marker
/// when a different widget reuses this automatic id on a later frame.
pub(crate) fn literal(response: &Response) {
    let frame = response.ctx.cumulative_frame_nr();
    response
        .ctx
        .data_mut(|d| d.insert_temp(response.id, Literal(frame)));
}

pub(crate) fn prepare(ctx: &Context, document: Id) {
    if !ctx.input(|i| i.events.iter().any(|e| matches!(e, Event::Paste(_)))) {
        return;
    }
    let Some(id) = ctx.memory(eframe::egui::Memory::focused) else {
        return;
    };
    let frame = ctx.cumulative_frame_nr();
    if id == document
        || ctx
            .data(|d| d.get_temp::<Literal>(id))
            .is_some_and(|mark| frame.saturating_sub(mark.0) <= 1)
        || TextEdit::load_state(ctx, id).is_none()
    {
        return;
    }
    ctx.input_mut(|i| {
        i.events.retain_mut(|e| {
            if let Event::Paste(text) = e {
                let end = text.trim_end().len();
                text.truncate(end);
                let start = text.len() - text.trim_start().len();
                if start != 0 {
                    text.drain(..start);
                }
                return !text.is_empty();
            }
            true
        });
    });
}

#[test]
fn paste_trims_fields_without_touching_editor_or_typed_spaces() {
    use eframe::egui::{self, RawInput};
    let ctx = Context::default();
    let field = Id::new("test_field");
    let document = Id::new("document");
    let raw = Id::new("raw");
    let mut value = String::new();
    let mut run = |id, events| {
        let _ = ctx.run(
            RawInput {
                events,
                ..Default::default()
            },
            |ctx| {
                prepare(ctx, document);
                egui::CentralPanel::default().show(ctx, |ui| {
                    let response = ui.add(TextEdit::singleline(&mut value).id(id));
                    if id == raw {
                        literal(&response);
                    }
                    response.request_focus();
                });
            },
        );
        value.clone()
    };
    let _ = run(field, vec![]);
    let _ = run(field, vec![Event::Text("  x ".into())]);
    assert_eq!(
        run(field, vec![Event::Paste("\u{a0}\t İz  mir \r\n".into())]),
        "  x İz  mir"
    );
    assert_eq!(run(field, vec![Event::Paste(" \n ".into())]), "  x İz  mir");
    for id in [document, raw] {
        let _ = run(id, vec![]);
        let result = run(id, vec![Event::Paste("  abc  ".into())]);
        assert!(result.ends_with("  abc  "));
    }
}
