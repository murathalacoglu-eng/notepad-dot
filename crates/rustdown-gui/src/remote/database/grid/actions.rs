//! Grid shortcuts and menus share the same operations.
use super::*;
use crate::menu::Symbol as S;

impl Browser {
    pub(super) fn copy_record(&self, ui: &Ui, row: usize, headers: bool) {
        let visible = self.visible_cols();
        let line = |header: bool| {
            visible
                .iter()
                .map(|&c| {
                    let v = if header {
                        self.table.columns[c].name.as_str()
                    } else {
                        self.value(row, c).unwrap_or("NULL")
                    };
                    if v.contains(['\t', '\n', '\r', '"']) {
                        format!("\"{}\"", v.replace('"', "\"\""))
                    } else {
                        v.to_string()
                    }
                })
                .collect::<Vec<_>>()
                .join("\t")
        };
        ui.ctx().copy_text(if headers {
            format!("{}\r\n{}", line(true), line(false))
        } else {
            line(false)
        });
    }

    pub(super) fn quick_filter(&mut self, r: usize, c: usize, op: usize) {
        let value = self.value(r, c);
        let op = if value.is_none() {
            if op == 0 { 8 } else { 9 }
        } else {
            op
        };
        let value = value.unwrap_or_default().to_owned();
        if !self
            .filters
            .iter()
            .any(|f| f.col == c && f.op == op && f.value == value)
        {
            self.filters.push(Filter {
                col: c,
                op,
                value,
                end: String::new(),
            });
            self.reset();
        }
    }

    pub(super) fn filter_actions(&mut self, ui: &mut Ui, row: usize, c: usize) {
        if S::Search.key(
            ui,
            tr!("Filter by value", "Bu değere göre filtrele"),
            "Ctrl+Q",
            true,
        ) {
            self.quick_filter(row, c, 0);
            ui.close();
        }
        ui.menu_button(tr!("Quick filter", "Hızlı filtre"), |ui| {
            let value = self.value(row, c);
            let sample = value
                .unwrap_or("NULL")
                .chars()
                .take(26)
                .collect::<String>()
                .replace(['\r', '\n'], " ");
            let ops: &[usize] = if value.is_none() {
                &[8, 9]
            } else if numeric(&self.table.columns[c].ty) {
                &[0, 1, 3, 5, 4, 6]
            } else {
                &[0, 1, 2, 3, 5, 4, 6]
            };
            for &op in ops {
                let label = format!(
                    "{}   {}   {}",
                    self.table.columns[c].name,
                    OPS[op],
                    if op < 8 { &sample } else { "" }
                );
                if ui.button(label).clicked() {
                    self.quick_filter(
                        row,
                        c,
                        match op {
                            8 => 0,
                            9 => 1,
                            _ => op,
                        },
                    );
                    ui.close();
                }
            }
        });
        self.clear_sort(ui);
    }

    fn clear_sort(&mut self, ui: &mut Ui) {
        if !self.sort.is_empty()
            && !self.pending()
            && S::Undo.row(ui, tr!("Clear sorting", "Sıralamayı temizle"))
        {
            self.sort.clear();
            self.reset();
            ui.close();
        }
    }
    pub(super) fn choose_columns(&mut self, ui: &mut Ui) {
        if ui.button(tr!("Show all", "Tümünü göster")).clicked() {
            self.hidden.clear();
        }
        ui.separator();
        egui::ScrollArea::vertical()
            .max_height(320.)
            .show(ui, |ui| {
                for &i in &self.order {
                    let mut visible = !self.hidden.contains(&i);
                    if ui
                        .add_enabled(
                            !visible || self.hidden.len() + 1 < self.order.len(),
                            crate::ui_style::controls::Check::new(
                                &mut visible,
                                &self.table.columns[i].name,
                            ),
                        )
                        .changed()
                    {
                        if visible {
                            self.hidden.remove(&i);
                        } else {
                            if self.selected.is_some_and(|(_, c)| c == i) {
                                self.selected = None;
                            }
                            self.hidden.insert(i);
                        }
                    }
                }
            });
    }
    pub(super) fn column_menu(&mut self, ui: &mut Ui) {
        let config = egui::containers::menu::MenuConfig::new()
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
        egui::containers::menu::MenuButton::new(if self.hidden.is_empty() {
            "▥"
        } else {
            "▥ •"
        })
        .config(config)
        .ui(ui, |ui| self.choose_columns(ui))
        .0
        .on_hover_text(tr!("Visible columns", "Görünür sütunlar"));
    }
    pub(super) fn header_actions(&mut self, ui: &mut Ui, c: usize) {
        crate::menu::popup_style(ui.style_mut());
        for (descending, caption) in [
            (false, tr!("Ascending", "Artan sırala")),
            (true, tr!("Descending", "Azalan sırala")),
        ] {
            let icon = if descending { S::Download } else { S::Upload };
            if icon.key(
                ui,
                caption,
                if descending { "Z → A" } else { "A → Z" },
                !self.pending(),
            ) {
                self.sort = vec![(c, descending)];
                self.reset();
                ui.close();
            }
        }
        self.clear_sort(ui);
        ui.separator();
        if S::Move.row(ui, tr!("Move to front", "Başa taşı")) {
            self.order.retain(|i| *i != c);
            self.order.insert(0, c);
            ui.close();
        }
        if S::Close.key(
            ui,
            tr!("Hide column", "Sütunu gizle"),
            "",
            self.hidden.len() + 1 < self.order.len(),
        ) {
            self.finish();
            self.selected = None;
            self.hidden.insert(c);
            ui.close();
        }
        ui.menu_button(tr!("Visible columns", "Görünür sütunlar"), |ui| {
            self.choose_columns(ui);
        });
        ui.separator();
        if S::Expand.row(ui, tr!("Best fit", "İçeriğe sığdır")) {
            self.widths.remove(&c);
            ui.close();
        }
        if S::Fullscreen.row(ui, tr!("Best fit all columns", "Tüm sütunları sığdır")) {
            self.widths.clear();
            ui.close();
        }
    }
}
