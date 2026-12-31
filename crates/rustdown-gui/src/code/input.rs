use super::{
    Arc, Color32, Key, Kind, Local, M, Report, RustdownApp, Span, Tool, byte_to_char, char_to_byte,
    language, scan,
};
use egui::{
    Event,
    text::{CCursor, CCursorRange},
};

fn select(text: &str, r: &Span) -> CCursorRange {
    CCursorRange::two(
        CCursor::new(byte_to_char(text, r.start)),
        CCursor::new(byte_to_char(text, r.end)),
    )
}
pub(crate) fn paint(
    ui: &egui::Ui,
    edit: &mut egui::text_edit::TextEditOutput,
    report: &Report,
    extra: &[scan::Problem],
    mark_identifier: bool,
) -> Option<(usize, bool)> {
    let s = &report.source;
    let origin = edit.galley_pos;
    let galley = &edit.galley;
    let point = |i| {
        galley
            .pos_from_cursor(CCursor::new(i))
            .translate(origin.to_vec2())
    };
    let byte = |i| char_to_byte(s, i);
    let first = byte(
        galley
            .cursor_from_pos(ui.clip_rect().left_top() - origin)
            .index,
    );
    let last = byte(
        galley
            .cursor_from_pos(ui.clip_rect().right_bottom() - origin)
            .index,
    );
    let pos = edit
        .response
        .hover_pos()
        .map(|p| byte(galley.cursor_from_pos(p - origin).index));
    if mark_identifier
        && let Some(caret) = edit
            .state
            .cursor
            .char_range()
            .filter(CCursorRange::is_empty)
    {
        let offset = byte(caret.primary.index);
        let tint = if ui.visuals().dark_mode {
            Color32::from_rgba_unmultiplied(246, 190, 57, 68)
        } else {
            Color32::from_rgba_unmultiplied(255, 218, 42, 82)
        };
        // The lexer uses bytes, the galley uses character positions. Count
        // intervening UTF-8 only once, even on lines with many references.
        let (mut previous, mut chars) = (0, 0);
        for span in report.occurrences(offset, first..last).take(300) {
            chars += s[previous..span.start].chars().count();
            let start = CCursor::new(chars);
            chars += s[span.clone()].chars().count();
            previous = span.end;
            let range = CCursorRange::two(start, CCursor::new(chars));
            crate::edit_ops::paint_range(ui, galley, origin, range, tint);
        }
    }
    for (r, color) in &report.colors {
        if r.start < first || r.start > last {
            continue;
        }
        let p = point(byte_to_char(s, r.start));
        if p.height() < 2. {
            continue;
        }
        let bar =
            egui::Rect::from_min_size(p.left_bottom() - egui::vec2(0., 2.), egui::vec2(25., 3.));
        ui.painter().rect_filled(bar, 1., *color);
        if ui.rect_contains_pointer(bar.expand(1.)) && edit.response.clicked() {
            return Some((r.start, false));
        }
    }
    let mut hover = None;
    for issue in report.errors.iter().chain(extra) {
        if issue.r.start > last || issue.r.end < first {
            continue;
        }
        let mut r = select(s, &issue.r).as_sorted_char_range();
        if r.is_empty() {
            if issue.r.start == s.len() {
                r.start = r.start.saturating_sub(1);
            } else {
                r.end += 1;
            }
        }
        if point(r.start).height() < 2. {
            continue;
        }
        let color = match issue.severity {
            1 => Color32::from_rgb(238, 73, 76),
            2 => Color32::from_rgb(227, 161, 44),
            _ => Color32::from_rgb(44, 146, 212),
        };
        crate::spell::paint_squiggles(
            ui.painter(),
            galley,
            origin,
            std::slice::from_ref(&r),
            color,
        );
        if issue.severity != 1 {
            let left = point(r.start).left_bottom();
            ui.painter()
                .circle_filled(left - egui::vec2(3., 1.), 2., color);
        }
        if pos.is_some_and(|n| n >= issue.r.start && n <= issue.r.end) {
            hover = Some(issue.message.clone());
        }
    }
    for h in &report.changes {
        if h.old.is_empty() || h.new.end < first || h.new.start > last {
            continue;
        }
        let y = point(byte_to_char(s, h.new.start)).top();
        let b = point(byte_to_char(
            s,
            s.floor_char_boundary(h.new.end.saturating_sub(1).max(h.new.start)),
        ))
        .bottom();
        if b - y < 2. {
            continue;
        }
        let rect = egui::Rect::from_min_max(
            egui::pos2(origin.x - 7., y),
            egui::pos2(origin.x - 2., b.max(y + 6.)),
        );
        let color = if h.new.is_empty() {
            Color32::from_rgb(226, 81, 81)
        } else {
            Color32::from_rgb(69, 157, 225)
        };
        ui.painter().rect_filled(rect, 1., color);
        if ui.rect_contains_pointer(rect) && ui.input(|i| i.pointer.primary_clicked()) {
            return Some((h.new.start, false));
        }
    }
    let token = pos.and_then(|p| report.identifier(p).or_else(|| report.at(p)));
    if let Some(t) = token
        && matches!(
            t.kind,
            Kind::Variable
                | Kind::Key
                | Kind::Function
                | Kind::Name
                | Kind::Property
                | Kind::Tag
                | Kind::Attribute
        )
    {
        if let Some(pointer) = edit.response.hover_pos() {
            let begin = point(byte_to_char(s, t.r.start));
            let end = point(byte_to_char(s, t.r.end));
            if (pointer.y <= begin.bottom() && pointer.x < begin.left())
                || (pointer.y >= end.top() && pointer.x > end.right())
            {
                return None;
            }
        }
        let name = &s[t.r.clone()];
        if hover.is_none()
            && let Some(def) = report.symbols.iter().find(|v| v.name == name)
        {
            hover = Some(format!("{}   ·  {}", def.detail, def.line));
        }
        let mods = ui.input(|i| i.modifiers);
        if (mods.ctrl || mods.command)
            && !mods.shift
            && !mods.alt
            && t.kind != Kind::Key
            && name.starts_with(scan::ident)
        {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            let a = point(byte_to_char(s, t.r.start));
            let b = point(byte_to_char(s, t.r.end));
            if a.height() >= 2. && (a.bottom() - b.bottom()).abs() < 0.5 {
                ui.painter().line_segment(
                    [a.left_bottom(), b.left_bottom()],
                    egui::Stroke::new(1.2, ui.visuals().hyperlink_color),
                );
            }
            if edit.response.clicked() {
                return Some((t.r.start, true));
            }
        } else if edit.response.clicked() && !mods.shift && !mods.alt && !mods.command && !mods.ctrl
        {
            // TextEdit handles caret placement, dragging and triple clicks.
            // Only extend a double-click to the full token (e.g. PHP's $price).
            if edit.response.double_clicked() && name.starts_with(scan::ident) {
                // The lexer splits hyphens to distinguish subtraction in code.
                // Join them only inside markup names and stylesheet identifiers.
                let span = if matches!(t.kind, Kind::Tag | Kind::Attribute)
                    || matches!(report.mode(t.r.start), "CSS" | "SCSS" | "Less")
                {
                    let part = |c| scan::ident(c) || c == '-';
                    let left = s[..t.r.start].trim_end_matches(part).len();
                    let right = s.len() - s[t.r.end..].trim_start_matches(part).len();
                    left..right
                } else {
                    t.r.clone()
                };
                edit.state.cursor.set_char_range(Some(select(s, &span)));
                edit.state.clone().store(ui.ctx(), edit.response.id);
                ui.ctx().request_repaint();
            }
        }
    }
    if let Some(tip) = hover {
        edit.response.clone().on_hover_text(tip);
    }
    None
}

