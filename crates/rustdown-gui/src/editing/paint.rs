use super::{
    Arc, CCursor, CCursorRange, Local, Options, RustdownApp, Span, byte_to_char, char_to_byte,
    cursor, edit_line, egui, end, leading, span, start,
};
use egui::{Align2, Color32, FontId, Rect, Stroke, pos2, vec2};

#[derive(Default)]
pub(super) struct Visual {
    galley: std::sync::Weak<egui::Galley>,
    rows: Vec<(usize, usize)>,
    anchor: Option<usize>,
    pub(super) highlights: Vec<Span>,
    pub(super) needle: String,
    pub(super) source: std::sync::Weak<String>,
}
pub(super) fn matching(s: &str, at: usize) -> Option<(usize, usize)> {
    let pairs = b"()[]{}";
    for a in [Some(at), at.checked_sub(1)].into_iter().flatten() {
        let Some(index) = pairs.iter().position(|v| Some(v) == s.as_bytes().get(a)) else {
            continue;
        };
        let mut depth = 0usize;
        let backwards = index % 2 == 1;
        for n in 0..s.len() {
            let i = if backwards { a.checked_sub(n)? } else { a + n };
            let ch = *s.as_bytes().get(i)?;
            if ch == pairs[index] {
                depth += 1;
            }
            if ch == pairs[index ^ 1] {
                depth -= 1;
                if depth == 0 {
                    return Some((a, i));
                }
            }
        }
    }
    None
}
impl RustdownApp {
    pub(crate) fn toggle_fold(&mut self, ctx: &egui::Context, at: usize, all: bool) {
        let coding = self.coding();
        let tab = self.tab_mut();
        let s = &tab.doc.text;
        let mut move_caret = None;
        let header = start(s, at);
        let last = end(s, at);
        let after = s[last..].find('\n').map_or(s.len(), |n| last + n + 1);
        if all {
            tab.local.folds.clear();
        } else if let Some(i) = tab
            .local
            .folds
            .iter()
            .position(|f| f.start == after || f.contains(&at))
        {
            tab.local.folds.remove(i);
        } else if coding && let Some(report) = tab.analysis().filter(|r| !r.reduced) {
            let line = report.lines.partition_point(|&byte| byte <= at);
            let block = report.block_on_line(line).or_else(|| {
                report
                    .blocks
                    .iter()
                    .rev()
                    .find(|(_, body)| body.contains(&at))
                    .map(|(_, body)| body)
            });
            let Some(body) = block.cloned() else { return };
            let selection = span(s, cursor(ctx, tab));
            if body.contains(&selection.start) || body.contains(&selection.end) {
                let header_end = body.start
                    - if s[..body.start].ends_with("\r\n") {
                        2
                    } else {
                        1
                    };
                move_caret = Some(byte_to_char(s, header_end));
            }
            tab.local.folds.push(body);
            tab.local.folds.sort_by_key(|f| f.start);
        } else {
            let title = s[header..last].trim_start();
            let heading = title.chars().take_while(|c| *c == '#').count();
            let fence = title.starts_with("```") || title.starts_with("~~~");
            let to = if let Some(brace) = s[header..last].rfind(['{', '[', '('])
                && let Some((_, right)) = matching(s, header + brace)
            {
                start(s, right)
            } else {
                let mut to = after;
                let pad = leading(&s[header..]).len();
                for line in s[after..].split_inclusive('\n') {
                    if fence {
                        if line.trim_start().starts_with(&title[..3]) {
                            break;
                        }
                    } else if heading > 0 {
                        let level = line.chars().take_while(|c| *c == '#').count();
                        if level > 0 && level <= heading {
                            break;
                        }
                    } else if !line.trim().is_empty() && leading(line).len() <= pad {
                        break;
                    }
                    to += line.len();
                }
                to
            };
            if to <= after {
                return;
            }
            tab.local.folds.retain(|f| f.end <= after || f.start >= to);
            tab.local.folds.push(after..to);
            tab.local.folds.sort_by_key(|f| f.start);
        }
        tab.doc.editor_galley_cache = None;
        if let Some(index) = move_caret {
            self.set_cursor(ctx, CCursorRange::one(CCursor::new(index)));
        }
        ctx.request_repaint();
    }
    pub(crate) fn refresh_marks(&mut self, ctx: &egui::Context) {
        let query = if self.search.visible {
            Some(self.search.query.as_str())
        } else {
            None
        };
        let tab = &mut self.tabs[self.active];
        let c = cursor(ctx, tab);
        let text = &tab.doc.text;
        let p = &mut tab.local.visual;
        let needle = if let Some(q) = query {
            q
        } else if self.desk.prefs.occurrences
            && !c.is_empty()
            && c.primary.index.abs_diff(c.secondary.index) <= 256
        {
            &text[span(text, c)]
        } else {
            ""
        };
        if self.desk.page == Some(super::Tool::Advanced)
            && let Some(found) = self.desk.search.highlights(text)
        {
            if p.source.strong_count() > 0 || p.highlights != *found {
                p.highlights.clone_from(found);
                p.source = std::sync::Weak::new();
            }
        } else if p.needle != needle || !p.source.ptr_eq(&Arc::downgrade(text)) {
            p.highlights.clear();
            needle.clone_into(&mut p.needle);
            p.source = Arc::downgrade(text);
            if !needle.is_empty() {
                let mut pos = 0;
                let mut n = 0;
                for (a, _) in text.match_indices(needle).take(10000) {
                    n += text[pos..a].chars().count();
                    let len = needle.chars().count();
                    p.highlights.push(n..n + len);
                    pos = a + needle.len();
                    n += len;
                }
            }
        }
        if !tab.local.folds.is_empty() {
            let pos = char_to_byte(text, c.primary.index);
            let before = tab.local.folds.len();
            tab.local.folds.retain(|r| !r.contains(&pos));
            if tab.local.folds.len() != before {
                tab.doc.editor_galley_cache = None;
            }
        }
    }
}
impl Local {
    pub(crate) fn after_input(&mut self, before: &str, after: &str, cursor: Option<CCursorRange>) {
        self.stack.clear();
        self.last_edit = cursor.map(|r| r.primary.index);
        if !self.auto_pairs.is_empty() || !self.marks.is_empty() || !self.folds.is_empty() {
            let pos = before
                .bytes()
                .zip(after.bytes())
                .take_while(|(a, b)| a == b)
                .count();
            // Preserve blocks wholly outside the edit. A modified boundary must
            // be expanded until the background analysis has matched it again.
            if !self.folds.is_empty() {
                let suffix = before.as_bytes()[pos..]
                    .iter()
                    .rev()
                    .zip(after.as_bytes()[pos..].iter().rev())
                    .take_while(|(a, b)| a == b)
                    .count();
                self.folds.retain_mut(|body| {
                    if body.end > before.len() || body.start == 0 {
                        return false;
                    }
                    if body.end < pos {
                        return true;
                    }
                    if body.start <= before.len() - suffix {
                        return false;
                    }
                    body.start = after.len() - (before.len() - body.start);
                    body.end = after.len() - (before.len() - body.end);
                    true
                });
            }
            for (n, _) in &mut self.auto_pairs {
                if *n >= pos {
                    *n = n.saturating_add(after.len()).saturating_sub(before.len());
                }
            }
            self.auto_pairs
                .retain(|(n, ch)| after.get(*n..).is_some_and(|v| v.starts_with(*ch)));
            if !self.marks.is_empty() {
                let line = edit_line(before, pos);
                let old = memchr::memchr_iter(b'\n', before.as_bytes()).count();
                let new = memchr::memchr_iter(b'\n', after.as_bytes()).count();
                for mark in &mut self.marks {
                    if *mark > line {
                        *mark = mark.saturating_add(new).saturating_sub(old).max(line);
                    }
                }
                self.marks.dedup();
            }
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn paint(
        &mut self,
        ui: &egui::Ui,
        edit: &egui::text_edit::TextEditOutput,
        text: &Arc<String>,
        options: Options,
        gutter: f32,
        report: Option<&crate::code::scan::Report>,
        coding: bool,
    ) -> Option<usize> {
        let mut clicked = None;
        let arrows = if coding { super::FOLD_WIDTH } else { 0. };
        let galley = &edit.galley;
        let origin = edit.galley_pos;
        let clip = ui.clip_rect();
        let painter = ui.painter();
        let color = ui.visuals().weak_text_color();
        let active = ui.visuals().hyperlink_color;
        let width = self.indent(options).width;
        let cache = &mut self.visual;
        if !cache.galley.ptr_eq(&Arc::downgrade(galley)) {
            let mut line_number = 1;
            let mut ch = 0;
            cache.rows.clear();
            for row in &galley.rows {
                cache.rows.push((line_number, ch));
                line_number += usize::from(row.ends_with_newline);
                ch += row.char_count_including_newline();
            }
            cache.galley = Arc::downgrade(galley);
        }
        let caret = edit.state.cursor.char_range().unwrap_or_default();
        let pos = galley
            .pos_from_cursor(caret.primary)
            .translate(origin.to_vec2());
        if options.highlight && caret.is_empty() && edit.response.has_focus() {
            painter.rect_filled(
                Rect::from_min_max(
                    pos2(clip.left(), pos.top()),
                    pos2(clip.right(), pos.bottom()),
                ),
                0.,
                active.gamma_multiply(0.07),
            );
        }
        let cell = ui.fonts_mut(|f| f.glyph_width(&FontId::monospace(14.), ' '));
        if options.column > 0 {
            painter.vline(
                origin.x + cell * options.column as f32,
                clip.y_range(),
                Stroke::new(1., color.gamma_multiply(0.25)),
            );
        }
        let first = galley
            .rows
            .partition_point(|row| row.rect().bottom() + origin.y < clip.top());
        let mut last = first;
        for (idx, row) in galley.rows.iter().enumerate().skip(first) {
            let rect = row.rect().translate(origin.to_vec2());
            if rect.top() > clip.bottom() {
                break;
            }
            last = idx;
            let (line_number, _) = cache.rows[idx];
            if rect.height() < 2. {
                continue;
            }
            let first_row = idx == 0 || galley.rows[idx - 1].ends_with_newline;
            if first_row
                && let Some(report) = report
                && let Some(body) = report.block_on_line(line_number)
            {
                let folded = self
                    .folds
                    .binary_search_by_key(&body.start, |r| r.start)
                    .is_ok();
                let button = Rect::from_min_max(
                    pos2(origin.x - arrows - 8., rect.top()),
                    pos2(origin.x - 8., rect.bottom()),
                );
                let response = ui
                    .interact(
                        button,
                        edit.response.id.with(("fold", line_number)),
                        egui::Sense::click(),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(super::Tool::Fold.label());
                let center = button.center();
                let points = if folded {
                    [vec2(-2., -4.), vec2(2., 0.), vec2(-2., 4.)]
                } else {
                    [vec2(-4., -2.), vec2(0., 2.), vec2(4., -2.)]
                };
                let ink = if folded || response.hovered() {
                    active
                } else {
                    color
                };
                painter.add(egui::Shape::line(
                    points.map(|p| center + p).to_vec(),
                    Stroke::new(1.5, ink),
                ));
                if response.clicked() {
                    clicked = Some(report.lines[line_number - 1]);
                    edit.response.request_focus();
                }
            }
            if options.numbers && first_row {
                let r = Rect::from_min_max(
                    pos2(origin.x - gutter, rect.top()),
                    pos2(origin.x - 11. - arrows, rect.bottom()),
                );
                let response = ui.interact(
                    r,
                    edit.response.id.with(("row", line_number)),
                    egui::Sense::click_and_drag(),
                );
                painter.text(
                    r.right_center(),
                    Align2::RIGHT_CENTER,
                    line_number.to_string(),
                    FontId::monospace(11.),
                    color,
                );
                if self.marks.binary_search(&line_number).is_ok() {
                    painter.circle_filled(r.left_center() + vec2(6., 0.), 3.5, active);
                }
                if response.clicked() || response.drag_started() {
                    cache.anchor = Some(line_number);
                }
                if response.double_clicked() {
                    match self.marks.binary_search(&line_number) {
                        Ok(j) => {
                            self.marks.remove(j);
                        }
                        Err(j) => self.marks.insert(j, line_number),
                    }
                }
                if response.clicked() || response.dragged() {
                    let anchor = cache.anchor.unwrap_or(line_number);
                    let pointer_pos = ui
                        .input(|i| i.pointer.interact_pos())
                        .unwrap_or_else(|| r.center());
                    let index = galley
                        .rows
                        .partition_point(|row| row.rect().bottom() + origin.y < pointer_pos.y)
                        .min(galley.rows.len() - 1);
                    let head = cache.rows[index].0;
                    let first = cache
                        .rows
                        .partition_point(|(num, _)| *num < anchor.min(head));
                    let last = cache
                        .rows
                        .partition_point(|(num, _)| *num <= anchor.max(head));
                    let from_char = cache.rows[first].1;
                    let to_char = cache
                        .rows
                        .get(last)
                        .map_or_else(|| text.chars().count(), |row| row.1);
                    let mut state = edit.state.clone();
                    state.cursor.set_char_range(Some(CCursorRange::two(
                        CCursor::new(from_char),
                        CCursor::new(to_char),
                    )));
                    state.store(ui.ctx(), edit.response.id);
                    edit.response.request_focus();
                }
            }
            if options.guides || options.spaces {
                let mut in_pad = true;
                for (i, gl) in row.glyphs.iter().enumerate() {
                    if !gl.chr.is_whitespace() {
                        in_pad = false;
                    }
                    if !in_pad && !options.spaces {
                        break;
                    }
                    let x = rect.left() + gl.pos.x;
                    if x > clip.right() {
                        break;
                    }
                    if options.guides && in_pad && (i % width == 0 || gl.chr == '\t') {
                        painter.vline(
                            x,
                            rect.y_range(),
                            Stroke::new(1., color.gamma_multiply(0.26)),
                        );
                    }
                    if options.spaces && matches!(gl.chr, ' ' | '\t') {
                        painter.text(
                            pos2(x, rect.center().y),
                            Align2::LEFT_CENTER,
                            if gl.chr == '\t' { "→" } else { "·" },
                            FontId::monospace(11.),
                            color,
                        );
                    }
                }
                if options.spaces && row.ends_with_newline {
                    painter.text(
                        rect.right_center(),
                        Align2::LEFT_CENTER,
                        "↵",
                        FontId::monospace(10.),
                        color,
                    );
                }
            }
        }
        if let (Some((_, anchor)), Some((_, head))) = (cache.rows.get(first), cache.rows.get(last))
        {
            let limit = head + galley.rows[last].glyphs.len();
            for r in cache
                .highlights
                .iter()
                .skip_while(|r| r.end < *anchor)
                .take_while(|r| r.start <= limit)
                .take(300)
            {
                crate::edit_ops::paint_inactive_selection(
                    ui,
                    galley,
                    origin,
                    CCursorRange::two(CCursor::new(r.start), CCursor::new(r.end)),
                );
            }
        }
        if options.brackets && caret.is_empty() && text.len() < 524_288 && edit.response.has_focus()
        {
            let at = char_to_byte(text, caret.primary.index);
            let found = matching(text, at);
            let pair = found.or_else(|| {
                text.as_bytes()
                    .get(at)
                    .filter(|ch| b"{}[]()".contains(ch))
                    .map(|_| (at, at))
            });
            if let Some(indices) = pair {
                for i in <[usize; 2]>::from(indices) {
                    let mut r = galley
                        .pos_from_cursor(CCursor::new(byte_to_char(text, i)))
                        .translate(origin.to_vec2());
                    r.set_width(cell);
                    painter.rect_filled(
                        r,
                        1.,
                        if found.is_some() {
                            active
                        } else {
                            Color32::RED
                        }
                        .gamma_multiply(0.28),
                    );
                }
            }
        }
        if options.minimap && !galley.rows.is_empty() {
            let bar = Rect::from_min_max(pos2(clip.right() - 43., clip.top()), clip.max);
            let response = ui.interact(
                bar,
                edit.response.id.with("map"),
                egui::Sense::click_and_drag(),
            );
            let step = bar.height() / galley.rows.len() as f32;
            painter.rect_filled(bar, 2., ui.visuals().panel_fill);
            for (i, row) in galley
                .rows
                .iter()
                .enumerate()
                .step_by((1. / step).max(1.) as usize)
            {
                painter.hline(
                    bar.left()..=row.size.x.min(700.).mul_add(0.055, bar.left()),
                    bar.top() + step * i as f32,
                    Stroke::new(1., color.gamma_multiply(0.55)),
                );
            }
            painter.rect_filled(
                Rect::from_min_max(
                    pos2(bar.left(), (first as f32).mul_add(step, bar.top())),
                    pos2(bar.right(), ((last + 1) as f32).mul_add(step, bar.top())),
                ),
                1.,
                active.gamma_multiply(0.2),
            );
            if (response.clicked() || response.dragged())
                && let Some(from_char) = response.interact_pointer_pos()
            {
                let i = (((from_char.y - bar.top()) / step) as usize).min(galley.rows.len() - 1);
                ui.scroll_to_rect(
                    galley.rows[i].rect().translate(origin.to_vec2()),
                    Some(egui::Align::Center),
                );
            }
        }
        clicked
    }
}
