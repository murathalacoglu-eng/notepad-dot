use super::{Key, Path, PathBuf, Result, Sheet, store};
use crate::dialog::{self, Role};
use eframe::egui;
use zeroize::Zeroizing;
#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Unlock,
    Set,
    Remove,
    Export,
}
pub(super) struct Prompt {
    action: Action,
    first: Zeroizing<String>,
    confirm: Zeroizing<String>,
    error: String,
    focus: bool,
    all: bool,
}
impl Prompt {
    fn new(action: Action) -> Self {
        Self {
            action,
            first: Zeroizing::default(),
            confirm: Zeroizing::default(),
            error: String::new(),
            focus: true,
            all: false,
        }
    }
    pub(super) fn change(remove: bool) -> Self {
        Self::new(if remove { Action::Remove } else { Action::Set })
    }
    pub(super) fn unlock() -> Self {
        Self::new(Action::Unlock)
    }
    pub(super) fn export() -> Self {
        Self::new(Action::Export)
    }
}
impl Sheet {
    pub(super) fn protected(&self) -> bool {
        self.key.as_ref().is_some_and(Key::protected)
    }
    pub(crate) fn save(&mut self, path: &mut Option<PathBuf>, copy: bool) -> bool {
        if self.locked
            || self.has_dialog()
            || !self.finish(path.as_deref().unwrap_or_else(|| Path::new("")))
        {
            return false;
        }
        if !copy && self.key.is_some() {
            self.notice = "Kaydedildi".into();
            return true;
        }
        let mut dialog = rfd::FileDialog::new()
            .set_title("Notepad. Tablosu · Yeni dosya seçin")
            .add_filter("Notepad. Tablosu", &["table"]);
        if let Some(dir) = path.as_deref().and_then(Path::parent) {
            dialog = dialog.set_directory(dir);
        }
        let stem = path
            .as_deref()
            .and_then(Path::file_stem)
            .and_then(|s| s.to_str())
            .unwrap_or("Tablo");
        let Some(mut target) = dialog.set_file_name(format!("{stem}.table")).save_file() else {
            return false;
        };
        if !target
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("table"))
        {
            target.as_mut_os_string().push(".table");
        }
        if let Err(msg) = self.save_to(&target) {
            self.error = msg;
            return false;
        }
        *path = Some(target);
        true
    }
    pub(super) fn save_previous(&mut self, path: &Path) -> Result<()> {
        let key = self.key.as_ref().ok_or("Tablo henüz kaydedilmedi.")?;
        let data = store::previous(path, self.rev, key, &self.data)?;
        let Some(mut target) = rfd::FileDialog::new()
            .set_title("Önceki sürümü ayrı kaydet")
            .add_filter("Notepad. Tablosu", &["table"])
            .set_file_name("Önceki sürüm.table")
            .save_file()
        else {
            return Ok(());
        };
        if !target
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("table"))
        {
            target.as_mut_os_string().push(".table");
        }
        store::create_at(&target, &data, key)?;
        self.notice = "Önceki sürüm ayrı bir dosyaya kaydedildi.".into();
        Ok(())
    }
    pub(super) fn save_to(&mut self, target: &Path) -> Result<()> {
        if self.locked {
            return Err("Tablo kilitli.".into());
        }
        if target.try_exists().map_err(super::err)? {
            return Err("Dosya zaten var. Yeni bir ad seçin.".into());
        }
        let fresh = if self.protected() {
            None
        } else {
            Some(Key::new(None)?)
        };
        let key = fresh
            .as_ref()
            .or(self.key.as_ref())
            .ok_or("Anahtar eksik.")?;
        store::create_at(target, &self.data, key)?;
        if let Some(key) = fresh {
            self.key = Some(key);
        }
        self.rev = 1;
        self.pending = false;
        self.error.clear();
        self.notice = "Kaydedildi".into();
        Ok(())
    }
    pub(super) fn change_password(&mut self, path: &Path, password: Option<&str>) -> Result<()> {
        let old = self.key.as_ref().ok_or("Önce tabloyu kaydedin.")?;
        let new = Key::new(password)?;
        self.rev = store::write(path, self.rev, &self.data, &self.data, old, &new)?;
        self.key = Some(new);
        self.notice = if password.is_some() {
            "Parola eklendi"
        } else {
            "Parola kaldırıldı"
        }
        .into();
        Ok(())
    }
    fn submit(&mut self, path: &Path, p: &Prompt) -> Result<()> {
        match p.action {
            Action::Unlock => {
                let opened = Self::read(path, Some(p.first.as_str()))?;
                if opened.locked {
                    return Err("Tablo açılamadı.".into());
                }
                *self = opened;
            }
            Action::Remove => {
                if !Self::read(path, Some(p.first.as_str()))?.protected() {
                    return Err("Dosya değişti.".into());
                }
                self.change_password(path, None)?;
            }
            Action::Set => {
                if p.first.trim().chars().count() < 8 {
                    return Err("En az 8 karakter girin.".into());
                }
                if p.first.as_str() != p.confirm.as_str() {
                    return Err("Parolalar eşleşmiyor.".into());
                }
                self.change_password(path, Some(p.first.as_str()))?;
            }
            Action::Export => self.export(p.all)?,
        }
        Ok(())
    }
    pub(super) fn access_ui(&mut self, ui: &mut egui::Ui, path: &Path) -> bool {
        if self.locked {
            ui.vertical_centered(|ui| {
                ui.add_space(40.);
                ui.heading("Tablo kilitli");
                if ui.button("Kilidi aç…").clicked() {
                    self.prompt = Some(Prompt::unlock());
                }
            });
        }
        let Some(mut p) = self.prompt.take() else {
            return self.locked;
        };
        let (title, accept) = match p.action {
            Action::Set => ("Tabloya parola ekle", "Parola ekle"),
            Action::Remove => ("Tablo parolasını kaldır", "Kaldır"),
            Action::Unlock => ("Tablonun kilidini aç", "Aç"),
            Action::Export => ("Şifresiz kopya oluştur", "Dışa aktar"),
        };
        let mut enter = false;
        let choice = dialog::show(
            ui.ctx(),
            "table_access",
            title,
            |ui| {
                if p.action == Action::Export {
                    ui.label(format!(
                        "Görünen satırlar   {} / {}",
                        self.view.len(),
                        self.data.rows.len()
                    ));
                    if self.view.len() != self.data.rows.len() {
                        ui.checkbox(&mut p.all, "Tüm satırları aktar");
                    }
                    ui.label("Kopya parola olmadan okunabilir. Formüllerin sonuçları aktarılır. Kasa ve bağlantı sütunları ile hücre biçimleri aktarılmaz.");
                } else {
                    if p.action == Action::Set {
                        ui.label("Parolayı unutursanız dosyayı açamazsınız. Önceden alınan kopyalar değişmez.");
                    }
                    if p.action == Action::Remove {
                        ui.label("Bu dosya artık parola sormadan açılacak.");
                    }
                    dialog::field_label(
                        ui,
                        if p.action == Action::Set {
                            "Yeni parola"
                        } else {
                            "Parola"
                        },
                    );
                    let field = ui.add(dialog::input(&mut p.first).password(true).hint_text(
                        if p.action == Action::Set {
                            "En az 8 karakter"
                        } else {
                            ""
                        },
                    ));
                    if std::mem::take(&mut p.focus) {
                        field.request_focus();
                    }
                    let next = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    enter = if p.action == Action::Set {
                        dialog::field_label(ui, "Parolayı doğrula");
                        let again = ui.add(
                            dialog::input(&mut p.confirm)
                                .password(true)
                                .hint_text("Parolayı tekrar girin"),
                        );
                        if next {
                            again.request_focus();
                        }
                        again.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
                    } else {
                        next
                    };
                }
                if !p.error.is_empty() {
                    ui.colored_label(ui.visuals().error_fg_color, &p.error);
                }
            },
            &[(accept, Role::Primary), ("İptal", Role::Secondary)],
            Some(1),
        );
        if choice != Some(1) {
            if choice == Some(0) || enter {
                match self.submit(path, &p) {
                    Ok(()) => {
                        ui.ctx().request_repaint();
                        return true;
                    }
                    Err(msg) => {
                        p.error = msg;
                        p.focus = true;
                    }
                }
            }
            self.prompt = Some(p);
        }
        true
    }
}
