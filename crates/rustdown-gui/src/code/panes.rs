//! The focused side is the regular editor. The other side borrows its tab's
//! immutable text and only lays out visible rows. No shadow history or file.
use super::{Arc, RustdownApp, scan};
pub(super) struct Pair {
    pinned: u64,
    other: u64,
    vertical: bool,
    lines: Vec<usize>,
    source: std::sync::Weak<String>,
}
impl super::Code {
    pub(crate) const fn pair_visible(&self) -> bool {
        self.pair.is_some()
    }
}
impl RustdownApp {
    pub(super) fn pane_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button(tr!("Split", "Böl"), |ui| {
            for (vertical, title) in [
                (true, tr!("Split right", "Sağa böl")),
                (false, tr!("Split down", "Aşağı böl")),
            ] {
                if ui.button(title).clicked() {
                    self.tab_mut().temporary = false;
                    let pinned = self.tab().id;
                    let other = self
                        .tabs
                        .iter()
                        .filter(|t| t.id != pinned && t.text_editor() && t.mode.uses_editor())
                        .map(|t| t.id)
                        .next()
                        .unwrap_or(pinned);
                    self.code.pair = Some(Pair {
                        pinned,
                        other,
                        vertical,
                        lines: vec![],
                        source: std::sync::Weak::new(),
                    });
                    ui.close();
                }
            }
            if self.code.pair.is_some() && ui.button(tr!("Close", "Kapat")).clicked() {
                self.code.pair = None;
                ui.close();
            }
        });
    }
    pub(crate) fn show_code_pair(&mut self, ctx: &egui::Context, frame: egui::Frame) {
        let Some(mut pair) = self.code.pair.take() else {
            return;
        };
        let active = self.tab().id;
        if self.tab_index(pair.pinned).is_none() {
            return;
        }
        if active != pair.pinned {
            pair.other = active;
        }
        let flip = active != pair.pinned;
        let shown = if flip { pair.pinned } else { pair.other };
        let Some(index) = self.tab_index(shown) else {
            return;
        };
        let tab = &self.tabs[index];
        if !tab.text_editor() || !tab.mode.uses_editor() {
            return;
        }
        let text = &tab.doc.text;
        if !pair.source.ptr_eq(&Arc::downgrade(text)) {
            pair.lines = scan::line_starts(text);
            pair.source = Arc::downgrade(text);
        }
        let mut close = false;
        let mut jump = None;
        let mut draw = |ui: &mut egui::Ui| {
            ui.horizontal(|ui| {
                close = ui
                    .button("×")
                    .on_hover_text(tr!("Close", "Kapat"))
                    .clicked();
                crate::ui_style::controls::Choice::from_id_salt("paired-document")
                    .selected_text(tab.title().as_ref())
                    .width((ui.available_width() - 12.).max(70.))
                    .show_ui(ui, |ui| {
                        for t in &self.tabs {
                            if t.text_editor()
                                && t.mode.uses_editor()
                                && ui
                                    .selectable_label(t.id == shown, t.title().as_ref())
                                    .clicked()
                            {
                                if flip {
                                    pair.pinned = t.id;
                                } else {
                                    pair.other = t.id;
                                }
                            }
                        }
                    });
            });
            ui.separator();
            let height = ui.text_style_height(&egui::TextStyle::Monospace);
            egui::ScrollArea::both()
                .id_salt(("pair", shown))
                .auto_shrink([false, false])
                .show_rows(ui, height, pair.lines.len(), |ui, rows| {
                    for row in rows {
                        let start = pair.lines[row];
                        let end = pair.lines.get(row + 1).copied().unwrap_or(text.len());
                        let s = text[start..end].trim_end_matches(['\r', '\n']);
                        let short = if s.len() > 5000 {
                            &s[..s.floor_char_boundary(5000)]
                        } else {
                            s
                        };
                        let label =
                            egui::RichText::new(format!("{:>4}  {short}", row + 1)).monospace();
                        if ui
                            .add(
                                egui::Label::new(label)
                                    .extend()
                                    .selectable(false)
                                    .sense(egui::Sense::click()),
                            )
                            .clicked()
                        {
                            jump = Some(start);
                        }
                    }
                });
        };
        if pair.vertical {
            let split = crate::split::remember(ctx, if flip { "pair-left" } else { "pair-right" });
            let p = if flip {
                egui::SidePanel::left(split.id)
            } else {
                egui::SidePanel::right(split.id)
            };
            p.min_width(140.)
                .default_width(ctx.available_rect().width() * 0.5)
                .resizable(true)
                .frame(frame)
                .show(ctx, &mut draw);
        } else {
            let split = crate::split::remember(ctx, if flip { "pair-top" } else { "pair-bottom" });
            let p = if flip {
                egui::TopBottomPanel::top(split.id)
            } else {
                egui::TopBottomPanel::bottom(split.id)
            };
            p.min_height(90.)
                .default_height(ctx.available_rect().height() * 0.5)
                .resizable(true)
                .frame(frame)
                .show(ctx, &mut draw);
        }
        if !close {
            self.code.pair = Some(pair);
        }
        if let Some(at) = jump {
            self.activate_tab(index);
            self.select_span(ctx, at..at, false);
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn two_views_follow_tab_edits_and_close() {
        let (mut app, ctx) = crate::code::tests::editor("JavaScript", "const a=1;");
        let pinned = app.tab().id;
        app.new_tab();
        app.choose_language(Some("JavaScript"));
        let other = app.tab().id;
        app.tab_mut().doc.text = Arc::new("let b=1;\nlet c=3;".into());
        let draw = |app: &mut RustdownApp| {
            let _ = ctx.run(crate::diagnostics::diagnostics_raw_input(), |ctx| {
                app.show_content_panels(ctx);
            });
        };
        for vertical in [true, false] {
            app.activate_tab(0);
            app.code.pair = Some(Pair {
                pinned,
                other,
                vertical,
                lines: vec![],
                source: std::sync::Weak::new(),
            });
            draw(&mut app);
            assert_eq!(app.code.pair.as_ref().map(|p| p.lines.len()), Some(2));
            app.activate_tab(1);
            draw(&mut app);
            assert_eq!(app.code.pair.as_ref().map(|p| p.lines.len()), Some(1));
        }
        app.close_tab_now(0);
        draw(&mut app);
        assert!(!app.code.pair_visible());
        assert_eq!(app.tab().doc.text.as_str(), "let b=1;\nlet c=3;");
    }
}
