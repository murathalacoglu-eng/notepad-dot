use super::{Arc, Dialog, Editor, Kind, Path, Remote, Result, Sheet, model};
use crate::{
    dialog::{self, Role},
    ui_style::controls::Choice,
};
impl Sheet {
    fn dialog(
        &mut self,
        ctx: &egui::Context,
        path: &Path,
        profiles: &[(String, String)],
    ) -> Result<()> {
        let Some(mut dlg) = self.dialog.take() else {
            return Ok(());
        };
        let mut pending = None;
        let cancel;
        match &mut dlg {
            Dialog::Column(index, col) => {
                let answer = dialog::show(
                    ctx,
                    "sheet_column",
                    "Sütun ayarları",
                    |ui| {
                        dialog::field_label(ui, "Başlık");
                        ui.add(dialog::input(&mut col.name));
                        dialog::field_label(ui, "Tür");
                        Choice::from_id_salt("column_type")
                            .width(ui.available_width())
                            .selected_text(col.kind.label())
                            .show_ui(ui, |ui| {
                                for ty in Kind::ALL {
                                    if ui.selectable_value(&mut col.kind, ty, ty.label()).changed()
                                    {
                                        col.rule.clear();
                                    }
                                }
                            });
                        ui.add(egui::Slider::new(&mut col.width, 24..=900).text("Genişlik"));
                        let tip = match col.kind {
                            Kind::Days => "Tarih sütununun harfi · C",
                            Kind::Formula => "Aynı satırdaki sayı sütunları · =B*C veya =(B+C)/2",
                            Kind::Choice => "Seçenekler · Aktif,Pasif,Bakım",
                            Kind::Vault | Kind::Connect => {
                                ui.label(
                                    "Yalnız kayıtlı profillere bağlanır. Parola tabloya yazılmaz.",
                                );
                                ""
                            }
                            _ => "",
                        };
                        if !tip.is_empty() {
                            dialog::field_label(ui, tip);
                            ui.add(dialog::input(&mut col.rule));
                        }
                        if !self.error.is_empty() {
                            ui.colored_label(ui.visuals().error_fg_color, &self.error);
                        }
                    },
                    &[("Kaydet", Role::Primary), ("İptal", Role::Secondary)],
                    Some(1),
                );
                if answer == Some(0) {
                    if let Err(error) = self.configure(path, *index, col.clone()) {
                        self.dialog = Some(dlg);
                        return Err(error);
                    }
                    return Ok(());
                }
                cancel = answer == Some(1);
            }
            Dialog::Link(r, c, q) => {
                let mut value = None;
                let col = &self.data.cols[*c];
                let answer = dialog::show(
                    ctx,
                    "sheet_pick",
                    &col.name,
                    |ui| {
                        if col.kind.linked() {
                            ui.label(
                                "Mevcut bağlantı profilini seçin. Parola tabloya kopyalanmaz.",
                            );
                            ui.add(dialog::input(q).hint_text("Ara…"));
                        }
                        egui::ScrollArea::vertical()
                            .max_height(240.)
                            .show(ui, |ui| {
                                if col.kind == Kind::Choice {
                                    for v in col.rule.split(',').map(str::trim) {
                                        if ui
                                            .selectable_label(self.data.raw(*r, *c) == v, v)
                                            .clicked()
                                        {
                                            value = Some(v.to_owned());
                                        }
                                    }
                                } else {
                                    if profiles.is_empty() {
                                        ui.weak("Önce bağlantı panelinde bir hesap kaydedin.");
                                    }
                                    for (id, name) in profiles {
                                        if crate::notes::fold(name).contains(&crate::notes::fold(q))
                                            && ui
                                                .selectable_label(
                                                    self.data.raw(*r, *c) == id.as_str(),
                                                    name,
                                                )
                                                .clicked()
                                        {
                                            value = Some(id.clone());
                                        }
                                    }
                                }
                            });
                    },
                    &[("Temizle", Role::Secondary), ("İptal", Role::Secondary)],
                    Some(1),
                );
                if answer == Some(0) {
                    value = Some(String::new());
                }
                if let Some(v) = value {
                    let mut next = self.data.clone();
                    next.ensure(*r, *c)?;
                    Arc::make_mut(&mut next.rows[*r])[*c].v = v;
                    pending = Some(next);
                }
                cancel = answer == Some(1);
            }
        }
        if let Some(next) = pending {
            if let Err(e) = self.commit(path, next) {
                self.dialog = Some(dlg);
                return Err(e);
            }
        } else if !cancel {
            self.dialog = Some(dlg);
        } else {
            self.error.clear();
        }
        Ok(())
    }
}
use super::letter;
use super::model::{MAX_COLS, MAX_ROWS};
use eframe::egui::{self, Color32, Key, RichText, TextEdit, Ui};

