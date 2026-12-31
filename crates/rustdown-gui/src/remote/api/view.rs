use super::{
    Page, Request,
    grid::{self, Col, Palette},
    model::{Check, METHODS, Pair, Reply, masked},
};
use crate::{
    menu::{self, Symbol},
    ui_style::{
        controls::{Choice, Controls as _},
        fluent::{self, primary},
    },
};
use egui::{CornerRadius, Frame, Margin, RichText, ScrollArea, Stroke, TextEdit, Ui};

pub(super) fn choice(ui: &mut Ui, id: &str, index: &mut usize, options: &[&str], width: f32) {
    Choice::from_id_salt(id)
        .width(width)
        .selected_text(options[*index])
        .show_ui(ui, |ui| {
            for (i, k) in options.iter().enumerate() {
                ui.selectable_value(index, i, *k);
            }
        });
}

pub(super) fn tabs(ui: &mut Ui, index: &mut usize, items: &[&str]) {
    grid::tab_strip(ui, index, items);
}

fn pairs(ui: &mut Ui, list: &mut Vec<Pair>, headers: bool, hide: bool) -> bool {
    let mut changed = false;
    let mut remove = None;
    let mut added = vec![];
    let p = Palette::from_ui(ui);
    let total = ui.available_width().max(260.);
    let key_w = ((total - 88.) * 0.34).max(90.);
    let val_w = (total - 88. - key_w).max(110.);
    let cols = [
        Col {
            title: "✓",
            width: 30.,
            right: false,
        },
        Col {
            title: if headers {
                tr!("Header", "Başlık")
            } else {
                tr!("Key", "Anahtar")
            },
            width: key_w,
            right: false,
        },
        Col {
            title: tr!("Value", "Değer"),
            width: val_w,
            right: false,
        },
        Col {
            title: "",
            width: 34.,
            right: false,
        },
    ];
    let ranges = grid::header_row(ui, &cols);
    for (i, item) in list.iter_mut().enumerate() {
        ui.push_id(i, |ui| {
            let fill = fluent::row_fill(ui.visuals(), false, false, i % 2 == 1);
            let frame = Frame::new()
                .fill(fill)
                .stroke(Stroke::new(1., p.grid))
                .inner_margin(Margin::symmetric(4, 2));
            let resp = frame
                .show(ui, |ui| {
                    ui.set_width((total - 10.).max(240.));
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.;
                        ui.allocate_ui_with_layout(
                            egui::vec2(22., 22.),
                            egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                            |ui| {
                                changed |= ui.check(&mut item.on, "").changed();
                            },
                        );
                        let kw = (ranges[1].1 - ranges[1].0 - 10.).max(72.);
                        let res = ui.add(
                            TextEdit::singleline(&mut item.name)
                                .desired_width(kw)
                                .hint_text(if headers {
                                    "Content-Type"
                                } else {
                                    tr!("Key", "Anahtar")
                                }),
                        );
                        changed |= res.changed();
                        if res.has_focus()
                            && let Some(v) = ui.input(|i| {
                                i.events.iter().find_map(|e| {
                                    if let egui::Event::Paste(s) = e {
                                        Some(s.clone())
                                    } else {
                                        None
                                    }
                                })
                            })
                            && v.lines().count() > 1
                        {
                            let mut rows = v
                                .lines()
                                .filter_map(|s| s.split_once(if headers { ':' } else { '=' }))
                                .map(|(k, v)| Pair::new(k.trim(), v.trim()));
                            if let Some(first) = rows.next() {
                                *item = first;
                                added.extend(rows);
                            }
                        }
                        let vw = (ranges[2].1 - ranges[2].0 - 10.).max(88.);
                        changed |= ui
                            .add(
                                TextEdit::singleline(&mut item.value)
                                    .password(hide)
                                    .desired_width(vw)
                                    .hint_text(tr!("Value", "Değer")),
                            )
                            .changed();
                        if grid::square_button(ui, "×", tr!("Remove row", "Satırı sil"), true) {
                            remove = Some(i);
                        }
                    });
                })
                .response;
            let r = resp.rect;
            for &(x0, _) in ranges.iter().skip(1) {
                ui.painter().vline(x0, r.y_range(), Stroke::new(1., p.grid));
            }
        });
    }
    if list.is_empty() {
        Frame::new()
            .fill(p.surface)
            .stroke(Stroke::new(1., p.grid))
            .inner_margin(Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.set_width((total - 22.).max(200.));
                ui.weak(tr!(
                    "No rows yet. Click '+ Add row' below.",
                    "Henüz satır yok. Aşağıdan '+ Satır ekle' ile ekleyin."
                ));
            });
    }
    if let Some(i) = remove {
        list.remove(i);
        changed = true;
    }
    list.extend(added);
    ui.add_space(4.);
    if ui.button(tr!("＋ Add row", "＋ Satır ekle")).clicked() {
        list.push(Pair::default());
    }
    changed
}

