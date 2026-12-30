use super::{Files, Job, Relaxed, egui, transfer};
use super::{PathBuf, bridge, browser::Edit, panes::Cmd};
use crate::win_ffi;
use egui::{Key, Ui};
use std::fmt::Write as _;
pub(super) fn size(n: u64) -> String {
    if n >= 1_073_741_824 {
        return format!("{:.2} GB", n as f64 / 1_073_741_824.);
    }
    if n < 1024 {
        return format!("{n} B");
    }
    if n < 1_048_576 {
        return format!("{:.1} KB", n as f64 / 1024.);
    }
    format!("{:.1} MB", n as f64 / 1_048_576.)
}
impl Files {
    pub(in crate::remote::work) fn status(&self, ui: &mut Ui, host: &str) {
        let Some(run) = &self.active else {
            return;
        };
        let Some(log) = &run.log else {
            ui.spinner();
            return;
        };
        let p = &run.progress;
        let bytes = p.bytes.load(Relaxed);
        let speed = p.speed();
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    !p.cancel.load(Relaxed),
                    egui::Button::new(tr!("Cancel", "İptal")),
                )
                .clicked()
            {
                p.cancel.store(true, Relaxed);
            }
            if p.waiting_for_file.load(Relaxed) {
                ui.spinner();
                ui.add(
                    egui::Label::new(tr!(
                        "Remote file in use. Retrying…",
                        "Uzak dosya kullanımda. Yeniden deneniyor…"
                    ))
                    .truncate(),
                )
                .on_hover_text(&log.source);
                return;
            }
            let total = p.total.load(Relaxed);
            if total > 0 {
                ui.add(
                    egui::ProgressBar::new(bytes as f32 / total as f32)
                        .desired_width(80.)
                        .show_percentage(),
                );
            } else {
                ui.spinner();
            }
            let eta = if speed > 0. && total > bytes {
                format!(" · {:.0} s", (total - bytes) as f64 / speed)
            } else {
                String::new()
            };
            ui.label(format!("{}  ·  {}/s{eta}", size(bytes), size(speed as u64)));
            let text = format!(
                "VNC  {host}  ·  {}  ·  {} → {}",
                log.operation, log.source, log.target
            );
            ui.add(egui::Label::new(&text).truncate())
                .on_hover_text(text);
        });
    }

    pub(in crate::remote::work::viewer) fn show(&mut self, ui: &mut Ui) {
        self.browser.ensure();
        self.browser.icons.prepare(ui.ctx());
        if let Err(e) = self.browser.poll(ui.ctx()) {
            self.notice = e;
        }
        egui::Frame::central_panel(ui.style()).show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                self.layout(ui);
            });
        });
    }
    fn layout(&mut self, ui: &mut Ui) {
        use super::grid::View;
        let id = ui.id();
        if let Some(path) = ui
            .ctx()
            .data_mut(|d| d.remove_temp::<PathBuf>(id.with("vnc-local-target")))
        {
            self.transfer(true, Some(path.display().to_string()));
        }
        let busy = self.active.is_some() || self.browser.inbox.is_some();
        let modal = self.browser.props.is_some()
            || matches!(self.browser.dialog, Some((_, Edit::Delete(_))))
            || self
                .active
                .as_ref()
                .is_some_and(|a| a.progress.conflicts.waiting());
        let editing = self.browser.dialog.is_some();
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            if editing {
                self.browser.edit_done = Some(false);
            }
            if egui::DragAndDrop::payload::<crate::remote::work::VncDrag>(ui.ctx())
                .is_some_and(|d| d.id == id)
            {
                egui::DragAndDrop::clear_payload(ui.ctx());
                self.browser.hover = None;
            }
        }
        if self
            .browser
            .cut
            .as_ref()
            .is_some_and(|c| c.sequence != win_ffi::clipboard_sequence())
        {
            self.browser.cut = None;
        } else if !editing
            && !modal
            && ui.input(|i| i.key_pressed(Key::Escape))
            && let Some(c) = self.browser.cut.take()
        {
            win_ffi::finish_file_cut(c.sequence);
            self.notice.clear();
        }
        let mut cmd = None;
        if !modal && !editing {
            let hovered = ui.rect_contains_pointer(ui.clip_rect());
            let delta = ui.input(|i| {
                if i.modifiers.ctrl && hovered {
                    i.raw_scroll_delta.y
                } else {
                    0.
                }
            });
            if delta != 0. {
                self.browser.density = (self.browser.density + delta.signum() as i8).clamp(-1, 2);
            }
        }
        self.browser.reconcile();
        let narrow = ui.available_width() < 594.;
        if narrow {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.browser.right, false, tr!("Local", "Yerel"));
                ui.selectable_value(&mut self.browser.right, true, tr!("Remote", "Uzak"));
            });
        }
        let mut area = ui.available_rect_before_wrap();
        let foot = if self.queue.expanded {
            (area.height() * 0.28).clamp(112., 195.)
        } else {
            62.
        };
        let mut bar = area;
        bar.min.y = (area.max.y - foot).max(area.min.y + 80.);
        area.max.y = bar.min.y - 4.;
        if area.height() < 60. {
            return;
        }
        let min = (255. / area.width()).min(0.5);
        let x = area
            .width()
            .mul_add(self.browser.fraction.clamp(min, 1. - min), area.left());
        let grip = egui::Rect::from_center_size(
            egui::pos2(x, area.center().y),
            egui::vec2(10., area.height()),
        );
        if !narrow {
            let r = ui
                .interact(grip, id.with("split"), egui::Sense::click_and_drag())
                .on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
            if r.dragged()
                && let Some(p) = r.interact_pointer_pos()
            {
                self.browser.fraction = ((p.x - area.left()) / area.width()).clamp(0.27, 0.73);
            }
            if r.double_clicked() {
                self.browser.fraction = 0.5;
            }
            ui.painter().vline(
                x,
                (grip.center().y - 18.)..=(grip.center().y + 18.),
                egui::Stroke::new(2., ui.visuals().weak_text_color()),
            );
        }
        for side in [false, true] {
            if narrow && side != self.browser.right {
                continue;
            }
            let mut rect = area;
            if !narrow {
                if side {
                    rect.min.x = grip.right();
                } else {
                    rect.max.x = grip.left();
                }
            }
            ui.scope_builder(egui::UiBuilder::new().id_salt(side).max_rect(rect), |ui| {
                ui.set_clip_rect(rect.intersect(ui.clip_rect()));
                let v = View {
                    host: &self.host,
                    keys: &self.keys,
                    id,
                    can_edit: !editing && !modal,
                };
                if modal
                    || editing
                        && self
                            .browser
                            .dialog
                            .as_ref()
                            .is_some_and(|(s, _)| *s != side)
                {
                    ui.disable();
                }
                if let Some(c) = self.browser.pane(ui, side, &v) {
                    cmd = Some((side, c));
                }
            });
        }
        ui.scope_builder(
            egui::UiBuilder::new().id_salt("actions").max_rect(bar),
            |ui| {
                ui.set_clip_rect(bar.intersect(ui.clip_rect()));
                if modal || editing {
                    ui.disable();
                }
                if let Some(c) = self.footer(ui) {
                    cmd = Some(c);
                }
            },
        );
        if !modal && !editing {
            let right = self.browser.right;
            let p = if right {
                &mut self.browser.remote
            } else {
                &mut self.browser.local
            };
            if cmd.is_none()
                && let Some(c) = p.hotkey(ui, &mut self.paste_down, &self.keys)
            {
                cmd = Some((right, c));
            }
            if let Some((side, c)) = cmd
                && (!busy || !matches!(c, Cmd::Rename | Cmd::Delete | Cmd::New))
            {
                if c == Cmd::Switch {
                    ui.memory_mut(egui::Memory::stop_text_input);
                }
                self.command(side, c);
            }
        }
        if modal {
            crate::dialog::modal(id.with("dialog")).show(ui.ctx(), |ui| {
                ui.set_max_width(490.);
                if let Some(a) = &self.active
                    && a.progress.conflicts.waiting()
                {
                    a.progress.conflicts.show(ui);
                } else if let Some(text) = &self.browser.props {
                    ui.strong(tr!("Properties", "Özellikler"));
                    ui.separator();
                    egui::ScrollArea::vertical()
                        .max_height(305.)
                        .show(ui, |ui| {
                            ui.label(text);
                        });
                    let close = ui.button(tr!("Close", "Kapat"));
                    if crate::dialog::activate(ui, &close, true)
                        || ui.input(|i| i.key_pressed(Key::Escape))
                    {
                        self.browser.props = None;
                    }
                } else if let Some((remote, Edit::Delete(names))) = &self.browser.dialog {
                    ui.strong(tr!("Delete permanently?", "Kalıcı olarak silinsin mi?"));
                    ui.label(format!(
                        "{}  ·  {}  ·  {}",
                        if *remote {
                            &self.host
                        } else {
                            tr!("Local", "Yerel")
                        },
                        names.len(),
                        names.first().map_or("", String::as_str)
                    ));
                    ui.horizontal(|ui| {
                        if ui.button(tr!("Cancel", "Vazgeç")).clicked()
                            || ui.input(|i| i.key_pressed(Key::Escape))
                        {
                            self.browser.edit_done = Some(false);
                        }
                        if crate::ui_style::fluent::default_primary(
                            ui,
                            tr!("Delete", "Sil"),
                            true,
                            true,
                        ) {
                            self.browser.edit_done = Some(true);
                        }
                    });
                }
            });
        }
        if let Some(ok) = self.browser.edit_done.take()
            && let Some((remote, edit)) = self.browser.dialog.take()
            && ok
        {
            if remote {
                self.start(self.dir.clone(), Job::Edit(edit));
            } else {
                self.browser
                    .load(self.browser.local.path.clone(), Some(edit));
            }
        }
        self.remember(ui);
    }
    fn command(&mut self, right: bool, cmd: Cmd) {
        let p = if right {
            &mut self.browser.remote
        } else {
            &mut self.browser.local
        };
        if p.selected.is_empty()
            && matches!(
                cmd,
                Cmd::Open
                    | Cmd::Info
                    | Cmd::Rename
                    | Cmd::Delete
                    | Cmd::Cut
                    | Cmd::Relocate(..)
                    | Cmd::PasteInto
                    | Cmd::Copy
                    | Cmd::Path
                    | Cmd::Name
                    | Cmd::Transfer
                    | Cmd::Last
            )
        {
            return;
        }
        let first = p.selected.first().map(|n| p.entries[*n].clone());
        let full = |name: &str| {
            if right {
                transfer::child(&p.path, name)
            } else {
                PathBuf::from(&p.path).join(name).display().to_string()
            }
        };
        let dest = match cmd {
            Cmd::Go => Some(p.address.clone()),
            Cmd::Refresh => Some(p.path.clone()),
            Cmd::Back => p.back.last().cloned(),
            Cmd::Forward => p.forward.last().cloned(),
            Cmd::Up => p.parent(right),
            Cmd::Open => first.as_ref().filter(|e| e.dir).map(|e| full(&e.name)),
            _ => None,
        };
        if let Some(dest) = dest {
            self.notice.clear();
            if right {
                if let Some(dir) = bridge::remote_path(&dest) {
                    self.list(dir);
                } else {
                    self.notice =
                        tr!("Enter a drive and path", "Sürücü ve klasör yolunu girin").into();
                }
            } else {
                self.browser.load(dest, None);
            }
            return;
        }
        match cmd {
            Cmd::Desktop if right => self.start(
                String::new(),
                Job::Home(super::home::Home {
                    user: self.user.clone(),
                    ..Default::default()
                }),
            ),
            Cmd::Search | Cmd::Address => p.edit_box(cmd == Cmd::Search),
            Cmd::All => p.selected.extend(p.rows.iter().copied()),
            Cmd::Switch => {
                self.browser.right = !right;
                p.focus = None;
            }
            Cmd::Toggle if !p.rows.is_empty() => {
                p.select(p.cursor.unwrap_or(0), egui::Modifiers::CTRL);
            }
            Cmd::Drop(dest, cut) => {
                let target = dest.map_or_else(|| p.path.clone(), |i| full(&p.entries[i].name));
                if cut {
                    let other = if right {
                        &self.browser.local
                    } else {
                        &self.browser.remote
                    };
                    if other.selected.is_empty() || other.path == "/" || target == "/" {
                        return;
                    }
                    let source = super::paste::Source::selection(other, !right);
                    self.start(
                        self.dir.clone(),
                        Job::Paste(super::paste::Paste {
                            source,
                            right,
                            target,
                            cut,
                            sequence: None,
                        }),
                    );
                } else {
                    self.transfer(!right, Some(target));
                }
            }
            Cmd::Favorite => {
                let path = first
                    .filter(|e| e.dir)
                    .map_or_else(|| p.path.clone(), |e| full(&e.name));
                p.star(path);
            }
            _ if p.path.is_empty() || right && p.path == "/" => {}
            Cmd::Name | Cmd::Path => {
                let paths = p
                    .chosen()
                    .iter()
                    .map(|e| {
                        if cmd == Cmd::Name {
                            e.name.clone()
                        } else {
                            super::navigation::display(&full(&e.name))
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                if let Err(e) = win_ffi::set_clipboard_html_and_text("", &paths) {
                    self.notice = e.to_string();
                }
            }
            Cmd::Info => {
                let mut text = p
                    .selected
                    .iter()
                    .take(12)
                    .map(|i| {
                        let e = &p.entries[*i];
                        format!(
                            "{}\n{}   {}   {}",
                            super::navigation::display(&full(&e.name)),
                            e.kind(),
                            if e.dir { String::new() } else { size(e.size) },
                            super::grid::stamp(e.modified)
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n\n");
                if p.selected.len() > 12 {
                    let _ = write!(text, "\n+{}", p.selected.len() - 12);
                }
                self.browser.props = Some(text);
            }
            Cmd::New => {
                p.filter.clear();
                p.mode = None;
                p.order();
                self.browser.edit_focus = true;
                p.seek = Some(0);
                self.browser.dialog = Some((right, Edit::Create(String::new())));
            }
            Cmd::Delete => {
                self.browser.dialog = Some((
                    right,
                    Edit::Delete(p.chosen().into_iter().map(|e| e.name).collect()),
                ));
            }
            Cmd::Rename if p.selected.len() == 1 => {
                if let Some(e) = first {
                    self.browser.edit_focus = true;
                    p.seek = p.rows.iter().position(|i| p.selected.contains(i));
                    self.browser.dialog = Some((right, Edit::Rename(e.name.clone(), e.name)));
                }
            }
            Cmd::Last => {
                let dest = if right {
                    &self.browser.local.view.target
                } else {
                    &self.browser.remote.view.target
                };
                if !dest.is_empty() {
                    self.transfer(right, Some(dest.clone()));
                }
            }
            Cmd::Relocate(index, cut) => {
                let target = if let Some(i) = index {
                    full(&p.entries[i].name)
                } else if let Some(parent) = p.parent(right) {
                    parent
                } else {
                    return;
                };
                let source = super::paste::Source::selection(p, right);
                self.start(
                    self.dir.clone(),
                    Job::Paste(super::paste::Paste {
                        source,
                        right,
                        target,
                        cut,
                        sequence: None,
                    }),
                );
            }
            Cmd::Cut => self.cut_selection(right),
            Cmd::Copy if right => {
                if let Some(c) = self.browser.cut.take() {
                    win_ffi::finish_file_cut(c.sequence);
                }
                let chosen = p.chosen();
                self.start(
                    self.dir.clone(),
                    Job::Copy(chosen, win_ffi::clipboard_sequence()),
                );
            }
            Cmd::Copy => {
                if let Err(e) = win_ffi::set_clipboard_paths(&p.local_paths(), false) {
                    self.notice = e.to_string();
                }
            }
            Cmd::Paste | Cmd::PasteInto => {
                let target = if cmd == Cmd::PasteInto {
                    let Some(e) = first.filter(|e| e.dir) else {
                        return;
                    };
                    full(&e.name)
                } else {
                    p.path.clone()
                };
                self.paste_selection(right, target);
            }
            Cmd::Transfer => self.transfer(right, None),
            _ => {}
        }
    }
    fn transfer(&mut self, from_remote: bool, target: Option<String>) {
        if from_remote {
            let items = self.browser.remote.chosen();
            if !items.is_empty() && self.dir.len() > 1 {
                self.start(
                    self.dir.clone(),
                    Job::Download(
                        items,
                        target
                            .unwrap_or_else(|| self.browser.local.path.clone())
                            .into(),
                    ),
                );
            }
        } else {
            let paths = self.browser.local.local_paths();
            let dir = target.unwrap_or_else(|| self.dir.clone());
            if !paths.is_empty() && dir.len() > 1 {
                self.start(dir, Job::Upload(paths));
            }
        }
    }
}
