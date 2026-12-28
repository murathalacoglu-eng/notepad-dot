//! Resizable security workspace. Only the explicit Save action requests execution.
use super::*;
use crate::menu::Symbol;
use crate::remote::database::{glyph::Glyph, grid::schema::field_row};
use crate::ui_style::controls::Controls as _;
use egui::{ScrollArea, SidePanel, TopBottomPanel, vec2};

const GLOBAL: &[&str] = &[
    "ALTER",
    "ALTER ROUTINE",
    "CREATE",
    "CREATE ROUTINE",
    "CREATE TABLESPACE",
    "CREATE TEMPORARY TABLES",
    "CREATE USER",
    "CREATE VIEW",
    "DELETE",
    "DROP",
    "EVENT",
    "EXECUTE",
    "FILE",
    "INDEX",
    "INSERT",
    "LOCK TABLES",
    "PROCESS",
    "REFERENCES",
    "RELOAD",
    "REPLICATION CLIENT",
    "REPLICATION SLAVE",
    "SELECT",
    "SHOW DATABASES",
    "SHOW VIEW",
    "SHUTDOWN",
    "SUPER",
    "TRIGGER",
    "UPDATE",
];

fn pane() -> egui::Frame {
    egui::Frame::new().inner_margin(egui::Margin::symmetric(4, 2))
}

