//! `TextEdit` owns the caret. Navigation and highlighting use the lexer for its exact document revision.
use super::{Kind, Report, RustdownApp, Span, Token, Tool, project, scan};
use std::sync::Arc;

const fn named(t: &Token) -> bool {
    matches!(
        t.kind,
        Kind::Variable | Kind::Name | Kind::Function | Kind::Property | Kind::Attribute | Kind::Tag
    )
}

fn identical(lang: &str, left: &str, right: &str) -> bool {
    left == right
        || (lang == "SQL" || lang == "PHP" && !left.starts_with('$'))
            && left.eq_ignore_ascii_case(right)
}

impl Report {
    pub(super) fn identifier(&self, at: usize) -> Option<&Token> {
        self.at(at)
            .filter(|t| named(t))
            .or_else(|| self.at(at.checked_sub(1)?).filter(|t| named(t)))
    }

    // Iterate the visible token slice only. No regex or full-document scan on caret motion.
    pub(super) fn occurrences(&self, at: usize, visible: Span) -> impl Iterator<Item = Span> + '_ {
        let token = self.identifier(at);
        let first = self.tokens.partition_point(|t| t.r.end <= visible.start);
        let end = if token.is_some() {
            self.tokens.partition_point(|t| t.r.start <= visible.end)
        } else {
            first
        };
        let lang = self.mode(at);
        self.tokens[first..end.max(first)]
            .iter()
            .filter(move |t| {
                named(t)
                    && token.is_some_and(|v| {
                        identical(lang, &self.source[v.r.clone()], &self.source[t.r.clone()])
                    })
            })
            .map(|t| t.r.clone())
    }

    /// Confine PHP variables to their enclosing function. A parameter is a
    /// declaration too, even when it has no default value.
    fn php_binding(&self, name: &str, at: usize) -> Option<Span> {
        let mut scope = self
            .tree
            .as_ref()?
            .root_node()
            .descendant_for_byte_range(at, at)?;
        while !matches!(
            scope.kind(),
            "function_definition" | "method_declaration" | "anonymous_function" | "arrow_function"
        ) {
            scope = scope.parent()?;
        }
        if let Some(params) = scope.child_by_field_name("parameters") {
            let first = self
                .tokens
                .partition_point(|t| t.r.end <= params.start_byte());
            if let Some(t) = self.tokens[first..]
                .iter()
                .take_while(|t| t.r.start < params.end_byte())
                .find(|t| t.kind == Kind::Variable && &self.source[t.r.clone()] == name)
            {
                return Some(t.r.clone());
            }
        }
        self.symbols
            .iter()
            .find(|s| s.name == name && scope.byte_range().contains(&s.r.start))
            .map(|s| s.r.clone())
    }

    pub(super) fn local_definition(&self, name: &str, at: usize) -> Option<Span> {
        let lang = self.mode(at);
        if lang == "PHP"
            && name.starts_with('$')
            && let Some(r) = self.php_binding(name, at)
        {
            return Some(r);
        }
        let mut hits = self
            .symbols
            .iter()
            .filter(|s| identical(lang, name, &s.name));
        let first = hits.next()?;
        if hits.next().is_none() {
            Some(first.r.clone())
        } else {
            None
        }
    }
}

pub(super) struct Lookup {
    tab: u64,
    text: Arc<String>,
    caret: usize,
    at: usize,
    name: String,
}

impl RustdownApp {
    pub(super) fn find_definition(&mut self, ctx: &egui::Context, at: usize, name: String) {
        if self.project_dir().is_none() {
            self.open_references(ctx, at);
            return;
        }
        self.index_project(ctx, true);
        self.code.project.lookup = Some(Lookup {
            tab: self.tab().id,
            text: self.tab().doc.text.clone(),
            caret: self.caret(ctx),
            at,
            name,
        });
    }

    pub(super) fn finish_lookup(&mut self, ctx: &egui::Context) {
        let Some(request) = self.code.project.lookup.take() else {
            return;
        };
        if self.code.window.is_some()
            || self.tab().id != request.tab
            || !Arc::ptr_eq(&request.text, &self.tab().doc.text)
            || self.caret(ctx) != request.caret
        {
            return;
        }
        let lang = self
            .tab()
            .analysis()
            .map_or_else(|| self.language(), |r| r.mode(request.at));
        let mut hits = self
            .code
            .project
            .entries
            .iter()
            .filter(|e| identical(lang, &request.name, &e.name));
        let Some(entry) = hits.next().cloned() else {
            self.open_references(ctx, request.at);
            return;
        };
        if hits.next().is_some() {
            self.code.window = Some(Tool::Workspace);
            self.code.filter = request.name;
            self.code.focused = true;
        } else {
            self.jump_entry(ctx, &entry);
        }
    }

    pub(super) fn jump_entry(&mut self, ctx: &egui::Context, entry: &project::Entry) {
        let path = entry.path.as_path();
        if self.tab().doc.path.as_deref() != Some(path) {
            self.open_from_explorer(path.to_owned());
            if !self.tab().has_path(&crate::tab::canonical_path(path)) {
                return;
            }
        }
        let text = &self.tab().doc.text;
        let start = text
            .split_inclusive('\n')
            .take(entry.line.saturating_sub(1))
            .map(str::len)
            .sum::<usize>();
        let line = text[start..].lines().next().unwrap_or_default();
        if let Some((offset, _)) = line.match_indices(&entry.name).find(|(i, _)| {
            !line[..*i].ends_with(scan::ident)
                && !line[i + entry.name.len()..].starts_with(scan::ident)
        }) {
            let pos = start + offset;
            self.select_span(ctx, pos..pos + entry.name.len(), false);
        } else {
            self.go_to_line(ctx, entry.line);
        }
    }
}
