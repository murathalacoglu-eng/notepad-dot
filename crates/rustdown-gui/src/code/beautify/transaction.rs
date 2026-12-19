use super::{EndOfLine, RustdownApp, Span, invalid, line_ending};
use crate::{Tab, edit_history::Snapshot, edit_ops::char_to_byte, editing::cursor};
use std::sync::Arc;
pub(super) type Selections = Vec<(Span, bool)>;
pub(super) struct Output {
    pub text: String,
    pub(super) selection: Selections,
}
pub(super) fn selection(ctx: &egui::Context, tab: &Tab) -> Selections {
    let ranges = tab.multi.directed_selections(&tab.doc.text);
    if !ranges.is_empty() {
        return ranges;
    }
    let r = cursor(ctx, tab);
    let [start, end] = r.sorted_cursors();
    vec![(
        char_to_byte(&tab.doc.text, start.index)..char_to_byte(&tab.doc.text, end.index),
        r.primary.index < r.secondary.index,
    )]
}
pub(super) fn restore(s: &str, formatted: &str, selections: &Selections) -> Selections {
    // Positions are monotonically ordered. Walk each buffer only once.
    let mut old = 0;
    let mut new = 0;
    let mut map = |point: usize| {
        if point == s.len() {
            return formatted.len();
        }
        let mut left = s[old..point].chars().filter(|c| !c.is_whitespace()).count();
        old = point;
        let whitespace = s[point..].starts_with(char::is_whitespace);
        for c in formatted[new..].chars() {
            if left == 0 && (whitespace || !c.is_whitespace()) {
                break;
            }
            if !c.is_whitespace() {
                left -= 1;
            }
            new += c.len_utf8();
        }
        new
    };
    selections
        .iter()
        .map(|(r, b)| (map(r.start)..map(r.end), *b))
        .collect()
}
pub(super) fn transform(
    source: &str,
    selection: &Selections,
    eol: EndOfLine,
    all: bool,
    mut format: impl FnMut(&str) -> Result<String, String>,
) -> Result<Output, String> {
    let newline = eol.as_str();
    let entire = all || selection.iter().all(|(r, _)| r.is_empty());
    let mut output = String::with_capacity(source.len());
    let mut after = Vec::new();
    let mut at = 0;
    let ranges = if entire {
        vec![(0..source.len(), false)]
    } else {
        selection.clone()
    };
    for (r, reverse) in ranges {
        output.push_str(source.get(at..r.start).ok_or_else(invalid)?);
        let start = output.len();
        let original = source.get(r.clone()).ok_or_else(invalid)?;
        if original.trim().is_empty() {
            output.push_str(original);
        } else {
            let formatted = format(original)?;
            let value = line_ending::normalize(&formatted, EndOfLine::Lf);
            let value = value.trim_end_matches('\n');
            if entire {
                output.push_str(&line_ending::normalize(value, eol));
            } else {
                let leading = crate::editing::leading(original);
                let line = source[..r.start].rsplit('\n').next().unwrap_or("");
                let indent = format!("{}{leading}", crate::editing::leading(line));
                output.push_str(leading);
                for (i, part) in value.split('\n').enumerate() {
                    if i != 0 {
                        output.push_str(newline);
                        if !part.is_empty() {
                            output.push_str(&indent);
                        }
                    }
                    output.push_str(part);
                    if output.len() > 8 * 1024 * 1024 {
                        return Err(invalid());
                    }
                }
                if !original.ends_with('\n') {
                    output.push_str(&original[original.trim_end_matches([' ', '\t']).len()..]);
                }
            }
            if original.ends_with('\n') {
                output.push_str(newline);
            }
        }
        at = r.end;
        after.push((start..output.len(), reverse));
    }
    output.push_str(source.get(at..).ok_or_else(invalid)?);
    if entire {
        after = restore(source, &output, selection);
    }
    Ok(Output {
        text: output,
        selection: after,
    })
}
impl RustdownApp {
    pub(super) fn format_markdown_ranges(&mut self, ctx: &egui::Context, selection: &Selections) {
        let tab = self.tab();
        let mut options = crate::format::options_for_path(tab.doc.path.as_deref());
        options.end_of_line = Some(tab.doc.line_ending);
        if let Ok(out) = transform(&tab.doc.text, selection, tab.doc.line_ending, false, |s| {
            Ok(crate::format::format_markdown(s, options))
        }) && out.text != *tab.doc.text
        {
            self.apply_format(ctx, out);
        }
    }
    pub(super) fn apply_format(&mut self, ctx: &egui::Context, out: Output) {
        let tab = self.tab_mut();
        let before = Snapshot::multiple(&tab.doc.text, cursor(ctx, tab), &tab.multi);
        tab.local.after_input(&tab.doc.text, &out.text, None);
        tab.doc.text = Arc::new(out.text);
        tab.multi
            .set_directed(ctx, tab.editor_id(), &tab.doc.text, out.selection);
        let after = Snapshot::multiple(&tab.doc.text, cursor(ctx, tab), &tab.multi);
        tab.history.record(before, after, None);
        tab.code.fields.clear();
        tab.doc.clear_editor_caches();
        tab.bump_edit_seq();
        tab.note_text_changed(true);
        self.focus_editor = true;
        ctx.request_repaint();
    }
}
