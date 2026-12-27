//! Successful shell launches are counted locally. No paths outside the board are retained.
use super::{Action, Board, Launcher, Link, Slot};
use crate::menu::{self, Symbol};
use egui::{Align2, Color32, FontId, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use serde::{Deserialize, Serialize};
use std::{cmp::Reverse, path::Path, sync::mpsc::TryRecvError};

const LIMIT: usize = 12;

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Stats {
    pub(super) last: u64,
    pub(super) count: u32,
}

impl Board {
    fn ranked(&self) -> Vec<Slot> {
        let mut used: Vec<_> = self
            .slots()
            .filter(|(_, l)| l.usage.count > 0)
            .map(|(s, l)| (s, l.usage))
            .collect();
        used.sort_unstable_by_key(|(s, stats)| {
            (
                Reverse(if self.frequent { stats.count } else { 0 }),
                Reverse(stats.last),
                *s,
            )
        });
        used.into_iter().take(LIMIT).map(|(s, _)| s).collect()
    }
}

impl Launcher {
    // Usage is independent of undo/redo for changes to the shortcut layout.
    fn update_usage(&mut self, path: Option<&Path>, serial: Option<u64>) {
        for board in std::iter::once(&mut self.board)
            .chain(&mut self.undo)
            .chain(&mut self.redo)
        {
            for link in board.groups.iter_mut().flat_map(|g| &mut g.links) {
                if path.is_some_and(|p| p != link.path) {
                    continue;
                }
                if let Some(seq) = serial {
                    link.usage.last = link.usage.last.max(seq);
                    link.usage.count = link.usage.count.saturating_add(1);
                } else {
                    link.usage = Stats::default();
                }
                if path.is_some() {
                    break;
                }
            }
        }
        self.ranked = None;
        self.page = 0;
    }

    pub(super) fn poll(&mut self) -> bool {
        let mut changed = false;
        if self.search_host.primary() {
            for path in notepad_search::opened_links() {
                self.serial = self.serial.saturating_add(1);
                self.update_usage(Some(Path::new(&path)), Some(self.serial));
                changed = true;
            }
        }
        for index in (0..self.pending.len()).rev() {
            match self.pending[index].try_recv() {
                Err(TryRecvError::Empty) => continue,
                Err(TryRecvError::Disconnected) => {}
                Ok((path, serial, Ok(()))) => {
                    self.update_usage(Some(&path), Some(serial));
                    changed = true;
                }
                Ok((path, _, Err(e))) => {
                    self.message = e.to_string();
                    self.missing = Some(path);
                }
            }
            self.pending.swap_remove(index);
        }
        changed
    }

    pub(super) fn usage_strip(&mut self, ui: &mut Ui, action: &mut Option<Action>) -> bool {
        if !self.query.trim().is_empty() {
            return false;
        }
        let mut changed = false;
        let cols = ((ui.available_width() / 164.) as usize).clamp(1, 6);
        let slots = self.ranked.get_or_insert_with(|| self.board.ranked());
        let pages = slots.len().div_ceil(cols);
        self.page = self.page.min(pages.saturating_sub(1));
        let mut clear = false;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            ui.spacing_mut().button_padding = vec2(7., 4.);
            let toggle = ui.add_sized(vec2(26., 26.), egui::Button::new("").frame(false));
            let icon = if self.board.folded {
                Symbol::Expand
            } else {
                Symbol::Collapse
            };
            icon.draw(
                ui.painter(),
                toggle.rect.center(),
                ui.visuals().text_color(),
            );
            if toggle.clicked() {
                self.board.folded = !self.board.folded;
                changed = true;
            }
            for (frequent, label) in [
                (false, tr!("Recently opened", "Son açılanlar")),
                (true, tr!("Most used", "En sık kullanılanlar")),
            ] {
                let active = !self.board.folded && frequent == self.board.frequent;
                if selector(ui, label, frequent, active).clicked() {
                    self.board.folded = active;
                    self.board.frequent = frequent;
                    self.page = 0;
                    changed = true;
                }
            }
            if !self.board.folded && !slots.is_empty() {
                if pages > 1 {
                    ui.separator();
                    if ui
                        .add_enabled(self.page > 0, egui::Button::new("‹"))
                        .on_hover_text(tr!("Previous page", "Önceki sayfa"))
                        .clicked()
                    {
                        self.page -= 1;
                    }
                    ui.weak(format!("{} / {pages}", self.page + 1));
                    if ui
                        .add_enabled(self.page + 1 < pages, egui::Button::new("›"))
                        .on_hover_text(tr!("Next page", "Sonraki sayfa"))
                        .clicked()
                    {
                        self.page += 1;
                    }
                }
                let more = ui.button("•••");
                menu::popup_menu(&more).show(|ui| {
                    clear = Symbol::Delete.row(ui, tr!("Clear history", "Geçmişi temizle"));
                });
            }
        });
        if clear {
            self.update_usage(None, None);
            return true;
        }
        if changed {
            self.ranked = Some(self.board.ranked());
        }
        if !self.board.folded
            && let Some(slots) = &self.ranked
        {
            let mut forget = None;
            if slots.is_empty() {
                ui.add(
                    egui::Label::new(
                        RichText::new(tr!(
                            "Open a shortcut to see it here",
                            "Açtığınız kısayollar burada görünecek"
                        ))
                        .weak()
                        .small(),
                    )
                    .truncate(),
                );
            } else {
                ui.horizontal(|ui| {
                    let gap = 7.;
                    ui.spacing_mut().item_spacing.x = gap;
                    let width = (ui.available_width() + gap) / cols as f32 - gap;
                    for &slot in slots.iter().skip(self.page * cols).take(cols) {
                        let Some(link) = self.board.link(slot) else {
                            continue;
                        };
                        let group = self.board.groups[slot.0].title(slot.0);
                        let r = card(
                            ui,
                            link,
                            group,
                            self.icons.get(&link.path),
                            width,
                            self.board.frequent,
                        );
                        if r.clicked() {
                            *action = Some(Action::Launch(slot));
                        }
                        menu::context_menu(&r, |ui| {
                            if Symbol::Open.row(ui, tr!("Open", "Aç")) {
                                *action = Some(Action::Launch(slot));
                            }
                            if Symbol::Folder.row(ui, tr!("Show in group", "Grubunda göster")) {
                                *action = Some(Action::Reveal(slot));
                            }
                            menu::separator(ui);
                            if Symbol::Close.row(ui, tr!("Remove from history", "Geçmişten kaldır"))
                            {
                                forget = Some(link.path.clone());
                            }
                        });
                    }
                });
            }
            if let Some(path) = forget {
                self.update_usage(Some(&path), None);
                changed = true;
            }
        }
        ui.add_space(6.);
        changed
    }
}

