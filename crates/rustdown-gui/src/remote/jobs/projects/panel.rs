use super::super::ui::{block, pick_folder, save_button};
use super::{Center, Form, Op, Project, Result, now_local, parse, repository};
use crate::ui_style::controls::Controls as _;
use crate::{
    RustdownApp,
    menu::{self, Symbol},
    ui_style::fluent::{BLUE, DANGER, primary},
};
use egui::{Color32, RichText, ScrollArea, TextEdit, Ui, vec2};
use std::{path::PathBuf, sync::atomic::Ordering};

pub(crate) fn git_icon(p: &egui::Painter, c: egui::Pos2) {
    let pen = egui::Stroke::new(1.7, Color32::from_rgb(232, 83, 48));
    let top = c + vec2(-4., -6.);
    let bottom = c + vec2(-4., 6.);
    let branch = c + vec2(5., -5.);
    p.line_segment([top, bottom], pen);
    p.line_segment([branch, c + vec2(5., -1.)], pen);
    p.line_segment([c + vec2(5., -1.), c + vec2(-4., 3.)], pen);
    for pos in [top, bottom, branch] {
        p.circle_filled(pos, 2.65, pen.color);
    }
}
#[derive(Clone, Copy)]
pub(super) enum Action {
    Show,
    New,
    Import,
    Schedule,
    Rename(usize),
    Edit(usize),
    Duplicate(usize),
    Remove(usize),
    Download(Option<usize>),
    Compare(usize),
    Folder(usize),
    History,
}

#[test]
fn edit_switches_from_new_or_other_record_without_dropping_dirty_fields() {
    let mut center = crate::RustdownApp::default().jobs;
    center.plan.git.projects = ["one", "two"]
        .map(|name| Project {
            repo: format!("account/{name}"),
            branch: "release".into(),
            label: name.into(),
            group: "Siteler".into(),
            folder: format!(r"D:\work\{name}"),
            paused: true,
            last: None,
        })
        .to_vec();
    let ctx = egui::Context::default();
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            center.new_project();
            center.git_action(ui, Action::Rename(1));
            assert!(matches!(&center.git.form, Some(Form::Rename {index:1, name, focus:true}) if name=="two"));
            for i in [1, 0] {
                center.git_action(ui, Action::Edit(i));
                assert!(matches!(center.git.form.as_ref(), Some(Form::Edit(Some(row), p))
                    if *row == i && p.same_fields(&center.plan.git.projects[i])));
            }
            center.git_action(ui, Action::Duplicate(0));
            center.git_action(ui, Action::Edit(1));
            assert!(matches!(center.git.form.as_ref(), Some(Form::Edit(None, p)) if p.label.contains("Kopya")));
            assert!(matches!(center.git.pending, Some(Action::Edit(1))));
            assert_eq!(center.plan.git.projects.len(), 2);
            center.git.form = None;
        });
    });
}
fn matches(p: &Project, term: &str) -> bool {
    term.is_empty()
        || [&p.repo, &p.branch, &p.group, &p.folder, &p.label]
            .iter()
            .any(|v| v.to_lowercase().contains(term))
}
fn status(ui: &mut Ui, p: &Project) {
    let (color, text) = match &p.last {
        Some(l) if l.success => (Color32::from_rgb(29, 158, 104), l.detail.as_str()),
        Some(l) => (DANGER, l.detail.as_str()),
        None => (ui.visuals().weak_text_color(), "Henüz çalıştırılmadı"),
    };
    ui.label(RichText::new("●").color(color))
        .on_hover_text(text);
}
fn more(ui: &mut Ui, i: usize, p: &Project, a: &mut Option<Action>) {
    if Symbol::Download.row(ui, "İndir") {
        *a = Some(Action::Download(Some(i)));
    }
    if Symbol::Upload.row(ui, "Karşılaştır ve gönder…") {
        *a = Some(Action::Compare(i));
    }
    if Symbol::Folder.row(ui, "Klasörü aç") {
        *a = Some(Action::Folder(i));
    }
    menu::separator(ui);
    if Symbol::Rename.key(ui, "Adını değiştir", "F2", true) {
        *a = Some(Action::Rename(i));
    }
    if Symbol::Edit.row(ui, "Düzenle…") {
        *a = Some(Action::Edit(i));
    }
    if Symbol::Duplicate.row(ui, "Çoğalt") {
        *a = Some(Action::Duplicate(i));
    }
    menu::separator(ui);
    if Symbol::Copy.row(ui, "Depo adresini kopyala") {
        ui.ctx().copy_text(p.url());
    }
    if Symbol::Path.row(ui, "Klasör yolunu kopyala") {
        ui.ctx().copy_text(p.folder.clone());
    }
    menu::separator(ui);
    if Symbol::Delete.row(ui, "Listeden kaldır…") {
        *a = Some(Action::Remove(i));
    }
}

