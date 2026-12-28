use super::{Center, Outcome, Page, title, transfer};
use crate::ui_style::controls::Controls as _;
use crate::{
    remote::database::Book,
    ui_style::fluent::{DANGER, EDGE, primary},
};
use egui::{Color32, Context, RichText, TextEdit, Ui, vec2};
use rfd::FileDialog;
use std::path::{Path, PathBuf};

fn start_folder(value: &str) -> Option<&Path> {
    let path = Path::new(value.trim().trim_matches('"'));
    // A new project or backup destination may not have been created yet.
    if !path.is_absolute() {
        return None;
    }
    path.ancestors().find(|dir| dir.is_dir())
}

pub(super) fn pick_folder(value: &str) -> Option<PathBuf> {
    let mut dialog = FileDialog::new();
    if let Some(dir) = start_folder(value) {
        dialog = dialog.set_directory(dir);
    }
    dialog.pick_folder()
}

pub(super) fn save_button(ui: &mut Ui, enabled: bool) -> bool {
    let r = ui
        .add_enabled(
            enabled,
            egui::Button::new("     Kaydet").min_size(vec2(93., 30.)),
        )
        .on_hover_text("Kaydet   Ctrl+S");
    let pos = egui::pos2(r.rect.left() + 16., r.rect.center().y);
    if !crate::icons::paint_char(
        ui.painter(),
        '\u{e74e}',
        pos,
        15.,
        crate::ui_style::fluent::BLUE,
    ) {
        ui.painter().rect_stroke(
            egui::Rect::from_center_size(pos, vec2(12., 12.)),
            2.,
            (1., crate::ui_style::fluent::BLUE),
            egui::StrokeKind::Inside,
        );
        ui.painter().rect_filled(
            egui::Rect::from_center_size(pos + vec2(0., 2.), vec2(6., 4.)),
            0.,
            crate::ui_style::fluent::BLUE,
        );
    }
    r.clicked()
}

