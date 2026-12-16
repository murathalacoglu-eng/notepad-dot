//! Commands work in UTF-8 byte positions. Convert to egui characters only at the UI boundary.
use crate::{
    RustdownApp, Tab,
    commands::AppCommand,
    edit_history::Snapshot,
    edit_ops::{byte_to_char, char_to_byte},
};
use egui::{
    self, Event, Key,
    text::{CCursor, CCursorRange},
};
use serde::{Deserialize, Serialize};
use std::{collections::VecDeque, ops::Range, sync::Arc};
mod catalog;
mod find;
pub(crate) use find::find as search_pattern;
mod input;
mod lines;
mod paint;
mod panel;
#[cfg(test)]
mod tests;
mod tools;
pub(crate) use catalog::{Tool, bindings};
pub(crate) use lines::{Indent, leading};
use lines::{block, end, start};
type Span = Range<usize>;
pub(crate) const FOLD_WIDTH: f32 = 16.;

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default)]
#[allow(clippy::struct_excessive_bools)]
pub(crate) struct Options {
    width: usize,
    tabs: bool,
    detect: bool,
    smart: bool,
    pub(crate) pairs: bool,
    pub(crate) lists: bool,
    home: bool,
    paste: bool,
    clipboard: bool,
    pub(crate) numbers: bool,
    guides: bool,
    spaces: bool,
    highlight: bool,
    brackets: bool,
    occurrences: bool,
    pub(crate) minimap: bool,
    column: usize,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            width: 4,
            tabs: false,
            detect: true,
            smart: true,
            pairs: true,
            lists: true,
            home: true,
            paste: true,
            clipboard: false,
            numbers: false,
            guides: false,
            spaces: false,
            highlight: true,
            brackets: true,
            occurrences: true,
            minimap: false,
            column: 0,
        }
    }
}
#[derive(Default)]
pub(crate) struct Local {
    detected: Option<Indent>,
    custom: Option<Indent>,
    marks: Vec<usize>,
    stack: Vec<CCursorRange>,
    last_edit: Option<usize>,
    pub(crate) folds: Vec<Span>,
    visual: paint::Visual,
    auto_pairs: Vec<(usize, char)>,
}
impl Local {
    pub(crate) fn for_text(text: &str) -> Self {
        Self {
            detected: Indent::detect(text),
            ..Default::default()
        }
    }
    pub(crate) fn indent(&self, p: Options) -> Indent {
        self.custom
            .or_else(|| self.detected.filter(|_| p.detect))
            .unwrap_or_else(|| Indent {
                tabs: p.tabs,
                width: p.width.clamp(1, 16),
            })
    }
}
#[derive(Default)]
pub(crate) struct Desk {
    pub(crate) page: Option<Tool>,
    pub(crate) prefs: Options,
    filter: String,
    argument: String,
    recent: Vec<AppCommand>,
    selected: usize,
    focus: bool,
    search: find::Search,
    back: Vec<(u64, usize)>,
    forward: Vec<(u64, usize)>,
    observed: Option<(u64, usize)>,
    clips: VecDeque<String>,
    line_clip: Option<[u8; 32]>,
    plain: bool,
    job: Option<tools::Job>,
}
fn cursor(ctx: &egui::Context, tab: &Tab) -> CCursorRange {
    egui::TextEdit::load_state(ctx, tab.editor_id())
        .and_then(|s| s.cursor.char_range())
        .unwrap_or_default()
}
fn span(text: &str, c: CCursorRange) -> Span {
    let [a, b] = c.sorted_cursors();
    char_to_byte(text, a.index)..char_to_byte(text, b.index)
}
fn extension(tab: &Tab) -> String {
    tab.doc
        .path
        .as_deref()
        .and_then(|p| p.extension().or_else(|| p.file_name()))
        .and_then(|v| v.to_str())
        .unwrap_or("")
        .trim_start_matches('.')
        .to_ascii_lowercase()
}
fn directed(text: &str, r: Span, reverse: bool) -> CCursorRange {
    let a = CCursor::new(byte_to_char(
        text,
        text.floor_char_boundary(r.start.min(text.len())),
    ));
    let b = CCursor::new(byte_to_char(
        text,
        text.floor_char_boundary(r.end.min(text.len())),
    ));
    CCursorRange {
        primary: if reverse { a } else { b },
        secondary: if reverse { b } else { a },
        h_pos: None,
    }
}
impl RustdownApp {
    fn set_cursor(&mut self, ctx: &egui::Context, c: CCursorRange) {
        let id = self.tab().editor_id();
        let mut state = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
        state.cursor.set_char_range(Some(c));
        state.store(ctx, id);
        self.tab_mut().multi = crate::multi::Multi::default();
        self.focus_editor = true;
        self.editor_ops.scroll_to_cursor = true;
        ctx.request_repaint();
    }
    pub(crate) fn select_span(&mut self, ctx: &egui::Context, r: Span, reverse: bool) {
        self.set_cursor(ctx, directed(&self.tab().doc.text, r, reverse));
    }
    pub(crate) fn change(
        &mut self,
        ctx: &egui::Context,
        r: Span,
        replacement: &str,
        target: Span,
        reverse: bool,
    ) {
        let tab = self.tab_mut();
        let old = cursor(ctx, tab);
        let before = Snapshot::multiple(&tab.doc.text, old, &tab.multi);
        if tab.doc.text.get(r.clone()) == Some(replacement) {
            self.select_span(ctx, target, reverse);
        } else {
            let text = Arc::make_mut(&mut tab.doc.text);
            text.replace_range(r, replacement);
            let next = directed(text, target, reverse);
            tab.history
                .record(before, Snapshot::new(&tab.doc.text, next), None);
            tab.local.last_edit = Some(next.primary.index);
            tab.local.stack.clear();
            tab.bump_edit_seq();
            tab.note_text_changed(true);
            self.set_cursor(ctx, next);
        }
    }
    fn edit_lines(&mut self, ctx: &egui::Context, tool: Tool) {
        let tab = &self.tabs[self.active];
        let selection = cursor(ctx, tab);
        let source = &tab.doc.text;
        let r = span(source, selection);
        let eol = tab.doc.line_ending.as_str();
        let indent = tab.local.indent(self.desk.prefs);
        let ext = extension(tab);
        if tool == Tool::Block {
            let bounds = if r.is_empty() { block(source, &r) } else { r };
            let (prefix, suffix) = lines::comment(&ext);
            if matches!(prefix, "#" | "--" | "REM" | ";") {
                self.edit_lines(ctx, Tool::Comment);
                return;
            }
            let (l, h) = if suffix.is_empty() {
                ("/*", "*/")
            } else {
                (prefix, suffix)
            };
            let body = &source[bounds.clone()];
            let out = body
                .strip_prefix(l)
                .and_then(|v| v.strip_suffix(h))
                .map_or_else(|| format!("{l}{body}{h}"), str::to_owned);
            let target = bounds.start..bounds.start + out.len();
            self.change(
                ctx,
                bounds,
                &out,
                target,
                selection.primary.index < selection.secondary.index,
            );
        } else if let Some((bounds, value, target)) =
            lines::line_change(source, r, tool, eol, indent, &ext)
        {
            self.change(
                ctx,
                bounds,
                &value,
                target,
                selection.primary.index < selection.secondary.index,
            );
        }
    }
    fn jump(&mut self, ctx: &egui::Context, tool: Tool) {
        let old = (self.tab().id, cursor(ctx, self.tab()).primary.index);
        let (from, to) = if tool == Tool::Back {
            (&mut self.desk.back, &mut self.desk.forward)
        } else {
            (&mut self.desk.forward, &mut self.desk.back)
        };
        while let Some((id, pos)) = from.pop() {
            if let Some(i) = self.tabs.iter().position(|t| t.id == id) {
                to.push(old);
                self.desk.observed = Some((id, pos));
                self.activate_tab(i);
                let p = pos.min(self.tab().doc.text.chars().count());
                self.set_cursor(ctx, CCursorRange::one(CCursor::new(p)));
                return;
            }
        }
    }
    pub(crate) fn run_tool(&mut self, ctx: &egui::Context, tool: Tool) {
        if self.tab().media.is_some() && !matches!(tool, Tool::Settings | Tool::Palette) {
            self.notify(ctx, tr!("Read only", "Salt okunur"));
            return;
        }
        if self.tab().reader.is_some()
            && !matches!(tool, Tool::Settings | Tool::Palette | Tool::Advanced)
        {
            self.notify(ctx, tr!("Large file mode", "Büyük dosya modu"));
            return;
        }
        if self.desk.page.is_some() {
            self.desk.page = None;
        }
        if (tool as usize) < Tool::Palette as usize {
            self.code_tool(ctx, tool);
            return;
        }
        let tab = &self.tabs[self.active];
        let selection = cursor(ctx, tab);
        let source = &tab.doc.text;
        let region = span(source, selection);
        let at = char_to_byte(source, selection.primary.index);
        let count = edit_line(source, at);
        match tool {
            Tool::Palette
            | Tool::Transforms
            | Tool::Settings
            | Tool::Advanced
            | Tool::Clips
            | Tool::Marks => {
                if tool == Tool::Advanced && tab.reader.is_some() {
                    self.execute(AppCommand::Find, ctx);
                    return;
                }
                if tool == Tool::Advanced {
                    self.desk
                        .search
                        .begin(&self.search.query, &source[region.clone()], region);
                }
                self.desk.filter.clear();
                self.desk.selected = 0;
                self.desk.focus = true;
                self.desk.page = Some(tool);
            }
            Tool::Next | Tool::MoreUp | Tool::MoreDown | Tool::Less => {
                let tab = self.tab_mut();
                tab.multi
                    .extra(ctx, tab.editor_id(), &tab.doc.text, selection, tool);
                self.focus_editor = true;
            }
            Tool::Select => {
                let a = start(source, region.start);
                let b = source[region.end..]
                    .find('\n')
                    .map_or(source.len(), |n| region.end + n + 1);
                self.select_span(ctx, a..b, false);
            }
            Tool::Match => {
                if let Some((_, b)) = paint::matching(source, at) {
                    self.select_span(ctx, b..b, false);
                }
            }
            Tool::Expand => {
                let target = input::expand(source, region);
                self.tab_mut().local.stack.push(selection);
                self.select_span(ctx, target, false);
            }
            Tool::Shrink => {
                if let Some(old) = self.tab_mut().local.stack.pop() {
                    self.set_cursor(ctx, old);
                }
            }
            Tool::Back | Tool::Forward => self.jump(ctx, tool),
            Tool::Last => {
                if let Some(p) = tab.local.last_edit {
                    self.select_in_editor(ctx, p..p);
                }
            }
            Tool::Bookmark => self.tab_mut().local.toggle_mark(count),
            Tool::NextMark | Tool::PreviousMark => {
                let marks = &tab.local.marks;
                let next = if tool == Tool::NextMark {
                    marks.iter().find(|n| **n > count).or_else(|| marks.first())
                } else {
                    marks
                        .iter()
                        .rev()
                        .find(|n| **n < count)
                        .or_else(|| marks.last())
                };
                if let Some(&line) = next {
                    self.go_to_line(ctx, line);
                }
            }
            Tool::Plain => {
                self.desk.plain = true;
                self.paste_into_editor(ctx);
            }
            Tool::Fold | Tool::Unfold => self.toggle_fold(ctx, at, tool == Tool::Unfold),
            Tool::Up
            | Tool::Down
            | Tool::CopyUp
            | Tool::CopyDown
            | Tool::Above
            | Tool::Below
            | Tool::Remove
            | Tool::Comment
            | Tool::Block
            | Tool::Indent
            | Tool::Outdent => self.edit_lines(ctx, tool),
            _ => self.transform(ctx, tool),
        }
    }
}
fn edit_line(s: &str, at: usize) -> usize {
    1 + memchr::memchr_iter(b'\n', &s.as_bytes()[..at]).count()
}
impl Local {
    fn toggle_mark(&mut self, n: usize) {
        match self.marks.binary_search(&n) {
            Ok(i) => {
                self.marks.remove(i);
            }
            Err(i) => self.marks.insert(i, n),
        }
    }
}