fn checks(ui: &mut Ui, list: &mut Vec<Check>) {
    let mut remove = None;
    let p = Palette::from_ui(ui);
    let total = ui.available_width().max(320.);
    let key_w = ((total - 220.) * 0.48).max(96.);
    let val_w = (total - 220. - key_w).max(96.);
    let cols = [
        Col {
            title: tr!("Rule", "Kural"),
            width: 168.,
            right: false,
        },
        Col {
            title: tr!("Field / Path", "Alan / Yol"),
            width: key_w,
            right: false,
        },
        Col {
            title: tr!("Expected", "Beklenen"),
            width: val_w,
            right: false,
        },
        Col {
            title: "",
            width: 34.,
            right: false,
        },
    ];
    let ranges = grid::header_row(ui, &cols);
    for (i, c) in list.iter_mut().enumerate() {
        ui.push_id(i, |ui| {
            let fill = fluent::row_fill(ui.visuals(), false, false, i % 2 == 1);
            let resp = Frame::new()
                .fill(fill)
                .stroke(Stroke::new(1., p.grid))
                .inner_margin(Margin::symmetric(4, 2))
                .show(ui, |ui| {
                    ui.set_width((total - 10.).max(300.));
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.;
                        choice(
                            ui,
                            "test",
                            &mut c.kind,
                            &[
                                tr!("Status =", "Durum ="),
                                tr!("Time < ms", "Süre < ms"),
                                tr!("Header contains", "Başlık içerir"),
                                tr!("JSON exists", "JSON alanı var"),
                                "JSON =",
                            ],
                            156.,
                        );
                        let kw = (ranges[1].1 - ranges[1].0 - 10.).max(80.);
                        if c.kind >= 2 {
                            ui.add(
                                TextEdit::singleline(&mut c.key)
                                    .desired_width(kw)
                                    .hint_text(if c.kind == 2 {
                                        "content-type"
                                    } else {
                                        "/data/id"
                                    }),
                            );
                        } else {
                            ui.allocate_ui_with_layout(
                                egui::vec2(kw, 22.),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| ui.weak("—"),
                            );
                        }
                        let vw = (ranges[2].1 - ranges[2].0 - 10.).max(80.);
                        if c.kind == 3 {
                            ui.allocate_ui_with_layout(
                                egui::vec2(vw, 22.),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| ui.weak(tr!("Exists", "Var olmalı")),
                            );
                        } else {
                            ui.add(TextEdit::singleline(&mut c.value).desired_width(vw));
                        }
                        if grid::square_button(ui, "×", tr!("Remove test", "Testi sil"), true) {
                            remove = Some(i);
                        }
                    });
                })
                .response;
            let r = resp.rect;
            for &(x0, _) in ranges.iter().skip(1) {
                ui.painter().vline(x0, r.y_range(), Stroke::new(1., p.grid));
            }
        });
    }
    if list.is_empty() {
        Frame::new()
            .fill(p.surface)
            .stroke(Stroke::new(1., p.grid))
            .inner_margin(Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.set_width((total - 22.).max(200.));
                ui.weak(tr!(
                    "No assertions yet. Add a status, latency, header or JSON check.",
                    "Henüz test kuralı yok. Durum kodu, süre, başlık veya JSON testi ekleyebilirsiniz."
                ));
            });
    }
    if let Some(i) = remove {
        list.remove(i);
    }
    ui.add_space(4.);
    if ui.button(tr!("＋ Add test", "＋ Test ekle")).clicked() {
        list.push(Check {
            value: "200".into(),
            ..Check::default()
        });
    }
}

