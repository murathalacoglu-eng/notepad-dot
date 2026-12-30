use super::{Center, Kind, Plan, Run, Sheet, script, ui::pick_folder};
use crate::ui_style::controls::Controls as _;
use crate::{
    remote::database::Book,
    ui_style::fluent::{BLUE, DANGER, EDGE, HOVER, INK, MUTED, primary},
};
use egui::{Color32, FontId, Key, Modifiers, RichText, ScrollArea, TextEdit, Ui, vec2};
use std::sync::{atomic::Ordering, mpsc};
const AMBER: Color32 = Color32::from_rgb(168, 83, 6);
const GREEN: Color32 = Color32::from_rgb(12, 126, 78);
const ROW: f32 = 24.;

#[derive(Default)]
#[allow(clippy::struct_excessive_bools)]
pub(super) struct Editor {
    pub(super) add_server: Option<(String, String)>,
    pub(super) files: Vec<Sheet>,
    pub(super) active: usize,
    pub(super) row: usize,
    jump: bool,
    pub(super) dirty: bool,
    rename: bool,
    reset: bool,
    pub(super) deleting: Option<usize>,
    generation: u64,
    lookup: Option<mpsc::Receiver<super::Result<Vec<String>>>>,
    source: String,
    databases: Vec<String>,
    hint: String,
}

