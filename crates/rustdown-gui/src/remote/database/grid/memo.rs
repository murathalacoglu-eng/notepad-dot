//! Cell-level saves and a floating long-text editor. Schema changes, bulk
//! pastes, inserts and deletes still go through the explicit review flow.
use super::*;

impl Browser {
    pub(super) fn queue_cell(&mut self, r: usize, c: usize) {
        let key = (r, c);
        if r < self.data.rows.len()
            && !self.changes.deleted.contains(&r)
            && self.changes.cells.contains_key(&key)
            && !self.autosave.contains(&key)
            && !self.save_failed
        {
            self.autosave.push_back(key);
        }
    }
    pub(in crate::remote::database) fn next_cell(
        &mut self,
        e: Engine,
        o: &Object,
    ) -> Option<Vec<Query>> {
        if self.review || self.saving.is_some() || self.save_failed || self.input.is_some() {
            return None;
        }
        while let Some(key) = self.autosave.pop_front() {
            if !self.changes.cells.contains_key(&key) || self.changes.deleted.contains(&key.0) {
                continue;
            }
            self.saving = Some(key);
            match self.plan_for(e, o, Some(key)) {
                Ok(q) if q.len() == 1 => return Some(q),
                Err(msg) => self.saved_cell(Err(msg)),
                Ok(_) => self.saved_cell(Err(invalid())),
            }
            break;
        }
        None
    }
    pub(in crate::remote::database) fn save_job(
        &self,
        queries: Vec<Query>,
        e: Engine,
        o: &Object,
    ) -> Job {
        let Some((row, col)) = self.saving else {
            return Job::Apply(queries);
        };
        if !self.has_key() || !self.table.columns.iter().any(|c| c.generated) {
            return Job::Apply(queries);
        }
        let mut predicates = Vec::new();
        for i in self.keys() {
            let v = if i == col {
                self.value(row, i)
            } else {
                self.data.rows[row][i].as_deref()
            };
            let Some(value) = v else {
                return Job::Apply(queries);
            };
            predicates.push(format!(
                "{}={}",
                e.ident(&self.table.columns[i].name),
                sql::literal(e, value)
            ));
        }
        Job::ApplyAndRead(
            queries,
            format!(
                "SELECT * FROM {} WHERE {} LIMIT 2",
                o.path(e),
                predicates.join(" AND ")
            ),
        )
    }
    pub(in crate::remote::database) fn reconcile_cell(&mut self, results: &[Grid]) {
        let Some((r, c)) = self.saving else {
            return;
        };
        self.saved_cell(Ok(()));
        if let [result] = results
            && result.names == self.data.names
            && !result.binary
            && !result.truncated
            && let [record] = result.rows.as_slice()
            && record.len() == self.table.columns.len()
        {
            let data = Arc::make_mut(&mut self.data);
            for (i, field) in self.table.columns.iter().enumerate() {
                if i == c || field.generated {
                    data.rows[r][i].clone_from(&record[i]);
                }
            }
        } else {
            self.error = tr!(
                "Saved. Refresh computed fields with F5.",
                "Kaydedildi. Hesaplanan alanları F5 ile yenileyin."
            )
            .into();
        }
    }
    pub(in crate::remote::database) fn saved_cell(&mut self, result: Result<()>) {
        let Some(key @ (row, col)) = self.saving.take() else {
            return;
        };
        if let Err(msg) = result {
            self.autosave.clear();
            self.save_failed = true;
            self.error = format!(
                "#{} · {} · {msg}",
                self.offset + row + 1,
                self.table.columns[col].name
            );
            return;
        }
        // The in-flight cell is locked, but selection and the next edit stay live.
        if let Some(value) = self.changes.cells.remove(&key) {
            Arc::make_mut(&mut self.data).rows[row][col] = value;
        }
        self.undo.clear();
        self.redo.clear();
        self.comparison = None;
    }
    pub(in crate::remote::database) const fn memo_open(&self) -> bool {
        self.memo.is_some()
    }
    pub(super) fn is_memo(&self, c: usize) -> bool {
        let ty = self.table.columns[c]
            .ty
            .split([' ', '('])
            .next()
            .unwrap_or_default();
        if ty.eq_ignore_ascii_case("varchar")
            && self.table.columns[c]
                .ty
                .split_once('(')
                .and_then(|(_, s)| s.split_once(')'))
                .and_then(|(n, _)| n.parse::<usize>().ok())
                .is_some_and(|n| n >= 200)
        {
            return true;
        }
        [
            "text",
            "tinytext",
            "mediumtext",
            "longtext",
            "clob",
            "json",
            "jsonb",
            "xml",
        ]
        .iter()
        .any(|s| ty.eq_ignore_ascii_case(s))
    }
    pub(super) fn show_memo(&mut self, ui: &Ui) {
        let (Some(anchor), Some((row, col, value))) = (self.memo, &mut self.editing) else {
            return;
        };
        let col = *col;
        let key = (*row, col);
        let field = &self.table.columns[col];
        let bounds = ui.ctx().content_rect().shrink(8.);
        let width = (bounds.width() - 18.).clamp(200., 520.);
        let y = if anchor.bottom() + 218. > bounds.bottom() {
            anchor.top() - 218.
        } else {
            anchor.bottom()
        };
        let pos = egui::pos2(
            anchor
                .left()
                .min(bounds.right() - width - 18.)
                .max(bounds.left()),
            y.max(bounds.top()),
        );
        let mut done = false;
        let mut cancel = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        let mut null = false;
        let first = std::mem::take(&mut self.focus);
        let panel = egui::Area::new(ui.id().with(("memo", key)))
            .order(egui::Order::Foreground)
            .movable(false)
            .fixed_pos(pos)
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(width);
                    ui.spacing_mut().item_spacing = egui::vec2(5., 4.);
                    ui.horizontal(|ui| {
                        ui.strong(&field.name);
                        ui.weak(&field.ty);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            cancel |= ui
                                .button("×")
                                .on_hover_text(tr!("Cancel · Esc", "İptal · Esc"))
                                .clicked();
                            done = ui
                                .button("✓")
                                .on_hover_text(tr!("Accept · Ctrl+Enter", "Tamam · Ctrl+Enter"))
                                .clicked();
                            ui.separator();
                            null = ui
                                .add_enabled(field.nullable, egui::Button::new("NULL"))
                                .clicked();
                            if ui.button(tr!("Copy", "Kopyala")).clicked() {
                                ui.ctx().copy_text(value.clone());
                            }
                        });
                    });
                    egui::ScrollArea::vertical()
                        .max_height(142.)
                        .min_scrolled_height(142.)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let response = ui.add_sized(
                                [ui.available_width(), 140.],
                                TextEdit::multiline(&mut *value)
                                    .desired_width(f32::INFINITY)
                                    .desired_rows(7),
                            );
                            crate::ui_style::paste::literal(&response);
                            if first {
                                response.request_focus();
                            }
                        });
                    ui.small(format!(
                        "{} {}  ·  {} B",
                        value.chars().count(),
                        tr!("characters", "karakter"),
                        value.len()
                    ));
                });
            });
        if cancel || null {
            self.memo = None;
            self.editing = None;
            if null && !cancel {
                self.checkpoint();
                self.set(key.0, key.1, None);
                self.queue_cell(key.0, key.1);
            }
        } else if done || (!first && panel.response.clicked_elsewhere()) {
            self.finish();
        }
    }
}
