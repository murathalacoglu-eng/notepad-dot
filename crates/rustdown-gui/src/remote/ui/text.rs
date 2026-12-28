use super::{Remote, actions, card, egui, primary};
use crate::remote::profiles_text::{Edit, Scope};

const EXAMPLE: &str = r#"[[accounts]]
name = "Example"
protocol = "SFTP"
host = "files.example.org"
user = "username"
password = ""
root = "/"
parallel = 3
"#;
const SSH_EXAMPLE: &str = r#"[[accounts]]
name = "SSH Demo"
protocol = "SSH"
host = "server.example.org"
user = "editor"
port = 22
environment = "Test"
remember = false
"#;
fn discard(ctx: &egui::Context, id: egui::Id) {
    ctx.data_mut(|data| data.remove::<egui::text_edit::TextEditState>(id));
}
impl Remote {
    pub(super) fn open_text(&mut self) {
        self.open_text_scope(Scope::All);
    }
    pub(in crate::remote) fn open_text_scope(&mut self, scope: Scope) {
        self.message.clear();
        self.manager = true;
        match Edit::new(&[], false).and_then(|mut edit| {
            edit.select(self, scope, false)?;
            Ok(edit)
        }) {
            Ok(edit) => self.text_edit = Some(edit),
            Err(e) => self.message = e,
        }
    }
    pub(super) fn close_text(&mut self, ctx: &egui::Context) {
        if let Some(edit) = self.text_edit.take() {
            discard(ctx, edit.widget);
        }
    }
    fn backup_bar(&mut self, ui: &mut egui::Ui, edit: &mut Edit) {
        let mut scope = edit.scope;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            ui.add_enabled_ui(!edit.dirty, |ui| {
                ui.selectable_value(&mut scope, Scope::All, tr!("All", "Tümü"));
                ui.selectable_value(&mut scope, Scope::Files, "FTP / SFTP");
                ui.selectable_value(&mut scope, Scope::Ssh, "SSH");
                #[cfg(windows)]
                ui.selectable_value(&mut scope, Scope::Database, tr!("Database", "Veritabanı"));
                #[cfg(windows)]
                for k in [
                    crate::remote::work::Kind::Rdp,
                    crate::remote::work::Kind::Vnc,
                    crate::remote::work::Kind::Browser,
                ] {
                    ui.selectable_value(&mut scope, Scope::Desktop(k), k.label());
                }
            });
            if edit.dirty && ui.button(tr!("Undo", "Geri al")).clicked() {
                let old = edit.widget;
                if let Err(e) = edit.select(self, scope, edit.include) {
                    self.message = e;
                } else {
                    discard(ui.ctx(), old);
                }
            }
        });
        if scope != edit.scope {
            let old = edit.widget;
            match edit.select(self, scope, edit.include) {
                Ok(()) => {
                    discard(ui.ctx(), old);
                    self.message.clear();
                }
                Err(e) => self.message = e,
            }
        }
        let count = edit.count;
        let external = edit.source_path().is_some();
        let mut switch = None;
        ui.horizontal_wrapped(|ui| {
            ui.strong(format!("{} · {count}", tr!("Records", "Kayıtlar")));
            let now = ui.input(|i| i.time);
            let label = if now < edit.copied_until {
                tr!("Backup copied", "Yedek kopyalandı")
            } else {
                tr!("Copy backup", "Yedeği kopyala")
            };
            if primary(ui, label, count > 0, false) {
                match edit.copy_saved(self) {
                    Ok(text) => {
                        ui.ctx().copy_text(text);
                        edit.copied_until = now + 2.;
                        ui.ctx()
                            .request_repaint_after(std::time::Duration::from_secs(2));
                    }
                    Err(e) => self.message = e,
                }
            }
            if external {
                if ui.button(tr!("Back", "Geri")).clicked() {
                    switch = Some(Edit::new(&self.accounts, false));
                }
            } else if ui
                .add_enabled(
                    !edit.dirty,
                    egui::Button::new(tr!("Open account file…", "Hesap dosyası aç…")),
                )
                .clicked()
                && let Some(path) = rfd::FileDialog::new()
                    .add_filter("Notepad.", &["npvault"])
                    .pick_file()
            {
                switch = Some(Edit::from_file(path));
            }
        });
        if let Some(result) = switch {
            match result {
                Ok(mut next) => {
                    if let Err(e) = next.select(self, Scope::All, false) {
                        self.message = e;
                        return;
                    }
                    discard(ui.ctx(), edit.widget);
                    *edit = next;
                    self.message.clear();
                }
                Err(e) => self.message = e,
            }
        }
        let local = crate::remote::vault_path().ok();
        if let Some(path) = edit.source_path().or(local.as_deref()) {
            let mut path = crate::explorer_fs::display_path(path);
            if edit.source_path().is_some() {
                path = format!("{} · {path}", tr!("Read only", "Salt okunur"));
            }
            ui.add(egui::Label::new(egui::RichText::new(&path).small().weak()).truncate())
                .on_hover_text(path);
        }
        if count > 0 || edit.include {
            let mut include = edit.include;
            if ui
                .add_enabled(
                    !edit.dirty,
                    crate::ui_style::controls::Check::new(
                        &mut include,
                        tr!("Include saved passwords", "Kayıtlı parolaları dahil et"),
                    ),
                )
                .changed()
            {
                let old = edit.widget;
                match edit.select(self, edit.scope, include) {
                    Ok(()) => discard(ui.ctx(), old),
                    Err(e) => self.message = e,
                }
            }
        }
    }
    pub(super) fn text_page(&mut self, ui: &mut egui::Ui, open: &[String], mut edit: Edit) {
        ui.spacing_mut().button_padding = egui::vec2(8., 4.);
        ui.spacing_mut().item_spacing = egui::vec2(7., 6.);
        ui.spacing_mut().interact_size.y = 26.;
        let mut keep = true;
        if let Some(changes) = &edit.preview {
            card(ui, |ui| {
                ui.strong(format!(
                    "{} · {}",
                    tr!("Preview changes", "Değişiklikleri önizle"),
                    changes.len()
                ));
                if !changes.links.is_empty() {
                    ui.strong(tr!(
                        "Restored folder links start paused.",
                        "Geri yüklenen klasör eşleşmeleri duraklatılmış başlar."
                    ));
                }
                egui::ScrollArea::vertical()
                    .id_salt("changes")
                    .max_height((ui.ctx().content_rect().height() * 0.48).clamp(110., 400.))
                    .show(ui, |ui| {
                        for detail in &changes.details {
                            ui.label(detail);
                        }
                        for a in &changes.accounts {
                            ui.horizontal_wrapped(|ui| {
                                let old = self.accounts.iter().find(|old| old.name == a.name);
                                ui.strong(if old.is_some() {
                                    tr!("Edit", "Düzen")
                                } else {
                                    tr!("New connection", "Yeni bağlantı")
                                });
                                if a.startup {
                                    ui.strong(tr!("Connect at startup", "Başlangıçta bağlan"));
                                }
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
            });
            let mut back = false;
            actions(ui, |ui| {
                if primary(ui, tr!("Save", "Kaydet"), changes.len() > 0, false)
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
            self.backup_bar(ui, &mut edit);
            let external = edit.source_path().is_some();
            if !external {
                ui.weak(tr!(
                    "Matching names update accounts. Other accounts are kept.",
                    "Aynı adlı hesaplar güncellenir. Diğer hesaplar korunur."
                ));
                ui.horizontal_wrapped(|ui| {
                    ui.strong("TOML");
                    if edit.dirty && ui.button(tr!("Copy", "Kopyala")).clicked() {
                        ui.ctx().copy_text(edit.text.as_str().to_owned());
                    }
                    if ui.button(tr!("Paste", "Yapıştır")).clicked() {
                        // A pasted backup replaces the clean draft, never the persisted profiles.
                        if !edit.dirty {
                            let mut state = egui::TextEdit::load_state(ui.ctx(), edit.widget)
                                .unwrap_or_default();
                            state
                                .cursor
                                .set_char_range(Some(egui::text::CCursorRange::two(
                                    egui::text::CCursor::new(0),
                                    egui::text::CCursor::new(edit.text.chars().count()),
                                )));
                            state.store(ui.ctx(), edit.widget);
                        }
                        ui.memory_mut(|m| m.request_focus(edit.widget));
                        ui.ctx()
                            .send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                    }
                    if matches!(edit.scope, Scope::All | Scope::Files)
                        && ui.button(tr!("Add example", "Örnek ekle")).clicked()
                    {
                        edit.text.push('\n');
                        edit.text.push_str(EXAMPLE);
                        edit.dirty = true;
                    }
                    if matches!(edit.scope, Scope::All | Scope::Ssh)
                        && ui
                            .button("+ SSH")
                            .on_hover_text(tr!("Add example", "Örnek ekle"))
                            .clicked()
                    {
                        edit.text.push('\n');
                        edit.text.push_str(SSH_EXAMPLE);
                        edit.dirty = true;
                    }
                });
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
                    let mut readonly = edit.text.as_str();
                    let buffer: &mut dyn egui::TextBuffer = if external {
                        &mut readonly
                    } else {
                        &mut *edit.text
                    };
                    if ui
                        .add(
                            egui::TextEdit::multiline(buffer)
                                .id(edit.widget)
                                .font(egui::TextStyle::Monospace)
                                .desired_width(f32::INFINITY)
                                .desired_rows(12)
                                .hint_text(tr!("No saved accounts", "Kayıtlı hesap yok")),
                        )
                        .changed()
                    {
                        edit.dirty = true;
                        self.message.clear();
                    }
                });
            actions(ui, |ui| {
                if !external
                    && primary(
                        ui,
                        tr!("Preview changes", "Değişiklikleri önizle"),
                        !edit.text.trim().is_empty(),
                        false,
                    )
                {
                    match self.preview_text(&edit.text) {
                        Ok(rows) if rows.len() == 0 => {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remote::{Account, Protocol, Result};
    use crate::test_harness::{Harness, SCREEN, find_text};

    #[test]
    fn backup_button_copies_all_saved_profiles_including_hidden() -> Result<()> {
        let mut app = crate::RustdownApp::default();
        for protocol in [Protocol::Ftp, Protocol::Ftps, Protocol::Sftp, Protocol::Ssh] {
            let mut a = Account::new();
            a.protocol = protocol;
            a.name = format!("Deneme {}", protocol.label());
            a.host = "test.example.org".into();
            a.user = "demo".into();
            a.visible = protocol != Protocol::Ftps;
            a.secret = "test-login".into();
            if protocol == Protocol::Ssh {
                a.key = "private-file".into();
                a.secret = "test-passphrase".into();
            }
            app.remote.accounts.push(a);
        }
        app.remote.open_text();
        let draft = app.remote.text_edit.as_ref().ok_or("missing editor")?;
        assert_eq!(draft.text.matches("[[accounts]]").count(), 4);
        let harness = Harness::new();
        let mut frame = |events| {
            harness.ctx.run(
                egui::RawInput {
                    screen_rect: Some(SCREEN),
                    events,
                    ..Default::default()
                },
                |ctx| app.remote_dialogs(ctx),
            )
        };
        let _ = frame(vec![]);
        let _ = frame(vec![]);
        let mut click = |label| -> Result<egui::FullOutput> {
            let rect =
                find_text(&frame(vec![]), label).ok_or_else(|| format!("missing {label}"))?;
            let pos = rect.center();
            let _ = frame(vec![egui::Event::PointerMoved(pos)]);
            let button = |pressed| egui::Event::PointerButton {
                pos,
                pressed,
                button: egui::PointerButton::Primary,
                modifiers: egui::Modifiers::NONE,
            };
            let _ = frame(vec![button(true)]);
            Ok(frame(vec![button(false)]))
        };
        for include in [false, true] {
            if include {
                let _ = click("Kayıtlı parolaları dahil et")?;
            }
            let output = click("Yedeği kopyala")?;
            let copied = output
                .platform_output
                .commands
                .iter()
                .find_map(|cmd| match cmd {
                    egui::OutputCommand::CopyText(text) => Some(text),
                    _ => None,
                })
                .ok_or("clipboard output missing")?;
            assert_eq!(copied.contains("test-login"), include);
            assert!(!copied.contains("test-passphrase") && !copied.contains("private-file"));
            let rows = Remote::default().text_changes(copied)?;
            assert_eq!(rows.len(), 4);
            assert!(!rows[1].visible);
            assert!(rows[3].protocol == Protocol::Ssh);
        }
        Ok(())
    }
}