fn selector(ui: &mut Ui, label: &str, frequent: bool, active: bool) -> egui::Response {
    let text = ui.painter().layout_no_wrap(
        label.to_owned(),
        FontId::proportional(13.),
        ui.visuals().text_color(),
    );
    let (rect, r) = ui.allocate_exact_size(vec2(text.size().x + 40., 27.), Sense::click());
    let p = ui.painter();
    let ink = if active {
        ui.visuals().hyperlink_color
    } else {
        ui.visuals().text_color()
    };
    p.rect_filled(
        rect,
        6.,
        crate::ui_style::fluent::row_fill(ui.visuals(), active, r.hovered(), false),
    );
    let c = rect.left_center() + vec2(15., 0.);
    if frequent {
        for (x, h) in [(-4., 5.), (0., 9.), (4., 13.)] {
            p.rect_filled(
                Rect::from_min_size(c + vec2(x - 1.5, 6. - h), vec2(3., h)),
                1.,
                ink,
            );
        }
    } else {
        let pen = Stroke::new(1.35, ink);
        p.circle_stroke(c, 6.5, pen);
        p.line_segment([c, c + vec2(0., -4.)], pen);
        p.line_segment([c, c + vec2(3., 1.5)], pen);
    }
    p.galley_with_override_text_color(c + vec2(13., -text.size().y / 2.), text, ink);
    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, active, label));
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn card(
    ui: &mut Ui,
    link: &Link,
    group: &str,
    icon: Option<egui::TextureId>,
    width: f32,
    frequent: bool,
) -> egui::Response {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 50.), Sense::hover());
    let r = ui.interact(rect, ui.id().with(("usage", &link.path)), Sense::click());
    let p = ui.painter_at(rect);
    let active = r.hovered() || r.has_focus();
    let v = ui.visuals();
    let border = if active {
        Stroke::new(1., v.hyperlink_color)
    } else {
        v.widgets.noninteractive.bg_stroke
    };
    p.rect(
        rect,
        7.,
        crate::ui_style::fluent::row_fill(v, false, active, false),
        border,
        StrokeKind::Inside,
    );
    let center = rect.left_center() + vec2(23., 0.);
    if let Some(icon) = icon {
        p.image(
            icon,
            Rect::from_center_size(center, vec2(27., 27.)),
            Rect::from_min_max(egui::Pos2::ZERO, pos2(1., 1.)),
            Color32::WHITE,
        );
    } else {
        Symbol::Open.draw(&p, center, v.weak_text_color());
    }
    let mut detail_width = width - 54.;
    if frequent {
        let count = p.text(
            rect.right_bottom() - vec2(9., 7.),
            Align2::RIGHT_BOTTOM,
            format!("{}×", link.usage.count),
            FontId::proportional(11.),
            v.hyperlink_color,
        );
        detail_width -= count.width() + 5.;
    }
    for (label, size, y, w, color) in [
        (link.label.as_str(), 13., 7., width - 54., v.text_color()),
        (group, 11., 26., detail_width, v.weak_text_color()),
    ] {
        let text = egui::WidgetText::from(RichText::new(label).size(size)).into_galley(
            ui,
            Some(egui::TextWrapMode::Truncate),
            w.max(1.),
            egui::TextStyle::Body,
        );
        p.galley(rect.min + vec2(45., y), text, color);
    }
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &link.label));
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_ui(|ui| {
            ui.strong(format!("{}  ·  {}×", link.label, link.usage.count));
            ui.label(link.path.display().to_string());
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quick_access::Rename;
    use std::sync::mpsc;

    fn sample() -> Launcher {
        let mut q = Launcher::default();
        q.add(0, vec![r"C:\A.exe".into(), r"C:\B.lnk".into()]);
        q.add(1, vec![r"C:\C".into()]);
        q
    }

    #[test]
    fn only_successful_opens_count_in_click_order() -> Result<(), Box<dyn std::error::Error>> {
        let mut q = sample();
        for (i, path) in [r"C:\A.exe", r"C:\A.exe", r"C:\C", r"C:\B.lnk"]
            .into_iter()
            .enumerate()
        {
            let (tx, rx) = mpsc::channel();
            q.pending.push(rx);
            let result = if i == 3 {
                Err(std::io::ErrorKind::NotFound.into())
            } else {
                Ok(())
            };
            tx.send((path.into(), i as u64 + 1, result))?;
        }
        assert!(q.poll());
        assert!(!q.poll());
        assert_eq!(q.board.ranked(), [Slot(1, 0), Slot(0, 0)]);
        q.board.frequent = true;
        assert_eq!(q.board.ranked(), [Slot(0, 0), Slot(1, 0)]);
        assert_eq!(q.board.groups[0].links[0].usage.count, 2);
        q.board.folded = true;
        let loaded = Launcher::new(toml::from_str(&toml::to_string(&q.board)?)?);
        assert_eq!(loaded.serial, 3);
        assert!(loaded.board.folded && loaded.board.frequent);
        assert_eq!(loaded.board.ranked(), q.board.ranked());
        Ok(())
    }

    #[test]
    fn moving_renaming_and_undo_keep_usage_but_never_restore_cleared_history() {
        let ctx = egui::Context::default();
        let mut q = sample();
        assert!(q.rename(Rename::Item(Slot(0, 0)), "Örnek"));
        assert!(q.apply(&ctx, Action::Move(Slot(0, 0), Slot(1, 0))));
        q.update_usage(Some(Path::new(r"C:\A.exe")), Some(1));
        assert_eq!(q.board.ranked(), [Slot(1, 0)]);
        assert!(q.apply(&ctx, Action::Undo));
        assert_eq!(q.board.ranked(), [Slot(0, 0)]);
        assert_eq!(q.board.groups[0].links[0].label, "Örnek");
        q.update_usage(None, None);
        assert!(q.apply(&ctx, Action::Redo));
        assert!(q.board.ranked().is_empty());
        assert_eq!(q.board.slots().count(), 3);
    }

    #[test]
    fn usage_tabs_switch_fold_and_launch_the_displayed_shortcut() -> Result<(), String> {
        use crate::test_harness::{Harness, find_text};
        let ctx = Harness::new().ctx;
        let mut q = sample();
        q.update_usage(Some(Path::new(r"C:\A.exe")), Some(1));
        let mut action = None;
        let mut frame = |events| {
            let mut input = crate::diagnostics::diagnostics_raw_input();
            input.events = events;
            ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    q.usage_strip(ui, &mut action);
                });
            })
        };
        let mut click = |label: &str| -> Result<egui::FullOutput, String> {
            let pos = find_text(&frame(vec![]), label)
                .ok_or_else(|| label.to_owned())?
                .center();
            for pressed in [true, false] {
                frame(vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ]);
            }
            Ok(frame(vec![]))
        };
        let frequent = tr!("Most used", "En sık kullanılanlar");
        assert!(find_text(&click(frequent)?, "1×").is_some());
        assert!(find_text(&click(frequent)?, "A").is_none());
        assert!(find_text(&click(tr!("Recently opened", "Son açılanlar"))?, "A").is_some());
        click("A")?;
        assert!(matches!(action, Some(Action::Launch(Slot(0, 0)))));
        Ok(())
    }
}