impl Editor {
    pub(super) const fn focus_row(&mut self, sheet: usize, row: usize) {
        self.active = sheet;
        self.row = row;
        self.jump = true;
        self.rename = false;
        self.deleting = None;
        self.reset = false;
    }
    pub(super) fn load(&mut self, plan: &Plan) {
        self.generation += 1;
        self.deleting = None;
        self.files = plan.sheets().cloned().collect();
        self.active = self.active.min(self.files.len() - 1);
        self.row = 0;
        self.dirty = false;
        self.reset = false;
        self.rename = false;
        self.jump = true;
    }
    pub(super) fn remove(&mut self, index: usize, plan: &Plan) {
        self.files.remove(index);
        if self.files.is_empty() {
            self.load(plan);
            return;
        }
        self.generation += 1;
        self.active = index.min(self.files.len() - 1);
        self.row = 0;
        self.jump = true;
        self.deleting = None;
        self.reset = false;
        self.rename = false;
        self.dirty = self.files.len() != plan.extra.len() + 1
            || self.files.iter().zip(plan.sheets()).any(|(a, b)| {
                a.text != b.text
                    || a.cmd != b.cmd
                    || a.name != b.name
                    || a.folder != b.folder
                    || a.enabled != b.enabled
                    || a.hour != b.hour
                    || a.minute != b.minute
                    || a.repeat != b.repeat
            });
    }
    fn current(&self) -> &str {
        self.files[self.active]
            .text
            .split('\n')
            .nth(self.row)
            .unwrap_or_default()
    }
    fn replace(&mut self, value: &str) {
        let text = &mut self.files[self.active].text;
        let start = if self.row == 0 {
            0
        } else {
            text.match_indices('\n')
                .nth(self.row - 1)
                .map_or(text.len(), |(p, _)| p + 1)
        };
        let len = text[start..].split('\n').next().unwrap_or_default().len();
        text.replace_range(start..start + len, value);
        self.dirty = true;
        self.jump = true;
    }
    fn toggle_row(&mut self) {
        let line = self.current();
        let value = if let Some(raw) = line.trim_start().strip_prefix('#') {
            raw.strip_prefix(' ').unwrap_or(raw).to_owned()
        } else {
            format!("# {line}")
        };
        self.replace(&value);
    }
    fn duplicate(&mut self) {
        let line = self.current();
        self.replace(&format!("{line}\n{line}"));
        self.row += 1;
    }
    fn insert(&mut self, cmd: &str) {
        if self.current().trim().is_empty() {
            self.replace(cmd);
        } else {
            self.replace(&format!("{}\n{cmd}", self.current()));
            self.row += 1;
        }
    }
    fn schedule(&mut self, ui: &mut Ui) {
        let f = &mut self.files[self.active];
        self.dirty |= f
            .repeat
            .controls(ui, &mut f.enabled, &mut f.hour, &mut f.minute);
    }
    pub(super) fn add_console(&mut self) {
        if self.files.len() >= 100 {
            return;
        }
        self.active = self.files.len();
        let mut name = String::from("Komutlar");
        let mut n = 2;
        while self.files.iter().any(|s| s.name == name) {
            name = format!("Komutlar {n}");
            n += 1;
        }
        self.files.push(Sheet::console(name));
        self.focus_row(self.active, 0);
        self.dirty = true;
    }
    pub(super) fn insert_task(&mut self, line: &str) {
        if self.files[self.active].cmd {
            if self.files.len() >= 100 {
                return;
            }
            self.active = self.files.len();
            self.files.push(Sheet {
                name: format!("Görevler {}", self.active + 1),
                ..Sheet::default()
            });
            self.row = 0;
        }
        self.insert(line);
    }
    pub(super) fn console_header(&mut self, ui: &mut Ui, response: &egui::Response) {
        let active = self.active;
        response
            .clone()
            .on_hover_text("Sağ tıklayarak adını değiştirin veya silin.");
        crate::menu::context_menu(response, |ui| {
            if crate::menu::Symbol::Rename.row(ui, "Adını değiştir") {
                self.rename = true;
                ui.close();
            }
            crate::menu::separator(ui);
            if crate::menu::Symbol::Delete.row(ui, "Listeyi sil") {
                self.deleting = Some(active);
                ui.close();
            }
        });
        if self.rename {
            self.rename_field(ui);
        } else if self
            .files
            .iter()
            .enumerate()
            .any(|(i, s)| i != active && (s.cmd || !s.text.trim().is_empty()))
        {
            let mut selected = active;
            crate::ui_style::controls::Choice::from_id_salt("cmd_sheets")
                .selected_text(&self.files[active].name)
                .width(155.)
                .show_ui(ui, |ui| {
                    for (index, file) in self.files.iter().enumerate() {
                        if file.cmd || !file.text.trim().is_empty() {
                            ui.selectable_value(&mut selected, index, &file.name);
                        }
                    }
                });
            if selected != active {
                self.focus_row(selected, 0);
            }
        } else if self.files[active].name != "Komutlar" {
            ui.strong(&self.files[active].name);
        }
    }
    fn rename_field(&mut self, ui: &mut Ui) {
        let edit = ui.add(
            TextEdit::singleline(&mut self.files[self.active].name)
                .char_limit(48)
                .desired_width(150.),
        );
        self.dirty |= edit.changed();
        if ui.button("Tamam").clicked()
            || edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
        {
            self.rename = false;
        }
    }
    fn tabs(&mut self, ui: &mut Ui) -> bool {
        ui.horizontal_wrapped(|ui| {
            for (index, file) in self.files.iter().enumerate() {
                if !file.cmd && file.text.trim().is_empty() && index != self.active {
                    continue;
                }
                let response = ui
                    .selectable_label(
                        index == self.active,
                        RichText::new(&file.name)
                            .strong()
                            .color(if index == self.active {
                                Color32::WHITE
                            } else {
                                INK
                            }),
                    )
                    .on_hover_text("Sağ tıklayarak adını değiştirin veya silin.");
                if response.clicked() {
                    self.active = index;
                    self.row = 0;
                    self.rename = response.double_clicked();
                    self.jump = true;
                }
                crate::menu::context_menu(&response, |ui| {
                    if crate::menu::Symbol::Rename.row(ui, "Adını değiştir") {
                        self.active = index;
                        self.row = 0;
                        self.rename = true;
                        ui.close();
                    }
                    crate::menu::separator(ui);
                    if crate::menu::Symbol::Delete.row(ui, "Listeyi sil") {
                        self.deleting = Some(index);
                        ui.close();
                    }
                });
            }
            if self.rename {
                self.rename_field(ui);
            }
            !self.files[self.active].cmd
                && ui
                    .button(RichText::new("Komutları yönet").color(BLUE))
                    .on_hover_text("Komut ekle, düzenle ve önizle")
                    .clicked()
        })
        .inner
    }
    fn lookup(&mut self, ui: &Ui, book: &Book, id: String) {
        self.source.clone_from(&id);
        self.databases.clear();
        let (tx, rx) = mpsc::channel();
        self.lookup = Some(rx);
        self.hint = "Veritabanları alınıyor…".into();
        let ctx = ui.ctx().clone();
        let book = book.clone();
        if std::thread::Builder::new()
            .name("task-schemas".into())
            .spawn(move || {
                let _ = tx.send(book.list_for_task(&id));
                ctx.request_repaint();
            })
            .is_err()
        {
            self.lookup = None;
            self.hint = "Liste alınamadı.".into();
        }
    }
    fn suggestions(&mut self, ui: &mut Ui, plan: &Plan, book: &Book) {
        if let Some(rx) = &self.lookup
            && let Ok(result) = rx.try_recv()
        {
            self.lookup = None;
            match result {
                Ok(names) => {
                    self.databases = names;
                    self.hint.clear();
                }
                Err(e) => self.hint = e,
            }
        }
        let line = self.current();
        let disabled = line.trim_start().starts_with('#');
        let Ok(mut fields) = script::words(script::body(line)) else {
            ui.weak("Boşluk içeren yolları çift tırnak içine alın.");
            return;
        };
        let def = fields.first().and_then(|s| plan.commands.get(s));
        let mut changed = false;
        match def.map(super::commands::Definition::kind) {
            Some(Kind::Database) => {
                fields.resize_with(fields.len().max(4), String::new);
                let choices = book.choices(false);
                ui.menu_button("Sunucu", |ui| {
                    if choices.is_empty() {
                        ui.label("Veritabanları’na MySQL veya MariaDB bağlantısı ekleyin.");
                    }
                    for (id, label) in choices {
                        if ui.button(&label).clicked() {
                            fields[1] = label;
                            self.lookup(ui, book, id);
                            changed = true;
                            ui.close();
                        }
                    }
                });
                let resolved = book.task_source(&fields[1], &fields[2]);
                if let Err(e) = &resolved
                    && ui
                        .button(RichText::new("Bağlantı ekle").color(AMBER))
                        .on_hover_text(e)
                        .clicked()
                {
                    self.add_server = Some((fields[1].clone(), fields[2].clone()));
                }
                let current = resolved.ok();
                let mut db = plan
                    .items
                    .iter()
                    .filter(|i| {
                        i.kind == Kind::Database
                            && !i.database.is_empty()
                            && current.as_ref().is_some_and(|id| *id == i.source)
                    })
                    .map(|i| i.database.clone())
                    .collect::<Vec<_>>();
                if current.as_ref() == Some(&self.source) {
                    db.extend(self.databases.iter().cloned());
                }
                db.sort();
                db.dedup();
                ui.menu_button("Veritabanı", |ui| {
                    if let Some(id) = &current {
                        if ui.button("Listeyi yenile").clicked() {
                            self.lookup(ui, book, id.clone());
                            ui.close();
                        }
                    } else {
                        ui.weak("Önce sunucu seçin.");
                    }
                    ScrollArea::vertical().max_height(270.).show(ui, |ui| {
                        for name in db.into_iter().filter(|name| !name.contains(['\n', '\r'])) {
                            if ui.button(&name).clicked() {
                                fields[2] = name;
                                changed = true;
                                ui.close();
                            }
                        }
                    });
                });
                changed |= folder(ui, &mut fields[3]);
                ui.menu_button("Yerel kopya", |ui| {
                    if ui.button("Yalnız SQL dosyası").clicked() {
                        fields.truncate(4);
                        changed = true;
                        ui.close();
                    }
                    for (_, label) in book.choices(true) {
                        if ui.button(&label).clicked() {
                            fields.truncate(4);
                            fields.push(label);
                            changed = true;
                            ui.close();
                        }
                    }
                });
                if current.as_ref() == Some(&self.source) && !self.hint.is_empty() {
                    ui.weak(&self.hint);
                }
            }
            Some(Kind::Git) => {
                fields.resize_with(fields.len().max(4), String::new);
                ui.menu_button("Depo seç", |ui| {
                    let mut any = false;
                    for item in plan.items.iter().filter(|i| i.kind == Kind::Git) {
                        any = true;
                        if ui
                            .button(format!("{} · {}", item.repo, item.branch))
                            .clicked()
                        {
                            fields[1].clone_from(&item.repo);
                            fields[2].clone_from(&item.branch);
                            fields[3].clone_from(&item.path);
                            changed = true;
                            ui.close();
                        }
                    }
                    if !any {
                        ui.weak("Kayıtlı depo yok.");
                    }
                });
                changed |= folder(ui, &mut fields[3]);
                let mut archive = fields.get(4).is_some_and(|s| s == "ARŞİV");
                if ui
                    .check(&mut archive, "Arşivle")
                    .on_hover_text(
                        "Yerel değişiklikler olsa bile eski klasörü saklayıp yeni kopyaya geç.",
                    )
                    .changed()
                {
                    fields.truncate(4);
                    if archive {
                        fields.push("ARŞİV".into());
                    }
                    changed = true;
                }
                ui.weak("GIT   hesap/depo   dal   klasör");
            }
            Some(Kind::Command) => {
                if ui.button("Dosya seç").clicked()
                    && let Some(path) = rfd::FileDialog::new()
                        .add_filter("Program veya komut", &["bat", "cmd", "exe", "ps1"])
                        .pick_file()
                {
                    fields.truncate(1);
                    fields.push(path.display().to_string());
                    changed = true;
                }
                ui.weak("BAT, CMD, PS1 veya EXE");
            }
            Some(Kind::Custom) => {
                if let Some(d) = def {
                    ui.colored_label(BLUE, format!("{}   {}", d.name, d.params));
                }
            }
            None => {
                for verb in ["YEDEKLE", "GIT", "ÇALIŞTIR"] {
                    if ui.button(verb).clicked() {
                        self.insert(&format!("{verb}  "));
                    }
                }
                if plan.commands.0.len() > 3 {
                    ui.menu_button("Komut ekle", |ui| {
                        for d in plan.commands.0.iter().skip(3) {
                            if ui.button(format!("{}   {}", d.name, d.params)).clicked() {
                                self.insert(&format!("{}  ", d.name));
                                ui.close();
                            }
                        }
                    });
                }
                if ui.available_width() > 200. {
                    ui.weak("# ile başlayan satırlar çalışmaz.");
                }
            }
        }
        if changed {
            let prefix = if disabled { "# " } else { "" };
            self.replace(&format!("{prefix}{}", script::join(&fields)));
        }
    }