#[derive(Clone)]
pub(super) struct Suggestion {
    pub label: String,
    pub text: String,
    pub detail: String,
}
pub(super) struct Popup {
    pub source: Arc<String>,
    pub r: Span,
    pub items: Vec<Suggestion>,
    pub index: Option<usize>,
    pub follow: bool,
}
fn snippets(lang: &str) -> &'static [(&'static str, &'static str)] {
    match lang {
        "Python" => &[
            ("def", "def «name»(«args»):\n    «pass»"),
            ("if", "if «condition»:\n    «pass»"),
            ("for", "for «item» in «items»:\n    «pass»"),
            ("class", "class «Name»:\n    «pass»"),
            (
                "try",
                "try:\n    «pass»\nexcept Exception as e:\n    «print(e)»",
            ),
        ],
        "HTML" | "Vue" | "Svelte" => &[
            (
                "html",
                "<!DOCTYPE html>\n<html>\n<head><meta charset=\"UTF-8\"><title>«Title»</title></head>\n<body>\n    «content»\n</body>\n</html>",
            ),
            ("div", "<div class=\"«name»\">«content»</div>"),
        ],
        "SQL" => &[
            ("SELECT", "SELECT «columns» FROM «table» WHERE «condition»;"),
            (
                "INSERT",
                "INSERT INTO «table» («columns») VALUES («values»);",
            ),
        ],
        "CSS" | "SCSS" | "Less" => &[
            ("rule", "«selector» {\n    «property»: «value»;\n}"),
            ("flex", "display: flex;\njustify-content: «center»;"),
        ],
        "PHP" => &[
            (
                "foreach",
                "foreach («$items» as «$item») {\n    «echo $item;»\n}",
            ),
            (
                "function",
                "function «name»(«$args») {\n    «return $args;»\n}",
            ),
            ("if", "if («condition») {\n    «code»\n}"),
        ],
        "JavaScript" | "Google Apps Script" | "TypeScript" | "TSX" | "Java" | "C#" | "C"
        | "C++" => &[
            ("if", "if («condition») {\n    «code»\n}"),
            (
                "for",
                "for (let «i» = 0; i < «length»; i++) {\n    «code»\n}",
            ),
            ("function", "function «name»(«args») {\n    «code»\n}"),
            (
                "try",
                "try {\n    «code»\n} catch («error») {\n    «handler»\n}",
            ),
            ("class", "class «Name» {\n    «code»\n}"),
        ],
        _ => &[],
    }
}
impl Local {
    pub(crate) fn track_fields(&mut self, old: &str, new: &str) {
        if self.fields.is_empty() {
            return;
        }
        let Some(field) = self.fields.get_mut(self.field) else {
            return;
        };
        let end = field
            .end
            .saturating_add(new.len())
            .saturating_sub(old.len());
        if end < field.start
            || old.get(..field.start) != new.get(..field.start)
            || old.get(field.end..) != new.get(end..)
        {
            self.fields.clear();
            return;
        }
        field.end = end;
        for r in self.fields.iter_mut().skip(self.field + 1) {
            r.start = r.start.saturating_add(new.len()).saturating_sub(old.len());
            r.end = r.end.saturating_add(new.len()).saturating_sub(old.len());
        }
    }
}
fn expand(body: &str, at: usize) -> (String, Vec<Span>) {
    let mut rest = body;
    let mut text = String::new();
    let mut fields = Vec::new();
    while let Some((prefix, t)) = rest.split_once('«')
        && let Some((v, next)) = t.split_once('»')
    {
        text.push_str(prefix);
        let first = text.len() + at;
        text.push_str(v);
        fields.push(first..text.len() + at);
        rest = next;
    }
    text.push_str(rest);
    (text, fields)
}
pub(super) fn word(s: &str, at: usize) -> Span {
    let left = s[..at].trim_end_matches(scan::ident).len();
    let right = s.len() - s[at..].trim_start_matches(scan::ident).len();
    left..right
}
impl RustdownApp {
    pub(super) fn suggest(&mut self, ctx: &egui::Context, manual: bool) {
        let tab = self.tab();
        if tab.multi.active() {
            return;
        }
        let s = &tab.doc.text;
        let at = self.caret(ctx);
        let r = word(s, at);
        let query = s[r.start..at].to_lowercase();
        let member = s[..r.start].ends_with('.')
            || s[..r.start].ends_with("->")
            || s[..r.start].ends_with("::");
        if !manual && (!member && query.chars().count() < 2 || at < r.end) {
            self.code.completion = None;
            return;
        }
        if query.len() > 160 {
            self.code.completion = None;
            return;
        }
        let report = tab.code.report.as_deref();
        let lang = super::php::context(self.language(), s, at, report);
        let php = lang == "PHP";
        let variable = php && query.starts_with('$');
        let service = if lang == "Google Apps Script" && member {
            s[..r.start].strip_suffix('.').and_then(|prefix| {
                let name = &prefix[word(prefix, prefix.len())];
                language::APPS_SERVICES.iter().find(|(svc, _)| *svc == name)
            })
        } else {
            None
        };
        let scoped = php && member || service.is_some();
        if !manual
            && (php && super::php::in_literal(s, r.start)
                || !php
                    && report
                        .and_then(|v| v.at(r.start.saturating_sub(1)))
                        .is_some_and(|t| {
                            matches!(t.kind, Kind::Comment | Kind::String) && t.r.end > r.start
                        }))
        {
            self.code.completion = None;
            return;
        }
        let mut items = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let mut add = |name: &str, body: &str, detail: &str| {
            if items.len() < 80
                && (if variable {
                    name.starts_with(&s[r.start..at])
                } else {
                    name.to_lowercase().starts_with(&query)
                })
                && (name != &s[r.clone()] || name != body)
                && seen.insert(name.to_owned())
            {
                items.push(Suggestion {
                    label: name.into(),
                    text: body.into(),
                    detail: detail.into(),
                });
            }
        };
        if php {
            super::php::complete(s, &r, &query, &mut add);
        } else if let Some((service, methods)) = service {
            for method in methods.split_ascii_whitespace() {
                add(method, method, service);
            }
        } else if lang == "Google Apps Script" && !member {
            for (name, _) in language::APPS_SERVICES {
                add(name, name, lang);
            }
        }
        if !scoped && let Some(list) = self.code.settings.formatting.snippets.get(lang) {
            for (name, body) in list {
                add(name, body, "{ … }");
            }
        }
        if !scoped && let Some(report) = report {
            let local_query = scan::name_key(lang, &s[r.start..at]);
            for (_, (name, sym)) in report
                .names
                .range(local_query.clone()..)
                .take_while(|(key, _)| key.starts_with(&local_query))
                .take(80)
            {
                let detail = sym
                    .and_then(|i| report.symbols.get(i))
                    .map_or("", |s| s.detail.as_str());
                add(name, name, detail);
            }
        }
        if !scoped
            && !query.is_empty()
            && let Some(root) = self
                .explorer
                .tree
                .as_ref()
                .map(crate::explorer_tree::ExplorerTree::root)
            && tab.remote.is_none()
            && self.code.project.root.as_deref() == Some(root)
            && self.code.window != Some(Tool::References)
        {
            let symbols = &self.code.project.entries;
            let start = symbols.partition_point(|sym| sym.name.to_lowercase() < query);
            for symbol in symbols[start..]
                .iter()
                .take(80)
                .take_while(|sym| sym.name.to_lowercase().starts_with(&query))
            {
                add(
                    &symbol.name,
                    &symbol.name,
                    symbol
                        .path
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or(""),
                );
            }
        }
        for (name, body) in snippets(lang) {
            if !scoped && (!body.starts_with('<') || !s[..r.start].ends_with('<')) {
                add(name, body, "{ … }");
            }
        }
        if !member {
            if lang == "SQL" {
                let words = [
                    "",
                    "AUTO_INCREMENT LIMIT SHOW DESCRIBE REPLACE",
                    "SERIAL ILIKE RETURNING JSONB",
                    "PRAGMA AUTOINCREMENT WITHOUT",
                    "TOP IDENTITY NVARCHAR GO",
                ][tab.code.dialect];
                for w in words.split_whitespace() {
                    add(w, w, "SQL");
                }
            }
            for key in language::words(lang).split_ascii_whitespace() {
                add(key, key, lang);
            }
        }
        self.code.completion = Some(Popup {
            source: s.clone(),
            r,
            items,
            index: None,
            follow: true,
        });
        self.code.sync_completion = !manual && self.code.service.is_some();
        if manual {
            self.ask_service(ctx, Tool::Complete, at);
        }
    }
    pub(super) fn accept(&mut self, ctx: &egui::Context, index: usize) {
        let Some(p) = self.code.completion.take() else {
            return;
        };
        let Some(item) = p.items.get(index) else {
            return;
        };
        if !Arc::ptr_eq(&p.source, &self.tab().doc.text) {
            return;
        }
        let prefix = crate::editing::leading(
            p.source[..p.r.start]
                .rsplit('\n')
                .next()
                .unwrap_or_default(),
        );
        let unit = self
            .tab()
            .local
            .custom
            .unwrap_or_else(|| self.default_code_indent(self.language()))
            .step("");
        let eol = self.tab().doc.line_ending.as_str();
        let mut template = item.text.replace("\r\n", "\n");
        if item.label != "Emmet" {
            template = template.replace("\n    ", &format!("\n{unit}"));
        }
        let template = template.replace('\n', &format!("{eol}{prefix}"));
        let (value, fields) = expand(&template, p.r.start);
        let end = p.r.start + value.len();
        self.change(
            ctx,
            p.r,
            &value,
            fields.first().cloned().unwrap_or(end..end),
            false,
        );
        let c = &mut self.tab_mut().code;
        c.field = 0;
        c.fields = fields;
    }
    pub(crate) fn code_keys(&mut self, ctx: &egui::Context) -> bool {
        if !self.coding()
            || !ctx.memory(|m| m.has_focus(self.tab().editor_id()))
            || self.tab().multi.active()
        {
            self.code.completion = None;
            return false;
        }
        if self.emmet_key(ctx) {
            return true;
        }
        let key = |m, k| ctx.input_mut(|i| i.consume_key(m, k));
        if let Some(p) = &mut self.code.completion
            && !p.items.is_empty()
        {
            let n = p.items.len();
            if key(M::NONE, Key::ArrowDown) {
                p.follow = true;
                p.index = Some(p.index.map_or(1 % n, |v| (v + 1) % n));
                return true;
            }
            if key(M::NONE, Key::ArrowUp) {
                p.follow = true;
                p.index = Some(p.index.map_or(n - 1, |v| (v + n - 1) % n));
                return true;
            }
            let tab = !ctx.input(|i| i.modifiers.shift) && key(M::NONE, Key::Tab);
            if tab || (p.index.is_some() && key(M::NONE, Key::Enter)) {
                let index = p.index.unwrap_or(0);
                self.accept(ctx, index);
                return true;
            }
            if key(M::NONE, Key::Escape) {
                self.code.completion = None;
                return true;
            }
            if ctx.input(|i| {
                [
                    Key::ArrowLeft,
                    Key::ArrowRight,
                    Key::Home,
                    Key::End,
                    Key::Enter,
                    Key::Tab,
                    Key::Delete,
                ]
                .iter()
                .any(|k| i.key_pressed(*k))
            }) {
                self.code.completion = None;
            }
        }
        if !self.tab().code.fields.is_empty() {
            if key(M::NONE, Key::Escape) {
                self.tab_mut().code.fields.clear();
                return true;
            }
            let back = key(M::SHIFT, Key::Tab);
            if back || key(M::NONE, Key::Tab) {
                let tab = self.tab_mut();
                let c = &mut tab.code;
                c.field = if back {
                    c.field.saturating_sub(1)
                } else {
                    c.field + 1
                };
                if let Some(r) = c.fields.get(c.field).cloned()
                    && tab.doc.text.get(r.clone()).is_some()
                {
                    if r.is_empty() && c.field + 1 == c.fields.len() {
                        c.fields.clear();
                    }
                    self.select_span(ctx, r, false);
                } else {
                    self.tab_mut().code.fields.clear();
                }
                return true;
            }
        }
        if matches!(self.language(), "HTML" | "XML" | "PHP" | "Vue" | "Svelte")
            && self.editor_selection(ctx).is_empty()
            && self.desk.prefs.pairs
            && self.tab().analysis().is_none_or(|r| {
                !r.islands
                    .iter()
                    .any(|(span, _)| span.contains(&self.caret(ctx)))
            })
            && ctx.input(|i| {
                i.events
                    .iter()
                    .any(|e| matches!(e,Event::Text(t) if t==">"))
            })
        {
            let s = &self.tab().doc.text;
            let at = self.caret(ctx);
            if let Some((_, body)) = s[..at].rsplit_once('<')
                && !body.contains(['>', '<', '\n'])
                && !body.ends_with('/')
                && let Some(tag) = body.split_whitespace().next()
                && tag.starts_with(char::is_alphabetic)
                && tag
                    .chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, '-' | ':' | '_'))
                && !matches!(
                    tag.to_ascii_lowercase().as_str(),
                    "img"
                        | "link"
                        | "input"
                        | "meta"
                        | "br"
                        | "hr"
                        | "area"
                        | "base"
                        | "col"
                        | "embed"
                        | "source"
                        | "track"
                        | "wbr"
                        | "param"
                )
                && !s[at..].starts_with(&format!("</{tag}>"))
            {
                let v = format!("></{tag}>");
                ctx.input_mut(|i| i.events.retain(|e| !matches!(e,Event::Text(t) if t==">")));
                self.change(ctx, at..at, &v, at + 1..at + 1, false);
                self.code.completion = None;
                return true;
            }
        }
        false
    }
    pub(crate) fn code_input(
        &mut self,
        ctx: &egui::Context,
        pointer: Option<(usize, bool)>,
        anchor: Option<egui::Pos2>,
        changed: bool,
        response: &egui::Response,
    ) {
        if let Some((at, def)) = pointer {
            if def {
                self.code.completion = None;
                self.definition(ctx, at, false);
            } else if let Some(r) = self.tab().analysis().and_then(|v| {
                v.colors
                    .iter()
                    .find(|(r, _)| r.start == at)
                    .map(|(r, _)| r.clone())
            }) {
                self.select_span(ctx, r, false);
                self.code_tool(ctx, Tool::Color);
            } else {
                self.show_hunk(at);
            }
            return;
        }
        if response.clicked() {
            self.code.completion = None;
            self.tab_mut().code.fields.clear();
        }
        if changed {
            if !self.code.settings.disable_auto && self.tab().code.fields.is_empty() && ctx.input(|i| i.key_pressed(Key::Backspace)||i.events.iter().any(|e|matches!(e,Event::Text(t) if t.ends_with(scan::ident)||t.ends_with(['.','>',':'])))){
                self.suggest(ctx,false);
            }else{self.code.completion=None;}
        }
        let Some(anchor) = anchor.filter(|_| response.has_focus() && !self.dialog_open()) else {
            return;
        };
        let Some(p) = &mut self.code.completion else {
            self.show_signature(ctx, anchor);
            return;
        };
        if !Arc::ptr_eq(&p.source, &self.tabs[self.active].doc.text) {
            self.code.completion = None;
            return;
        }
        if p.items.is_empty() {
            self.show_signature(ctx, anchor);
            return;
        }
        let screen = ctx.content_rect();
        let focus = p.index.unwrap_or_default();
        let follow = std::mem::take(&mut p.follow);
        let pos = egui::pos2(
            anchor.x.min(screen.right() - 340.).max(0.),
            if anchor.y + 205. > screen.bottom() {
                (anchor.y - 220.).max(0.)
            } else {
                anchor.y + 4.
            },
        );
        let mut pick = None;
        egui::Area::new("code_completion".into())
            .fixed_pos(pos)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(320.);
                    if let Some(item) = p.items.get(p.index.unwrap_or_default())
                        && item.detail.contains("PHP 8.4")
                    {
                        ui.label(egui::RichText::new(&item.detail).small());
                        ui.separator();
                    }
                    let stride = 23. + ui.spacing().item_spacing.y;
                    let mut scroll = egui::ScrollArea::vertical()
                        .id_salt("code_completion_rows")
                        .max_height(stride * 7.);
                    if follow {
                        let start = focus.saturating_sub(5).min(p.items.len().saturating_sub(7));
                        scroll = scroll.vertical_scroll_offset(
                            f32::from(u16::try_from(start).unwrap_or_default()) * stride,
                        );
                    }
                    scroll.show_rows(ui, 23., p.items.len(), |ui, rows| {
                        for i in rows {
                            let item = &p.items[i];
                            let button =
                                egui::Button::new(egui::RichText::new(&item.label).monospace())
                                    .selected(focus == i)
                                    .shortcut_text(item.detail.chars().take(24).collect::<String>())
                                    .truncate();
                            if ui.add_sized([ui.available_width(), 23.], button).clicked() {
                                pick = Some(i);
                            }
                        }
                    });
                });
            });
        if let Some(i) = pick {
            self.accept(ctx, i);
        }
    }
    fn show_signature(&self, ctx: &egui::Context, anchor: egui::Pos2) {
        if self.tab().multi.active() {
            return;
        }
        let at = self.caret(ctx);
        let s = &self.tab().doc.text;
        let php = if self.language() == "PHP"
            && super::php::context("PHP", s, at, self.tab().code.report.as_deref()) == "PHP"
        {
            super::php::call(s, at)
        } else {
            None
        };
        let local = || {
            let r = self.tab().code.report.as_deref()?;
            let (before, args) =
                s[s.ceil_char_boundary(at.saturating_sub(4096))..at].rsplit_once('(')?;
            if args.contains([')', '\n']) {
                return None;
            }
            let name = &before[word(before, before.len())];
            let i = r.names.get(&scan::name_key(r.lang, name))?.1?;
            Some((r.symbols.get(i)?.detail.clone(), args.matches(',').count()))
        };
        if let Some((detail, index)) = php.or_else(local) {
            egui::Area::new("signature".into())
                .fixed_pos(anchor)
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        if let Some((name, parts)) = detail.split_once('(')
                            && let Some((params, _)) = parts.rsplit_once(')')
                        {
                            ui.set_max_width(425.);
                            ui.horizontal_wrapped(|ui| {
                                ui.monospace(format!("{name}("));
                                for (i, arg) in params.split(',').enumerate() {
                                    if i > 0 {
                                        ui.monospace(",");
                                    }
                                    if i == index {
                                        ui.colored_label(
                                            ui.visuals().hyperlink_color,
                                            egui::RichText::new(arg.trim()).strong(),
                                        );
                                    } else {
                                        ui.monospace(arg.trim());
                                    }
                                }
                                ui.monospace(")");
                            });
                        } else {
                            ui.monospace(&detail);
                        }
                    });
                });
        }
    }
}