fn check_label(c: &Check) -> (&'static str, String) {
    match c.kind {
        0 => (tr!("Status =", "Durum ="), c.value.clone()),
        1 => (tr!("Time < ms", "Süre < ms"), format!("{} ms", c.value)),
        2 => (
            tr!("Header contains", "Başlık içerir"),
            format!("{}: {}", c.key, c.value),
        ),
        3 => (tr!("JSON exists", "JSON alanı var"), c.key.clone()),
        _ => ("JSON =", format!("{} = {}", c.key, c.value)),
    }
}

impl Page {
    pub(super) fn draw(&mut self, ui: &mut Ui) {
        let idle = self.running.is_none();
        let old = self.site;
        let p = Palette::from_ui(ui);
        ui.spacing_mut().item_spacing = egui::vec2(6., 5.);
        grid::strip(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.add_enabled_ui(idle, |ui| {
                    ui.selectable_value(&mut self.site, false, tr!("Request", "İstek"));
                    ui.selectable_value(&mut self.site, true, tr!("Site test", "Site Ölçüm"));
                });
                ui.separator();
                ui.add(
                    TextEdit::singleline(&mut self.req.name)
                        .hint_text(tr!("Request name", "İstek adı"))
                        .desired_width(164.),
                );
                if ui
                    .button(tr!("Save", "Kaydet"))
                    .on_hover_text("Ctrl+S")
                    .clicked()
                {
                    self.save = true;
                }
                ui.menu_button("⋯", |ui| {
                    menu::popup_style(ui.style_mut());
                    ui.check(
                        &mut self.remember,
                        tr!(
                            "Store credentials and variables in vault",
                            "Kimlik bilgilerini ve değişkenleri kasada sakla"
                        ),
                    );
                    ui.small(tr!(
                        "URL and body are saved as entered. Use variables for secrets.",
                        "Adres ve gövde yazıldığı gibi kaydedilir. Sırlar için değişken kullanın."
                    ));
                    if Symbol::Copy.row(ui, tr!("Copy masked cURL", "Maskeli cURL kopyala")) {
                        ui.ctx().copy_text(self.req.curl());
                    }
                    ui.horizontal(|ui| {
                        ui.label(tr!("Timeout (s)", "Zaman aşımı (sn)"));
                        ui.add(egui::DragValue::new(&mut self.req.timeout).range(1..=120));
                    });
                    if ui.button("CA · PEM / DER…").clicked() {
                        self.files.ca = rfd::FileDialog::new().pick_file();
                    }
                    if self.files.ca.is_some() && ui.button(tr!("Remove CA", "CA kaldır")).clicked()
                    {
                        self.files.ca = None;
                    }
                    if ui
                        .button(tr!(
                            "Stream next response to file…",
                            "Sonraki yanıtı dosyaya yaz…"
                        ))
                        .clicked()
                    {
                        self.files.download = rfd::FileDialog::new().save_file();
                    }
                    if self.files.download.is_some()
                        && ui
                            .button(tr!("Cancel file output", "Dosyaya yazmayı iptal et"))
                            .clicked()
                    {
                        self.files.download = None;
                    }
                });
                if let Ok(url) = self.req.expand(&self.req.url)
                    && (!self.site || self.demo == 0)
                {
                    ui.weak(masked(&url));
                }
            });
        });
        if old != self.site {
            self.message.clear();
            self.confirm = false;
        }
        if self.site {
            self.measure_ui(ui);
            return;
        }
        let mut cancel = false;
        grid::strip(ui, |ui| {
            ui.horizontal(|ui| {
                let narrow = ui.available_width() < 470.;
                let req = &mut self.req;
                ui.add_enabled_ui(idle, |ui| {
                    let mut m = METHODS.iter().position(|k| *k == req.method).unwrap_or(0);
                    choice(ui, "method", &mut m, &METHODS, 84.);
                    if req.method != METHODS[m] {
                        req.method = METHODS[m].to_string();
                    }
                    let width = (ui.available_width() - if narrow { 95. } else { 210. }).max(54.);
                    if ui
                        .add(
                            TextEdit::singleline(&mut req.url)
                                .hint_text("https://…")
                                .desired_width(width),
                        )
                        .changed()
                    {
                        req.sync_params();
                    }
                    if !narrow {
                        environment(ui, req);
                    }
                });
                if primary(
                    ui,
                    if idle {
                        tr!("Send", "Gönder")
                    } else {
                        tr!("Stop", "İptal")
                    },
                    true,
                    !idle,
                ) {
                    if idle {
                        self.send = true;
                    } else {
                        cancel = true;
                    }
                }
            });
        });
        if cancel {
            self.cancel();
        }
        if self.files.download.is_some() {
            ui.small(tr!(
                "Next response will be saved to disk",
                "Sonraki yanıt diske kaydedilecek"
            ));
        }
        if !self.message.is_empty() && self.reply.is_none() {
            Frame::new()
                .fill(p.err.gamma_multiply(0.10))
                .stroke(Stroke::new(1., p.err.gamma_multiply(0.45)))
                .corner_radius(CornerRadius::same(3))
                .inner_margin(Margin::symmetric(8, 5))
                .show(ui, |ui| {
                    ui.colored_label(p.err, &self.message);
                });
        }
        let h = (ui.available_height() - 12.).max(100.);
        let top = (h * self.ratio).clamp(50., (h - 50.).max(50.));
        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), top),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_height(top);
                ui.add_enabled_ui(idle, |ui| {
                    tabs(
                        ui,
                        &mut self.edit,
                        &[
                            tr!("Parameters", "Parametreler"),
                            tr!("Headers", "Başlıklar"),
                            tr!("Auth", "Kimlik"),
                            tr!("Body", "Gövde"),
                            tr!("Tests", "Testler"),
                            tr!("Variables", "Değişkenler"),
                            "cURL",
                        ],
                    );
                    ScrollArea::vertical()
                        .id_salt(("request", self.edit))
                        .max_height(ui.available_height().max(12.))
                        .show(ui, |ui| self.editor(ui));
                });
            },
        );
        let (rect, drag) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), 6.),
            egui::Sense::click_and_drag(),
        );
        let drag = drag.on_hover_cursor(egui::CursorIcon::ResizeVertical);
        if drag.dragged() {
            self.ratio = (self.ratio + drag.drag_delta().y / h).clamp(0.18, 0.8);
        }
        if drag.double_clicked() {
            self.ratio = 0.39;
        }
        ui.painter().hline(
            rect.x_range(),
            rect.center().y,
            Stroke::new(
                if drag.hovered() || drag.dragged() {
                    2.
                } else {
                    1.
                },
                if drag.hovered() || drag.dragged() {
                    p.accent
                } else {
                    p.border
                },
            ),
        );
        self.response(ui);
        if self.confirm {
            use crate::dialog::{self, Role};
            match dialog::show(
                ui.ctx(),
                "api-live",
                tr!("Send to production?", "Canlı ortama gönderilsin mi?"),
                |ui| {
                    ui.label(format!(
                        "{}  {}",
                        self.req.method,
                        masked(&self.req.expand(&self.req.url).unwrap_or_default())
                    ));
                },
                &[
                    (tr!("Send", "Gönder"), Role::Explicit),
                    (tr!("Cancel", "Vazgeç"), Role::Secondary),
                ],
                Some(1),
            ) {
                Some(0) => self.start(ui.ctx()),
                Some(_) => self.confirm = false,
                None => {}
            }
        }
    }
    fn editor(&mut self, ui: &mut Ui) {
        let r = &mut self.req;
        match self.edit {
            0 => {
                if pairs(ui, &mut r.params, false, false) {
                    r.sync_url();
                }
            }
            1 => {
                pairs(ui, &mut r.headers, true, false);
            }
            2 => {
                grid::card(ui, 260., |ui| {
                    ui.horizontal_wrapped(|ui| {
                        choice(
                            ui,
                            "auth",
                            &mut r.auth,
                            &[
                                tr!("None", "Yok"),
                                "Basic",
                                "Bearer",
                                "API Key · Header",
                                "API Key · URL",
                            ],
                            168.,
                        );
                        if r.auth != 0 {
                            if r.auth != 2 {
                                ui.add(TextEdit::singleline(&mut r.user).hint_text(
                                    if r.auth == 1 {
                                        tr!("Username", "Kullanıcı")
                                    } else {
                                        tr!("Key", "Anahtar")
                                    },
                                ));
                            }
                            ui.add(
                                TextEdit::singleline(&mut r.secret)
                                    .password(true)
                                    .hint_text("{{token}}"),
                            );
                        }
                    });
                    ui.add_space(4.);
                    ui.check(
                        &mut self.remember,
                        tr!(
                            "Store credentials and variables in vault",
                            "Kimlik bilgilerini ve değişkenleri kasada sakla"
                        ),
                    );
                });
            }
            3 => {
                ui.horizontal_wrapped(|ui| {
                    choice(
                        ui,
                        "body",
                        &mut r.format,
                        &[
                            tr!("None", "Yok"),
                            "JSON",
                            tr!("Text", "Metin"),
                            "XML",
                            "Form URL",
                            "Multipart",
                        ],
                        148.,
                    );
                    if r.format == 5 {
                        if ui.button(tr!("File…", "Dosya…")).clicked() {
                            self.files.upload = rfd::FileDialog::new().pick_file();
                        }
                        if let Some(f) = &self.files.upload {
                            ui.label(f.file_name().unwrap_or_default().to_string_lossy());
                        }
                    }
                    if r.format != 0 && matches!(r.method.as_str(), "GET" | "HEAD") {
                        ui.weak(tr!(
                            "GET/HEAD requests ignore body",
                            "GET/HEAD isteklerinde gövde gönderilmez"
                        ));
                    }
                });
                if r.format != 0 {
                    ui.add(
                        TextEdit::multiline(&mut r.body)
                            .code_editor()
                            .desired_width(f32::INFINITY)
                            .desired_rows(5)
                            .hint_text(if r.format >= 4 { "key=value&…" } else { "" }),
                    );
                }
            }
            4 => checks(ui, &mut r.checks),
            5 => {
                ui.horizontal(|ui| {
                    ui.label(tr!("Environment:", "Ortam:"));
                    environment(ui, r);
                });
                ui.add_space(2.);
                pairs(ui, &mut r.vars[r.env], false, true);
            }
            _ => {
                if ui
                    .button(tr!("Import without sending", "Göndermeden içe aktar"))
                    .clicked()
                {
                    match Request::import(&self.import) {
                        Ok(new) => {
                            *r = Request {
                                id: r.id.clone(),
                                group: r.group.clone(),
                                name: r.name.clone(),
                                ..new
                            };
                            self.files = super::http::Files::default();
                            self.remember = false;
                            self.edit = 0;
                            self.message.clear();
                            self.import.clear();
                        }
                        Err(e) => self.message = e,
                    }
                }
                ui.add(
                    TextEdit::multiline(&mut self.import)
                        .code_editor()
                        .desired_width(f32::INFINITY)
                        .hint_text("curl …"),
                );
            }
        }
    }
    fn response(&mut self, ui: &mut Ui) {
        let p = Palette::from_ui(ui);
        grid::strip(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if let Some(job) = &self.running {
                    ui.spinner();
                    ui.label(format!("{:.1} s", job.started.elapsed().as_secs_f32()));
                }
                if let Some(res) = &self.reply {
                    let color = if (200..300).contains(&res.code) {
                        p.ok
                    } else if (300..400).contains(&res.code) {
                        p.warn
                    } else {
                        p.err
                    };
                    grid::badge(ui, &format!("HTTP {}", res.code), color);
                    grid::badge(ui, &format!("{} ms", res.ms), p.accent);
                    grid::badge(
                        ui,
                        &format!(
                            "{}{}",
                            grid::format_bytes(res.bytes),
                            if res.cut { " · ≤ 1 MiB" } else { "" }
                        ),
                        p.muted,
                    );
                    if !res.tests.is_empty() {
                        let passed = res.tests.iter().filter(|t| **t).count();
                        let tc = if passed == res.tests.len() {
                            p.ok
                        } else {
                            p.err
                        };
                        grid::badge(
                            ui,
                            &format!("✓ {passed}/{} {}", res.tests.len(), tr!("tests", "test")),
                            tc,
                        );
                    }
                } else if self.running.is_none() {
                    ui.weak(tr!("Response", "Yanıt"));
                }
                if !self.message.is_empty() {
                    let message = ui
                        .add(
                            egui::Label::new(RichText::new(&self.message).color(p.err))
                                .truncate()
                                .sense(egui::Sense::click()),
                        )
                        .on_hover_text(&self.message);
                    if message.clicked() {
                        ui.ctx().copy_text(self.message.clone());
                    }
                }
            });
        });
        let Some(res) = &self.reply else {
            ui.centered_and_justified(|ui| {
                ui.weak(tr!(
                    "Send a request with Ctrl+Enter",
                    "Ctrl+Enter ile istek gönderin"
                ))
            });
            return;
        };
        tabs(
            ui,
            &mut self.show,
            &[
                tr!("Response", "Yanıt"),
                tr!("Raw", "Ham"),
                tr!("Tree", "Ağaç"),
                tr!("Table", "Tablo"),
                tr!("Headers", "Başlıklar"),
                tr!("Tests", "Testler"),
                tr!("Diff", "Fark"),
            ],
        );
        ui.horizontal_wrapped(|ui| {
            if ui
                .toggle_value(&mut self.search, tr!("Find", "Bul"))
                .clicked()
            {
                self.focus_find = self.search;
            }
            if self.search {
                let find = ui.add(TextEdit::singleline(&mut self.find).desired_width(148.));
                if std::mem::take(&mut self.focus_find) {
                    find.request_focus();
                }
            }
            if ui.button(tr!("New document", "Yeni belge")).clicked() {
                self.doc = Some(res.raw.clone());
            }
            if !res.cut
                && ui.button(tr!("Save text…", "Metni kaydet…")).clicked()
                && let Some(path) = rfd::FileDialog::new().save_file()
                && std::fs::write(path, &res.raw).is_err()
            {
                self.message = tr!("Cannot save", "Kaydedilemedi").into();
            }
        });
        ScrollArea::both()
            .id_salt(("reply", self.show))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if self.search && !self.find.is_empty() {
                    let cols = [
                        Col {
                            title: "#",
                            width: 52.,
                            right: true,
                        },
                        Col {
                            title: tr!("Matching line", "Eşleşen satır"),
                            width: 240.,
                            right: false,
                        },
                    ];
                    let ranges = grid::header_row(ui, &cols);
                    for (idx, (i, line)) in res
                        .raw
                        .lines()
                        .enumerate()
                        .filter(|(_, s)| s.contains(&self.find))
                        .take(500)
                        .enumerate()
                    {
                        let num = (i + 1).to_string();
                        let clipped: String = line.chars().take(2048).collect();
                        if grid::data_row(
                            ui,
                            &ranges,
                            idx % 2 == 1,
                            23.,
                            &[
                                (&num, Some(p.muted), true, true),
                                (&clipped, None, false, true),
                            ],
                        )
                        .on_hover_text(tr!("Copy line", "Satırı kopyala"))
                        .clicked()
                        {
                            ui.ctx().copy_text(clipped);
                        }
                    }
                    return;
                }
                match self.show {
                    2 => {
                        if let Some(v) = &res.json {
                            tree(ui, "", v, &mut self.req);
                        } else {
                            ui.weak("— JSON —");
                        }
                    }
                    3 => table(ui, res),
                    4 => {
                        let total = ui.available_width().max(260.);
                        let cols = [
                            Col {
                                title: tr!("Header", "Başlık"),
                                width: (total * 0.32).clamp(120., 260.),
                                right: false,
                            },
                            Col {
                                title: tr!("Value", "Değer"),
                                width: 180.,
                                right: false,
                            },
                        ];
                        let ranges = grid::header_row(ui, &cols);
                        for (i, (k, v)) in res.headers.iter().enumerate() {
                            if grid::data_row(
                                ui,
                                &ranges,
                                i % 2 == 1,
                                23.,
                                &[(k, Some(p.accent), false, true), (v, None, false, true)],
                            )
                            .on_hover_text(tr!("Click to copy", "Kopyalamak için tıklayın"))
                            .clicked()
                            {
                                ui.ctx().copy_text(format!("{k}: {v}"));
                            }
                        }
                    }
                    5 => {
                        let cols = [
                            Col {
                                title: "#",
                                width: 40.,
                                right: true,
                            },
                            Col {
                                title: tr!("Result", "Sonuç"),
                                width: 110.,
                                right: false,
                            },
                            Col {
                                title: tr!("Rule", "Kural"),
                                width: 140.,
                                right: false,
                            },
                            Col {
                                title: tr!("Expected", "Beklenen"),
                                width: 160.,
                                right: false,
                            },
                        ];
                        let ranges = grid::header_row(ui, &cols);
                        for (i, ok) in res.tests.iter().enumerate() {
                            let num = (i + 1).to_string();
                            let status = if *ok {
                                tr!("✓ Passed", "✓ Geçti")
                            } else {
                                tr!("× Failed", "× Başarısız")
                            };
                            let (rule, expected) = self
                                .req
                                .checks
                                .get(i)
                                .map_or(("—", String::new()), check_label);
                            let _ = grid::data_row(
                                ui,
                                &ranges,
                                i % 2 == 1,
                                24.,
                                &[
                                    (&num, Some(p.muted), true, true),
                                    (status, Some(if *ok { p.ok } else { p.err }), false, false),
                                    (rule, None, false, false),
                                    (&expected, None, false, true),
                                ],
                            );
                        }
                    }
                    6 => {
                        if let Some(old) = &self.previous {
                            let before = pretty(old);
                            let after = pretty(res);
                            let mut lines = before.lines();
                            let cols = [
                                Col {
                                    title: "#",
                                    width: 48.,
                                    right: true,
                                },
                                Col {
                                    title: tr!("Change", "Değişiklik"),
                                    width: 240.,
                                    right: false,
                                },
                            ];
                            let ranges = grid::header_row(ui, &cols);
                            let mut row_idx = 0usize;
                            for (i, line) in after
                                .lines()
                                .map(Some)
                                .chain(std::iter::repeat(None))
                                .enumerate()
                            {
                                let prev = lines.next();
                                if prev.is_none() && line.is_none() {
                                    break;
                                }
                                if prev != line {
                                    let num = (i + 1).to_string();
                                    if let Some(s) = prev {
                                        let text = format!("− {s}");
                                        let _ = grid::data_row(
                                            ui,
                                            &ranges,
                                            row_idx % 2 == 1,
                                            22.,
                                            &[
                                                (&num, Some(p.muted), true, true),
                                                (&text, Some(p.err), false, true),
                                            ],
                                        );
                                        row_idx += 1;
                                    }
                                    if let Some(s) = line {
                                        let text = format!("+ {s}");
                                        let _ = grid::data_row(
                                            ui,
                                            &ranges,
                                            row_idx % 2 == 1,
                                            22.,
                                            &[
                                                (&num, Some(p.muted), true, true),
                                                (&text, Some(p.ok), false, true),
                                            ],
                                        );
                                        row_idx += 1;
                                    }
                                }
                            }
                            if row_idx == 0 {
                                ui.weak(tr!("No differences", "Fark bulunamadı"));
                            }
                        } else {
                            ui.weak(tr!(
                                "Send twice to compare",
                                "Karşılaştırmak için iki yanıt gerekli"
                            ));
                        }
                    }
                    _ => {
                        let mut text = if self.show == 0 {
                            pretty(res)
                        } else {
                            res.raw.as_str()
                        };
                        ui.add(
                            TextEdit::multiline(&mut text)
                                .code_editor()
                                .desired_width(ui.available_width().max(250.)),
                        );
                    }
                }
            });
    }
}

