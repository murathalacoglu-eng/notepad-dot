use super::{
    Page, Request,
    model::{Check, METHODS, Pair, Reply, masked},
};
use crate::{
    menu::{self, Symbol},
    ui_style::{
        controls::{Choice, Controls as _},
        fluent::primary,
    },
};
use egui::{ScrollArea, TextEdit, Ui};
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
    ScrollArea::horizontal()
        .id_salt(ui.next_auto_id())
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                for (i, name) in items.iter().enumerate() {
                    ui.selectable_value(index, i, *name);
                }
            });
        });
}
fn pairs(ui: &mut Ui, list: &mut Vec<Pair>, headers: bool, hide: bool) -> bool {
    let mut changed = false;
    let mut remove = None;
    let mut added = vec![];
    for (i, p) in list.iter_mut().enumerate() {
        ui.push_id(i, |ui| {
            ui.horizontal(|ui| {
                changed |= ui.check(&mut p.on, "").changed();
                let w = (ui.available_width() - 56.).max(100.);
                let res = ui.add(
                    TextEdit::singleline(&mut p.name)
                        .desired_width(w * 0.32)
                        .hint_text(tr!("Key", "Anahtar")),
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
                        *p = first;
                        added.extend(rows);
                    }
                }
                changed |= ui
                    .add(
                        TextEdit::singleline(&mut p.value)
                            .password(hide)
                            .desired_width(w * 0.68)
                            .hint_text(tr!("Value", "Değer")),
                    )
                    .changed();
                if ui.button("×").clicked() {
                    remove = Some(i);
                }
            })
        });
    }
    if let Some(i) = remove {
        list.remove(i);
        changed = true;
    }
    list.extend(added);
    if ui.button(tr!("＋ Add row", "＋ Satır ekle")).clicked() {
        list.push(Pair::default());
    }
    changed
}
fn checks(ui: &mut Ui, list: &mut Vec<Check>) {
    let mut remove = None;
    for (i, c) in list.iter_mut().enumerate() {
        ui.push_id(i, |ui| {
            ui.horizontal_wrapped(|ui| {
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
                    160.,
                );
                if c.kind >= 2 {
                    ui.add(
                        TextEdit::singleline(&mut c.key)
                            .desired_width(160.)
                            .hint_text(if c.kind == 2 {
                                "content-type"
                            } else {
                                "/data/id"
                            }),
                    );
                }
                if c.kind != 3 {
                    ui.add(TextEdit::singleline(&mut c.value).desired_width(160.));
                }
                if ui.button("×").clicked() {
                    remove = Some(i);
                }
            })
        });
    }
    if let Some(i) = remove {
        list.remove(i);
    }
    if ui.button(tr!("＋ Add test", "＋ Test ekle")).clicked() {
        list.push(Check {
            value: "200".into(),
            ..Check::default()
        });
    }
}
impl Page {
    pub(super) fn draw(&mut self, ui: &mut Ui) {
        let idle = self.running.is_none();
        let old = self.site;
        ui.spacing_mut().item_spacing = egui::vec2(6., 5.);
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
                if self.files.ca.is_some() && ui.button(tr!("Remove CA", "CA kaldır")).clicked() {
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
        if old != self.site {
            self.message.clear();
            self.confirm = false;
        }
        if self.site {
            self.measure_ui(ui);
            return;
        }
        let mut cancel = false;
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
        if cancel {
            self.cancel();
        }
        if self.files.download.is_some() {
            ui.small(tr!(
                "Next response will be saved to disk",
                "Sonraki yanıt diske kaydedilecek"
            ));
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
            ui.style().interact(&drag).fg_stroke,
        );
        self.response(ui);
        if self.confirm {
            use crate::dialog::{self, Role};
            if let Some(action) = dialog::show(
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
                if action == 0 {
                    self.start(ui.ctx());
                } else {
                    self.confirm = false;
                }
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
                            ui.add(TextEdit::singleline(&mut r.user).hint_text(if r.auth == 1 {
                                tr!("Username", "Kullanıcı")
                            } else {
                                tr!("Key", "Anahtar")
                            }));
                        }
                        ui.add(
                            TextEdit::singleline(&mut r.secret)
                                .password(true)
                                .hint_text("{{token}}"),
                        );
                    }
                });
                ui.check(
                    &mut self.remember,
                    tr!(
                        "Store credentials and variables in vault",
                        "Kimlik bilgilerini ve değişkenleri kasada sakla"
                    ),
                );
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
                environment(ui, r);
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
        ui.horizontal(|ui| {
            if let Some(job) = &self.running {
                ui.spinner();
                ui.label(format!("{:.1} s", job.started.elapsed().as_secs_f32()));
            }
            if let Some(res) = &self.reply {
                let color = if (200..300).contains(&res.code) {
                    ui.visuals().hyperlink_color
                } else {
                    ui.visuals().error_fg_color
                };
                ui.colored_label(
                    color,
                    format!(
                        "HTTP {}   ·   {} ms   ·   {} B{}",
                        res.code,
                        res.ms,
                        res.bytes,
                        if res.cut { "  ·  ≤ 1 MiB" } else { "" }
                    ),
                );
                if !res.tests.is_empty() {
                    ui.label(format!(
                        "✓ {}/{}",
                        res.tests.iter().filter(|t| **t).count(),
                        res.tests.len()
                    ));
                }
            }
            if !self.message.is_empty() {
                let message = ui
                    .add(
                        egui::Label::new(&self.message)
                            .truncate()
                            .sense(egui::Sense::click()),
                    )
                    .on_hover_text(&self.message);
                if message.clicked() {
                    ui.ctx().copy_text(self.message.clone());
                }
            }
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
                    for (i, line) in res
                        .raw
                        .lines()
                        .enumerate()
                        .filter(|(_, s)| s.contains(&self.find))
                        .take(500)
                    {
                        ui.monospace(format!(
                            "{}  {}",
                            i + 1,
                            line.chars().take(2048).collect::<String>()
                        ));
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
                        for (k, v) in &res.headers {
                            ui.monospace(format!("{k}  {v}"));
                        }
                    }
                    5 => {
                        for (i, ok) in res.tests.iter().enumerate() {
                            ui.label(format!("{}    #{}", if *ok { "✓" } else { "×" }, i + 1));
                        }
                    }
                    6 => {
                        if let Some(old) = &self.previous {
                            let before = pretty(old);
                            let after = pretty(res);
                            let mut lines = before.lines();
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
                                    if let Some(s) = prev {
                                        ui.colored_label(
                                            ui.visuals().error_fg_color,
                                            format!("− {}   {s}", i + 1),
                                        );
                                    }
                                    if let Some(s) = line {
                                        ui.colored_label(
                                            ui.visuals().hyperlink_color,
                                            format!("+ {}   {s}", i + 1),
                                        );
                                    }
                                }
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
        let s = v.as_str().map_or_else(|| v.to_string(), str::to_owned);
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
    if let Some(a) = res.json.as_ref().and_then(serde_json::Value::as_array)
        && let Some(m) = a.first().and_then(serde_json::Value::as_object)
    {
        egui::Grid::new("values").striped(true).show(ui, |ui| {
            for k in m.keys().take(40) {
                ui.strong(k);
            }
            ui.end_row();
            for row in a.iter().take(200) {
                for k in m.keys().take(40) {
                    ui.label(row[k].to_string());
                }
                ui.end_row();
            }
        });
        ui.small(format!("{} / {}", a.len().min(200), a.len()));
    } else {
        ui.weak(tr!(
            "Requires an array of objects",
            "JSON nesne dizisi gerekli"
        ));
    }
}
