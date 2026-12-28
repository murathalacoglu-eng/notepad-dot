//! User-entered website logins. Kept separate from connection profiles,
//! Basic Auth, recent addresses and plaintext connection exports.
use super::{Book, manager::field};
use crate::remote::{Remote, ui::dialog};
use eframe::egui;
use serde::{Deserialize, Serialize};
use zeroize::Zeroize as _;

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct Login {
    site: String,
    user: String,
    password: String,
}
impl Drop for Login {
    fn drop(&mut self) {
        self.password.zeroize();
    }
}
impl Book {
    pub(super) fn has_site(&self, site: &str) -> bool {
        self.sites.iter().any(|item| item.site == site)
    }
}

pub(super) struct Editor {
    tab: u64,
    current: Login,
    selected: Option<String>,
    focus: bool,
    deleting: bool,
    notice: String,
}

impl Editor {
    pub(super) fn new(tab: u64, site: &str, book: &Book) -> Self {
        let mut editor = Self {
            tab,
            current: Login {
                site: site.to_owned(),
                user: String::new(),
                password: String::new(),
            },
            selected: None,
            focus: true,
            deleting: false,
            notice: String::new(),
        };
        if let Some(p) = book.sites.iter().find(|item| item.site == site) {
            editor.select(Some(p));
        }
        editor
    }
    fn select(&mut self, item: Option<&Login>) {
        self.notice.clear();
        self.deleting = false;
        self.focus = item.is_none();
        self.selected = item.map(|p| p.user.clone());
        self.current.password.zeroize();
        self.current.user.clear();
        if let Some(p) = item {
            self.current = p.clone();
        }
    }
    fn changed(&self, book: &Book) -> bool {
        self.selected.as_ref() != Some(&self.current.user) || !book.sites.contains(&self.current)
    }
    fn update(&self, book: &mut Book, remove: bool) -> Result<(), String> {
        let mut next = book.sites.clone();
        if let Some(user) = &self.selected {
            next.retain(|p| p.site != self.current.site || &p.user != user);
        }
        if !remove {
            if self.current.password.is_empty() || self.current.user.chars().any(char::is_control) {
                return Err(tr!("Check login details", "Giriş bilgilerini kontrol edin").into());
            }
            if next
                .iter()
                .any(|p| p.site == self.current.site && p.user == self.current.user)
            {
                return Err(tr!(
                    "Select the existing account to update it.",
                    "Güncellemek için mevcut hesabı seçin."
                )
                .into());
            }
            next.insert(0, self.current.clone());
        }
        book.sites = next;
        Ok(())
    }
    fn draw(&mut self, ctx: &egui::Context, book: &Book, trusted: bool) -> Action {
        let mut action = Action::None;
        let close = dialog::sheet(
            ctx,
            "site_password",
            tr!("Site passwords", "Site parolaları"),
            dialog::Mark::Key,
            436.,
            |ui| {
                ui.spacing_mut().interact_size.y = 28.;
                ui.strong(&self.current.site);
                ui.weak(tr!(
                    "Saved logins are included in encrypted application backups.",
                    "Burada kaydettiğiniz girişler şifreli uygulama yedeğine eklenir."
                ));
                let current = self.current.site.clone();
                if book.has_site(&current) {
                    ui.horizontal_wrapped(|ui| {
                        for login in book.sites.iter().filter(|l| l.site == current) {
                            let title = if login.user.is_empty() {
                                tr!("Password only", "Yalnız parola")
                            } else {
                                &login.user
                            };
                            if ui
                                .selectable_label(
                                    self.selected.as_ref() == Some(&login.user),
                                    title,
                                )
                                .clicked()
                            {
                                self.select(Some(login));
                            }
                        }
                        if ui.button(tr!("+ Account", "+ Hesap")).clicked() {
                            self.select(None);
                        }
                    });
                }
                dialog::card(ui, |ui| {
                    let username = field(
                        ui,
                        tr!("Username", "Kullanıcı adı"),
                        &mut self.current.user,
                        false,
                    );
                    if self.focus && !ui.is_sizing_pass() {
                        self.focus = false;
                        username.request_focus();
                    }
                    field(
                        ui,
                        tr!("Password", "Parola"),
                        &mut self.current.password,
                        true,
                    );
                    ui.horizontal_wrapped(|ui| {
                        for (label, value) in [
                            (
                                tr!("Copy username", "Kullanıcı adını kopyala"),
                                &self.current.user,
                            ),
                            (
                                tr!("Copy password", "Parolayı kopyala"),
                                &self.current.password,
                            ),
                        ] {
                            if ui
                                .add_enabled(!value.is_empty(), egui::Button::new(label))
                                .clicked()
                            {
                                self.notice =
                                    if crate::win_ffi::copy_connection_value(value).is_ok() {
                                        tr!("Copied", "Kopyalandı")
                                    } else {
                                        tr!("Copy failed", "Kopyalanamadı")
                                    }
                                    .into();
                            }
                        }
                    });
                });
                if !trusted {
                    ui.weak(tr!(
                        "Filling requires verified HTTPS.",
                        "Form doldurmak için doğrulanmış HTTPS gerekir."
                    ));
                }
                if !self.notice.is_empty() {
                    ui.label(&self.notice);
                }
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    if self.deleting {
                        if dialog::primary(ui, tr!("Confirm removal", "Silmeyi onayla"), true, true)
                        {
                            action = Action::Delete;
                        }
                        if ui.button(tr!("Cancel", "Vazgeç")).clicked() {
                            self.deleting = false;
                        }
                        return;
                    }
                    let changed = self.changed(book);
                    let ok = !self.current.password.is_empty();
                    if trusted
                        && dialog::primary(
                            ui,
                            if changed {
                                tr!("Save and fill", "Kaydet ve doldur")
                            } else {
                                tr!("Fill", "Doldur")
                            },
                            ok,
                            false,
                        )
                    {
                        action = Action::Fill;
                    }
                    if changed && dialog::primary(ui, tr!("Save", "Kaydet"), ok, false) {
                        action = Action::Save;
                    }
                    if self.selected.is_some() && ui.button(tr!("Delete", "Sil")).clicked() {
                        self.deleting = true;
                    }
                    if ui.button(tr!("Close", "Kapat")).clicked() {
                        action = Action::Close;
                    }
                });
            },
        );
        if close { Action::Close } else { action }
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    None,
    Save,
    Fill,
    Delete,
    Close,
}

