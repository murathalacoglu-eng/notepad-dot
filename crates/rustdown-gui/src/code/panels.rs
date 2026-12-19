use super::{Arc, Key, RustdownApp, Span, Tool, input, language, scan};
pub(super) struct Review {
    pub id: u64,
    pub old: Arc<String>,
    pub r: Span,
    pub new: String,
    pub diff: Vec<scan::Hunk>,
}
impl Review {
    pub fn new(id: u64, old: Arc<String>, r: Span, new: String) -> Self {
        let mut diff = scan::diff(&old[r.clone()], &new);
        if diff.is_empty() {
            diff.push(scan::Hunk {
                old: 0..r.len(),
                new: 0..new.len(),
                line: 1,
            });
        }
        Self {
            id,
            old,
            r,
            new,
            diff,
        }
    }
}
fn sample(s: &str) -> String {
    s.chars().take(2000).collect()
}
impl RustdownApp {
    pub(crate) fn language_picker(&mut self, ui: &mut egui::Ui) {
        let lang = self.language();
        let mut choice = None;
        ui.menu_button(
            if lang == "Text" {
                tr!("Text", "Metin")
            } else {
                lang
            },
            |ui| {
                ui.set_min_width(180.);
                if ui.button(tr!("Auto detect", "Otomatik algıla")).clicked() {
                    choice = Some(None);
                    ui.close();
                }
                let key = self.tab().key();
                if !key.is_empty()
                    && ui
                        .button(format!("{} · {key}", tr!("Remember", "Hatırla")))
                        .clicked()
                {
                    self.code
                        .settings
                        .associations
                        .insert(key.clone(), lang.into());
                    self.save_preferences();
                    ui.close();
                }
                if self.code.settings.associations.contains_key(&key)
                    && ui.button(tr!("Reset", "Sıfırla")).clicked()
                {
                    self.code.settings.associations.remove(&key);
                    self.save_preferences();
                    choice = Some(None);
                    ui.close();
                }
                ui.separator();
                egui::ScrollArea::vertical()
                    .max_height(290.)
                    .show(ui, |ui| {
                        for &(name, _) in language::LANGS {
                            if ui.selectable_label(lang == name, name).clicked() {
                                choice = Some(Some(name));
                                ui.close();
                            }
                        }
                    });
                ui.separator();
                let mut update = false;
                update |= ui
                    .checkbox(
                        &mut self.code.settings.disable_auto,
                        tr!("Manual suggestions", "Elle öneri"),
                    )
                    .changed();
                update |= ui
                    .checkbox(
                        &mut self.code.settings.hide_numbers,
                        tr!("Hide line numbers", "Satır numaralarını gizle"),
                    )
                    .changed();
                update |= ui
                    .checkbox(
                        &mut self.code.settings.hide_path,
                        tr!("Hide breadcrumbs", "Konum çubuğunu gizle"),
                    )
                    .changed();
                if update {
                    self.save_preferences();
                }
            },
        );
        if let Some(lang) = choice {
            self.choose_language(lang);
            if !self.mode.uses_editor() {
                self.mode = crate::Mode::Raw;
            }
        }
        if self.coding() {
            let count =
                self.tab().analysis().map_or(0, |r| r.errors.len()) + self.service_errors().len();
            if ui
                .selectable_label(self.code.dock == Some(Tool::Problems), format!("⚠ {count}"))
                .on_hover_text(Tool::Problems.label())
                .clicked()
            {
                self.code_tool(ui.ctx(), Tool::Problems);
            }
        }
    }
    pub(crate) fn code_panels(&mut self, ctx: &egui::Context) {
        if !self.coding() || self.focus_mode || !self.mode.uses_editor() {
            return;
        }
        let mut action = None;
        let mut jump = None;
        let report = self
            .tab()
            .code
            .report
            .clone()
            .filter(|r| Arc::ptr_eq(&r.source, &self.tab().doc.text));
        if let Some(page) = self.code.dock {
            egui::TopBottomPanel::bottom("code-dock")
                .resizable(true)
                .default_height(145.)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        for tool in [Tool::Problems, Tool::Changes] {
                            if ui.selectable_label(tool == page, tool.label()).clicked() {
                                self.code.dock = Some(tool);
                            }
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("×").clicked() {
                                self.code.dock = None;
                            }
                        });
                    });
                    ui.separator();
                    let mut n = 0;
                    egui::ScrollArea::both().show(ui, |ui| {
                        if page == Tool::Problems {
                            for issue in report
                                .iter()
                                .flat_map(|r| r.errors.iter())
                                .chain(self.service_errors().iter())
                            {
                                n += 1;
                                let icon = match issue.severity {
                                    1 => "×",
                                    2 => "△",
                                    _ => "i",
                                };
                                if ui
                                    .selectable_label(
                                        false,
                                        format!(
                                            "{icon}    {}   {}:{}    {}",
                                            self.tab().title(),
                                            issue.line,
                                            issue.col,
                                            issue.message
                                        ),
                                    )
                                    .clicked()
                                {
                                    jump = Some(issue.r.clone());
                                }
                            }
                        } else if let Some(r) = &report {
                            for h in &r.changes {
                                n += 1;
                                let old = sample(&r.base[h.old.clone()]);
                                let new = sample(&r.source[h.new.clone()]);
                                ui.horizontal(|ui| {
                                    if ui.link(format!("L{}", h.line)).clicked() {
                                        jump = Some(h.new.clone());
                                    }
                                    if ui
                                        .small_button("↶")
                                        .on_hover_text(tr!("Undo", "Geri al"))
                                        .clicked()
                                    {
                                        self.show_hunk(h.new.start);
                                    }
                                    ui.monospace(format!(
                                        "− {}    + {}",
                                        old.lines().next().unwrap_or_default(),
                                        new.lines().next().unwrap_or_default()
                                    ));
                                });
                            }
                        }
                        if n == 0 {
                            ui.weak(if report.is_some() {
                                tr!("No results", "Sonuç yok")
                            } else {
                                "…"
                            });
                        }
                    });
                });
        }
        if self.code.symbols {
            egui::SidePanel::left("symbols")
                .resizable(true)
                .default_width(195.)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.strong(Tool::Symbols.label());
                        if ui.small_button("×").clicked() {
                            self.code.symbols = false;
                        }
                    });
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        if let Some(r) = &report {
                            for sym in &r.symbols {
                                if ui
                                    .selectable_label(
                                        false,
                                        format!(
                                            "{}  {}   {}",
                                            if sym.class { "◇" } else { "ƒ" },
                                            sym.name,
                                            sym.line
                                        ),
                                    )
                                    .on_hover_text(&sym.detail)
                                    .clicked()
                                {
                                    jump = Some(sym.r.clone());
                                }
                            }
                        }
                    });
                });
        }
        if !self.code.settings.hide_path {
            egui::TopBottomPanel::top("code-path").show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.menu_button(
                        egui::RichText::new("</>")
                            .monospace()
                            .strong()
                            .color(ui.visuals().hyperlink_color),
                        |ui| {
                            self.pane_menu(ui);
                            for &t in &Tool::ALL[..Tool::Palette as usize] {
                                let hint = self
                                    .shortcuts
                                    .shortcut_for(&crate::AppCommand::Tool(t))
                                    .map(|k| crate::shortcuts::display(ctx, k))
                                    .unwrap_or_default();
                                if ui
                                    .add(egui::Button::new(t.label()).shortcut_text(hint))
                                    .clicked()
                                {
                                    action = Some(t);
                                    ui.close();
                                }
                            }
                        },
                    );
                    let shortcut = self
                        .shortcuts
                        .shortcut_for(&crate::AppCommand::FormatDocument)
                        .map(|key| crate::shortcuts::display(ctx, key))
                        .unwrap_or_default();
                    if ui
                        .button("{ }")
                        .on_hover_text(format!("{}   {shortcut}", Tool::FormatCode.label()))
                        .clicked()
                    {
                        action = Some(Tool::FormatCode);
                    }
                    if ui
                        .selectable_label(self.code.symbols, "ƒ")
                        .on_hover_text(Tool::Symbols.label())
                        .clicked()
                    {
                        self.code.symbols = !self.code.symbols;
                    }
                    if let Some(name) = self
                        .tab()
                        .code_path()
                        .and_then(std::path::Path::parent)
                        .and_then(std::path::Path::file_name)
                    {
                        if ui
                            .link(name.to_string_lossy())
                            .on_hover_text(Tool::Workspace.label())
                            .clicked()
                        {
                            action = Some(Tool::Workspace);
                        }
                        ui.weak("›");
                    }
                    if ui.link(self.tab().title()).clicked() {
                        action = Some(Tool::Symbols);
                    }
                    if let Some(r) = &report {
                        if r.reduced {
                            ui.weak(tr!("Reduced analysis", "Sınırlı analiz"));
                        } else {
                            let at = self.caret(ctx);
                            let n = r.symbols.partition_point(|s| s.r.start <= at);
                            for class in [true, false] {
                                if let Some(sym) = r.symbols[..n].iter().rev().find(|s| {
                                    s.class == class
                                        && s.scope.as_ref().is_some_and(|span| span.contains(&at))
                                }) {
                                    ui.weak("›");
                                    if ui.link(&sym.name).on_hover_text(&sym.detail).clicked() {
                                        jump = Some(sym.r.clone());
                                    }
                                }
                            }
                        }
                    } else {
                        ui.spinner();
                    }
                    if self.tab().doc.dirty
                        && ui
                            .small_button("±")
                            .on_hover_text(Tool::Changes.label())
                            .clicked()
                    {
                        action = Some(Tool::Changes);
                    }
                    if self.language() == "SQL" {
                        egui::ComboBox::from_id_salt("dialect")
                            .selected_text(
                                ["SQL", "MySQL", "PostgreSQL", "SQLite", "T-SQL"]
                                    [self.tab().code.dialect],
                            )
                            .show_ui(ui, |ui| {
                                for (i, label) in ["SQL", "MySQL", "PostgreSQL", "SQLite", "T-SQL"]
                                    .iter()
                                    .enumerate()
                                {
                                    ui.selectable_value(
                                        &mut self.tab_mut().code.dialect,
                                        i,
                                        *label,
                                    );
                                }
                            });
                    }
                    if self.tab().code.draft.is_some() && ui.button(Tool::Apply.label()).clicked() {
                        action = Some(Tool::Apply);
                    }
                    if !self.code.info.is_empty() {
                        ui.weak(&self.code.info);
                    }
                });
            });
        }
        if let Some(t) = action {
            self.code_tool(ctx, t);
        }
        if let Some(r) = jump {
            self.select_span(ctx, r, false);
        }
    }
    pub(super) fn show_hunk(&mut self, at: usize) {
        if let Some(r) = self.tab().analysis()
            && let Some(h) = r.changes.iter().find(|h| h.new.start == at)
        {
            self.review(
                self.tab().id,
                r.source.clone(),
                h.new.clone(),
                r.base[h.old.clone()].to_owned(),
            );
        }
    }
    pub(super) fn review(&mut self, id: u64, old: Arc<String>, r: Span, new: String) {
        self.code.related.clear();
        self.code.review = Some(Review::new(id, old, r, new));
        self.code.window = Some(Tool::Changes);
    }
    pub(super) fn definition(&mut self, ctx: &egui::Context, at: usize, peek: bool) {
        if !peek && self.ask_service(ctx, Tool::Definition, at) {
            return;
        }
        let s = &self.tabs[self.active].doc.text;
        let name = &s[input::word(s, at)];
        if name.is_empty() {
            return;
        }
        if let Some(r) = self.tabs[self.active].analysis() {
            let mut matches = r.symbols.iter().filter(|s| s.name == name);
            if let Some(sym) = matches.next()
                && matches.next().is_none()
            {
                if peek {
                    self.code.window = Some(Tool::Peek);
                    self.code.value = s[r.lines[sym.line - 1]
                        ..r.lines.get(sym.line + 6).copied().unwrap_or(s.len())]
                        .chars()
                        .take(2500)
                        .collect();
                    self.code.target = Some((self.tab().id, s.clone(), sym.r.clone()));
                } else {
                    self.select_span(ctx, sym.r.clone(), false);
                }
                return;
            }
        }
        self.open_symbols(ctx, true, name.to_owned());
    }
    pub(crate) fn code_tool(&mut self, ctx: &egui::Context, tool: Tool) {
        if tool == Tool::FormatCode {
            self.smart_format(ctx, false);
            return;
        }
        if !self.coding() && !matches!(tool, Tool::Workspace | Tool::SqlView) {
            return;
        }
        let at = self.caret(ctx);
        match tool {
            Tool::Problems | Tool::Changes => {
                self.code.dock = (self.code.dock != Some(tool)).then_some(tool);
            }
            Tool::Symbols | Tool::Workspace => {
                self.open_symbols(ctx, tool == Tool::Workspace, String::new());
            }
            Tool::References => self.open_references(ctx, at),
            Tool::Definition | Tool::Peek => self.definition(ctx, at, tool == Tool::Peek),
            Tool::Complete => {
                self.suggest(ctx, true);
                self.focus_editor = true;
            }
            Tool::NextError | Tool::PrevError | Tool::Fix => {
                let diagnostics = self.service_errors();
                let mut errors: Vec<_> = self
                    .tab()
                    .analysis()
                    .into_iter()
                    .flat_map(|r| r.errors.iter())
                    .chain(diagnostics.iter())
                    .collect();
                errors.sort_by_key(|p| p.r.start);
                let next = match tool {
                    Tool::PrevError => errors
                        .iter()
                        .rev()
                        .find(|e| e.r.start < at)
                        .or_else(|| errors.last()),
                    Tool::Fix => errors.iter().find(|e| e.r.start <= at && e.r.end >= at),
                    _ => errors
                        .iter()
                        .find(|e| e.r.start > at)
                        .or_else(|| errors.first()),
                };
                if tool == Tool::Fix {
                    if let Some(p) = next
                        && let Some(value) = &p.fix
                    {
                        self.review(
                            self.tab().id,
                            self.tab().doc.text.clone(),
                            p.r.clone(),
                            value.clone(),
                        );
                    } else if !self.ask_service(ctx, tool, at) {
                        self.code.dock = Some(Tool::Problems);
                    }
                } else if let Some(p) = next {
                    self.select_span(ctx, p.r.clone(), false);
                } else {
                    self.code.dock = Some(Tool::Problems);
                }
            }
            Tool::Extract => {
                let r = self.span_at_caret(ctx);
                if r.is_empty() {
                    self.notify(ctx, tr!("Select text", "Metin seçin"));
                    return;
                }
                let old = self.tab().doc.text.clone();
                let id = self.tab().id;
                let lang = self.language();
                let eol = self.tab().doc.line_ending;
                self.new_tab();
                self.tab_mut().doc.line_ending = eol;
                self.choose_language(Some(lang));
                self.change(ctx, 0..0, &old[r.clone()], 0..0, false);
                self.tab_mut().code.draft = Some((id, old, r));
            }
            Tool::Apply => {
                if let Some((id, old, r)) = self.tab().code.draft.clone() {
                    self.review(id, old, r, self.tab().doc.text.as_ref().clone());
                }
            }
            Tool::Color | Tool::Rename | Tool::SqlView | Tool::Service | Tool::Runner => {
                let s = &self.tabs[self.active].doc.text;
                let mut r = self.span_at_caret(ctx);
                if r.is_empty() {
                    r = if tool == Tool::SqlView {
                        0..s.len()
                    } else {
                        input::word(s, at)
                    };
                }
                if tool == Tool::Color
                    && let Some((span, _)) = self.tabs[self.active]
                        .analysis()
                        .and_then(|v| v.colors.iter().find(|(span, _)| span.contains(&at)))
                {
                    r = span.clone();
                }
                if tool == Tool::Color && s[..r.start].ends_with('#') {
                    r.start -= 1;
                }
                self.code.value = match tool {
                    Tool::Runner => self
                        .project_dir()
                        .and_then(|d| self.code.settings.runners.get(&d).cloned())
                        .unwrap_or_default(),
                    Tool::Service => String::new(),
                    _ => s[r.clone()].to_owned(),
                };
                self.code.target = Some((self.tab().id, s.clone(), r));
                self.code.window = Some(tool);
                self.code.focused = true;
            }
            _ => {}
        }
    }
    pub(crate) fn code_windows(&mut self, ctx: &egui::Context) {
        let Some(tool) = self.code.window else {
            return;
        };
        let mut open = true;
        let mut done = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape));
        egui::Window::new(tool.label())
            .open(&mut open)
            .id(egui::Id::new(("code-dialog", tool)))
            .default_width(540.)
            .collapsible(false)
            .show(ctx, |ui| {
                let available = ui.ctx().content_rect().height() * 0.6;
                ui.set_max_height(available);
                match tool {
                    Tool::Symbols | Tool::Workspace => {
                        done |= self.symbols_window(ui, tool == Tool::Workspace);
                    }
                    Tool::References => done |= self.symbols_window(ui, true),
                    Tool::Changes => {
                        if let Some(review) = &self.code.review {
                            let batch = std::iter::once(review).chain(self.code.related.iter());
                            let valid = batch.clone().all(|item| {
                                self.tab_index(item.id)
                                    .is_some_and(|i| Arc::ptr_eq(&self.tabs[i].doc.text, &item.old))
                            });
                            if !valid {
                                ui.colored_label(
                                    ui.visuals().error_fg_color,
                                    tr!("Source changed", "Kaynak değişti"),
                                );
                            }
                            egui::ScrollArea::both()
                                .max_height((available - 60.).max(80.))
                                .show(ui, |ui| {
                                    for row in batch {
                                        if let Some(i) = self.tab_index(row.id) {
                                            ui.strong(self.tabs[i].title());
                                        }
                                        let old = &row.old[row.r.clone()];
                                        for h in &row.diff {
                                            ui.weak(format!("L{}", h.line));
                                            ui.colored_label(
                                                ui.visuals().error_fg_color,
                                                format!("− {}", sample(&old[h.old.clone()])),
                                            );
                                            ui.colored_label(
                                                ui.visuals().hyperlink_color,
                                                format!("+ {}", sample(&row.new[h.new.clone()])),
                                            );
                                        }
                                        ui.separator();
                                    }
                                });
                            if ui
                                .add_enabled(valid, egui::Button::new(tr!("Apply", "Uygula")))
                                .clicked()
                                && let Some(primary) = self.code.review.take()
                            {
                                for item in std::mem::take(&mut self.code.related)
                                    .into_iter()
                                    .chain(std::iter::once(primary))
                                {
                                    if let Some(i) = self.tab_index(item.id) {
                                        self.activate_tab(i);
                                        let a = item.r.start;
                                        self.change(
                                            ctx,
                                            item.r,
                                            &item.new,
                                            a..a + item.new.len(),
                                            false,
                                        );
                                    }
                                }
                                done = true;
                            }
                        }
                    }
                    Tool::Peek => {
                        ui.code(&self.code.value);
                        if ui.button(Tool::Definition.label()).clicked()
                            && let Some((_, _, r)) = &self.code.target
                        {
                            self.select_span(ctx, r.clone(), false);
                            done = true;
                        }
                    }
                    Tool::Service => done |= self.server_window(ui),
                    Tool::Runner => done |= self.runner_window(ui),
                    Tool::SqlView => {
                        let report = self.code.sql.get_or_insert_with(|| {
                            scan::Report::sql_preview(sample(&self.code.value))
                        });
                        let mut sections = crate::editor::raw_sections(ui.style(), &report.source);
                        super::colorize(&mut sections, &report.tokens, ui.visuals().dark_mode);
                        egui::ScrollArea::both()
                            .max_height(available)
                            .show(ui, |ui| {
                                ui.label(egui::text::LayoutJob {
                                    text: report.source.as_ref().clone(),
                                    sections,
                                    ..Default::default()
                                })
                            });
                    }
                    Tool::Color | Tool::Rename => {
                        if let Some((id, s, r)) = self.code.target.clone()
                            && id == self.tab().id
                            && Arc::ptr_eq(&s, &self.tab().doc.text)
                        {
                            ui.monospace(sample(&s[r.clone()]));
                            if tool == Tool::Color
                                && let Some(mut c) = super::colors::parse(&self.code.value)
                                && ui.color_edit_button_srgba(&mut c).changed()
                            {
                                self.code.value = super::colors::format(c, &self.code.value);
                            }
                            let resp = ui.text_edit_singleline(&mut self.code.value);
                            if std::mem::take(&mut self.code.focused) {
                                resp.request_focus();
                            }
                            let paired = (tool == Tool::Rename)
                                .then(|| self.tab().analysis()?.paired_tag(&r))
                                .flatten();
                            if tool == Tool::Rename
                                && self.code.service.is_none()
                                && paired.is_none()
                            {
                                ui.weak(tr!("Only this selection", "Yalnızca bu seçim"));
                            }
                            if (ui
                                .button(tr!("Preview changes", "Değişiklikleri önizle"))
                                .clicked()
                                || resp.lost_focus() && ctx.input(|i| i.key_pressed(Key::Enter)))
                                && !r.is_empty()
                            {
                                if let Some(other) = paired {
                                    let (first, last) = if other.start < r.start {
                                        (other, r)
                                    } else {
                                        (r, other)
                                    };
                                    let new = format!(
                                        "{}{}{}",
                                        self.code.value,
                                        &s[first.end..last.start],
                                        self.code.value
                                    );
                                    self.review(id, s, first.start..last.end, new);
                                } else if tool == Tool::Rename && self.code.service.is_some() {
                                    done = self.ask_service(ctx, tool, r.start);
                                } else {
                                    self.review(id, s, r, self.code.value.clone());
                                }
                            }
                        } else {
                            done = true;
                        }
                    }
                    _ => done = true,
                }
            });
        if (!open || done) && self.code.window == Some(tool) {
            self.code.window = None;
            self.code.review = None;
            self.code.related.clear();
            self.code.sql = None;
            self.code.target = None;
            self.code.project = super::project::Index::default();
            self.focus_editor = true;
        }
    }
    fn runner_window(&mut self, ui: &mut egui::Ui) -> bool {
        let Some(dir) = self.project_dir() else {
            ui.weak(tr!("Open folder", "Klasör aç"));
            return false;
        };
        ui.monospace(dir.display().to_string());
        ui.text_edit_singleline(&mut self.code.value);
        if ui.button(tr!("Save", "Kaydet")).clicked() {
            self.code
                .settings
                .runners
                .insert(dir.clone(), self.code.value.clone());
            self.save_preferences();
        }
        #[cfg(windows)]
        {
            if ui
                .add_enabled(
                    !self.code.value.trim().is_empty(),
                    egui::Button::new(tr!("Run", "Çalıştır")),
                )
                .clicked()
            {
                self.run_profile(ui.ctx(), dir, &self.code.value.clone());
                return true;
            }
            if ui.button(tr!("Stop", "Durdur")).clicked() {
                self.stop_profile();
            }
        }
        false
    }
}