pub(super) fn block(ui: &mut Ui, f: impl FnOnce(&mut Ui)) {
    egui::Frame::new()
        .fill(Color32::WHITE)
        .stroke(egui::Stroke::new(1., EDGE))
        .inner_margin(12)
        .corner_radius(8)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            f(ui);
        });
}
impl Center {
    pub(crate) fn footer(&self, ui: &mut Ui, id: u64) -> bool {
        let flag = if self.worker.is_some() {
            " …"
        } else if self.pending
            || self.plan.git.has_errors()
            || self.broken
            || self
                .plan
                .batches
                .iter()
                .any(super::backups::Batch::has_errors)
            || self
                .plan
                .items
                .iter()
                .any(|i| i.enabled && i.last.as_ref().is_some_and(|l| !l.success))
        {
            " !"
        } else {
            ""
        };
        let text = if ui.available_width() < 185. {
            "◷".into()
        } else {
            format!("◷ {}{flag}", title())
        };
        ui.selectable_label(self.active(id), RichText::new(text).size(12.))
            .on_hover_text("Görevler")
            .clicked()
    }
    pub(super) fn show(&mut self, ui: &mut Ui, book: &Book) -> bool {
        let busy = self.worker.is_some();
        ui.spacing_mut().item_spacing = vec2(9., 8.);
        ui.spacing_mut().interact_size.y = 28.;
        if self.page != Page::Jobs {
            ui.heading("Yedekleme ve geri yükleme");
            if busy {
                ui.spinner();
            }
            if !self.message.is_empty() {
                ui.label(&self.message);
            }
        }
        if !self.primary {
            ui.label("Zamanlama ve yedekleme için uygulamanın ana penceresini kullanın.");
            return false;
        }
        if self.pending {
            block(ui, |ui| {
                ui.strong("Geri yükleme hazır");
                ui.label("Açık belgelerinizi kaydedin. Sistem tepsisinden de çıkıp programı yeniden açın. Görevler o zamana kadar bekler.");
                if ui.button("Bekleyen yüklemeyi iptal et").clicked() {
                    match transfer::cancel() {
                        Ok(()) => {
                            self.pending = false;
                            self.message = "Bekleyen yükleme iptal edildi.".into();
                        }
                        Err(e) => self.message = e,
                    }
                }
            });
            return false;
        }
        if self.page == Page::Jobs {
            if self.broken {
                ui.label("Görev listesi açılamadı. Ayarlar’dan yedeğinizi geri yükleyebilirsiniz.");
            } else {
                self.tasks(ui, book);
            }
            return false;
        }
        if self.editor.dirty || self.dashboard.editing() || self.git.editing() {
            ui.colored_label(
                DANGER,
                "Önce Görevler’e dönüp değişikliklerinizi kaydedin veya geri alın.",
            );
            return false;
        }
        ui.add_enabled_ui(!busy, |ui| self.backup_ui(ui)).inner
    }
    fn backup_ui(&mut self, ui: &mut Ui) -> bool {
        let mut export = false;
        block(ui, |ui| {
            if self.preview.is_none() {
                ui.horizontal_wrapped(|ui| {
                    for (page, text) in [(Page::Backup, "Yedek al"), (Page::Restore, "Geri yükle")]
                    {
                        if ui.selectable_label(page == self.page, text).clicked()
                            && self.page != page
                        {
                            self.clear_secrets();
                            self.message.clear();
                            self.page = page;
                        }
                    }
                });
                ui.separator();
            }
            if let Some(b) = &self.preview {
                ui.separator();
                ui.strong(b.summary());
                ui.weak("Not ve taslaklar birleştirilir. Aynı isimli farklı içerikler numaralandırılır.");
                ui.colored_label(DANGER,"Mevcut ayarlar, bağlantılar, geçmiş ve sekmeler değiştirilecek. Önce açık belgelerinizi kaydedin.");
                ui.check(
                    &mut self.resume_jobs,
                    "Zamanlamaları yedekteki gibi etkinleştir (komutlar otomatik çalışabilir)",
                );
                if let Some(enabled) = b.cmd_setting() {
                    ui.check(
                        &mut self.restore_cmd,
                        if enabled {
                            "Windows CMD özelliklerini bu bilgisayarda aç"
                        } else {
                            "Windows CMD özelliklerini bu bilgisayarda kapat"
                        },
                    );
                }
                ui.check(
                    &mut self.confirm,
                    "Mevcut ayarları ve kayıtları değiştirmeyi onaylıyorum",
                );
                ui.horizontal_wrapped(|ui| {
                    if primary(ui, "Yeniden açılışta yükle", self.confirm, true)
                        && let Some(mut bundle) = self.preview.take()
                    {
                        self.confirm = false;
                        let resume = std::mem::take(&mut self.resume_jobs);
                        let apply_cmd = std::mem::take(&mut self.restore_cmd);
                        self.start(ui.ctx(), move |_, _| {
                            bundle.stage(resume, apply_cmd)?;
                            Ok(Outcome::Staged)
                        });
                    }
                    if ui.button("İptal").clicked() {
                        self.clear_secrets();
                    }
                });
                return;
            }
            if self.page == Page::Backup {
                ui.strong("Tam uygulama yedeği");
                ui.label("Ayarlar, hesaplar, görevler, geçmiş, notlar, taslaklar ve açık metinler tek şifreli dosyaya kaydedilir.");
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Tarayıcı hesaplarını kontrol et").clicked() {
                        self.open_web_accounts = true;
                    }
                    if ui.button("Parola CSV’si ekle…").clicked()
                        && let Some(path) =
                            FileDialog::new().add_filter("CSV", &["csv"]).pick_file()
                    {
                        self.browser_csv = Some(path);
                    }
                });
                if let Some(path) = &self.browser_csv {
                    let remove = ui
                        .horizontal_wrapped(|ui| {
                            ui.label(path.file_name().unwrap_or_default().to_string_lossy());
                            ui.button("Kaldır").clicked()
                        })
                        .inner;
                    if remove {
                        self.browser_csv = None;
                    }
                    ui.weak("Seçilen CSV’deki site hesapları sadece yedeğe eklenir. CSV açık metindir, güvenli saklayın.");
                } else {
                    ui.weak("Tarayıcı hesapları ve adres çubuğundaki anahtarla kaydedilen site parolaları yedeklenir.");
                }
                ui.collapsing("Yedeğe neler girer?",|ui|{
                    ui.label("Hızlı Erişim, kısayollar, sözlük, ağ envanteri, FTP/SFTP, SSH, RDP, VNC, Tarayıcı ve DB hesapları, Git projelerinin ayarları, görev ve CMD geçmişi, FTP kurtarma ve aktarım kopyaları.");
                    ui.label("Yalnız WebView2’de kayıtlı parolalar otomatik taşınmaz. Siteyi açıp anahtar simgesinden kaydedin veya kendi parola CSV’nizi ekleyin.");
                    ui.label("Çerezler, geçici pano ve oturumlar, sertifika istisnaları, harici anahtarlar, Git kimlikleri, proje ve veritabanı dosyaları dahil değildir. Büyük dosya ve medya içerikleri taşınmaz. Sınır 128 MB.");
                });
                ui.label("Yeni yedek parolası");
                ui.add(
                    TextEdit::singleline(&mut *self.password)
                        .password(true)
                        .desired_width(340.)
                        .hint_text("En az 12 karakter"),
                );
                ui.label("Parolayı tekrar girin");
                ui.add(
                    TextEdit::singleline(&mut *self.repeat)
                        .password(true)
                        .desired_width(340.),
                );
                ui.weak("Dosyayı geri yüklemek için bu parola gerekecek.");
                export = primary(ui, "Şifreli yedek oluştur", true, false);
            } else {
                ui.label("Yedeği oluştururken kullandığınız parolayı girin.");
                ui.add(
                    TextEdit::singleline(&mut *self.password)
                        .password(true)
                        .desired_width(340.)
                        .hint_text("Yedek parolası"),
                );
                if primary(ui, "Yedek dosyasını seç", !self.password.is_empty(), false)
                    && let Some(path) = FileDialog::new()
                        .add_filter("Notepad", &["npbackup"])
                        .pick_file()
                {
                    let password = std::mem::take(&mut self.password);
                    self.clear_secrets();
                    self.start(ui.ctx(), move |_, _| {
                        transfer::inspect(Some(&path), &password)
                            .map(|b| Outcome::Preview(Box::new(b)))
                    });
                }
                if self.previous && ui.button("Yükleme öncesine dön").clicked() {
                    self.clear_secrets();
                    self.start(ui.ctx(), |_, _| {
                        transfer::inspect(None, "").map(|b| Outcome::Preview(Box::new(b)))
                    });
                }
            }
        });
        export
    }
    pub(super) fn export(
        &mut self,
        ctx: &Context,
        prefs: crate::preferences::UserPreferences,
        live: crate::session::backup::Snapshot,
    ) {
        if self.password.chars().count() < 12 || self.password != self.repeat {
            self.message = "En az 12 karakterli ve eşleşen iki parola girin.".into();
            return;
        }
        if let Some(path) = FileDialog::new()
            .add_filter("Notepad", &["npbackup"])
            .set_file_name(format!(
                "Notepad-{}.npbackup",
                super::day(super::now_local())
            ))
            .save_file()
        {
            let password = std::mem::take(&mut self.password);
            let browser_csv = self.browser_csv.take();
            self.clear_secrets();
            self.start(ctx, move |_, _| {
                transfer::export(&path, &password, &prefs, live, browser_csv.as_deref())
                    .map(Outcome::Message)
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::start_folder;

    #[test]
    fn picker_uses_typed_folder_or_closest_parent() -> std::io::Result<()> {
        let root = tempfile::tempdir()?;
        let folder = root.path().join("Örnek proje.com.tr");
        std::fs::create_dir(&folder)?;
        let typed = format!("  \"{}\"  ", folder.display());
        assert_eq!(start_folder(&typed), Some(folder.as_path()));
        let missing = folder.join("yeni").join("alt klasör");
        assert_eq!(
            start_folder(&missing.to_string_lossy()),
            Some(folder.as_path())
        );
        assert!(!missing.exists());
        assert_eq!(start_folder("  "), None);
        assert_eq!(start_folder("relative/path"), None);
        Ok(())
    }
}