fn row(
    ui: &mut Ui,
    title: &str,
    selected: bool,
    depth: f32,
    symbol: Option<Glyph>,
    mark: &str,
) -> egui::Response {
    let (r, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), 21.), egui::Sense::click());
    let v = ui.visuals();
    let ink = if selected {
        v.hyperlink_color
    } else {
        v.text_color()
    };
    let paint = ui.painter_at(r);
    if selected || response.hovered() {
        paint.rect_filled(
            r,
            1.,
            v.hyperlink_color
                .gamma_multiply(if selected { 0.15 } else { 0.06 }),
        );
    }
    if selected {
        paint.vline(r.left() + 1., r.y_range(), (2., ink));
    }
    let at = r.left_center() + vec2(depth + 10., 0.);
    if let Some(s) = symbol {
        s.draw(&paint, at, ink);
    } else {
        crate::remote::database::icon(&paint, at, ink);
    }
    let font = egui::FontId::proportional(13.);
    let extra = if mark.is_empty() { 0. } else { 25. };
    let galley = egui::WidgetText::from(title).into_galley(
        ui,
        Some(egui::TextWrapMode::Truncate),
        (r.width() - depth - 26. - extra).max(1.),
        egui::TextStyle::Body,
    );
    paint.galley(at + vec2(13., -galley.size().y / 2.), galley, ink);
    paint.text(
        r.right_center() - vec2(6., 0.),
        egui::Align2::RIGHT_CENTER,
        mark,
        font,
        v.hyperlink_color,
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn user_actions(ui: &mut Ui, edit: &mut Option<&'static str>, write: bool) {
    crate::menu::popup_style(ui.style_mut());
    for (op, name, sym) in [
        ("PASSWORD", tr!("Password", "Parola"), Symbol::Edit),
        ("LOCK", tr!("Lock", "Kilitle"), Symbol::Disconnect),
        ("UNLOCK", tr!("Unlock", "Kilidi aç"), Symbol::Connect),
        ("ROLE +", tr!("Assign role", "Rol ata"), Symbol::Add),
        ("ROLE −", tr!("Remove role", "Rolü kaldır"), Symbol::Delete),
        (
            "DROP",
            tr!("Delete user…", "Kullanıcıyı sil…"),
            Symbol::Delete,
        ),
    ] {
        if matches!(op, "ROLE +" | "DROP") {
            ui.separator();
        }
        if sym.key(ui, name, "", write) {
            *edit = Some(op);
            ui.close();
        }
    }
}

impl Security {
    fn list_users(&mut self, ui: &mut Ui, e: Engine, write: bool, edit: &mut Option<&'static str>) {
        let pending = self.pending();
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    write && !pending,
                    egui::Button::new(tr!("＋ User", "＋ Kullanıcı")),
                )
                .clicked()
            {
                *edit = Some("CREATE");
            }
            if ui
                .add_enabled(
                    write && !pending && self.selected.is_some(),
                    egui::Button::new(tr!("× Delete", "× Sil")),
                )
                .clicked()
            {
                *edit = Some("DROP");
            }
        });
        ui.add(
            TextEdit::singleline(&mut self.search)
                .hint_text(tr!("Find user or host", "Kullanıcı veya sunucu ara"))
                .desired_width(f32::INFINITY),
        );
        let term = folded(&self.search);
        let mut change = None;
        ui.spacing_mut().item_spacing.y = 0.;
        ScrollArea::vertical().id_salt("users").show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            let mut groups = BTreeMap::<&str, Vec<usize>>::new();
            for i in 0..self.users.rows.len() {
                if term.is_empty()
                    || folded(self.users.val(i, 0)).contains(&term)
                    || folded(self.users.val(i, 1)).contains(&term)
                {
                    groups.entry(self.users.val(i, 1)).or_default().push(i);
                }
            }
            for (host, ids) in groups {
                let label = if e.mysql() { host } else { "PostgreSQL" };
                ui.spacing_mut().indent = 13.;
                egui::CollapsingHeader::new(
                    RichText::new(format!("{label}  ({})", ids.len())).strong(),
                )
                .id_salt(("host", host))
                .default_open(true)
                .show(ui, |ui| {
                    for i in ids {
                        let name = self.users.val(i, 0);
                        let active = self.selected == Some(i);
                        let b = row(
                            ui,
                            if name.is_empty() { "(anonymous)" } else { name },
                            active,
                            1.,
                            Some(Glyph::Users),
                            if active && pending { "*" } else { "" },
                        );
                        if pending && !active {
                            b.on_hover_text(tr!(
                                "Save or undo first",
                                "Önce değişiklikleri kaydedin veya geri alın"
                            ));
                            continue;
                        }
                        if (b.clicked() || b.secondary_clicked()) && !active {
                            change = Some(i);
                        }
                        crate::menu::context_menu(&b, |ui| {
                            user_actions(ui, edit, write && !pending);
                        });
                    }
                });
            }
        });
        if let Some(i) = change {
            self.selected = Some(i);
            self.index_grants(e);
            if self.only_assigned {
                self.target = self.assigned.keys().flatten().next().copied();
                self.reveal_target();
            }
        }
    }

    fn available(&self, e: Engine, scope: Scope) -> &'static [&'static str] {
        if let Some(i) = scope {
            designer::selectors::grants(e.mysql(), !self.targets.val(i, 1).is_empty())
        } else {
            GLOBAL
        }
    }
    fn checked(&self, scope: Scope, k: &str) -> bool {
        let d = self.edits.get(&scope);
        d.is_some_and(|d| d.add.iter().any(|s| s == k))
            || self.assigned.get(&scope).is_some_and(|a| a.contains_key(k))
                && !d.is_some_and(|d| d.remove.iter().any(|s| s == k))
    }
    fn permissions(&mut self, ui: &mut Ui, e: Engine, scope: Scope) {
        let available = self.available(e, scope);
        let n = available.iter().filter(|k| self.checked(scope, k)).count();
        let mut all = n == available.len();
        let global = scope.is_none();
        ui.horizontal(|ui| {
            ui.strong(if global {
                tr!("Global privileges", "Global yetkiler")
            } else {
                tr!("Privileges", "Yetkiler")
            });
            ui.weak(format!("{n} / {}", available.len()));
        });
        let partial = n > 0 && !all;
        if ui
            .add(
                crate::ui_style::controls::Check::new(
                    &mut all,
                    tr!("All privileges", "Tüm yetkiler"),
                )
                .indeterminate(partial),
            )
            .changed()
        {
            for &perm in available {
                self.set(scope, perm, all);
            }
        }
        ui.separator();
        ScrollArea::vertical()
            .id_salt(("permissions", scope))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 0.;
                ui.spacing_mut().interact_size.y = 20.;
                let mut grant = false;
                let v = ui.visuals();
                let ink = v.hyperlink_color;
                for &key in available {
                    let mut enabled = self.checked(scope, key);
                    let stored = self.assigned.get(&scope).and_then(|a| a.get(key));
                    grant |= stored == Some(&true);
                    let label = if enabled == stored.is_some() {
                        RichText::new(key)
                    } else {
                        RichText::new(format!("{} {key}", if enabled { "+" } else { "−" }))
                            .color(ink)
                    };
                    let changed = if global {
                        let width = ui.available_width();
                        let b = field_row(
                            ui,
                            &[
                                (key, (width - 105.).max(95.)),
                                (if enabled { "☑" } else { "☐" }, 104.),
                            ],
                            false,
                            enabled != stored.is_some(),
                        );
                        if b.clicked() {
                            enabled = !enabled;
                            true
                        } else {
                            false
                        }
                    } else {
                        ui.check(&mut enabled, label).changed()
                    };
                    if changed {
                        self.set(scope, key, enabled);
                    }
                }
                ui.separator();
                let delta = self.edits.get_mut(&scope);
                let mut delegate = grant || delta.as_ref().is_some_and(|d| d.delegate);
                if ui
                    .add_enabled(
                        !grant && delta.as_ref().is_some_and(|d| !d.add.is_empty()),
                        crate::ui_style::controls::Check::new(&mut delegate, "WITH GRANT OPTION"),
                    )
                    .on_hover_text(tr!(
                        "Delegate newly granted permissions",
                        "Yeni verilen izinleri başkasına verme hakkı"
                    ))
                    .changed()
                    && let Some(d) = delta
                {
                    d.delegate = delegate;
                    self.summary_cache = None;
                }
            });
    }
    fn objects(&mut self, ui: &mut Ui, e: Engine) {
        ui.horizontal(|ui| {
            if ui.available_width() > 365. {
                ui.strong(tr!("Objects", "Nesneler"));
            }
            let w = (ui.available_width() - 123.).clamp(45., 310.);
            ui.add(
                TextEdit::singleline(&mut self.filter)
                    .desired_width(w)
                    .hint_text(tr!("Find database or table", "Veritabanı veya tablo ara")),
            );
            let mut all = !self.only_assigned;
            if ui
                .check(&mut all, tr!("Show all", "Tümünü göster"))
                .changed()
            {
                self.only_assigned = !all;
            }
        });
        let term = folded(&self.filter);
        let mut entries = Vec::new();
        let mut last = None;
        let mut visible = false;
        for i in 0..self.targets.rows.len() {
            let db = self.targets.val(i, 0);
            let table = self.targets.val(i, 1);
            let matched = !self.only_assigned
                || self.assigned.contains_key(&Some(i))
                || self.edits.contains_key(&Some(i));
            if table.is_empty() {
                last = Some(i);
                visible = false;
                if matched && (term.is_empty() || folded(db).contains(&term)) {
                    entries.push(i);
                    visible = true;
                }
            } else if matched
                && (!e.mysql()
                    || !term.is_empty()
                    || self.only_assigned
                    || self.expanded.contains(db))
                && (term.is_empty() || folded(table).contains(&term) || folded(db).contains(&term))
            {
                if !visible && let Some(parent) = last {
                    entries.push(parent);
                    visible = true;
                }
                entries.push(i);
            }
        }
        let reveal = std::mem::take(&mut self.reveal);
        let mut scroll = ScrollArea::vertical().id_salt("objects");
        if reveal && let Some(pos) = entries.iter().position(|i| Some(*i) == self.target) {
            scroll = scroll.vertical_scroll_offset(
                ((pos as f32).mul_add(21., -ui.available_height() * 0.4)).max(0.),
            );
        }
        ui.spacing_mut().item_spacing.y = 0.;
        if entries.is_empty() {
            ui.weak(tr!("No matching objects", "Eşleşen nesne yok"));
        }
        scroll.show_rows(ui, 21., entries.len(), |ui, range| {
            for &i in &entries[range] {
                let db = self.targets.val(i, 0);
                let name = self.targets.val(i, 1);
                let key = Some(i);
                let mark = if self.edits.contains_key(&key) {
                    "*"
                } else if self.assigned.contains_key(&key) {
                    "✓"
                } else {
                    ""
                };
                if name.is_empty() {
                    let open = self.expanded.contains(db) || !term.is_empty() || self.only_assigned;
                    let b = row(ui, db, self.target == key, 18., None, mark);
                    ui.painter().text(
                        b.rect.left_center() + vec2(9., 0.),
                        egui::Align2::CENTER_CENTER,
                        if open { "▾" } else { "▸" },
                        egui::FontId::proportional(14.),
                        ui.visuals().text_color(),
                    );
                    if b.clicked() {
                        if b.double_clicked()
                            || b.interact_pointer_pos()
                                .is_some_and(|pt| pt.x < b.rect.left() + 19.)
                        {
                            if !self.expanded.remove(db) {
                                self.expanded.insert(db.into());
                            }
                        } else {
                            self.target = key;
                        }
                    }
                } else {
                    let label = if e.mysql() {
                        name.into()
                    } else {
                        format!("{db}.{name}")
                    };
                    let icon = if self.targets.val(i, 2) == "VIEW" {
                        Glyph::Columns
                    } else {
                        Glyph::Data
                    };
                    if row(
                        ui,
                        &label,
                        self.target == key,
                        if e.mysql() { 36. } else { 1. },
                        Some(icon),
                        mark,
                    )
                    .on_hover_text(format!("{db}.{name}"))
                    .clicked()
                    {
                        self.target = key;
                    }
                }
            }
        });
        if self
            .target
            .is_some_and(|i| entries.binary_search(&i).is_err())
        {
            self.target = None;
        }
    }

    fn grant_rows(&mut self) -> Arc<Vec<GrantRow>> {
        if let Some(cache) = &self.summary_cache {
            return cache.clone();
        }
        let mut rows = Vec::new();
        for (&scope, rights) in &self.assigned {
            let Some(i) = scope else {
                continue;
            };
            for (key, delegated) in rights {
                rows.push((
                    key.clone(),
                    i,
                    if self.checked(Some(i), key) {
                        "✓"
                    } else {
                        "−"
                    },
                    *delegated,
                ));
            }
        }
        for (&scope, d) in &self.edits {
            if let Some(i) = scope {
                for key in &d.add {
                    rows.push((key.clone(), i, "+", d.delegate));
                }
            }
        }
        rows.sort_unstable();
        let cache = Arc::new(rows);
        self.summary_cache = Some(cache.clone());
        cache
    }
    fn summary(&mut self, ui: &mut Ui, e: Engine, write: bool) {
        let rows = self.grant_rows();
        ui.spacing_mut().item_spacing.y = 0.;
        let w = (ui.available_width() - 100.).max(200.);
        let widths = [w * 0.37, w * 0.32, w * 0.31];
        field_row(
            ui,
            &[
                ("", 25.),
                (tr!("Granted privileges", "Verilmiş yetkiler"), widths[0]),
                (tr!("Database", "Veritabanı"), widths[1]),
                (tr!("Object", "Nesne"), widths[2]),
                ("Grant", 55.),
            ],
            true,
            false,
        );
        if rows.is_empty() {
            ui.weak(tr!(
                "No direct object grants visible",
                "Görünen doğrudan nesne yetkisi yok"
            ));
            return;
        }
        ScrollArea::vertical()
            .id_salt("summary")
            .show_rows(ui, 23., rows.len(), |ui, range| {
                for (key, i, status, delegate) in &rows[range] {
                    let scope = Some(*i);
                    let selected = self
                        .selected_grant
                        .as_ref()
                        .is_some_and(|(s, k)| *s == scope && k == key);
                    let name = self.targets.val(*i, 1);
                    let b = field_row(
                        ui,
                        &[
                            (*status, 25.),
                            (key, widths[0]),
                            (self.targets.val(*i, 0), widths[1]),
                            (if name.is_empty() { "*" } else { name }, widths[2]),
                            (if *delegate { "✓" } else { "—" }, 55.),
                        ],
                        false,
                        selected,
                    );
                    if b.clicked() || b.secondary_clicked() {
                        self.selected_grant = Some((scope, key.clone()));
                        self.target = scope;
                        self.filter.clear();
                        self.reveal_target();
                    }
                    crate::menu::context_menu(&b, |ui| {
                        crate::menu::popup_style(ui.style_mut());
                        let undo = *status != "✓";
                        if (if undo { Symbol::Undo } else { Symbol::Delete }).key(
                            ui,
                            if undo {
                                tr!("Undo change", "Değişikliği geri al")
                            } else {
                                tr!("Revoke privilege…", "Yetkiyi kaldır…")
                            },
                            "",
                            write && self.available(e, scope).contains(&key.as_str()),
                        ) {
                            self.set(scope, key, *status == "−");
                            ui.close();
                        }
                    });
                }
            });
    }

    pub(in crate::remote::database::tabs) fn show(
        &mut self,
        ui: &mut Ui,
        p: &Profile,
        db: &mut Workspace,
        write: bool,
    ) -> Option<Job> {
        let e = p.engine;
        let mut job = None;
        let mut edit = None;
        let pending = self.pending();
        let truncated = self.users.truncated || self.targets.truncated || self.grants.truncated;
        let write = write && !truncated;
        ui.spacing_mut().item_spacing = vec2(4., 2.);
        ui.spacing_mut().interact_size.y = 22.;
        ui.spacing_mut().button_padding = vec2(5., 2.);
        let width = ui.available_width();
        let compressed = width < 680.;
        if !compressed {
            let split = crate::split::remember(ui.ctx(), ui.id().with("users"));
            SidePanel::left(split.id)
                .default_width(193.)
                .width_range(145.0..=(width * 0.37).min(340.))
                .frame(pane())
                .show_inside(ui, |ui| {
                    ui.strong(tr!("Users", "Kullanıcılar"))
                        .on_hover_text(&p.name);
                    self.list_users(ui, e, write, &mut edit);
                });
        }
        let save =
            ui.is_enabled() && write && pending && ui.input_mut(|i| i.consume_key(M::CTRL, Key::S));
        ScrollArea::horizontal()
            .id_salt("account_bar")
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if compressed {
                        ui.menu_button(tr!("Users ▾", "Kullanıcılar ▾"), |ui| {
                            ui.set_width(205.);
                            ui.set_max_height(315.);
                            self.list_users(ui, e, write, &mut edit);
                        });
                    }
                    if ui
                        .add_enabled(!pending, egui::Button::new("↻"))
                        .on_hover_text(tr!("Refresh  F5", "Yenile  F5"))
                        .clicked()
                    {
                        job = Some(Job::Run(queries(e), 50000));
                    }
                    if ui
                        .add_enabled(pending && write, egui::Button::new(tr!("Save…", "Kaydet…")))
                        .on_hover_text("Ctrl+S")
                        .clicked()
                        || save
                    {
                        self.review = Some(self.script(e));
                    }
                    if ui
                        .add_enabled(pending, egui::Button::new(tr!("Undo", "Geri al")))
                        .clicked()
                    {
                        self.reset();
                    }
                    if ui
                        .add_enabled(
                            pending,
                            egui::Button::new(tr!("Script changes", "SQL üret")),
                        )
                        .clicked()
                    {
                        db.open = Some(Open::Sql(p.clone(), self.script(e)));
                    }
                    ui.separator();
                    ui.add_enabled_ui(self.selected.is_some() && !pending, |ui| {
                        ui.menu_button(tr!("Account ▾", "Hesap ▾"), |ui| {
                            user_actions(ui, &mut edit, write);
                        });
                    });
                    if truncated {
                        ui.colored_label(
                            ui.visuals().warn_fg_color,
                            tr!("Incomplete · read only", "Katalog eksik · salt okunur"),
                        );
                    } else if pending {
                        ui.colored_label(
                            ui.visuals().hyperlink_color,
                            format!(
                                "{}  {}",
                                self.edits
                                    .values()
                                    .map(|d| d.add.len() + d.remove.len())
                                    .sum::<usize>(),
                                tr!("changes", "değişiklik")
                            ),
                        );
                    }
                });
            });
        if let Some(op) = edit {
            let mut d = Design::new(p.clone(), None).operation(designer::Task::Users, op);
            if let Some(i) = self.selected
                && op != "CREATE"
            {
                d.account(self.users.val(i, 0), self.users.val(i, 1));
            }
            db.dialog = Some(Dialog::Design(Box::new(d)));
        }
        if !self.loaded {
            return job;
        }
        let Some(user) = self.selected else {
            ui.weak(tr!("Select a user", "Kullanıcı seçin"));
            return job;
        };
        let account = self.account(e);
        ui.horizontal(|ui| {
            ui.weak(&p.name);
            ui.label("›");
            ui.strong(&account);
            ui.small("ⓘ").on_hover_text(tr!(
                "Only direct grants visible to this login",
                "Yalnızca bu oturumda görünen doğrudan yetkiler"
            ));
        });
        ScrollArea::horizontal()
            .id_salt("grant_tabs")
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 1.;
                    for (i, (glyph, name)) in [
                        (Glyph::Users, tr!("General", "Genel")),
                        (Glyph::Index, tr!("Roles", "Roller")),
                        (Glyph::Key, tr!("Global privileges", "Global yetkiler")),
                        (Glyph::Data, tr!("Object privileges", "Nesne yetkileri")),
                        (Glyph::Settings, "SSL"),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        if studio::section(ui, glyph, name, self.section == i) {
                            self.section = i;
                        }
                    }
                });
            });
        ui.separator();
        if self.section == 3 {
            let h = ui.available_height();
            if h > 185. {
                let split = crate::split::remember(ui.ctx(), ui.id().with("grants"));
                TopBottomPanel::bottom(split.id)
                    .default_height(h * 0.36)
                    .height_range(60.0..=(h - 110.))
                    .resizable(true)
                    .frame(pane())
                    .show_inside(ui, |ui| self.summary(ui, e, write));
            }
            if ui.available_width() < 405. {
                ui.menu_button(
                    self.scope(e, self.target)
                        .map_or_else(|| tr!("Objects", "Nesneler").into(), |(_, _, v)| v),
                    |ui| {
                        ui.set_width(288.);
                        ui.set_max_height(260.);
                        self.objects(ui, e);
                    },
                );
                if self.target.is_some() {
                    ui.add_enabled_ui(write, |ui| self.permissions(ui, e, self.target));
                }
            } else {
                let split = crate::split::remember(ui.ctx(), ui.id().with("privileges"));
                SidePanel::right(split.id)
                    .default_width(221.)
                    .width_range(175.0..=(ui.available_width() * 0.5).min(360.))
                    .frame(pane())
                    .show_inside(ui, |ui| {
                        if self.target.is_some() {
                            ui.add_enabled_ui(write, |ui| self.permissions(ui, e, self.target));
                        } else {
                            ui.weak(tr!("Choose an object", "Nesne seçin"));
                        }
                    });
                self.objects(ui, e);
            }
        } else if self.section == 2 && e.mysql() {
            ui.add_enabled_ui(write, |ui| self.permissions(ui, e, None));
        } else {
            ScrollArea::vertical().id_salt("account_detail").show(ui,|ui|{
            match self.section{
                0=>{
                    let fields=if e.mysql(){
                        vec![tr!("Name","Kullanıcı"),"Host","SSL",tr!("Authentication","Kimlik doğrulama"),tr!("Connections / h","Bağlantı / saat"),tr!("Queries / h","Sorgu / saat"),tr!("Updates / h","Güncelleme / saat"),tr!("Concurrent connections","Eşzamanlı bağlantı")]
                    }else{vec![tr!("Name","Kullanıcı"),"","LOGIN"]};
                    ui.spacing_mut().item_spacing.y=0.;
                    let w=(ui.available_width()-185.).clamp(100.,445.);
                    for (i,label) in fields.into_iter().enumerate(){
                        if !label.is_empty(){field_row(ui,&[(label,175.),(self.users.val(user,i),w)],false,false);}
                    }
                }
                1 => {
                    if ui
                        .button(tr!("Show role memberships", "Rol üyeliklerini göster"))
                        .clicked()
                    {
                        let query=match e{
 Engine::PostgreSQL=>"SELECT pg_get_userbyid(member),pg_get_userbyid(roleid) FROM pg_auth_members".to_owned(),
 Engine::MariaDB=>"SELECT User,Host,Role FROM mysql.roles_mapping".to_owned(),
 _=>"SELECT TO_USER,TO_HOST,FROM_USER FROM mysql.role_edges".to_owned()};
                        job = Some(Job::Run(vec![query], 5000));
                    }
                    for r in &self.roles.rows {
                        if r.first().and_then(Option::as_deref) == Some(self.users.val(user, 0))
                            && (!e.mysql()
                                || r.get(1).and_then(Option::as_deref)
                                    == Some(self.users.val(user, 1)))
                        {
                            ui.monospace(r.last().and_then(Option::as_deref).unwrap_or(""));
                        }
                    }
                }
                2 => {
                    if ui
                        .button(tr!("Role attributes", "Rol nitelikleri"))
                        .clicked()
                    {
                        db.open = Some(Open::Review(
                            p.clone(),
                            format!(
                                "SELECT rolname,rolsuper,rolcreaterole,rolcreatedb,rolcanlogin FROM pg_roles WHERE rolname={}",
                                sql::literal(e, self.users.val(user, 0))
                            ),
                        ));
                    }
                }
                _ => {
                    if e.mysql() {
                        ui.label(format!("SSL · {}", self.users.val(user, 2)));
                        if ui
                            .add_enabled(write, egui::Button::new("REQUIRE SSL…"))
                            .clicked()
                        {
                            db.open = Some(Open::Review(
                                p.clone(),
                                format!("ALTER USER {account} REQUIRE SSL;"),
                            ));
                        }
                    } else if ui
                        .button(tr!("Current session TLS", "Geçerli oturum TLS"))
                        .clicked()
                    {
                        db.open = Some(Open::Review(
                            p.clone(),
                            "SELECT * FROM pg_stat_ssl WHERE pid=pg_backend_pid()".into(),
                        ));
                    }
                }
            }
            });
        }
        job
    }
}
