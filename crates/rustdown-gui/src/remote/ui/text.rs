use super::{Remote, actions, card, egui, primary};
use crate::remote::profiles_text::Edit;

const EXAMPLE: &str = r#"[[accounts]]
name = "Example"
protocol = "SFTP"
host = "files.example.org"
user = "username"
password = ""
root = "/"
parallel = 3
"#;
fn discard(ctx: &egui::Context, id: egui::Id) {
    ctx.data_mut(|data| data.remove::<egui::text_edit::TextEditState>(id));
}
impl Remote {
    pub(super) fn open_text(&mut self) {
        self.message.clear();
        self.manager = true;
        match Edit::new(&self.accounts, false) {
            Ok(edit) => self.text_edit = Some(edit),
            Err(e) => self.message = e,
        }
    }
    pub(super) fn close_text(&mut self, ctx: &egui::Context) {
        if let Some(edit) = self.text_edit.take() {
            discard(ctx, edit.widget);
        }
    }
    pub(super) fn text_page(&mut self, ui: &mut egui::Ui, open: &[String], mut edit: Edit) {
        let mut keep = true;
        ui.weak(tr!(
            "Matching names update accounts. Other accounts are kept.",
            "Aynı adlı hesaplar güncellenir. Diğer hesaplar korunur."
        ));
        if let Some(changes) = &edit.preview {
            card(ui, |ui| {
                ui.strong(format!(
                    "{} · {}",
                    tr!("Preview changes", "Değişiklikleri önizle"),
                    changes.len()
                ));
                for a in changes {
                    ui.horizontal_wrapped(|ui| {
                        let old = self.accounts.iter().find(|old| old.name == a.name);
                        ui.strong(if old.is_some() {
                            tr!("Edit", "Düzen")
                        } else {
                            tr!("New connection", "Yeni bağlantı")
                        });
                        ui.label(format!(
                            "{} · {} · {}:{}",
                            a.name,
                            a.protocol.label(),
                            a.host,
                            a.port
                        ));
                    });
                    if a.protocol == super::Protocol::Ftp {
                        super::warning(ui);
                    }
                }
            });
            let mut back = false;
            actions(ui, |ui| {
                if primary(ui, tr!("Save", "Kaydet"), !changes.is_empty(), false)
                    && self.save_text_changes(changes, open)
                {
                    self.message = "✓".into();
                    keep = false;
                }
                back = ui.button(tr!("Back", "Geri")).clicked();
            });
            if back {
                edit.preview = None;
                self.message.clear();
            }
        } else {
            ui.horizontal_wrapped(|ui| {
                ui.strong("TOML");
                if ui.button(tr!("Copy", "Kopyala")).clicked() {
                    ui.ctx().copy_text(edit.text.as_str().to_owned());
                }
                if ui.button(tr!("Paste", "Yapıştır")).clicked() {
                    ui.memory_mut(|m| m.request_focus(edit.widget));
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                }
                if ui.button(tr!("Add example", "Örnek ekle")).clicked() {
                    edit.text.push('\n');
                    edit.text.push_str(EXAMPLE);
                    edit.dirty = true;
                }
            });
            if !self.accounts.is_empty() {
                let mut include = edit.include;
                if ui
                    .add_enabled(
                        !edit.dirty,
                        egui::Checkbox::new(
                            &mut include,
                            tr!("Include saved passwords", "Kayıtlı parolaları dahil et"),
                        ),
                    )
                    .changed()
                {
                    match Edit::new(&self.accounts, include) {
                        Ok(next) => {
                            discard(ui.ctx(), edit.widget);
                            edit = next;
                        }
                        Err(e) => self.message = e,
                    }
                }
            }
            if edit.include || edit.dirty {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    tr!(
                        "Passwords in this text are visible when copied.",
                        "Bu metindeki parolalar kopyalandığında açıkça görünür."
                    ),
                );
            }
            let height = (ui.ctx().content_rect().height() * 0.43).clamp(130., 410.);
            egui::ScrollArea::vertical()
                .id_salt(edit.widget)
                .max_height(height)
                .show(ui, |ui| {
                    if ui
                        .add(
                            egui::TextEdit::multiline(&mut *edit.text)
                                .id(edit.widget)
                                .font(egui::TextStyle::Monospace)
                                .desired_width(f32::INFINITY)
                                .desired_rows(14)
                                .hint_text(EXAMPLE),
                        )
                        .changed()
                    {
                        edit.dirty = true;
                        self.message.clear();
                    }
                });
            actions(ui, |ui| {
                if primary(
                    ui,
                    tr!("Preview changes", "Değişiklikleri önizle"),
                    !edit.text.trim().is_empty(),
                    false,
                ) {
                    match self.text_changes(&edit.text) {
                        Ok(rows) if rows.is_empty() => {
                            tr!("No changes", "Değişiklik yok").clone_into(&mut self.message);
                        }
                        Ok(rows) => {
                            self.message.clear();
                            edit.preview = Some(rows);
                        }
                        Err(e) => self.message = e,
                    }
                }
                if super::cancel(ui) {
                    keep = false;
                    self.message.clear();
                }
            });
        }
        if keep {
            self.text_edit = Some(edit);
        } else {
            discard(ui.ctx(), edit.widget);
        }
    }
}
