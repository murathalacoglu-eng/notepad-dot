//! Only the selected profile's explicitly requested field goes to the protected
//! Windows clipboard. No secrets in egui output, hover text or persisted widget IDs.
use super::Account;
use crate::menu::{self, Symbol};
use egui::{Align, Color32, Layout, RichText, Ui, vec2};
use std::borrow::Cow;
use std::io;

const MASK: &str = "••••••••";

pub(super) struct Fields<'a> {
    id: &'a str,
    host: Cow<'a, str>,
    endpoint: Option<String>,
    user: &'a str,
    password: &'a str,
    file: bool,
}

impl Account {
    pub(super) fn copy_fields(&self) -> Fields<'_> {
        // With SSH keys the secret unlocks the key, it isn't a login password.
        let password = if self.protocol.ssh() && !self.key.is_empty() {
            ""
        } else {
            &self.secret
        };
        Fields::server(&self.id, &self.host, self.port, &self.user, password)
    }
}

fn notice(ctx: &egui::Context, ok: bool) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::new("connection_copy_result"), ok));
    ctx.request_repaint();
}
pub(super) fn take_notice(ctx: &egui::Context) -> Option<&'static str> {
    ctx.data_mut(|d| d.remove_temp::<bool>(egui::Id::new("connection_copy_result")))
        .map(|ok| {
            if ok {
                tr!("Copied", "Kopyalandı")
            } else {
                tr!("Copy failed", "Kopyalanamadı")
            }
        })
}

impl<'a> Fields<'a> {
    pub(super) fn server(
        id: &'a str,
        host: &'a str,
        port: u16,
        user: &'a str,
        password: &'a str,
    ) -> Self {
        let host = host.trim_matches(['[', ']']);
        let endpoint = if host.contains(':') {
            format!("[{host}]:{port}")
        } else {
            format!("{host}:{port}")
        };
        Self {
            id,
            host: Cow::Borrowed(host),
            endpoint: Some(endpoint),
            user,
            password,
            file: false,
        }
    }

    pub(super) const fn url(id: &'a str, url: String, user: &'a str, password: &'a str) -> Self {
        Self {
            id,
            host: Cow::Owned(url),
            endpoint: None,
            user,
            password,
            file: false,
        }
    }

    pub(super) const fn file(id: &'a str, path: &'a str) -> Self {
        Self {
            id,
            host: Cow::Borrowed(path),
            endpoint: None,
            user: "",
            password: "",
            file: true,
        }
    }