    fn lines(&mut self, ui: &mut Ui, plan: &Plan, running: Option<usize>, pending: &[usize]) {
        let active = self.active;
        let file = &mut self.files[active];
        let mut colors = std::collections::HashMap::new();
        if plan
            .sheets()
            .nth(active)
            .is_some_and(|saved| saved.text == file.text)
        {
            for (idx, item) in plan
                .items
                .iter()
                .enumerate()
                .filter(|(_, i)| i.sheet == active && i.enabled)
            {
                if Some(idx) == running {
                    colors.insert(item.row, BLUE);
                } else if let Some(log) = &item.last {
                    colors.insert(item.row, if log.success { GREEN } else { DANGER });
                }
            }
        }
        for &row in pending {
            colors.insert(row, AMBER);
        }
        let font = FontId::monospace(14.);
        let mut layout = |ui: &Ui, buf: &dyn egui::TextBuffer, _: f32| {
            let mut job = egui::text::LayoutJob {
                first_row_min_height: 17.,
                ..Default::default()
            };
            for (idx, line) in buf.as_str().split_inclusive('\n').enumerate() {
                let color = colors.get(&idx).copied().unwrap_or_else(|| {
                    if file.cmd {
                        if line.trim_start().starts_with('#') {
                            MUTED
                        } else {
                            INK
                        }
                    } else if let Some(note) = line.trim_start().strip_prefix('#') {
                        if matches!(
                            note.split_whitespace().next(),
                            Some("YEDEKLE" | "GIT" | "ÇALIŞTIR")
                        ) {
                            MUTED
                        } else {
                            BLUE
                        }
                    } else {
                        INK
                    }
                });
                job.append(
                    line,
                    0.,
                    egui::TextFormat {
                        font_id: font.clone(),
                        line_height: Some(ROW),
                        color,
                        ..Default::default()
                    },
                );
            }
            ui.fonts_mut(|fonts| fonts.layout_job(job))
        };
        let h = (ui.available_height()
            - if !file.cmd && plan.history.is_empty() {
                88.
            } else {
                148.
            })
        .max(90.);
        egui::Frame::new()
            .fill(Color32::WHITE)
            .stroke(egui::Stroke::new(1., EDGE))
            .inner_margin(8)
            .corner_radius(7)
            .show(ui, |ui| {
                ScrollArea::both()
                    .id_salt(("task_rows", active))
                    .max_height(h)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let start = ui.cursor().min;
                        let gutter = 48.;
                        let id = ui.make_persistent_id(("cmd", self.generation, active));
                        if self.jump {
                            let end = file
                                .text
                                .split('\n')
                                .take(self.row + 1)
                                .map(|s| s.chars().count() + 1)
                                .sum::<usize>()
                                .saturating_sub(1);
                            let mut state = TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
                            state
                                .cursor
                                .set_char_range(Some(egui::text::CCursorRange::one(
                                    egui::text::CCursor::new(end),
                                )));
                            state.store(ui.ctx(), id);
                            ui.memory_mut(|m| m.request_focus(id));
                            self.jump = false;
                        }
                        let w = (ui.available_width() - gutter - 15.).max(180.);
                        let out = ui
                            .horizontal_top(|ui| {
                                ui.add_space(gutter);
                                TextEdit::multiline(&mut file.text)
                                    .id(id)
                                    .code_editor()
                                    .font(font.clone())
                                    .frame(false)
                                    .desired_width(w)
                                    .desired_rows(5)
                                    .char_limit(250_000)
                                    .hint_text(if file.cmd {
                                        "Windows komutlarını yazın…"
                                    } else {
                                        "Bir komut seçin veya buraya yazın…"
                                    })
                                    .layouter(&mut layout)
                                    .show(ui)
                            })
                            .inner;
                        crate::ui_style::paste::literal(&out.response);
                        self.dirty |= out.response.changed();
                        if let Some(cursor) = out.cursor_range {
                            self.row = file
                                .text
                                .chars()
                                .take(cursor.primary.index)
                                .filter(|c| *c == '\n')
                                .count();
                        }
                        self.row = self.row.min(out.galley.rows.len().saturating_sub(1));
                        for (idx, row) in out.galley.rows.iter().enumerate() {
                            let rect = egui::Rect::from_min_size(
                                egui::pos2(start.x, out.galley_pos.y + row.pos.y - 1.),
                                vec2(gutter - 6., 17.),
                            );
                            if !ui.is_rect_visible(rect) {
                                continue;
                            }
                            if ui
                                .interact(rect, id.with(idx), egui::Sense::click())
                                .clicked()
                            {
                                self.row = idx;
                                self.jump = true;
                            }
                            if idx == self.row {
                                ui.painter().rect_filled(rect, 4., HOVER);
                            }
                            let ink = colors.get(&idx).copied().unwrap_or(if idx == self.row {
                                BLUE
                            } else {
                                MUTED
                            });
                            ui.painter().text(
                                rect.center(),
                                egui::Align2::CENTER_CENTER,
                                format!("{:02}", idx + 1),
                                FontId::monospace(13.),
                                ink,
                            );
                        }
                    });
            });
    }
}
fn folder(ui: &mut Ui, value: &mut String) -> bool {
    if ui.button("Klasör seç").clicked()
        && let Some(path) = pick_folder(value)
    {
        *value = path.display().to_string();
        true
    } else {
        false
    }
}

