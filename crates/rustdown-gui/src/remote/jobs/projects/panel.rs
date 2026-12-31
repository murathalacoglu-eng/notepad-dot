use super::super::ui::{block, pick_folder, save_button};
use super::Tasks;
use super::{
    Center, Collection, Form, Op, Project, ProjectFilter, ProjectSource, Result, now_local, parse,
    repository,
};
use crate::remote::{
    desktop::Kind as DropKind,
    drag,
    work::{directory, tree},
};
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
    Open(ProjectSource),
    Import,
    Schedule(usize),
    Rename(usize),
    Remove(usize),
    Download(Option<usize>),
    Compare(usize),
    Init(usize),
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
            ..Project::default()
        })
        .to_vec();
    let ctx = egui::Context::default();
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            center.new_project(ui);
            center.git_action(ui, Action::Rename(1));
            assert!(matches!(&center.git.form, Some(Form::Rename {index:1, name, focus:true}) if name=="two"));
            for i in [1, 0] {
                center.git_action(ui, Action::Open(ProjectSource::Saved(i)));
                assert!(matches!(center.git.form.as_ref(), Some(Form::Edit(ProjectSource::Saved(row), p))
                    if *row == i && p.same_fields(&center.plan.git.projects[i])));
            }
            // An untouched duplicate must never block editing a different project.
            center.git_action(ui, Action::Open(ProjectSource::CopyOf(0)));
            center.git_action(ui, Action::Open(ProjectSource::Saved(1)));
            assert!(center.git.pending.is_none());
            assert_eq!(center.git.selected, 1);
            assert!(matches!(&center.git.form, Some(Form::Edit(ProjectSource::Saved(1), p))
                if p.same_fields(&center.plan.git.projects[1])));
            center.git_action(ui, Action::Open(ProjectSource::CopyOf(0)));
            if let Some(Form::Edit(_, p)) = &mut center.git.form {
                p.branch = "work".into();
            }
            center.git.selected = 1;
            center.git_action(ui, Action::Open(ProjectSource::Saved(1)));
            assert_eq!(center.git.selected, 0);
            assert!(matches!(&center.git.form, Some(Form::Edit(ProjectSource::CopyOf(0), p)) if p.branch == "work"));
            assert!(matches!(center.git.pending, Some(Action::Open(ProjectSource::Saved(1)))));
            assert_eq!(center.plan.git.projects.len(), 2);
            center.git.form = None;
        });
    });
}
#[test]
fn duplicate_then_edit_shows_target_and_protects_actual_changes() -> Result<()> {
    use crate::test_harness::{Harness, SCREEN, find_text};
    use egui::{Event, Key, Modifiers};
    let h = Harness::new();
    let mut center = RustdownApp::default().jobs;
    center.plan.git.projects = ["alpha", "beta"]
        .map(|name| Project {
            repo: format!("account/{name}"),
            folder: format!(r"D:\work\{name}"),
            ..Project::blank()
        })
        .to_vec();
    let frame = |center: &mut Center, action: Option<Action>, events| {
        h.ctx.run(
            egui::RawInput {
                screen_rect: Some(SCREEN),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    if let Some(a) = action {
                        center.git_action(ui, a);
                    }
                    center.git_tasks(ui);
                });
            },
        )
    };
    let copy = Some(Action::Open(ProjectSource::CopyOf(0)));
    let edit = Some(Action::Open(ProjectSource::Saved(1)));
    let _ = frame(&mut center, copy, vec![]);
    let _ = frame(&mut center, edit, vec![]);
    let view = frame(&mut center, None, vec![]);
    for value in ["Projeyi düzenle · beta", "account/beta", r"D:\work\beta"] {
        assert!(find_text(&view, value).is_some(), "{value}");
    }
    assert!(find_text(&view, "account/alpha").is_none());
    let _ = frame(&mut center, copy, vec![]);
    if let Some(Form::Edit(_, p)) = &mut center.git.form {
        p.repo.clear();
    }
    let _ = frame(&mut center, edit, vec![]);
    let view = frame(&mut center, None, vec![]);
    assert!(find_text(&view, "Düzenle · beta").is_some());
    assert!(find_text(&view, "GitHub deposu").is_none());
    let _ = frame(
        &mut center,
        None,
        vec![Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }],
    );
    assert!(center.git.pending.is_none());
    assert!(
        matches!(&center.git.form, Some(Form::Edit(ProjectSource::CopyOf(0), p)) if p.repo.is_empty())
    );
    for button in ["Kaydet ve geç", "Kaydetmeden geç"] {
        let _ = frame(&mut center, edit, vec![]);
        let view = frame(&mut center, None, vec![]);
        let pos = find_text(&view, button)
            .ok_or_else(|| button.to_owned())?
            .center();
        for pressed in [true, false] {
            let _ = frame(
                &mut center,
                None,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
            );
        }
        if button == "Kaydet ve geç" {
            // Invalid drafts must stay open for correction without writing a plan.
            assert!(!center.message.is_empty());
            assert!(
                matches!(&center.git.form, Some(Form::Edit(ProjectSource::CopyOf(0), p)) if p.repo.is_empty())
            );
        }
    }
    assert!(
        matches!(&center.git.form, Some(Form::Edit(ProjectSource::Saved(1), p)) if p.repo == "account/beta")
    );
    assert_eq!(center.plan.git.projects.len(), 2);
    Ok(())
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
    if Symbol::Clock.row(ui, "Görev ayarları…") {
        *a = Some(Action::Schedule(i));
    }
    if Symbol::Rename.key(ui, "Adını değiştir", "F2", true) {
        *a = Some(Action::Rename(i));
    }
    if Symbol::Edit.row(ui, "Düzenle…") {
        *a = Some(Action::Open(ProjectSource::Saved(i)));
    }
    if Symbol::Duplicate.row(ui, "Çoğalt") {
        *a = Some(Action::Open(ProjectSource::CopyOf(i)));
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

#[derive(Clone, Copy)]
struct GitDrag(usize);
fn drop_group(ui: &Ui, row: &egui::Response, g: &str, dest: &mut Option<(usize, String)>) {
    if row.dnd_hover_payload::<GitDrag>().is_some() {
        drag::feedback(
            ui,
            row.rect,
            DropKind::Move,
            if g.is_empty() { "Ana liste" } else { g },
            1,
            Some("Git projesini taşı"),
        );
    }
    if let Some(drag) = row.dnd_release_payload::<GitDrag>() {
        *dest = Some((drag.0, g.to_string()));
    }
}

fn summary(list: &Collection, p: &Project) -> Vec<String> {
    if p.manual() {
        return vec!["Yalnızca elle".into()];
    }
    let t = list.timers(p);
    let mut labels = Vec::new();
    if t.download.enabled {
        labels.push(t.download.label("↓ İndir"));
    }
    if t.upload.enabled {
        labels.push(t.upload.label("↑ Gönder"));
    }
    if labels.is_empty() {
        labels.push("↓ İndir · Toplu".into());
    }
    labels
}
impl RustdownApp {
    pub(crate) fn git_sidebar(&mut self, ui: &mut Ui) {
        let shared = &self.remote.work.book.directory;
        let center = &mut self.jobs;
        if !center.primary || center.broken || center.pending {
            ui.label("Görevler için ana pencereyi kullanın ve varsa geri yüklemeyi tamamlayın.");
            return;
        }
        let state = &mut center.git;
        let list = &center.plan.git;
        let mut action = None;
        let mut dest = None;
        let ready = center.worker.is_none()
            && !center.dashboard.editing()
            && center.dashboard.delete.is_none()
            && center.manager.is_none()
            && center.editor.deleting.is_none();
        ui.add_enabled_ui(ready, |ui| {
            let dragging = egui::DragAndDrop::has_payload_of_type::<GitDrag>(ui.ctx());
            ui.horizontal(|ui| {
                let width = (ui.available_width() - 113.).max(48.);
                if let Some(target) = directory::git_root_target(ui, shared, dragging, width) {
                    drop_group(ui, &target, "", &mut dest);
                } else {
                    ui.add(
                        TextEdit::singleline(&mut state.search)
                            .hint_text("Proje ara")
                            .desired_width(width),
                    );
                }
                if ui.button("＋").on_hover_text("Git projesi ekle").clicked() {
                    action = Some(Action::Open(ProjectSource::New));
                }
                let folder = ui
                    .add_sized([26., 26.], egui::Button::new(""))
                    .on_hover_text("Yeni ortak klasör");
                Symbol::NewFolder.draw(
                    ui.painter(),
                    folder.rect.center(),
                    ui.visuals().text_color(),
                );
                if folder.clicked() {
                    directory::git_new(ui, "");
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
            }
            let search = state.search.trim().to_lowercase();
            let mut groups = std::collections::BTreeMap::<&str, Vec<_>>::new();
            if search.is_empty() {
                for path in state.folders.keys() {
                    groups.entry(path.as_str()).or_default();
                }
            }
            for (i, p) in list
                .projects
                .iter()
                .enumerate()
                .filter(|(_, p)| matches(p, &search))
            {
                groups.entry(p.group.as_str()).or_default().push((i, p));
                let mut g = p.group.as_str();
                while let Some((parent, _)) = g.rsplit_once('/') {
                    groups.entry(parent).or_default();
                    g = parent;
                }
            }
            let h = (ui.available_height() - 176.).max(60.);
            ScrollArea::vertical()
                .id_salt("git_tree")
                .max_height(h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let font = crate::explorer_ui::tree_font(ui);
                    let height = crate::explorer_ui::row_height(&font);
                    ui.spacing_mut().interact_size.y = height;
                    ui.spacing_mut().item_spacing.y = 0.;
                    directory::scroll_drag(ui);
                    if dragging {
                        drag::scroll_list(ui);
                    }
                    let mut paths: Vec<_> = groups.keys().map(ToString::to_string).collect();
                    directory::sort_groups(shared, &mut paths);
                    for path in paths {
                        let group = path.as_str();
                        let items = groups.remove(group).unwrap_or_default();
                        let depth = if group.is_empty() {
                            0
                        } else {
                            if search.is_empty()
                                && state.collapsed.iter().any(|path| {
                                    group
                                        .strip_prefix(path.as_str())
                                        .is_some_and(|tail| tail.starts_with('/'))
                                })
                            {
                                continue;
                            }
                            let closed = state.collapsed.contains(group) && search.is_empty();
                            let r = ui
                                .push_id(("git_group", group), |ui| {
                                    directory::git_folder(
                                        ui,
                                        shared,
                                        group,
                                        closed,
                                        state.group == group,
                                        items.len(),
                                    )
                                })
                                .inner;
                            if closed && dragging && drag::dwell_list(ui, r.rect, group) {
                                state.collapsed.remove(group);
                            }
                            if r.clicked() || r.secondary_clicked() {
                                group.clone_into(&mut state.group);
                                r.request_focus();
                            }
                            if r.clicked() && !state.collapsed.remove(group) {
                                state.collapsed.insert(group.into());
                            }
                            drop_group(ui, &r, group, &mut dest);
                            if directory::git_commands(ui, shared, group, &r) {
                                group.clone_into(&mut state.group);
                                action = Some(Action::Open(ProjectSource::New));
                            }
                            if closed {
                                continue;
                            }
                            group.matches('/').count() + 1
                        };
                        for (i, p) in items {
                            ui.push_id(i, |ui| {
                                ui.horizontal(|ui| {
                                    if depth > 0 {
                                        ui.add_space(14. * depth as f32);
                                    }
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
                                            .sense(egui::Sense::click_and_drag())
                                            .truncate()
                                            .min_size(vec2(ui.available_width(), height)),
                                        )
                                        .on_hover_text(
                                            format!("{} · {}\n{}", p.repo, p.branch, p.folder),
                                        );
                                    if row.drag_started() {
                                        row.dnd_set_drag_payload(GitDrag(i));
                                    }
                                    if row.clicked() || row.secondary_clicked() {
                                        p.group.clone_into(&mut state.group);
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
                ui.add(egui::Label::new(format!("⎇  {}  ·  GitHub", p.branch)).truncate());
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
                for label in summary(list, p) {
                    if ui
                        .link(label)
                        .on_hover_text("Projenin Git görevlerini düzenle")
                        .clicked()
                    {
                        action = Some(Action::Schedule(state.selected));
                    }
                }
            }
        });
        if let Some((index, g)) = dest
            && !center.git.editing()
            && index < list.projects.len()
        {
            let mut plan = center.plan.clone();
            let p = &mut plan.git.projects[index];
            p.group.clone_from(&g);
            center.git.bind(p);
            if center.store(plan) {
                center.git.selected = index;
                center.git.collapsed.remove(&g);
                center.git.group = g;
            }
        }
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
                && !matches!(a, Action::Open(_) | Action::Rename(_) | Action::Schedule(_))
            {
                center.git.shown = true;
                center.dashboard.console = false;
                self.open_jobs();
                return;
            }
            if !matches!(
                a,
                Action::Download(_) | Action::Open(_) | Action::Schedule(_)
            ) {
                self.open_jobs();
            }
            self.jobs.git_action(ui, a);
        }
    }
}
fn review_lines(ui: &mut Ui, index: usize, summary: &str) {
    let lines: Vec<_> = summary.lines().collect();
    let height = ui.text_style_height(&egui::TextStyle::Monospace);
    ScrollArea::both()
        .id_salt(("git_diff", index))
        .max_height(300.)
        .auto_shrink([false, true])
        .show_rows(ui, height, lines.len(), |ui, range| {
            for line in &lines[range] {
                ui.add(egui::Label::new(RichText::new(*line).monospace()).extend());
            }
        });
}

fn setup_controls(
    ui: &mut Ui,
    step: super::Setup,
    project: &Project,
    index: usize,
    action: &mut Option<Action>,
) {
    use super::Setup;
    match step {
        Setup::InstallGit => {
            ui.strong("Git for Windows bulunamadı");
            ui.label("Git’i kurduktan sonra tekrar kontrol edin.");
            ui.hyperlink_to(
                "Git kurulum sayfasını aç ↗",
                "https://git-scm.com/install/windows",
            );
        }
        Setup::Init => {
            ui.strong("Bu klasörde henüz Git deposu yok");
            ui.label(format!("Yerel depo ve {} dalı hazırlanacak. GitHub adresi origin olarak eklenecek. Dosyalarınızı göndermeden önce inceleyebilirsiniz.", project.branch));
        }
        Setup::Remote => {
            ui.strong("GitHub deposuna erişilemedi");
            ui.label("Bağlantıyı, depo adını ve GitHub hesabınızın erişimini kontrol edin. Depo yoksa GitHub’da README, lisans ve .gitignore eklemeden boş bir depo oluşturun.");
            if let Some((owner, name)) = project.repo.split_once('/') {
                ui.horizontal_wrapped(|ui| {
                    ui.hyperlink_to(
                        "GitHub’da depo oluştur ↗",
                        format!("https://github.com/new?owner={owner}&name={name}"),
                    );
                    ui.hyperlink_to(
                        "Depoyu kontrol et ↗",
                        format!("https://github.com/{}", project.repo),
                    );
                });
            }
        }
    }
    ui.horizontal_wrapped(|ui| {
        if ui.button("Geri").clicked() {
            *action = Some(Action::Show);
        }
        if ui.button("Projeyi düzenle").clicked() {
            *action = Some(Action::Open(ProjectSource::Saved(index)));
        }
        if step == Setup::Init {
            if primary(ui, "Yerel depoyu oluştur", true, false) {
                *action = Some(Action::Init(index));
            }
        } else if primary(ui, "Tekrar kontrol et", true, false) {
            *action = Some(Action::Compare(index));
        }
    });
}

fn field(ui: &mut Ui, label: &str, value: &mut String, hint: &str) {
    ui.label(label);
    ui.add(
        TextEdit::singleline(value)
            .desired_width(f32::INFINITY)
            .hint_text(hint),
    );
}
fn timers_ui(ui: &mut Ui, t: &mut Tasks, allow_off: bool) {
    ui.horizontal_wrapped(|ui| {
        ui.label("İşlem");
        let mut selection = (t.download.enabled, t.upload.enabled);
        ui.selectable_value(&mut selection, (true, false), "↓ İndir")
            .on_hover_text("GitHub’dan bu bilgisayara");
        ui.selectable_value(&mut selection, (false, true), "↑ Gönder")
            .on_hover_text("Bu bilgisayardan GitHub’a");
        ui.selectable_value(&mut selection, (true, true), "İkisi")
            .on_hover_text("İndirme ve gönderme için ayrı saatler");
        if allow_off {
            ui.selectable_value(&mut selection, (false, false), "Yalnızca elle");
        }
        (t.download.enabled, t.upload.enabled) = selection;
    });
    for (label, clock) in [("↓ İndir", &mut t.download), ("↑ Gönder", &mut t.upload)] {
        if !clock.enabled {
            continue;
        }
        ui.push_id(label, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.strong(label);
                clock
                    .repeat
                    .controls(ui, &mut clock.enabled, &mut clock.hour, &mut clock.minute);
            });
        });
    }
    if t.upload.enabled {
        ui.colored_label(ui.visuals().warn_fg_color,"Gönder, yerel değişiklikleri ve silmeleri otomatik commit edip GitHub’a gönderir. İlk gönderim elle yapılır.");
    }
}
fn edit(ui: &mut Ui, p: &mut Project, list: &Collection, state: &super::State) {
    field(
        ui,
        "GitHub deposu",
        &mut p.repo,
        "hesap/depo veya GitHub bağlantısı",
    );
    ui.horizontal(|ui| {
        ui.label("Dal");
        ui.add(TextEdit::singleline(&mut p.branch).desired_width(120.));
        ui.label("Klasör");
        crate::ui_style::controls::Choice::from_id_salt("git-folder")
            .width(220.)
            .selected_text(if p.group.is_empty() {
                "Klasör yok"
            } else {
                &p.group
            })
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut p.group, String::new(), "Klasör yok");
                for g in state.folders.keys() {
                    ui.selectable_value(&mut p.group, g.clone(), g.as_str());
                }
            });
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
    ui.separator();
    let mut t = list.timers(p);
    let original = t.clone();
    let mut enabled = t.enabled();
    if ui.check(&mut enabled, "Görevlere ekle").changed() {
        t.download.enabled = enabled;
        t.upload.enabled = false;
    }
    if enabled {
        timers_ui(ui, &mut t, false);
    } else if p.manual() {
        ui.weak("Yalnızca elle · Toplu ve zamanlanmış işlemlerin dışında.");
    } else if ui.link("Toplu indirmeden de çıkar").clicked() {
        p.set_tasks(t.clone());
    }
    if original != t {
        p.set_tasks(t);
    }
}
impl Form {
    const fn project_index(&self) -> Option<usize> {
        match self {
            Self::Edit(ProjectSource::Saved(i) | ProjectSource::CopyOf(i), _)
            | Self::Rename { index: i, .. }
            | Self::Remove(i) => Some(*i),
            _ => None,
        }
    }

    fn changed(&self, list: &Collection) -> bool {
        match self {
            Self::Rename { index, name, .. } => name != list.projects[*index].name(),
            Self::Edit(ProjectSource::Saved(i), p) => !p.same_fields(&list.projects[*i]),
            // A duplicate is prefilled, but is still a new record when saved.
            Self::Edit(source, p) => !p.same_fields(&source.initial(list)),
            Self::Schedule(i, t) => list.timers(&list.projects[*i]) != *t,
            Self::Import { owner, group, text } => {
                !text.is_empty() || !group.is_empty() || owner != import_owner(list)
            }
            Self::Remove(_) => false,
        }
    }
}

fn import_owner(list: &Collection) -> &str {
    list.projects
        .first()
        .and_then(|p| p.repo.split_once('/'))
        .map_or("", |(o, _)| o)
}

impl Center {
    pub(in crate::remote::jobs) fn new_project(&mut self, ui: &Ui) {
        self.git_action(ui, Action::Open(ProjectSource::New));
    }

    pub(in crate::remote::jobs) fn new_git_task(&mut self, ui: &Ui) {
        if self.plan.git.projects.is_empty() {
            self.new_project(ui);
            return;
        }
        self.git_action(
            ui,
            Action::Schedule(self.git.selected.min(self.plan.git.projects.len() - 1)),
        );
    }
    fn switch_project(&mut self, a: Action) -> bool {
        if let Some(form) = &self.git.form {
            let same = match (form, a) {
                (Form::Edit(source, _), Action::Open(target)) => *source == target,
                (Form::Rename { index: i, .. }, Action::Rename(j)) => *i == j,
                _ => false,
            };
            if same || form.changed(&self.plan.git) {
                if let Some(i) = form.project_index() {
                    self.git.selected = i;
                }
                self.git.pending = (!same).then_some(a);
                return false;
            }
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
            Action::Open(source) => {
                let mut p = source.initial(list);
                if source == ProjectSource::New {
                    p.group.clone_from(&self.git.group);
                }
                let form = Form::Edit(source, p);
                if let Some(i) = form.project_index() {
                    self.git.selected = i;
                }
                self.git.form = Some(form);
            }
            Action::Import => {
                self.git.form = Some(Form::Import {
                    owner: import_owner(list).to_owned(),
                    group: String::new(),
                    text: String::new(),
                });
            }
            Action::Schedule(i) => {
                if let Some(p) = list.projects.get(i) {
                    let mut t = list.timers(p);
                    if !t.enabled() {
                        t.download.enabled = true;
                    }
                    self.git.selected = i;
                    self.git.form = Some(Form::Schedule(i, t));
                }
            }
            Action::Rename(i) => {
                self.git.selected = i;
                self.git.form = Some(Form::Rename {
                    index: i,
                    name: list.projects[i].name().to_owned(),
                    focus: true,
                });
            }
            Action::Remove(i) => self.git.form = Some(Form::Remove(i)),
            Action::Download(only) => self.download_git(ui.ctx(), only, now_local()),
            Action::Compare(i) | Action::Init(i) => {
                self.git.selected = i;
                let op = if matches!(a, Action::Init(_)) {
                    Op::Init
                } else {
                    Op::Inspect
                };
                self.git_job(ui.ctx(), Some(i), op, now_local());
            }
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
            Form::Edit(source, p) => {
                let mut p = Project {
                    repo: repository(&p.repo, ""),
                    branch: p.branch.trim().to_owned(),
                    folder: p.folder.trim().to_owned(),
                    group: p.group.trim().to_owned(),
                    label: p.label.trim().to_owned(),
                    ..p.clone()
                };
                self.git.bind(&mut p);
                if let ProjectSource::Saved(i) = source {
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
            Form::Schedule(i, t) => {
                t.validate()?;
                list.projects[*i].set_tasks(t.clone());
                selected = *i;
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
            self.git.revision = None;
            self.git.scope = ProjectFilter::Batch;
            if matches!(form, Form::Edit(..) | Form::Schedule(..))
                && self.plan.git.projects[selected].manual()
            {
                self.message = format!(
                    "{} · Yalnızca elle.",
                    self.plan.git.projects[selected].name()
                );
            }
            if let Some(p) = self.plan.git.projects.get(selected) {
                self.git.group.clone_from(&p.group);
                self.git.collapsed.retain(|g| {
                    !(p.group == *g
                        || p.group
                            .strip_prefix(g.as_str())
                            .is_some_and(|s| s.starts_with('/')))
                });
            }
            self.git.search.clear();
            Ok(())
        } else {
            Err(self.message.clone())
        }
    }

    fn git_form(&mut self, ui: &mut Ui, mut form: Form) {
        let mut cancel = ui.input(|i| i.key_pressed(egui::Key::Escape));
        let mut save = false;
        if let Some(next) = self.git.pending {
            let list = &self.plan.git;
            let current = match &form {
                Form::Edit(ProjectSource::Saved(i), _) | Form::Rename { index: i, .. } => {
                    list.projects[*i].name()
                }
                Form::Edit(_, p) if !p.name().is_empty() => p.name(),
                Form::Edit(..) => "Yeni Git projesi",
                Form::Import { .. } => "İçeri aktar",
                Form::Schedule(..) => "Git görevi",
                Form::Remove(_) => "Listeden kaldır",
            };
            let target = match next {
                Action::Open(ProjectSource::Saved(i)) => {
                    format!("Düzenle · {}", list.projects[i].name())
                }
                Action::Open(ProjectSource::CopyOf(i)) => {
                    format!("Çoğalt · {}", list.projects[i].name())
                }
                Action::Rename(i) => format!("Adını değiştir · {}", list.projects[i].name()),
                Action::Open(ProjectSource::New) => "Yeni Git projesi".into(),
                _ => "Git projeleri".into(),
            };
            let mut discard = false;
            block(ui, |ui| {
                ui.heading(target);
                ui.label(format!("“{current}” için kaydedilmemiş değişiklikler var."));
                ui.horizontal_wrapped(|ui| {
                    save = primary(ui, "Kaydet ve geç", true, false)
                        || ui.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::S));
                    discard = ui.button("Kaydetmeden geç").clicked();
                    cancel |= ui.button("Burada kal").clicked();
                });
            });
            if cancel {
                self.git.pending = None;
            } else if discard || save {
                self.git.pending = None;
                if save && let Err(e) = self.save_git_form(&form) {
                    self.message = e;
                } else {
                    self.git_action(ui, next);
                    return;
                }
            }
            self.git.form = Some(form);
            return;
        }
        let popup = matches!(form, Form::Edit(..) | Form::Schedule(..));
        let render = |ui: &mut Ui| {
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
                Form::Edit(source, p) => {
                    let heading = ui.heading(match *source {
                        ProjectSource::Saved(i) => {
                            format!("Projeyi düzenle · {}", self.plan.git.projects[i].name())
                        }
                        ProjectSource::CopyOf(i) => {
                            format!("Projeyi çoğalt · {}", self.plan.git.projects[i].name())
                        }
                        ProjectSource::New => "Yeni Git projesi".into(),
                    });
                    crate::dialog::drag_title(ui, heading.rect);
                    ui.separator();
                    ui.push_id(("git_fields", *source), |ui| {
                        edit(ui, p, &self.plan.git, &self.git);
                    });
                    if let Some(t) = &p.tasks
                        && let Err(e) = t.validate()
                    {
                        ui.colored_label(DANGER, e);
                        valid = false;
                    }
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
                Form::Schedule(index, t) => {
                    let heading = ui.heading("Git görevi");
                    crate::dialog::drag_title(ui, heading.rect);
                    ui.separator();
                    let list = &self.plan.git;
                    let before = *index;
                    ui.label("Proje");
                    crate::ui_style::controls::Choice::from_id_salt("git_task_project")
                        .width(ui.available_width().min(480.))
                        .selected_text(list.projects[*index].name())
                        .show_ui(ui, |ui| {
                            for (i, p) in list.projects.iter().enumerate() {
                                ui.selectable_value(
                                    index,
                                    i,
                                    format!("{}  ·  {}", p.name(), p.branch),
                                )
                                .on_hover_text(&p.folder);
                            }
                        });
                    if *index != before {
                        *t = list.timers(&list.projects[*index]);
                        if !t.enabled() {
                            t.download.enabled = true;
                        }
                    }
                    ui.weak(&list.projects[*index].folder);
                    ui.separator();
                    timers_ui(ui, t, true);
                    if !t.enabled() {
                        ui.weak("Yalnızca elle · Tüm otomatik işlemler kapalı.");
                    }
                    if let Err(e) = t.validate() {
                        ui.colored_label(DANGER, e);
                        valid = false;
                    }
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
        };
        if popup {
            ui.scope(render);
        } else {
            block(ui, render);
        }
        if cancel {
            self.message.clear();
        } else {
            if save {
                match self.save_git_form(&form) {
                    Ok(()) => return,
                    Err(e) => self.message = e,
                }
            }
            self.git.form = Some(form);
        }
    }

    pub(crate) const fn git_modal(&self) -> bool {
        matches!(self.git.form, Some(Form::Edit(..) | Form::Schedule(..)))
    }
    pub(in crate::remote::jobs) fn git_popup(&mut self, ctx: &egui::Context) {
        if self.worker.is_some() || !self.git_modal() {
            return;
        }
        if let Some(form) = self.git.form.take() {
            crate::dialog::movable(ctx, egui::Id::new("git_project_popup")).show(ctx, |ui| {
                ui.set_width((ctx.content_rect().width() - 80.).clamp(280., 550.));
                ScrollArea::vertical()
                    .max_height((ctx.content_rect().height() - 95.).max(180.))
                    .show(ui, |ui| self.git_form(ui, form));
            });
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
        if self.git_modal() {
            self.git_popup(ui.ctx());
            ui.disable();
        }
        let form_id = self.git.form.as_ref().map(|form| {
            (
                std::mem::discriminant(form),
                form.project_index(),
                self.git.pending.is_some(),
            )
        });
        ScrollArea::vertical().id_salt(("git_center",form_id,self.git.scope)).show(ui,|ui|{
            if !self.git_modal() && let Some(form)=self.git.form.take(){
                self.git_form(ui,form);
                return;
            }
            let list=&self.plan.git;
            if let Some(r)=&mut self.git.review{
                let p=&list.projects[r.index];
                block(ui, |ui| {
                    ui.heading(format!("{}  ·  {}",p.repo,p.branch));
                    ui.weak(&p.folder);
                    if let Some(step) = r.setup {
                        setup_controls(ui, step, p, r.index, &mut action);
                        return;
                    }
                    if r.remote.is_none() {
                        ui.strong(if r.head.is_none() { "İlk gönderim · GitHub deposu boş" } else { "İlk gönderim · Yerel geçmiş dahil" });
                    }
                    if !r.summary.is_empty() {
                        review_lines(ui, r.index, &r.summary);
                    }
                    if let Some(reason)=&r.blocked {
                        ui.colored_label(DANGER,reason);
                    } else {
                        if r.staged.is_some() {
                            ui.label("Bazı dosyalar hazırlandıktan sonra değişmiş veya silinmiş. Önceki hazırlık yerelde yedeklenecek.");
                            ui.check(&mut r.use_disk, "Diskteki son hâli gönder, silinen dosyaları hariç tut");
                        }
                        if !r.status.is_empty() {field(ui,"Commit açıklaması",&mut r.message,"guncelle");}
                    }
                    ui.horizontal_wrapped(|ui|{
                        if ui.button("Geri").clicked(){action=Some(Action::Show);}
                        if ui.button("Yenile").clicked(){action=Some(Action::Compare(r.index));}
                        let ready = !r.message.trim().is_empty() && (r.staged.is_none() || r.use_disk);
                        let label = if r.head.is_none() { "İlk commit’i oluştur ve gönder" } else { "↑  GitHub’a gönder" };
                        if r.blocked.is_none() && primary(ui,label,ready,false){send=Some(r.clone());}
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
            let batch = list.projects.iter().filter(|p| p.in_batch()).count();
            ui.horizontal_wrapped(|ui|{
                ui.heading("Git projeleri");
                if primary(ui,"＋ Proje",true,false){action=Some(Action::Open(ProjectSource::New));}
                if ui.button("İçeri aktar").clicked(){action=Some(Action::Import);}
                if !list.projects.is_empty() && ui.button("＋ Görev ekle").clicked(){action=Some(Action::Schedule(self.git.selected.min(list.projects.len()-1)));}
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
                for (scope, label, count) in [
                    (ProjectFilter::Batch, "Görevler", list.projects.iter().filter(|p|!p.manual()).count()),
                    (ProjectFilter::Manual, "Yalnızca elle", list.projects.iter().filter(|p|p.manual()).count()),
                    (ProjectFilter::All, "Tümü", list.projects.len()),
                    (ProjectFilter::Failed, "Hatalı", list.projects.iter().filter(|p|p.failed()).count()),
                ] {
                    ui.selectable_value(&mut self.git.scope,scope,format!("{label}  {count}"));
                }
                ui.add(TextEdit::singleline(&mut self.git.filter).desired_width(190.).hint_text("Proje veya klasör ara"));
                if self.git.scope == ProjectFilter::Batch && primary(ui,&format!("↓  Toplu indir ({batch})"),batch>0,false){action=Some(Action::Download(None));}
            });
            if list.projects.iter().all(Project::manual) && self.git.scope == ProjectFilter::Batch {
                ui.weak("Toplu indirmeye dahil proje yok. Projelerinize “Yalnızca elle” bölümünden ulaşabilirsiniz.");
            }
            let term=self.git.filter.trim().to_lowercase();
            let mut grouped=std::collections::BTreeMap::new();
            for (i,p) in list.projects.iter().enumerate(){
                if self.git.scope.includes(p) && matches(p,&term) {
                    grouped.entry(p.group.as_str()).or_insert_with(Vec::new).push((i,p));
                }
            }
            for (g,items) in grouped {
                if !g.is_empty() {
                    let title=g.replace('/',"  ›  ");
                    let closed=term.is_empty() && self.git.task_closed.contains(g);
                    let row=ui.push_id(("task_folder",g),|ui|tree::row_detail(ui,tree::Node::Folder(closed),0,&title,false,Some(&items.len().to_string()))).inner;
                    if row.clicked() && term.is_empty() && !self.git.task_closed.remove(g) {self.git.task_closed.insert(g.into());}
                    if closed {continue;}
                }
                for (i,p) in items {
                ui.push_id(i,|ui|block(ui,|ui|{
                    ui.horizontal_wrapped(|ui|{
                        status(ui,p);
                        let name = ui.add(egui::Label::new(RichText::new(p.name()).strong()).sense(egui::Sense::click())).on_hover_text(&p.repo);
                        if crate::explorer_ui::rename_key(&name) { action=Some(Action::Rename(i)); }
                        menu::context_menu(&name,|ui|more(ui,i,p,&mut action));
                        ui.colored_label(BLUE,format!("⎇  {}",p.branch));
                        for line in summary(list,p) {
                            if ui.link(line).on_hover_text("Görevi düzenle").clicked(){action=Some(Action::Schedule(i));}
                        }
                        if ui.button("↓ İndir").clicked(){action=Some(Action::Download(Some(i)));}
                        if ui.button("↑ Gönder").on_hover_text("Önce farkları göster").clicked(){action=Some(Action::Compare(i));}
                        if ui.button("Düzenle").clicked(){action=Some(Action::Open(ProjectSource::Saved(i)));}
                        if ui.button("Çoğalt").on_hover_text("Ayarları yeni bir projeye kopyala").clicked(){action=Some(Action::Open(ProjectSource::CopyOf(i)));}
                        let button=ui.button("•••");
                        menu::popup_menu(&button).show(|ui|more(ui,i,p,&mut action));
                    });
                    ui.horizontal_wrapped(|ui|{
                        if ui.link(&p.folder).clicked(){action=Some(Action::Folder(i));}
                        if let Some(l)=&p.last{ui.weak(&l.stamp);ui.colored_label(if l.success{BLUE}else{DANGER},&l.detail);}
                    });
                }));
                }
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