    fn address_label(&self) -> &'static str {
        if self.file {
            tr!("Path", "Yol")
        } else if self.endpoint.is_some() {
            tr!("Host", "Sunucu")
        } else {
            "URL"
        }
    }

    pub(super) fn menu(&self, ui: &mut Ui) {
        menu::submenu(ui, tr!("Copy", "Kopyala"), |ui| {
            let mut item = |name: &str, value: &str| {
                if Symbol::Copy.key(ui, name, "", !value.is_empty()) {
                    notice(
                        ui.ctx(),
                        crate::win_ffi::copy_connection_value(value).is_ok(),
                    );
                    ui.close();
                }
            };
            item(self.address_label(), &self.host);
            if let Some(endpoint) = &self.endpoint {
                item("Host:Port", endpoint);
            }
            if !self.file {
                item(tr!("Username", "Kullanıcı adı"), self.user);
                item(tr!("Password", "Parola"), self.password);
            }
        });
    }

    pub(super) fn show(&self, ui: &mut Ui) {
        self.draw(ui, crate::win_ffi::copy_connection_value);
    }

    /// Reserve the bottom of this pane before laying out its scrollable content.
    pub(super) fn footer(&self, ui: &mut Ui, name: &str, actions: Option<&mut dyn FnMut(&mut Ui)>) {
        let fields = if self.file { 24. } else { 50. };
        let buttons = if actions.is_some() { 31. } else { 0. };
        let title = !name.is_empty() && ui.available_height() >= fields + buttons + 150.;
        let height = fields + buttons + 12. + if title { 23. } else { 0. };
        egui::TopBottomPanel::bottom(ui.id().with("connection_footer"))
            .resizable(false)
            .exact_height(height)
            .show_separator_line(true)
            .frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(8, 6)))
            .show_inside(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 3.;
                if title {
                    ui.add(egui::Label::new(RichText::new(name).strong()).truncate())
                        .on_hover_text(name);
                }
                self.show(ui);
                if let Some(actions) = actions {
                    ui.horizontal(actions);
                }
            });
    }

    fn draw(&self, ui: &mut Ui, mut copy: impl FnMut(&str) -> io::Result<()>) {
        ui.push_id(("connection_details", self.id), |ui| {
            ui.spacing_mut().item_spacing = vec2(5., 2.);
            ui.spacing_mut().interact_size.y = 22.;
            let endpoint = self.endpoint.as_deref().unwrap_or(&self.host);
            field(ui, 0, self.address_label(), &self.host, endpoint, &mut copy);
            if !self.file {
                ui.columns(2, |cols| {
                    field(
                        &mut cols[0],
                        1,
                        tr!("Username", "Kullanıcı adı"),
                        self.user,
                        self.user,
                        &mut copy,
                    );
                    field(
                        &mut cols[1],
                        2,
                        tr!("Password", "Parola"),
                        self.password,
                        MASK,
                        &mut copy,
                    );
                });
            }
        });
    }
}

