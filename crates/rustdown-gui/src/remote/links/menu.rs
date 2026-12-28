use super::{Command, Link, Offer, Ordering, Path, RustdownApp, egui};

pub(crate) fn send_label() -> &'static str {
    tr!("Send to FTP", "FTP’ye gönder")
}
pub(crate) fn remove_label() -> &'static str {
    tr!("Remove FTP link", "FTP eşleşmesini kaldır")
}
fn title() -> &'static str {
    tr!("Linked folders", "Eşleşmiş klasörler")
}

fn delete_option(ui: &mut egui::Ui, enabled: bool, on: &mut bool) -> bool {
    let label = tr!(
        "Also delete files on the server when I delete them locally",
        "Yerelde sildiğim dosyaları sunucudan da sil"
    );
    let mut title = egui::RichText::new(label).strong();
    if *on {
        title = title.color(ui.visuals().error_fg_color);
    }
    ui.add_enabled(enabled, crate::ui_style::controls::Check::new(on, title))
        .changed()
}
impl Offer {
    pub(in crate::remote) fn delete_option(&self, ui: &mut egui::Ui) {
        let mut on = self.mirror_deletes.load(Ordering::Acquire);
        if delete_option(ui, self.enabled(), &mut on) {
            self.mirror_deletes.store(on, Ordering::Release);
        }
    }
}

impl Link {
    pub(crate) fn menu_for(&self, path: &Path) -> Option<(String, Command, Option<Command>)> {
        let to = self.destination(path)?;
        Some((
            format!("{} → {to}", self.name),
            Command::Send(self.id.clone(), path.to_owned()),
            (path == self.local).then(|| Command::Remove(self.id.clone())),
        ))
    }
}
impl RustdownApp {
    pub(in crate::remote) fn link_menu(&mut self, ui: &mut egui::Ui) {
        let r = &self.remote;
        if r.desktop.places.links.is_empty() {
            return;
        }
        let mut command = None;
        ui.menu_button(
            format!("{} ({})", title(), r.desktop.places.links.len()),
            |ui| {
                ui.set_max_width(400.);
                egui::ScrollArea::vertical()
                    .max_height(385.)
                    .show(ui, |ui| {
                        for link in &r.desktop.places.links {
                            let active = r.enabled_link(link);
                            let a = r.get(&link.account);
                            let name = a.map_or(&link.name, |a| &a.name);
                            ui.push_id(&link.id, |ui| {
                                ui.strong(format!("{name} → {}", link.target));
                                ui.add(egui::Label::new(link.local.display().to_string()).wrap());
                                if let Some(hold) = r.links.held.get(&link.id) {
                                    let reason = match hold {
                                        super::Hold::Disconnected => {
                                            tr!("Disconnected", "Bağlantı kesildi")
                                        }
                                        super::Hold::Problem(reason) => reason.as_str(),
                                    };
                                    ui.colored_label(ui.visuals().warn_fg_color, reason);
                                } else if a.is_some_and(super::Account::needs_login) {
                                    ui.weak(tr!("Connect", "Bağlan"));
                                } else if r.links.watchers.contains_key(&link.id) && active {
                                    ui.colored_label(
                                        ui.visuals().hyperlink_color,
                                        format!("✓ {}", tr!("Auto upload", "Otomatik yükleme")),
                                    );
                                }
                                let mut on = link.mirror_deletes;
                                if delete_option(ui, true, &mut on) {
                                    command = Some(Command::MirrorDeletes(link.id.clone(), on));
                                }
                                ui.horizontal_wrapped(|ui| {
                                    if ui
                                        .button(if active {
                                            tr!("Pause", "Duraklat")
                                        } else {
                                            tr!("Resume", "Sürdür")
                                        })
                                        .clicked()
                                    {
                                        command = Some(Command::Pause(link.id.clone(), active));
                                    }
                                    if ui
                                        .add_enabled(
                                            a.is_some_and(|a| link.allowed(a)),
                                            egui::Button::new(send_label()),
                                        )
                                        .clicked()
                                    {
                                        command = Some(Command::Send(
                                            link.id.clone(),
                                            link.local.clone(),
                                        ));
                                    }
                                    if ui.button(remove_label()).clicked() {
                                        command = Some(Command::Remove(link.id.clone()));
                                    }
                                });
                                ui.separator();
                            });
                        }
                    });
            },
        );
        if let Some(cmd) = command {
            ui.close();
            self.link_command(cmd);
        }
    }
}