impl RustdownApp {
    pub(crate) fn git_sidebar(&mut self, ui: &mut Ui) {
        let center = &mut self.jobs;
        if !center.primary || center.broken || center.pending {
            ui.label("Görevler için ana pencereyi kullanın ve varsa geri yüklemeyi tamamlayın.");
            return;
        }
        let state = &mut center.git;
        let list = &center.plan.git;
        let mut action = None;
        let ready = center.worker.is_none()
            && !center.dashboard.editing()
            && center.dashboard.delete.is_none()
            && center.manager.is_none()
            && center.editor.deleting.is_none();
        ui.add_enabled_ui(ready, |ui| {
            ui.horizontal(|ui| {
                let width = (ui.available_width() - 77.).max(48.);
                ui.add(
                    TextEdit::singleline(&mut state.search)
                        .hint_text("Proje ara")
                        .desired_width(width),
                );
                if ui.button("＋").on_hover_text("Git projesi ekle").clicked() {
                    action = Some(Action::New);
                }
                if ui.button("⚙").on_hover_text("Git görevleri").clicked() {
                    action = Some(Action::Show);
                }
            });
            if list.projects.is_empty() {
                ui.add_space(8.);
                if ui.link("Proje listesini içeri aktar").clicked() {
                    action = Some(Action::Import);
                }
                return;
            }
            let search = state.search.trim().to_lowercase();
            let mut groups = std::collections::BTreeMap::new();
            for (i, p) in list
                .projects
                .iter()
                .enumerate()
                .filter(|(_, p)| matches(p, &search))
            {
                groups
                    .entry(if p.group.is_empty() {
                        "Projeler"
                    } else {
                        p.group.as_str()
                    })
                    .or_insert_with(Vec::new)
                    .push((i, p));
            }
            let h = (ui.available_height() - 149.).max(60.);
            ScrollArea::vertical()
                .id_salt("git_tree")
                .max_height(h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let font = crate::explorer_ui::tree_font(ui);
                    let height = crate::explorer_ui::row_height(&font);
                    ui.spacing_mut().interact_size.y = height;
                    ui.spacing_mut().item_spacing.y = 0.;
                    if groups.is_empty() {
                        ui.weak("Sonuç yok");
                    }
                    for (group, items) in groups {
                        let closed = state.collapsed.contains(group);
                        if ui
                            .selectable_label(
                                false,
                                RichText::new(format!(
                                    "{}  {group}   {}",
                                    if closed && search.is_empty() {
                                        "▸"
                                    } else {
                                        "▾"
                                    },
                                    items.len()
                                ))
                                .strong(),
                            )
                            .clicked()
                            && !state.collapsed.remove(group)
                        {
                            state.collapsed.insert(group.into());
                        }
                        if closed && search.is_empty() {
                            continue;
                        }
                        for (i, p) in items {
                            ui.push_id(i, |ui| {
                                ui.horizontal(|ui| {
                                    ui.add_space(10.);
                                    status(ui, p);
                                    let row =
                                        ui.add(
                                            egui::Button::selectable(
                                                state.selected == i,
                                                (
                                                    RichText::new(p.name()).font(font.clone()),
                                                    egui::Atom::grow(),
                                                ),
                                            )
                                            .truncate()
                                            .min_size(vec2(ui.available_width(), height)),
                                        )
                                        .on_hover_text(
                                            format!("{} · {}\n{}", p.repo, p.branch, p.folder),
                                        );
                                    if row.clicked() || row.secondary_clicked() {
                                        state.selected = i;
                                    }
                                    if row.double_clicked() {
                                        action = Some(Action::Folder(i));
                                    }
                                    if crate::explorer_ui::rename_key(&row) {
                                        action = Some(Action::Rename(i));
                                    } else if crate::explorer_ui::delete_key(&row) {
                                        action = Some(Action::Remove(i));
                                    }
                                    menu::context_menu(&row, |ui| more(ui, i, p, &mut action));
                                })
                            });
                        }
                    }
                });
            ui.separator();
            if let Some(p) = list.projects.get(state.selected) {
                ui.add(egui::Label::new(RichText::new(&p.repo).strong()).truncate())
                    .on_hover_text(&p.repo);
                ui.add(
                    egui::Label::new(format!(
                        "⎇  {}  ·  {}",
                        p.branch,
                        if p.paused { "Elle" } else { "GitHub" }
                    ))
                    .truncate(),
                );
                ui.add(egui::Label::new(RichText::new(&p.folder).weak().small()).truncate())
                    .on_hover_text(&p.folder);
                if let Some(l) = &p.last {
                    ui.add(egui::Label::new(RichText::new(&l.detail).small()).truncate())
                        .on_hover_text(format!("{} · {}", l.stamp, l.detail));
                }
                ui.horizontal_wrapped(|ui| {
                    if ui.button("↓ İndir").clicked() {
                        action = Some(Action::Download(Some(state.selected)));
                    }
                    if ui
                        .button("↑ Gönder")
                        .on_hover_text("Önce değişiklikleri incele")
                        .clicked()
                    {
                        action = Some(Action::Compare(state.selected));
                    }
                });
            }
            if ui
                .link(list.schedule())
                .on_hover_text("Otomatik indirme ayarları")
                .clicked()
            {
                action = Some(Action::Schedule);
            }
        });
        if let Some(a) = action {
            if let Action::Folder(i) = a {
                let folder = PathBuf::from(&center.plan.git.projects[i].folder);
                if folder.is_dir() {
                    self.open_folder(&folder);
                } else {
                    self.notify(ui.ctx(), "Klasör bulunamadı. Önce projeyi indirin.");
                }
                return;
            }
            if center.git.editing()
                && !matches!(
                    a,
                    Action::Edit(_) | Action::Rename(_) | Action::Duplicate(_) | Action::New
                )
            {
                center.git.shown = true;
                center.dashboard.console = false;
                self.open_jobs();
                return;
            }
            if !matches!(a, Action::Download(_)) {
                self.open_jobs();
            }
            self.jobs.git_action(ui, a);
        }
    }
}
fn field(ui: &mut Ui, label: &str, value: &mut String, hint: &str) {
    ui.label(label);
    ui.add(
        TextEdit::singleline(value)
            .desired_width(f32::INFINITY)
            .hint_text(hint),
    );
}
fn edit(ui: &mut Ui, p: &mut Project) {
    field(
        ui,
        "GitHub deposu",
        &mut p.repo,
        "hesap/depo veya GitHub bağlantısı",
    );
    ui.horizontal(|ui| {
        ui.label("Dal");
        ui.add(TextEdit::singleline(&mut p.branch).desired_width(120.));
        ui.label("Grup");
        ui.add(
            TextEdit::singleline(&mut p.group)
                .hint_text("İsteğe bağlı")
                .desired_width(160.),
        );
    });
    ui.label("Yerel klasör");
    ui.horizontal(|ui| {
        ui.add(
            TextEdit::singleline(&mut p.folder)
                .desired_width((ui.available_width() - 75.).max(60.)),
        );
        if ui.button("Seç…").clicked()
            && let Some(dir) = pick_folder(&p.folder)
        {
            p.folder = dir.display().to_string();
            if let Ok(head) = std::fs::read_to_string(dir.join(".git/HEAD"))
                && let Some(branch) = head.trim().strip_prefix("ref: refs/heads/")
            {
                branch.clone_into(&mut p.branch);
            }
            if p.repo.is_empty()
                && let Ok(config) = std::fs::read_to_string(dir.join(".git/config"))
            {
                let mut origin = false;
                for line in config.lines().map(str::trim) {
                    if line.starts_with('[') {
                        origin = line == "[remote \"origin\"]";
                    }
                    if origin && let Some(url) = line.strip_prefix("url = ") {
                        let repo = repository(url, "");
                        if super::runner::git_valid(&repo, &p.branch) {
                            p.repo = repo;
                        }
                        break;
                    }
                }
            }
        }
    });
    field(ui, "Görünen ad", &mut p.label, "Varsayılan olarak depo adı");
    ui.check(
        &mut p.paused,
        "Toplu ve zamanlanmış indirmelerin dışında tut",
    );
}
impl Center {
    pub(in crate::remote::jobs) fn new_project(&mut self) {
        self.git.shown = true;
        if self.git.editing() {
            return;
        }
        self.git.form = Some(Form::Edit(None, Project::blank()));
        self.git.review = None;
        self.message.clear();
    }
    fn switch_project(&mut self, a: Action) -> bool {
        if let Some(form) = &self.git.form {
            if let Form::Rename { index, name, .. } = form
                && name == self.plan.git.projects[*index].name()
            {
                self.git.form = None;
                return true;
            }
            if let Form::Edit(index, current) = form {
                if matches!(a, Action::Edit(i) if *index == Some(i)) {
                    self.git.pending = None;
                    return false;
                }
                let blank = Project::blank();
                let saved = index
                    .and_then(|i| self.plan.git.projects.get(i))
                    .unwrap_or(&blank);
                if current.same_fields(saved) {
                    self.git.form = None;
                    return true;
                }
            }
            self.git.pending = Some(a);
            return false;
        }
        true
    }
    fn git_action(&mut self, ui: &Ui, a: Action) {
        self.git.shown = true;
        self.dashboard.console = false;
        if !self.switch_project(a) {
            return;
        }
        self.git.pending = None;
        self.message.clear();
        self.git.form = None;
        self.git.review = None;
        self.git.history = false;
        let list = &self.plan.git;
        match a {
            Action::New => self.new_project(),
            Action::Import => {
                self.git.form = Some(Form::Import {
                    owner: list
                        .projects
                        .first()
                        .and_then(|p| p.repo.split_once('/'))
                        .map(|(o, _)| o.to_owned())
                        .unwrap_or_default(),
                    group: String::new(),
                    text: String::new(),
                });
            }
            Action::Schedule => {
                self.git.form = Some(Form::Schedule(
                    list.repeat,
                    list.enabled,
                    list.hour,
                    list.minute,
                ));
            }
            Action::Rename(i) => {
                self.git.selected = i;
                self.git.form = Some(Form::Rename {
                    index: i,
                    name: list.projects[i].name().to_owned(),
                    focus: true,
                });
            }
            Action::Edit(i) => {
                self.git.selected = i;
                self.git.form = Some(Form::Edit(Some(i), list.projects[i].clone()));
            }
            Action::Duplicate(i) => {
                self.git.form = Some(Form::Edit(None, list.duplicate(i)));
            }
            Action::Remove(i) => self.git.form = Some(Form::Remove(i)),
            Action::Download(only) => self.download_git(ui.ctx(), only, now_local()),
            Action::Compare(i) => self.git_job(ui.ctx(), Some(i), Op::Inspect, now_local()),
            Action::Folder(i) => self.git.folder = Some(PathBuf::from(&list.projects[i].folder)),
            Action::History => self.git.history = true,
            Action::Show => {}
        }
    }