fn environment(ui: &mut Ui, r: &mut Request) {
    choice(
        ui,
        "env",
        &mut r.env,
        &[tr!("Local", "Yerel"), "Test", tr!("Live", "Canlı")],
        96.,
    );
}
fn pretty(res: &Reply) -> &str {
    if res.pretty.is_empty() {
        &res.raw
    } else {
        &res.pretty
    }
}
fn cell_text(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::Null => "null".into(),
        serde_json::Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}
fn tree(ui: &mut Ui, path: &str, v: &serde_json::Value, r: &mut Request) {
    let key = path
        .rsplit('/')
        .next()
        .filter(|k| !k.is_empty())
        .unwrap_or("$");
    if v.is_object() || v.is_array() {
        egui::CollapsingHeader::new(key)
            .id_salt(path)
            .default_open(path.is_empty())
            .show(ui, |ui| {
                if let Some(m) = v.as_object() {
                    for (k, x) in m.iter().take(500) {
                        tree(
                            ui,
                            &format!("{path}/{}", k.replace('~', "~0").replace('/', "~1")),
                            x,
                            r,
                        );
                    }
                }
                if let Some(a) = v.as_array() {
                    for (i, x) in a.iter().take(500).enumerate() {
                        tree(ui, &format!("{path}/{i}"), x, r);
                    }
                }
            });
    } else {
        let s = cell_text(v);
        let row = ui.selectable_label(false, format!("{key}   {s}"));
        menu::context_menu(&row, |ui| {
            if Symbol::Copy.row(ui, tr!("Copy value", "Değeri kopyala")) {
                ui.ctx().copy_text(s.clone());
            }
            if Symbol::Path.row(ui, "JSON Pointer") {
                ui.ctx().copy_text(path.into());
            }
            if Symbol::Add.row(ui, tr!("Add test", "Test ekle")) {
                r.checks.push(Check {
                    kind: 3,
                    key: path.into(),
                    value: String::new(),
                });
            }
            if Symbol::Save.row(ui, tr!("Use as variable", "Değişken olarak kullan")) {
                r.vars[r.env].push(Pair::new(key, &s));
            }
        });
    }
}
fn table(ui: &mut Ui, res: &Reply) {
    let p = Palette::from_ui(ui);
    let Some(root) = &res.json else {
        ui.weak(tr!("Requires a JSON response", "JSON yanıtı gerekli"));
        return;
    };
    let array = root.as_array().or_else(|| {
        root.as_object().and_then(|m| {
            m.values().find_map(|v| {
                v.as_array()
                    .filter(|a| a.first().is_some_and(serde_json::Value::is_object))
            })
        })
    });
    if let Some(a) = array
        && let Some(m) = a.first().and_then(serde_json::Value::as_object)
    {
        let keys: Vec<&String> = m.keys().take(16).collect();
        Frame::new()
            .stroke(Stroke::new(1., p.border))
            .fill(p.surface)
            .show(ui, |ui| {
                egui::Grid::new("values")
                    .striped(true)
                    .spacing([12., 4.])
                    .show(ui, |ui| {
                        for k in &keys {
                            ui.label(RichText::new(k.as_str()).small().strong().color(p.accent));
                        }
                        ui.end_row();
                        for row in a.iter().take(200) {
                            for k in &keys {
                                let text = cell_text(&row[k.as_str()]);
                                if ui
                                    .add(
                                        egui::Label::new(RichText::new(&text).small().monospace())
                                            .sense(egui::Sense::click()),
                                    )
                                    .on_hover_text(tr!("Click to copy", "Kopyalamak için tıklayın"))
                                    .clicked()
                                {
                                    ui.ctx().copy_text(text);
                                }
                            }
                            ui.end_row();
                        }
                    });
            });
        ui.small(format!(
            "{} / {} {}",
            a.len().min(200),
            a.len(),
            tr!("rows", "satır")
        ));
        return;
    }
    if let Some(m) = root.as_object() {
        let total = ui.available_width().max(260.);
        let cols = [
            Col {
                title: tr!("Field", "Alan"),
                width: (total * 0.32).clamp(120., 260.),
                right: false,
            },
            Col {
                title: tr!("Value", "Değer"),
                width: 180.,
                right: false,
            },
        ];
        let ranges = grid::header_row(ui, &cols);
        for (i, (k, v)) in m.iter().take(500).enumerate() {
            let val = cell_text(v);
            if grid::data_row(
                ui,
                &ranges,
                i % 2 == 1,
                23.,
                &[(k, Some(p.accent), false, true), (&val, None, false, true)],
            )
            .on_hover_text(tr!("Click to copy", "Kopyalamak için tıklayın"))
            .clicked()
            {
                ui.ctx().copy_text(val);
            }
        }
        return;
    }
    ui.weak(tr!(
        "Requires a JSON object or array of objects",
        "JSON nesnesi veya nesne dizisi gerekli"
    ));
}