fn field(
    cell: &mut Ui,
    col: u8,
    label: &str,
    value: &str,
    display: &str,
    copy: &mut impl FnMut(&str) -> io::Result<()>,
) {
    let hint = if col == 0 && display != value {
        format!("{} · {label}  {value}", tr!("Copy", "Kopyala"))
    } else {
        format!("{} · {label}", tr!("Copy", "Kopyala"))
    };
    let enabled = !value.is_empty();
    let feedback = cell.id().with(("copied", col));
    let now = cell.input(|i| i.time);
    cell.allocate_ui_with_layout(
        vec2(cell.available_width(), 24.),
        Layout::right_to_left(Align::Center),
        |ui| {
            let response = ui.add_enabled(enabled, egui::Button::new("").min_size(vec2(25., 22.)));
            response.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, &hint)
            });
            if response.clicked() && enabled {
                let result = copy(value);
                if result.is_ok() {
                    ui.data_mut(|d| d.insert_temp(feedback, now + 1.6));
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(1650));
                } else {
                    notice(ui.ctx(), false);
                }
            }
            let success = enabled
                && ui
                    .data(|d| d.get_temp::<f64>(feedback))
                    .is_some_and(|until| now < until);
            let center = response.rect.center();
            if success {
                let green = if ui.visuals().dark_mode {
                    Color32::from_rgb(85, 220, 160)
                } else {
                    Color32::from_rgb(12, 121, 78)
                };
                ui.painter().text(
                    center,
                    egui::Align2::CENTER_CENTER,
                    "✓",
                    egui::FontId::proportional(16.),
                    green,
                );
            } else {
                let color = if enabled {
                    ui.visuals().hyperlink_color
                } else {
                    ui.visuals().weak_text_color()
                };
                Symbol::Copy.draw(ui.painter(), center, color);
            }
            response
                .on_hover_text(hint)
                .on_disabled_hover_text(format!("{label} · —"));
            let text = if !enabled {
                RichText::new("—").weak()
            } else if success {
                RichText::new(tr!("Copied", "Kopyalandı"))
            } else {
                RichText::new(display)
            };
            let label_response =
                ui.add(egui::Label::new(text.small()).truncate().selectable(false));
            if col != 2 && enabled {
                label_response.on_hover_text(display);
            } else {
                label_response.on_hover_text(label);
            }
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_harness::{Harness, find_text};
    use egui::{Event, PointerButton, pos2};

    #[test]
    fn footer_stays_below_short_and_scrollable_lists() -> Result<(), &'static str> {
        let ctx = Harness::new().ctx;
        let profile = Fields::server("test", "host.invalid", 22, "demo", "not-on-screen");
        for (width, height) in [(212., 370.), (340., 760.)] {
            let mut first = None;
            for count in [1, 100] {
                let mut input = crate::diagnostics::diagnostics_raw_input();
                input.screen_rect = Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    vec2(width, height),
                ));
                let mut list_bottom = 0.;
                let output = ctx.run(input, |ctx| {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::NONE)
                        .show(ctx, |ui| {
                            ui.label("SSH");
                            profile.footer(
                                ui,
                                "Server",
                                Some(&mut |ui| {
                                    ui.label("Connect");
                                }),
                            );
                            list_bottom = ui.available_rect_before_wrap().bottom();
                            egui::ScrollArea::vertical().show(ui, |ui| {
                                for _ in 0..count {
                                    ui.label("row");
                                }
                            });
                        });
                });
                let address = find_text(&output, "host.invalid:22").ok_or("address missing")?;
                let user = find_text(&output, "demo").ok_or("username missing")?;
                let action = find_text(&output, "Connect").ok_or("button missing")?;
                assert!(address.top() > list_bottom && user.top() > address.bottom());
                assert!(action.bottom() <= height && action.bottom() > height - 28.);
                assert_eq!(first.get_or_insert(address), &address);
                assert!(find_text(&output, "not-on-screen").is_none());
            }
        }
        Ok(())
    }

    #[test]
    fn host_is_separate_from_port_and_key_passphrases_are_not_login_passwords() {
        let mut account = Account::new();
        account.host = "[::1]".into();
        account.key = "local-key".into();
        account.secret = "test passphrase".into();
        let fields = account.copy_fields();
        assert_eq!(fields.host, "::1");
        assert_eq!(fields.endpoint.as_deref(), Some("[::1]:22"));
        assert!(fields.password.is_empty());
    }

    #[test]
    fn credential_icons_are_independent_and_only_paint_a_fixed_mask() {
        let ctx = Harness::new().ctx;
        let mut profile = Account::new();
        profile.host = "demo.invalid".into();
        profile.user = "ali".into();
        profile.secret = "öç Ğ 1234!".into();
        let mut copied = Vec::new();
        for (index, x) in [224., 103., 224., 224.].into_iter().enumerate() {
            if index == 3 {
                profile.secret.clear();
            }
            let pos = pos2(x, if index == 0 { 12. } else { 38. });
            for step in 0..3 {
                let mut input = crate::diagnostics::diagnostics_raw_input();
                input.screen_rect = Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    vec2(240., 320.),
                ));
                input.events.push(Event::PointerMoved(pos));
                if step != 0 {
                    input.events.push(Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed: step == 1,
                        modifiers: egui::Modifiers::NONE,
                    });
                }
                let output = ctx.run(input, |ctx| {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::NONE)
                        .show(ctx, |ui| {
                            let bounds = ui
                                .scope(|ui| {
                                    profile.copy_fields().draw(ui, |v| {
                                        copied.push(v.to_owned());
                                        Ok(())
                                    });
                                })
                                .response
                                .rect;
                            assert!(bounds.height() < 56., "{bounds:?}");
                            assert!(bounds.width() <= 241., "{bounds:?}");
                        });
                });
                if index == 0 && step == 0 {
                    assert!(find_text(&output, "ali").is_some());
                    assert!(find_text(&output, MASK).is_some());
                }
                assert!(find_text(&output, "öç Ğ 1234!").is_none());
                assert!(output.platform_output.commands.is_empty());
            }
        }
        assert_eq!(copied, ["demo.invalid", "ali", "öç Ğ 1234!"]);
    }
}