pub(super) const fn tint(v: u8) -> Color32 {
    match v {
        1 => Color32::from_rgb(239, 176, 29),
        2 => Color32::from_rgb(45, 180, 110),
        3 => Color32::from_rgb(230, 78, 85),
        4 => Color32::from_rgb(54, 150, 249),
        5 => Color32::from_rgb(162, 102, 224),
        _ => Color32::TRANSPARENT,
    }
}

impl Sheet {
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        path: &Path,
        remote: &Remote,
        open: &mut Option<String>,
    ) -> Result<()> {
        if self.access_ui(ui, path) {
            return Ok(());
        }
        if ui.input(|i| {
            i.pointer.any_pressed()
                && i.pointer
                    .interact_pos()
                    .is_some_and(|p| !ui.max_rect().contains(p))
        }) {
            self.grid_focus = false;
        }
        let today = model::today();
        if self.day != today {
            self.day = today;
            self.rebuild();
        }
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs(60));
        let profiles = if self.data.cols.iter().any(|c| c.kind.linked()) {
            remote.sheet_profiles()
        } else {
            Vec::new()
        };
        if self.reveal && self.grid_focus && self.editor.is_none() && self.dialog.is_none() {
            ui.memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            });
        }
        if self.dialog.is_none()
            && self.editor.is_none()
            && self.grid_focus
            && !ui.ctx().wants_keyboard_input()
            && !egui::Popup::is_any_open(ui.ctx())
        {
            self.keys(ui, path)?;
        }
        self.toolbar(ui, path)?;
        if self.locked {
            return Ok(());
        }
        let (y, c) = self.selected;
        let col = self.data.column(c);
        ui.horizontal(|ui| {
            ui.strong(format!("{}{}", letter(c), y + 1));
            ui.separator();
            ui.weak(col.kind.label());
            if col.kind.calculated() {
                ui.monospace(&col.rule);
            }
            if let Some(&r) = self.view.get(y) {
                let raw = self.data.raw(r, c);
                if col.kind.linked() {
                    if ui.button("Kayıt seç…").clicked() {
                        self.dialog = Some(Dialog::Link(r, c, String::new()));
                    }
                    if !raw.is_empty() {
                        if col.kind == Kind::Connect && ui.button("Bağlan").clicked() {
                            *open = Some(raw.to_owned());
                        }
                        if col.kind == Kind::Vault {
                            remote.sheet_credentials(ui, raw);
                        }
                    }
                } else {
                    if matches!(col.kind, Kind::Ip | Kind::Web)
                        && !raw.is_empty()
                        && ui.button("Tarayıcıda aç").clicked()
                    {
                        *open = if col.kind == Kind::Ip {
                            raw.parse::<std::net::IpAddr>().ok().map(|ip| match ip {
                                std::net::IpAddr::V4(v) => format!("http://{v}"),
                                std::net::IpAddr::V6(v) => format!("http://[{v}]"),
                            })
                        } else {
                            model::web(raw)
                        };
                    }
                    let value = if raw.starts_with('=') {
                        raw.to_string()
                    } else {
                        self.data.display(r, c, self.day)
                    };
                    ui.add(egui::Label::new(value).truncate());
                }
            }
        });
        self.grid(ui, path, &profiles, open)?;
        self.dialog(ui.ctx(), path, &profiles)
    }
    fn toolbar(&mut self, ui: &mut Ui, path: &Path) -> Result<()> {
        ui.horizontal_wrapped(|ui| -> Result<()> {
            if path.as_os_str().is_empty() || self.key.is_none() {
                let label = if path.as_os_str().is_empty() {
                    "Kaydet…"
                } else {
                    "Eski biçim · .table olarak kaydet…"
                };
                if ui
                    .button(label)
                    .on_hover_text("Yeni dosya oluşturur. Özgün dosya korunur.")
                    .clicked()
                {
                    self.save_copy = true;
                }
            } else {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(path.file_stem().unwrap_or_default().to_string_lossy())
                            .strong(),
                    )
                    .truncate(),
                )
                .on_hover_text(crate::explorer_fs::display_path(path));
            }
            ui.separator();
            if ui.button("+ Satır").clicked() && self.finish(path) {
                self.add(path)?;
            }
            if ui
                .add_enabled(
                    self.data.cols.len() < MAX_COLS,
                    egui::Button::new("+ Sütun"),
                )
                .clicked()
                && self.finish(path)
            {
                let c = self.data.cols.len();
                let mut next = self.data.clone();
                next.extend_cols(c)?;
                self.commit(path, next)?;
                self.select((0, c), false);
                self.reveal = true;
            }
            if ui.button("Sütun ayarları").clicked() && self.finish(path) {
                let c = self.selected.1;
                self.dialog = Some(Dialog::Column(c, self.data.column(c)));
            }
            if ui
                .add_enabled(!self.undo.is_empty(), egui::Button::new("↶"))
                .on_hover_text("Geri al")
                .clicked()
                && self.finish(path)
            {
                self.history(path, false)?;
            }
            if ui
                .add_enabled(!self.redo.is_empty(), egui::Button::new("↷"))
                .on_hover_text("Yinele")
                .clicked()
                && self.finish(path)
            {
                self.history(path, true)?;
            }
            ui.menu_button("Renk", |ui| {
                for (i, label) in ["Temizle", "Sarı", "Yeşil", "Kırmızı", "Mavi", "Mor"]
                    .iter()
                    .enumerate()
                {
                    if ui
                        .button(
                            RichText::new(*label)
                                .background_color(tint(i as u8).gamma_multiply(0.38)),
                        )
                        .clicked()
                    {
                        if self.finish(path)
                            && let Err(e) = self.paint_range(path, Some(i as u8))
                        {
                            self.error = e;
                        }
                        ui.close();
                    }
                }
            });
            if ui
                .button("Dışa aktar…")
                .on_hover_text("XLSX · CSV · TSV · Kasa ve bağlantı sütunları hariç")
                .clicked()
                && self.finish(path)
            {
                self.prompt = Some(super::Prompt::export());
            }
            if self.key.is_some() {
                use crate::menu::{self, Symbol};
                let more = ui
                    .button("•••")
                    .on_hover_text("Parola ve kayıt seçenekleri");
                menu::popup_menu(&more).show(|ui| {
                    let protected = self.protected();
                    let label = if protected {
                        "Parolayı kaldır…"
                    } else {
                        "Parola ekle…"
                    };
                    if Symbol::SiteKey.row(ui, label) && self.finish(path) {
                        self.prompt = Some(super::Prompt::change(protected));
                    }
                    if protected && Symbol::SiteKey.row(ui, "Kilitle") && self.finish(path) {
                        *self = Self {
                            locked: true,
                            ..Self::default()
                        };
                        ui.ctx().request_repaint();
                    }
                    menu::separator(ui);
                    if Symbol::Save.row(ui, "Farklı kaydet…") {
                        self.save_copy = true;
                    }
                    if Symbol::Clock.row(ui, "Önceki sürümü ayrı kaydet…")
                        && let Err(msg) = self.save_previous(path)
                    {
                        self.error = msg;
                    }
                });
            }
            Ok(())
        })
        .inner?;
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            let old = self.filter;
            Choice::from_id_salt("filter_col")
                .width(140.)
                .truncate()
                .selected_text(
                    self.filter
                        .map_or("Tüm sütunlar", |i| self.data.cols[i].name.as_str()),
                )
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.filter, None, "Tüm sütunlar");
                    for (i, col) in self
                        .data
                        .cols
                        .iter()
                        .enumerate()
                        .filter(|(_, col)| !col.kind.linked())
                    {
                        ui.selectable_value(&mut self.filter, Some(i), &col.name);
                    }
                });
            let search = ui.add(
                TextEdit::singleline(&mut self.search)
                    .hint_text("Ara ve filtrele…")
                    .desired_width(180.),
            );
            if std::mem::take(&mut self.find) {
                search.request_focus();
            }
            if search.has_focus() {
                self.grid_focus = false;
            }
            let clear = ui.button("Temizle").clicked()
                || (search.lost_focus() && ui.input(|i| i.key_pressed(Key::Escape)));
            if clear {
                self.search.clear();
                self.filter = None;
                self.sort = None;
                self.grid_focus = true;
            }
            if search.changed() || clear || old != self.filter {
                self.selected.0 = 0;
                self.rebuild();
                self.reveal = true;
            }
            ui.weak(format!(
                "{} / {} satır",
                self.view.len(),
                self.data.rows.len()
            ));
            if self.error.is_empty() {
                ui.weak(if self.editor.is_some() {
                    "Düzenleniyor"
                } else if self.key.is_none() {
                    if self.pending {
                        "Kaydedilmedi · Ctrl+S"
                    } else if path.as_os_str().is_empty() {
                        "Adsız tablo"
                    } else {
                        "Eski dosya korunuyor"
                    }
                } else {
                    "Otomatik kayıt"
                });
            }
        });
        if !self.error.is_empty() {
            ui.colored_label(ui.visuals().error_fg_color, &self.error);
        }
        if !self.notice.is_empty() {
            ui.label(&self.notice);
        }
        Ok(())
    }
    fn add(&mut self, path: &Path) -> Result<()> {
        let mut next = self.data.clone();
        if next.rows.len() >= MAX_ROWS {
            return Err("100.000 satır sınırına ulaşıldı.".into());
        }
        next.add_row();
        self.commit(path, next)?;
        self.search.clear();
        self.sort = None;
        self.rebuild();
        self.select((self.view.len() - 1, 0), false);
        self.reveal = true;
        Ok(())
    }
    pub(super) fn edit(&mut self, path: &Path, text: Option<String>) -> Result<()> {
        let (y, c) = self.selected;
        let r = self.row(y);
        let kind = self.data.kind(c);
        if kind.linked() || kind == Kind::Choice {
            self.dialog = Some(Dialog::Link(r, c, String::new()));
        } else if kind == Kind::Check {
            let mut next = self.data.clone();
            next.ensure(r, c)?;
            let v = &mut Arc::make_mut(&mut next.rows[r])[c].v;
            *v = if v == "1" { "0" } else { "1" }.into();
            self.commit(path, next)?;
        } else if !kind.calculated() {
            self.editor = Some(Editor {
                r,
                c,
                text: text.unwrap_or_else(|| self.data.raw(r, c).to_owned()),
                focus: true,
            });
            self.reveal = true;
        } else {
            self.dialog = Some(Dialog::Column(c, self.data.column(c)));
        }
        Ok(())
    }
    pub(super) fn step(&mut self, key: Key, shift: bool, ctrl: bool) {
        let (mut y, mut c) = self.selected;
        let vertical = matches!(
            key,
            Key::ArrowUp | Key::ArrowDown | Key::Enter | Key::PageUp | Key::PageDown
        );
        let end_row = if self.search.is_empty() {
            MAX_ROWS - 1
        } else {
            self.view.len().saturating_sub(1)
        };
        let back = matches!(key, Key::ArrowUp | Key::ArrowLeft | Key::PageUp)
            || shift && matches!(key, Key::Tab | Key::Enter);
        let step = if matches!(key, Key::PageUp | Key::PageDown) {
            20
        } else {
            1
        };
        if key == Key::Home {
            c = 0;
            if ctrl {
                y = 0;
            }
        } else if key == Key::End {
            c = self.data.cols.len() - 1;
            if ctrl {
                y = self.view.len().saturating_sub(1);
            }
        } else if ctrl && key != Key::Tab {
            if vertical {
                y = if back {
                    0
                } else {
                    self.view.len().saturating_sub(1)
                };
            } else {
                c = if back { 0 } else { self.data.cols.len() - 1 };
            }
        } else if vertical {
            y = if back {
                y.saturating_sub(step)
            } else {
                (y + step).min(end_row)
            };
        } else if key == Key::Tab && !back && c + 1 == self.data.cols.len() && y < end_row {
            c = 0;
            y += 1;
        } else if key == Key::Tab && back && c == 0 && y > 0 {
            c = self.data.cols.len() - 1;
            y -= 1;
        } else {
            c = if back {
                c.saturating_sub(1)
            } else {
                (c + 1).min(self.data.cols.len() - 1)
            };
        }
        self.select((y, c), shift && !matches!(key, Key::Tab | Key::Enter));
        self.reveal = true;
    }
    fn keys(&mut self, ui: &Ui, path: &Path) -> Result<()> {
        let events = ui.input(|i| i.events.clone());
        for event in events {
            match event {
                egui::Event::Paste(s) => self.paste(path, &s)?,
                egui::Event::Copy => ui.ctx().copy_text(self.copy()?),
                egui::Event::Cut => {
                    ui.ctx().copy_text(self.copy()?);
                    self.paint_range(path, None)?;
                }
                egui::Event::Text(s) if !s.is_empty() => {
                    self.edit(path, Some(s))?;
                    break;
                }
                egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers: m,
                    ..
                } => match key {
                    Key::Z if m.command => self.history(path, m.shift)?,
                    Key::Y if m.command => self.history(path, true)?,
                    Key::A if m.command => self.select_all(),
                    Key::B | Key::I | Key::U if m.command => self.toggle_style(
                        path,
                        match key {
                            Key::B => 1,
                            Key::I => 2,
                            _ => 4,
                        },
                    )?,
                    Key::Space if m.command => self.select_column(self.selected.1),
                    Key::Space if m.shift => self.select_row(self.selected.0),
                    Key::Delete | Key::Backspace => self.paint_range(path, None)?,
                    Key::F2 => self.edit(path, None)?,
                    Key::Escape => {
                        self.error.clear();
                        self.anchor = self.selected;
                    }
                    Key::ArrowDown
                    | Key::ArrowUp
                    | Key::ArrowLeft
                    | Key::ArrowRight
                    | Key::Tab
                    | Key::Enter
                    | Key::PageDown
                    | Key::PageUp
                    | Key::Home
                    | Key::End => self.step(key, m.shift, m.command),
                    _ => {}
                },
                _ => {}
            }
        }
        Ok(())
    }
    pub(super) const fn select_column(&mut self, c: usize) {
        self.select((0, c), false);
        self.anchor = (self.view.len().saturating_sub(1), c);
    }
    pub(super) const fn select_row(&mut self, y: usize) {
        self.select((y, 0), false);
        self.anchor = (y, self.data.cols.len() - 1);
    }
    pub(super) fn toggle_style(&mut self, path: &Path, mask: u8) -> Result<()> {
        let (y, c) = self.selected;
        let active = self
            .data
            .cell(self.row(y), c)
            .is_some_and(|cell| cell.style & mask != 0);
        self.apply_range(path, false, |cell| {
            if active {
                cell.style &= !mask;
            } else {
                cell.style |= mask;
            }
        })
    }
    pub(super) fn auto_fit(&mut self, ui: &Ui, path: &Path, c: usize) -> Result<()> {
        let font = egui::FontId::proportional(14.);
        let measure = |s: String| {
            ui.painter()
                .layout_no_wrap(s, font.clone(), egui::Color32::WHITE)
                .size()
                .x
        };
        let mut width = measure(self.data.column(c).name);
        if c < self.data.cols.len() {
            for i in 0..self.data.rows.len() {
                width = width.max(measure(self.data.display(i, c, self.day)));
                if width > 875. {
                    break;
                }
            }
        }
        self.size_column(path, c, ((width + 20.).ceil() as u16).max(40))
    }
}