impl Center {
    fn confirm_delete(&mut self, ui: &mut Ui, index: usize) {
        let Some(sheet) = self.editor.files.get(index).map(|s| s.name.clone()) else {
            self.editor.deleting = None;
            return;
        };
        super::ui::block(ui, |ui| {
            ui.heading(format!("“{sheet}” listesi silinsin mi?"));
            ui.label(
                "Bu listedeki satırlar ve zamanlama silinir. Bilgisayardaki dosyalar korunur.",
            );
            ui.horizontal(|ui| {
                if ui.button("Vazgeç").clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                    self.editor.deleting = None;
                }
                if crate::ui_style::fluent::inline_remove(
                    ui,
                    "Evet, listeyi sil",
                    self.worker.is_none(),
                ) {
                    let mut plan = self.plan.clone();
                    plan.remove_sheet(index);
                    if index <= self.plan.extra.len() && !self.store(plan) {
                        self.editor.deleting = None;
                        return;
                    }
                    self.editor.remove(index, &self.plan);
                    self.output.clear();
                    self.message = "Liste silindi.".into();
                }
            });
        });
    }
    pub(super) fn overview(&mut self, ui: &mut Ui, book: &Book) {
        if self.editor.files.is_empty() {
            self.plan.prepare(book);
            self.editor.load(&self.plan);
        }
        if self.manager.is_some() {
            self.manage_commands(ui);
            return;
        }
        if let Some(index) = self.editor.deleting {
            self.confirm_delete(ui, index);
            return;
        }
        let ready = self.worker.is_none() && ui.is_enabled();
        let key = |key, mods| ready && ui.input_mut(|i| i.consume_key(mods, key));
        let mut save = key(Key::S, Modifiers::CTRL);
        let mut all = key(Key::F5, Modifiers::NONE);
        let mut one = key(Key::F9, Modifiers::NONE);
        let mut duplicate = key(Key::D, Modifiers::CTRL);
        let editor = &mut self.editor;
        ui.spacing_mut().item_spacing = vec2(7., 6.);
        ui.spacing_mut().interact_size.y = 30.;
        let old = editor.active;
        if !editor.files[editor.active].cmd && ui.add_enabled_ui(ready, |ui| editor.tabs(ui)).inner
        {
            self.manager = Some(super::commands::Manager::open(
                &self.plan.commands,
                if editor.files[editor.active].cmd {
                    ""
                } else {
                    editor.current()
                },
            ));
            return;
        }
        if editor.deleting.is_some() {
            return;
        }
        if editor.active != old {
            self.output.clear();
            self.message.clear();
        }
        let cmd_mode = editor.files[editor.active].cmd;
        let pending = if !cmd_mode
            && self
                .plan
                .sheets()
                .nth(editor.active)
                .is_some_and(|s| s.text == editor.files[editor.active].text)
        {
            self.plan
                .items
                .iter()
                .filter(|i| {
                    i.sheet == editor.active
                        && i.enabled
                        && i.kind == Kind::Database
                        && i.source.is_empty()
                        && i.values
                            .first()
                            .is_some_and(|v| book.task_source(v, &i.database).is_err())
                })
                .map(|i| i.row)
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        egui::Frame::new()
            .fill(Color32::WHITE)
            .inner_margin(8)
            .corner_radius(7)
            .stroke((1., EDGE))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    save |= super::ui::save_button(ui, ready);
                    all |= primary(ui, "▶  Çalıştır   F5", ready, false);
                    let line_button =
                        ui.add_enabled(ready, egui::Button::new("Satırı çalıştır   F9"));
                    one |= line_button.clicked();
                    if cmd_mode {
                        line_button
                            .clone()
                            .on_hover_text("Satır işlemleri için sağ tıklayın");
                        crate::menu::context_menu(&line_button, |ui| {
                            duplicate |= crate::menu::Symbol::Duplicate.key(
                                ui,
                                "Satırı çoğalt",
                                "Ctrl+D",
                                true,
                            );
                            let line = editor.current();
                            let title = if line.trim_start().starts_with('#') {
                                "Satırı aç"
                            } else {
                                "Satırı kapat"
                            };
                            if crate::menu::Symbol::Edit.key(
                                ui,
                                title,
                                "",
                                ready && !line.trim().is_empty(),
                            ) {
                                editor.toggle_row();
                                ui.close();
                            } else if duplicate {
                                ui.close();
                            }
                        });
                    }
                    if self.worker.is_some()
                        && ui.button("■  Durdur").clicked()
                        && let Some(w) = &self.worker
                    {
                        w.stop.store(true, Ordering::Release);
                        self.message = "Durduruluyor…".into();
                    }
                    ui.add_enabled_ui(ready, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            if cmd_mode {
                                let file = &mut editor.files[editor.active];
                                let path = if file.folder.is_empty() {
                                    "Belgeler"
                                } else {
                                    &file.folder
                                };
                                if ui.button("Çalışma klasörü").on_hover_text(path).clicked()
                                    && let Some(dir) = pick_folder(&file.folder)
                                {
                                    file.folder = dir.display().to_string();
                                    editor.dirty = true;
                                }
                            }
                            editor.schedule(ui);
                        });
                    });
                });
                if !cmd_mode {
                    ui.separator();
                    ui.add_enabled_ui(ready, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(format!("Satır {:02}", editor.row + 1))
                                    .strong()
                                    .color(BLUE),
                            );
                            duplicate |= ui
                                .button("Çoğalt")
                                .on_hover_text("Satırı çoğalt   Ctrl+D")
                                .clicked();
                            let disabled = editor.current().trim_start().starts_with('#');
                            let cmd = script::body(editor.current())
                                .split_whitespace()
                                .next()
                                .unwrap_or_default()
                                .to_uppercase();
                            if self.plan.commands.get(&cmd).is_some()
                                && ui
                                    .button(if disabled {
                                        "Satırı aç"
                                    } else {
                                        "Satırı kapat"
                                    })
                                    .on_hover_text("Satırı aç veya kapat")
                                    .clicked()
                            {
                                editor.toggle_row();
                            }
                            editor.suggestions(ui, &self.plan, book);
                        });
                    });
                }
                if ready && duplicate {
                    editor.duplicate();
                }
            });
        if let Some(row) = pending.first() {
            egui::Frame::new()
                .fill(Color32::from_rgb(255, 246, 228))
                .inner_margin(7)
                .corner_radius(5)
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(
                            AMBER,
                            format!("{} satır bağlantı bekliyor", pending.len()),
                        );
                        if ui.link(format!("{}. satıra git", row + 1)).clicked() {
                            editor.row = *row;
                            editor.jump = true;
                        }
                        if ui.available_width() > 270. {
                            ui.label("Sunucu seçin veya bağlantı ekleyin.");
                        }
                    });
                });
        }
        ui.add_enabled_ui(self.worker.is_none(), |ui| {
            editor.lines(ui, &self.plan, self.running, &pending);
        });
        let mut reset = false;
        ui.horizontal_wrapped(|ui| {
            if cmd_mode {
                ui.strong("CMD çıktısı");
            } else {
                ui.strong("Çalışma sonuçları");
            }
            if !self.output.is_empty() && ui.button("Çıktıyı temizle").clicked() {
                self.output.clear();
            }
            if self.worker.is_some() {
                ui.spinner();
            }
            if editor.dirty {
                ui.colored_label(AMBER, "Kaydedilmedi");
                if editor.reset {
                    if ui.small_button("Tüm değişiklikleri sil").clicked() {
                        reset = true;
                    }
                    if ui.small_button("Vazgeç").clicked() {
                        editor.reset = false;
                    }
                } else if ui.button("Geri al").clicked() {
                    editor.reset = true;
                }
            }
            if !self.message.is_empty() {
                ui.colored_label(
                    if self.message.contains("kaydedildi") {
                        GREEN
                    } else {
                        INK
                    },
                    &self.message,
                );
            }
        });
        if reset {
            editor.load(&self.plan);
            self.message.clear();
        }
        if save {
            match self.plan.compile(&editor.files, book) {
                Ok(p) => {
                    if self.store(p) {
                        self.editor.dirty = false;
                        self.editor.reset = false;
                    }
                }
                Err(e) => self.message = e,
            }
        } else if all || one {
            if self.editor.dirty && !cmd_mode {
                self.message = "Çalıştırmadan önce değişiklikleri kaydedin (Ctrl+S).".into();
            } else {
                self.run(
                    ui.ctx(),
                    if one {
                        Run::One(self.editor.row)
                    } else {
                        Run::All
                    },
                );
            }
        }
        ScrollArea::vertical()
            .id_salt("task_results")
            .max_height(ui.available_height().max(64.))
            .show(ui, |ui| {
                if !self.output.is_empty() {
                    ui.add(
                        egui::Label::new(RichText::new(&self.output).monospace().color(INK))
                            .selectable(true)
                            .wrap(),
                    );
                }
                if self.plan.history.is_empty() && !cmd_mode {
                    ui.weak("Henüz çalışma kaydı yok.");
                }
                for log in &self.plan.history {
                    if cmd_mode
                        && log.name.strip_prefix("CMD · ")
                            != Some(self.editor.files[self.editor.active].name.as_str())
                    {
                        continue;
                    }
                    ui.horizontal(|ui| {
                        ui.colored_label(
                            if log.success { GREEN } else { DANGER },
                            if log.success { "✓" } else { "!" },
                        );
                        ui.weak(&log.stamp);
                        ui.strong(&log.name);
                        ui.add(egui::Label::new(&log.detail).truncate())
                            .on_hover_text(&log.detail);
                    });
                }
            });
    }
}
