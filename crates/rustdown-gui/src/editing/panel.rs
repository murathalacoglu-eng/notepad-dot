use super::{AppCommand, Event, Key, Options, RustdownApp, Tool, cursor, egui};
use crate::ui_style::controls::Controls as _;
fn score(query: &str, src: &str) -> Option<usize> {
    let s = src.to_lowercase();
    if query.is_empty() || s.starts_with(query) {
        return Some(0);
    }
    if s.contains(query) {
        return Some(1);
    }
    let mut iter = s.chars();
    query.chars().all(|c| iter.any(|x| x == c)).then_some(2)
}
fn section(ui: &mut egui::Ui, icon: crate::menu::Symbol, title: &str) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(18.), egui::Sense::hover());
        icon.draw(ui.painter(), rect.center(), ui.visuals().hyperlink_color);
        ui.strong(title);
    });
}

fn switch(ui: &mut egui::Ui, p: &mut Options) {
    use crate::menu::Symbol;
    section(ui, Symbol::Code, tr!("Indentation", "Girinti"));
    ui.horizontal_wrapped(|ui| {
        ui.add(egui::DragValue::new(&mut p.width).range(1..=16));
        for w in [2, 4, 8] {
            ui.selectable_value(&mut p.width, w, w.to_string());
        }
        ui.check(&mut p.tabs, "Tab");
        ui.check(&mut p.detect, tr!("Auto detect", "Otomatik algıla"));
    });
    ui.separator();
    let mut editing = |a: &mut egui::Ui| {
        section(a, Symbol::Edit, tr!("Editing", "Düzenleme"));
        a.check(&mut p.smart, tr!("Smart indent", "Akıllı girinti"));
        a.check(&mut p.home, tr!("Smart Home", "Akıllı Home"));
        a.check(
            &mut p.pairs,
            tr!("Auto pairs", "Parantez ve tırnak tamamlama"),
        );
        a.check(&mut p.lists, tr!("Continue lists", "Listeleri devam ettir"));
        a.check(
            &mut p.paste,
            tr!("Indent on paste", "Yapıştırırken girintile"),
        );
        a.check(&mut p.clipboard, Tool::Clips.label());
    };
    let mut view = |b: &mut egui::Ui| {
        section(b, Symbol::View, tr!("View", "Görünüm"));
        b.check(&mut p.highlight, tr!("Active line", "Etkin satır"));
        b.check(&mut p.numbers, tr!("Line numbers", "Satır numaraları"));
        b.check(&mut p.guides, tr!("Indent guides", "Girinti kılavuzları"));
        b.check(&mut p.spaces, tr!("Whitespace", "Boşluk işaretleri"));
        b.check(
            &mut p.brackets,
            tr!("Matching brackets", "Eşleşen parantezler"),
        );
        b.check(
            &mut p.occurrences,
            tr!("Highlight matches", "Eşleşmeleri vurgula"),
        );
        b.check(&mut p.minimap, tr!("Minimap", "Mini harita"));
    };
    if ui.available_width() < 440. {
        editing(ui);
        ui.separator();
        view(ui);
    } else {
        ui.columns(2, |cols| {
            editing(&mut cols[0]);
            view(&mut cols[1]);
        });
    }
    ui.separator();
    ui.horizontal(|ui| {
        ui.label(tr!("Column guide (0 = off)", "Sütun çizgisi (0 = kapalı)"));
        ui.add(egui::DragValue::new(&mut p.column).range(0..=500));
    });
}
impl RustdownApp {
    pub(crate) fn indent_picker(&mut self, ui: &mut egui::Ui) {
        let current = self.tab().local.indent(self.desk.prefs);
        let label = if current.tabs {
            "Tab"
        } else {
            tr!("Spaces", "Boşluk")
        };
        ui.menu_button(format!("{label} · {}", current.width), |ui| {
            let mut style = current;
            ui.horizontal(|ui| {
                for n in [2, 4, 8] {
                    ui.selectable_value(&mut style.width, n, n.to_string());
                }
                ui.add(egui::DragValue::new(&mut style.width).range(1..=16));
            });
            ui.check(&mut style.tabs, "Tab");
            if style != current {
                self.tab_mut().local.custom = Some(style);
            }
            if ui.button(tr!("Auto detect", "Otomatik algıla")).clicked() {
                self.tab_mut().local.custom = None;
                ui.close();
            }
            for tool in [Tool::ToSpaces, Tool::ToTabs, Tool::Settings] {
                if ui.button(tool.label()).clicked() {
                    self.run_tool(ui.ctx(), tool);
                    ui.close();
                }
            }
        });
        let count = self.tab().multi.count();
        if count > 1 {
            ui.strong(format!("×{count}"));
        }
    }
    fn palette(&mut self, ui: &mut egui::Ui, page: Tool) -> Option<AppCommand> {
        let mut choice = None;
        let accept = ui.input(|i| i.key_pressed(Key::Enter));
        let filter = ui.add(
            egui::TextEdit::singleline(&mut self.desk.filter)
                .desired_width(f32::INFINITY)
                .hint_text(tr!("Search", "Ara")),
        );
        if std::mem::take(&mut self.desk.focus) {
            filter.request_focus();
        }
        if filter.changed() {
            self.desk.selected = 0;
        }
        let query = self.desk.filter.trim().to_lowercase();
        let mut commands = Vec::new();
        if page == Tool::Palette {
            commands.extend(self.desk.recent.iter().cloned());
            for (_, cmd) in crate::commands::bound_shortcuts()
                .into_iter()
                .chain(crate::commands::editor_handled_shortcuts())
            {
                if !commands.contains(&cmd) {
                    commands.push(cmd);
                }
            }
            for (_, cmd) in crate::menu::EDIT_MENU_GROUPS.iter().flat_map(|v| v.iter()) {
                if !commands.contains(cmd) {
                    commands.push(cmd.clone());
                }
            }
        }
        for &t in Tool::ALL {
            if page == Tool::Transforms && (t as usize) < Tool::Upper as usize {
                continue;
            }
            let cmd = AppCommand::Tool(t);
            if !commands.contains(&cmd) {
                commands.push(cmd);
            }
        }
        let mut list: Vec<_> = commands
            .into_iter()
            .filter_map(|cmd| {
                let label = crate::shortcuts::name(&cmd);
                if label == "—" || cmd == AppCommand::Tool(Tool::Palette) {
                    return None;
                }
                let value = if let AppCommand::Tool(t) = cmd {
                    let (en, tr) = t.names();
                    [en, tr, label]
                        .into_iter()
                        .filter_map(|s| score(&query, s))
                        .min()
                } else {
                    score(&query, label)
                }?;
                Some((value, label, cmd))
            })
            .collect();
        list.sort_by_key(|row| row.0);
        let moved = ui.input(|i| i.key_pressed(Key::ArrowDown) || i.key_pressed(Key::ArrowUp));
        if moved {
            if ui.input(|i| i.key_pressed(Key::ArrowDown)) {
                self.desk.selected += 1;
            } else {
                self.desk.selected = self.desk.selected.saturating_sub(1);
            }
        }
        self.desk.selected = self.desk.selected.min(list.len().saturating_sub(1));
        let current = list.get(self.desk.selected).map(|v| &v.2);
        if page == Tool::Transforms
            || matches!(current,Some(AppCommand::Tool(t)) if (*t as usize)>=Tool::Upper as usize)
        {
            ui.horizontal_wrapped(|ui| {
                let label = if self.editor_selection(ui.ctx()).is_empty() {
                    tr!("Entire document", "Tüm belge")
                } else {
                    tr!("Selection", "Seçim")
                };
                ui.colored_label(ui.visuals().hyperlink_color, label);
                ui.add(
                    egui::TextEdit::singleline(&mut self.desk.argument)
                        .hint_text(tr!(
                            "Prefix, suffix or delimiter",
                            "Ön ek, son ek veya ayraç"
                        ))
                        .char_limit(1024),
                );
            });
        }
        ui.separator();
        egui::ScrollArea::vertical()
            .max_height((ui.ctx().content_rect().height() * 0.53).clamp(120., 450.))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                for (i, (_, label, cmd)) in list.into_iter().enumerate() {
                    let selected = i == self.desk.selected;
                    let hint = self
                        .shortcuts
                        .shortcut_for(&cmd)
                        .map(|k| crate::shortcuts::display(ui.ctx(), k))
                        .unwrap_or_default();
                    let response = ui.add_sized(
                        [ui.available_width(), 29.],
                        egui::Button::new(label)
                            .shortcut_text(hint)
                            .selected(selected),
                    );
                    if selected && (moved || filter.changed()) {
                        response.scroll_to_me(None);
                    }
                    if response.clicked() || accept && selected {
                        choice = Some(cmd);
                    }
                }
            });
        choice
    }
    pub(crate) fn show_desk(&mut self, ctx: &egui::Context) {
        self.finish_tool(ctx);
        let Some(page) = self.desk.page else {
            if self.mode.uses_editor() && ctx.memory(|m| m.has_focus(self.tab().editor_id())) {
                let now = (self.tab().id, cursor(ctx, self.tab()).primary.index);
                if let Some(old) = self.desk.observed.replace(now)
                    && (old.0 != now.0
                        || old.1.abs_diff(now.1) > 4
                        || ctx.input(|i| i.pointer.any_pressed()) && old != now)
                {
                    if self.desk.back.len() >= 200 {
                        self.desk.back.remove(0);
                    }
                    self.desk.back.push(old);
                    self.desk.forward.clear();
                }
            }
            return;
        };
        let mut open = true;
        let mut command = None;
        let mut done = ctx.input(|i| i.key_pressed(Key::Escape));
        let mut save = false;
        egui::Window::new(page.label())
            .id(egui::Id::new(("desk", page as u8)))
            .default_width(528.)
            .default_pos(ctx.content_rect().center_top() + egui::vec2(-264., 78.))
            .collapsible(false)
            .open(&mut open)
            .show(ctx, |ui| {
                crate::dialog::form(ui);
                ui.set_min_width((ctx.content_rect().width() - 50.).clamp(180., 470.));
                ui.spacing_mut().item_spacing = egui::vec2(7., 6.);
                match page {
                    Tool::Settings => {
                        ui.spacing_mut().interact_size.y = crate::ui_style::controls::FORM;
                        egui::ScrollArea::vertical()
                            .max_height((ctx.content_rect().height() - 205.).max(100.))
                            .show(ui, |ui| switch(ui, &mut self.desk.prefs));
                        if !self.desk.prefs.clipboard {
                            self.desk.clips.clear();
                        }
                        ui.separator();
                        if crate::ui_style::fluent::primary(ui, tr!("Save", "Kaydet"), true, false)
                        {
                            save = true;
                            done = true;
                        }
                    }
                    Tool::Clips => {
                        if self.desk.prefs.clipboard {
                            let mut pick = None;
                            egui::ScrollArea::vertical()
                                .max_height(320.)
                                .show(ui, |ui| {
                                    for clip in &self.desk.clips {
                                        if ui
                                            .button(clip.chars().take(70).collect::<String>())
                                            .clicked()
                                        {
                                            pick = Some(clip.clone());
                                        }
                                    }
                                });
                            if let Some(text) = pick {
                                self.queue_editor_event(ctx, Event::Paste(text));
                                done = true;
                            }
                            if ui.button(tr!("Clear", "Temizle")).clicked() {
                                self.desk.clips.clear();
                            }
                        } else if ui.button(Tool::Settings.label()).clicked() {
                            command = Some(AppCommand::Tool(Tool::Settings));
                        }
                    }
                    Tool::Marks => {
                        let mut jump = None;
                        let mut rows = String::new();
                        egui::ScrollArea::vertical()
                            .max_height(320.)
                            .show(ui, |ui| {
                                for (i, row) in self.tab().doc.text.lines().enumerate() {
                                    if self.tab().local.marks.binary_search(&(i + 1)).is_ok() {
                                        if ui
                                            .button(format!(
                                                "{}  {}",
                                                i + 1,
                                                row.chars().take(64).collect::<String>()
                                            ))
                                            .clicked()
                                        {
                                            jump = Some(i + 1);
                                        }
                                        rows.push_str(row);
                                        rows.push_str(self.tab().doc.line_ending.as_str());
                                    }
                                }
                            });
                        if let Some(n) = jump {
                            self.go_to_line(ctx, n);
                            done = true;
                        }
                        ui.horizontal(|ui| {
                            if ui.button(tr!("Copy", "Kopyala")).clicked() {
                                ctx.copy_text(rows.clone());
                            }
                            if ui.button(tr!("New tab", "Yeni sekme")).clicked() {
                                self.results_tab(ctx, &rows);
                                done = true;
                            }
                            if ui.button(tr!("Clear", "Temizle")).clicked() {
                                self.tab_mut().local.marks.clear();
                            }
                        });
                    }
                    Tool::Advanced => {
                        done |= self.advanced_search(ui);
                    }
                    _ => command = self.palette(ui, page),
                }
            });
        if !open || done || command.is_some() {
            if page == Tool::Settings {
                save = true;
            }
            if page == Tool::Advanced {
                self.desk.search.stop();
            }
            self.desk.page = None;
            self.focus_editor = true;
            if save {
                self.save_preferences();
            }
        }
        if let Some(cmd) = command {
            self.desk.recent.retain(|v| *v != cmd);
            self.desk.recent.insert(0, cmd.clone());
            self.desk.recent.truncate(8);
            self.execute(cmd, ctx);
        }
    }
    pub(super) fn results_tab(&mut self, ctx: &egui::Context, s: &str) {
        self.new_tab();
        self.change(ctx, 0..0, s, 0..0, false);
    }
}