    fn save_git_form(&mut self, form: &Form) -> Result<()> {
        let mut plan = self.plan.clone();
        let list = &mut plan.git;
        let mut selected = self.git.selected;
        match form {
            Form::Rename { index, name, .. } => {
                if name.trim().is_empty() {
                    return Err("Proje adını yazın.".into());
                }
                name.trim().clone_into(&mut list.projects[*index].label);
                selected = *index;
            }
            Form::Edit(index, p) => {
                let mut p = Project {
                    repo: repository(&p.repo, ""),
                    branch: p.branch.trim().to_owned(),
                    folder: p.folder.trim().to_owned(),
                    group: p.group.trim().to_owned(),
                    label: p.label.trim().to_owned(),
                    ..p.clone()
                };
                if let Some(i) = index {
                    let old = &list.projects[*i];
                    if (old.key(), &old.repo, &old.branch) != (p.key(), &p.repo, &p.branch) {
                        p.last = None;
                    }
                    list.projects[*i] = p;
                    selected = *i;
                } else {
                    selected = list.projects.len();
                    list.projects.push(p);
                }
            }
            Form::Import { owner, group, text } => {
                let new = parse(text, owner, group)?;
                selected = list.projects.len();
                list.projects.extend(new);
            }
            Form::Remove(i) => {
                list.projects.remove(*i);
                selected = selected.min(list.projects.len().saturating_sub(1));
            }
            Form::Schedule(repeat, enabled, hour, minute) => {
                list.repeat = *repeat;
                list.enabled = *enabled;
                list.hour = *hour;
                list.minute = *minute;
                list.last.clear();
            }
        }
        list.validate()?;
        if list.projects.iter().any(|p| {
            plan.items.iter().any(|item| {
                item.kind == super::super::Kind::Git
                    && item.enabled
                    && item
                        .path
                        .replace('/', r"\")
                        .trim_end_matches('\\')
                        .to_lowercase()
                        == p.key()
            })
        }) {
            return Err("Aynı hedef için kayıtlı bir Git komutu var. Önce CMD’de o satırı devre dışı bırakın.".into());
        }
        if self.store(plan) {
            self.git.selected = selected;
            self.git.filter.clear();
            self.git.errors = false;
            self.git.search.clear();
            Ok(())
        } else {
            Err(self.message.clone())
        }
    }

    fn git_form(&mut self, ui: &mut Ui, mut form: Form) {
        let mut cancel = ui.input(|i| i.key_pressed(egui::Key::Escape));
        let mut save = false;
        let mut discard = false;
        block(ui, |ui| {
            if self.git.pending.is_some() {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Önce açık formu tamamlayın.");
                    discard = ui.button("Kaydetmeden geç").clicked();
                    if ui.button("Burada kal").clicked() {
                        self.git.pending = None;
                    }
                });
            }
            let mut valid = true;
            match &mut form {
                Form::Rename { index, name, focus } => {
                    ui.strong("Proje adını değiştir");
                    ui.weak(&self.plan.git.projects[*index].repo);
                    let enter = ui
                        .push_id(("git_name", *index), |ui| {
                            crate::explorer_ui::label_input(ui, name, std::mem::take(focus))
                        })
                        .inner;
                    valid = !name.trim().is_empty();
                    save = valid && enter;
                }
                Form::Edit(index, p) => {
                    ui.heading(if index.is_some() {
                        "Projeyi düzenle"
                    } else {
                        "Yeni Git projesi"
                    });
                    ui.push_id(("git_fields", *index), |ui| edit(ui, p));
                }
                Form::Import { owner, group, text } => {
                    ui.heading("Projeleri içeri aktar");
                    field(
                        ui,
                        "GitHub hesabı veya kuruluş",
                        owner,
                        "Depo adında hesap yoksa kullanılır",
                    );
                    field(ui, "Grup", group, "Örn. Web siteleri");
                    ui.label("BAT dosyanızı buraya yapıştırın. Yalnızca proje satırları okunur.");
                    ui.add(
                        TextEdit::multiline(text)
                            .desired_width(f32::INFINITY)
                            .desired_rows(6)
                            .code_editor()
                            .hint_text(r#"call :GitIndir "D:\siteler\site" "site" "main""#),
                    );
                    valid = false;
                    if !text.trim().is_empty() {
                        match parse(text, owner, group) {
                            Ok(rows) => {
                                valid = true;
                                ui.strong(format!("{} proje", rows.len()));
                                ScrollArea::vertical()
                                    .id_salt("git_import")
                                    .max_height(148.)
                                    .show(ui, |ui| {
                                        for p in rows {
                                            ui.label(format!(
                                                "{} · {}  →  {}",
                                                p.repo, p.branch, p.folder
                                            ));
                                        }
                                    });
                            }
                            Err(e) => {
                                ui.colored_label(DANGER, e);
                            }
                        }
                    }
                }
                Form::Schedule(repeat, enabled, hour, minute) => {
                    ui.heading("GitHub’dan otomatik indir");
                    ui.horizontal_wrapped(|ui| {
                        repeat.controls(ui, enabled, hour, minute);
                    });
                    ui.label("Notepad. açıkken çalışır. Yerel değişiklik varsa proje atlanır. Otomatik gönderim yapılmaz.");
                }
                Form::Remove(i) => {
                    ui.heading(format!(
                        "{} listeden kaldırılsın mı?",
                        self.plan.git.projects[*i].repo
                    ));
                    ui.label("Dosyalar ve GitHub deposu korunur.");
                }
            }
            if !self.message.is_empty() {
                ui.colored_label(DANGER, &self.message);
            }
            ui.horizontal_wrapped(|ui| {
                if ui.button("Vazgeç").clicked() {
                    cancel = true;
                }
                save |= if matches!(form, Form::Remove(_)) {
                    crate::ui_style::fluent::inline_remove(ui, "Listeden kaldır", true)
                } else {
                    save_button(ui, valid)
                        || valid
                            && ui.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::S))
                };
            });
        });
        if discard {
            if let Some(next) = self.git.pending.take() {
                self.git_action(ui, next);
            }
        } else if cancel {
            self.git.pending = None;
            self.message.clear();
        } else {
            if save {
                match self.save_git_form(&form) {
                    Ok(()) => {
                        if let Some(next) = self.git.pending.take()
                            && !matches!(form, Form::Remove(_))
                        {
                            self.git_action(ui, next);
                        }
                        return;
                    }
                    Err(e) => self.message = e,
                }
            }
            self.git.form = Some(form);
        }
    }

    pub(in crate::remote::jobs) fn git_tasks(&mut self, ui: &mut Ui) {
        if let Some(worker) = &self.worker {
            ui.horizontal_wrapped(|ui| {
                ui.spinner();
                ui.label(&self.message);
                if ui.button("Durdur").clicked() {
                    worker.stop.store(true, Ordering::Release);
                }
            });
            return;
        }
        let mut action = None;
        let mut send = None;
        let form_id = match &self.git.form {
            Some(Form::Rename { index, .. }) => Some(Some(*index)),
            Some(Form::Edit(i, _)) => Some(*i),
            _ => None,
        };
        ScrollArea::vertical().id_salt(("git_center",form_id)).show(ui,|ui|{
            if let Some(form)=self.git.form.take(){
                self.git_form(ui,form);
                return;
            }
            let list=&self.plan.git;
            if let Some(r)=&mut self.git.review{
                let p=&list.projects[r.index];
                block(ui,|ui|{
                    ui.heading(format!("{}  ·  {}",p.repo,p.branch));
                    ui.weak(&p.folder);
                    if !r.summary.is_empty(){
                        ScrollArea::vertical().id_salt("git_diff").max_height(300.).show(ui,|ui|{ui.monospace(&r.summary);});
                    }
                    if let Some(reason)=&r.blocked{ui.colored_label(DANGER,reason);}
                    else if !r.status.is_empty(){field(ui,"Commit açıklaması",&mut r.message,"guncelle");}
                    ui.horizontal_wrapped(|ui|{
                        if ui.button("Geri").clicked(){action=Some(Action::Show);}
                        if r.blocked.is_none() && primary(ui,"↑  GitHub’a gönder",!r.message.trim().is_empty(),false){send=Some(r.clone());}
                    });
                });
                return;
            }
            if self.git.history{
                if ui.button("‹  Projeler").clicked(){action=Some(Action::Show);}
                for l in self.plan.history.iter().filter(|l|l.name.starts_with("Git · ")){
                    ui.horizontal_wrapped(|ui|{
                        ui.weak(&l.stamp);ui.strong(&l.name);
                        ui.colored_label(if l.success{BLUE}else{DANGER},&l.detail);
                    });
                }
                return;
            }
            ui.horizontal_wrapped(|ui|{
                ui.heading("Git projeleri");
                if primary(ui,"＋ Proje",true,false){action=Some(Action::New);}
                if ui.button("İçeri aktar").clicked(){action=Some(Action::Import);}
                if ui.button(format!("◷  {}",list.schedule())).on_hover_text("İndirme zamanı").clicked(){action=Some(Action::Schedule);}
                if ui.button("Geçmiş").clicked(){action=Some(Action::History);}
            });
            if !self.message.is_empty(){ui.label(&self.message);}
            if list.projects.is_empty(){
                block(ui,|ui|{
                    ui.strong("GitHub’dan bilgisayarınıza");
                    ui.label("Bir proje ekleyin veya GitIndir satırlarını içeri aktarın. İndirme zamanı isteğe bağlıdır.");
                });
                return;
            }
            ui.horizontal_wrapped(|ui|{
                if primary(ui,"↓  Tümünü indir",list.projects.iter().any(|p|!p.paused),false){action=Some(Action::Download(None));}
                ui.selectable_value(&mut self.git.errors,false,format!("Tümü  {}",list.projects.len()));
                ui.selectable_value(&mut self.git.errors,true,format!("Hatalı  {}",list.projects.iter().filter(|p|p.failed()).count()));
                ui.add(TextEdit::singleline(&mut self.git.filter).desired_width(190.).hint_text("Proje veya klasör ara"));
            });
            let term=self.git.filter.trim().to_lowercase();
            for (i,p) in list.projects.iter().enumerate(){
                if self.git.errors && !p.failed() || !matches(p,&term){continue;}
                ui.push_id(i,|ui|block(ui,|ui|{
                    ui.horizontal_wrapped(|ui|{
                        status(ui,p);
                        let name = ui.add(egui::Label::new(RichText::new(p.name()).strong()).sense(egui::Sense::click())).on_hover_text(&p.repo);
                        if crate::explorer_ui::rename_key(&name) { action=Some(Action::Rename(i)); }
                        menu::context_menu(&name,|ui|more(ui,i,p,&mut action));
                        if !p.group.is_empty(){ui.weak(&p.group);}
                        ui.colored_label(BLUE,format!("⎇  {}",p.branch));
                        if p.paused{ui.weak("Elle");}
                        if ui.button("↓ İndir").clicked(){action=Some(Action::Download(Some(i)));}
                        if ui.button("↑ Gönder").on_hover_text("Önce farkları göster").clicked(){action=Some(Action::Compare(i));}
                        if ui.button("Düzenle").clicked(){action=Some(Action::Edit(i));}
                        if ui.button("Çoğalt").on_hover_text("Ayarları yeni bir projeye kopyala").clicked(){action=Some(Action::Duplicate(i));}
                        let button=ui.button("•••");
                        menu::popup_menu(&button).show(|ui|more(ui,i,p,&mut action));
                    });
                    ui.horizontal_wrapped(|ui|{
                        if ui.link(&p.folder).clicked(){action=Some(Action::Folder(i));}
                        if let Some(l)=&p.last{ui.weak(&l.stamp);ui.colored_label(if l.success{BLUE}else{DANGER},&l.detail);}
                    });
                }));
            }
        });
        if let Some(a) = action {
            self.git_action(ui, a);
        }
        if let Some(r) = send {
            self.git.review = None;
            self.git_job(ui.ctx(), Some(r.index), Op::Send(r), now_local());
        }
    }
}