#[test]
fn site_accounts_are_origin_scoped_and_excluded_from_plain_text() -> Result<(), String> {
    let mut book = Book::default();
    let site = "https://example.invalid";
    let mut entry = Editor::new(1, site, &book);
    assert!(entry.update(&mut book, false).is_err());
    entry.current.user = "test".into();
    entry.current.password = "example-password".into();
    entry.update(&mut book, false)?;
    assert!(entry.update(&mut book, false).is_err());
    for other in [
        "http://example.invalid",
        "https://example.invalid:8443",
        "https://sub.example.invalid",
    ] {
        assert!(Editor::new(2, other, &book).current.password.is_empty());
    }
    let mut existing = Editor::new(2, site, &book);
    assert_eq!(existing.current.password, "example-password");
    existing.current.password = "new-example-password".into();
    existing.update(&mut book, false)?;
    assert_eq!(book.site_count(), 1);
    let portable = serde_json::to_string(&book.portable(None, true)).map_err(|e| e.to_string())?;
    assert!(!portable.contains("example-password"));
    entry.current.user = "other".into();
    entry.update(&mut book, false)?;
    assert_eq!(book.site_count(), 2);
    existing.update(&mut book, true)?;
    assert_eq!(Editor::new(3, site, &book).current.user, "other");
    Ok(())
}

impl Remote {
    pub(in crate::remote) fn site_password_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut editor) = self.work.site_editor.take() else {
            return;
        };
        let trusted = self
            .work
            .live_web(editor.tab)
            .is_some_and(|web| web.can_fill(&editor.current.site));
        let action = editor.draw(ctx, &self.work.book, trusted);
        if action == Action::Close {
            return;
        }
        if action == Action::None {
            self.work.site_editor = Some(editor);
            return;
        }
        if action != Action::Fill || editor.changed(&self.work.book) {
            let before = self.work.book.sites.clone();
            if let Err(msg) = editor.update(&mut self.work.book, action == Action::Delete) {
                editor.notice = msg;
                self.work.site_editor = Some(editor);
                return;
            }
            if !self.save() {
                self.work.book.sites = before;
                editor.notice = tr!(
                    "Could not save. Check the account vault.",
                    "Kaydedilemedi. Hesap kasasını kontrol edin."
                )
                .into();
                self.work.site_editor = Some(editor);
                return;
            }
        }
        if action == Action::Fill
            && !self.work.live_web(editor.tab).is_some_and(|web| {
                web.fill_login(
                    &editor.current.site,
                    &editor.current.user,
                    &editor.current.password,
                )
                .is_ok()
            })
        {
            editor.notice = tr!(
                "Could not fill. Check the site address.",
                "Doldurulamadı. Site adresini kontrol edin."
            )
            .into();
            self.work.site_editor = Some(editor);
        }
        ctx.request_repaint();
    }
}
