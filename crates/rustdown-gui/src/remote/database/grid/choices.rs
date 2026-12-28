//! Choice values come from the catalog, never from a query fragment.
use super::*;
use crate::ui_style::controls::Controls as _;

fn literals(ty: &str, multi: bool) -> Option<Vec<String>> {
    let (_, args) = ty.split_once('(')?;
    let mut tail = args.strip_suffix(')')?;
    let mut result = Vec::new();
    loop {
        tail = tail.trim_start().strip_prefix('\'')?;
        let mut value = String::new();
        loop {
            let (part, rest) = tail.split_once('\'')?;
            // Ambiguous backslash escaping depends on the session SQL mode.
            if part.contains('\\') || (multi && part.contains(',')) {
                return None;
            }
            value.push_str(part);
            tail = rest;
            if let Some(escaped) = tail.strip_prefix('\'') {
                value.push('\'');
                tail = escaped;
            } else {
                break;
            }
        }
        if multi && value.is_empty() {
            return None;
        }
        result.push(value);
        if tail.is_empty() {
            return Some(result);
        }
        tail = tail.strip_prefix(',')?;
    }
}

pub(super) fn supports(ty: &str) -> bool {
    ty.get(..5).is_some_and(|s| s.eq_ignore_ascii_case("enum("))
        || ty.get(..4).is_some_and(|s| s.eq_ignore_ascii_case("set("))
}

impl Browser {
    pub(super) fn pick(&mut self, row: usize, c: usize, value: Option<String>) {
        if self.can_edit_cell(row, c) && self.allow_row(row) {
            self.checkpoint();
            self.set(row, c, value);
            self.pasted = Some((row, c));
        }
    }

    pub(super) fn choices(&mut self, b: &egui::Response, row: usize, c: usize, open: bool) -> bool {
        let id = b.id.with(("choices", row, c));
        if !open && !egui::Popup::is_id_open(&b.ctx, id) {
            return false;
        }
        let ty = &self.table.columns[c].ty;
        let multi = ty.starts_with(['s', 'S']);
        let Some(values) = literals(ty, multi) else {
            return false;
        };
        let current = self.value(row, c);
        let selected_id = id.with("checked");
        if open {
            if multi {
                let flags = values
                    .iter()
                    .map(|v| current.is_some_and(|s| s.split(',').any(|part| part == v)))
                    .collect::<Vec<_>>();
                b.ctx.data_mut(|d| d.insert_temp(selected_id, flags));
            }
            egui::Popup::open_id(&b.ctx, id);
        }
        let mut picked = None;
        egui::Popup::from_response(b)
            .id(id)
            .open_memory(None)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
                ui.spacing_mut().scroll.foreground_color = true;
                ui.set_min_width(b.rect.width().clamp(208., 320.));
                let mut checked = ui
                    .data(|d| d.get_temp::<Vec<bool>>(selected_id))
                    .unwrap_or_default();
                egui::ScrollArea::vertical()
                    .max_height(232.)
                    .show(ui, |ui| {
                        for (i, v) in values.iter().enumerate() {
                            if multi {
                                if let Some(flag) = checked.get_mut(i) {
                                    ui.check(flag, v);
                                }
                            } else if ui
                                .selectable_label(
                                    current == Some(v.as_str()),
                                    if v.is_empty() {
                                        tr!("Empty text", "Boş metin")
                                    } else {
                                        v
                                    },
                                )
                                .clicked()
                            {
                                picked = Some(Some(v.clone()));
                            }
                        }
                    });
                if multi && checked.len() == values.len() {
                    ui.separator();
                    if ui.button(tr!("Apply", "Uygula")).clicked() {
                        picked = Some(Some(
                            values
                                .iter()
                                .zip(&checked)
                                .filter(|(_, on)| **on)
                                .map(|(s, _)| s.as_str())
                                .collect::<Vec<_>>()
                                .join(","),
                        ));
                    }
                    ui.data_mut(|d| d.insert_temp(selected_id, checked));
                }
                if self.table.columns[c].nullable && ui.button("NULL").clicked() {
                    picked = Some(None);
                }
                if picked.is_some() {
                    ui.close();
                }
            });
        if let Some(value) = picked {
            self.pick(row, c, value);
        }
        true
    }
}
#[test]
fn catalog_choices_preserve_exact_values() {
    assert_eq!(
        literals("enum('a,b','İzmir','O''Neil','')", false),
        Some(vec![
            "a,b".into(),
            "İzmir".into(),
            "O'Neil".into(),
            String::new()
        ])
    );
    assert_eq!(
        literals("set('A','B')", true),
        Some(vec!["A".into(), "B".into()])
    );
    for ty in ["set('a,b')", "set('A',)", "set('a\\n')", "set('broken)"] {
        assert!(literals(ty, true).is_none());
    }
}
