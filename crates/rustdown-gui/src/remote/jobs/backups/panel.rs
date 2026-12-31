mod form;

use super::{Batch, Book, Center, Database, now_local};
use crate::{
    remote::jobs::ui::{block, save_button},
    ui_style::fluent::{BLUE, DANGER, INK, MUTED, primary},
};
use egui::{Color32, RichText, ScrollArea, Ui, vec2};
use form::Form;

const GREEN: Color32 = Color32::from_rgb(16, 124, 70);

#[derive(Default)]
pub(in crate::remote::jobs) struct Dashboard {
    pub(in crate::remote::jobs) console: bool,
    failed: bool,
    filter: String,
    form: Option<Form>,
    pub(in crate::remote::jobs) delete: Option<usize>,
}
impl Dashboard {
    pub(in crate::remote::jobs) const fn editing(&self) -> bool {
        self.form.is_some()
    }
}
#[derive(Clone, Copy)]
enum Action {
    New,
    Cmd,
    Tab,
    Git,
    GitTask,
    Edit(usize),
    Delete(usize),
    Run(usize, Option<usize>),
}

impl Center {
    fn task_header(&mut self, ui: &mut Ui) -> Option<Action> {
        let mut action = None;
        ui.horizontal_wrapped(|ui| {
            if ui
                .selectable_label(!self.dashboard.console && !self.git.shown, "Yedekler")
                .clicked()
            {
                self.git.shown = false;
                self.dashboard.console = false;
            }
            if ui.selectable_label(self.git.shown, "Git").clicked() {
                self.git.shown = true;
                self.dashboard.console = false;
            }
            let cmd = ui.selectable_label(self.dashboard.console, "CMD");
            if cmd.clicked() {
                action = Some(Action::Tab);
            }
            if self.dashboard.console && self.editor.files[self.editor.active].cmd {
                let old = self.editor.active;
                self.editor.console_header(ui, &cmd);
                if old != self.editor.active {
                    self.output.clear();
                    self.message.clear();
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.menu_button(RichText::new("＋").size(18.).color(BLUE), |ui| {
                    if ui.button("Veritabanı yedeği").clicked() {
                        action = Some(Action::New);
                        ui.close();
                    }
                    if !self.plan.git.projects.is_empty() && ui.button("Git görevi").clicked() {
                        action = Some(Action::GitTask);
                        ui.close();
                    }
                    if ui.button("Git projesi").clicked() {
                        action = Some(Action::Git);
                        ui.close();
                    }
                    if ui
                        .add_enabled(self.editor.files.len() < 100, egui::Button::new("Yeni CMD"))
                        .clicked()
                    {
                        action = Some(Action::Cmd);
                        ui.close();
                    }
                })
                .response
                .on_hover_text("Yeni görev");
            });
        });
        action
    }
    fn task_action(&mut self, a: Action, ui: &Ui) {
        self.git.shown = false;
        match a {
            Action::GitTask => self.new_git_task(ui),
            Action::Git => {
                self.dashboard.console = false;
                self.new_project(ui);
            }
            Action::New | Action::Edit(_) => {
                let index = if let Action::Edit(i) = a {
                    Some(i)
                } else {
                    None
                };
                let batch = index
                    .and_then(|i| self.plan.batches.get(i))
                    .cloned()
                    .unwrap_or_default();
                self.dashboard.form = Some(Form::open(index, batch));
                self.dashboard.console = false;
                self.message.clear();
            }
            Action::Cmd => {
                self.editor.add_console();
                self.dashboard.console = true;
                self.output.clear();
            }
            Action::Tab => {
                if !self.editor.files[self.editor.active].cmd {
                    if let Some(i) = self.editor.files.iter().position(|s| s.cmd) {
                        self.editor.focus_row(i, 0);
                    } else if self.editor.files.len() < 100 {
                        self.editor.add_console();
                    } else {
                        self.message = "En fazla 100 sekme açabilirsiniz.".into();
                        return;
                    }
                    self.output.clear();
                }
                self.dashboard.console = true;
            }
            Action::Delete(i) => self.dashboard.delete = Some(i),
            Action::Run(i, only) => self.run_batch(ui.ctx(), i, only, now_local()),
        }
    }
    pub(in crate::remote::jobs) fn tasks(&mut self, ui: &mut Ui, book: &Book) {
        if self.editor.files.is_empty() {
            self.plan.prepare(book);
            self.editor.load(&self.plan);
        }
        ui.spacing_mut().interact_size.y = 30.;
        ui.spacing_mut().button_padding = vec2(10., 5.);
        ui.spacing_mut().item_spacing = vec2(8., 7.);
        let ready = self.worker.is_none();
        if self.dashboard.editing() {
            self.backup_form(ui, book);
            return;
        }
        if self.manager.is_some() || self.editor.deleting.is_some() {
            self.overview(ui, book);
            return;
        }
        if let Some(i) = self.dashboard.delete {
            block(ui, |ui| {
                ui.strong(format!(
                    "“{}” yedekleme görevi silinsin mi?",
                    self.plan.batches[i].name
                ));
                ui.label("Yedek dosyaları ve sunucudaki kopyalar korunur.");
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Vazgeç").clicked()
                        || crate::dialog::take_key(ui.ctx(), eframe::egui::Key::Escape)
                    {
                        self.dashboard.delete = None;
                    } else if crate::ui_style::fluent::inline_remove(ui, "Görevi sil", ready) {
                        let mut p = self.plan.clone();
                        p.batches.remove(i);
                        if self.store(p) {
                            self.dashboard.delete = None;
                        }
                    }
                });
                ui.label(&self.message);
            });
            return;
        }
        if let Some(a) = ui.add_enabled_ui(ready, |ui| self.task_header(ui)).inner {
            self.task_action(a, ui);
        }
        if self.dashboard.editing() {
            ui.ctx().request_repaint();
            return;
        }
        if self.git.shown {
            self.git_tasks(ui);
            return;
        }
        if self.dashboard.console {
            self.overview(ui, book);
            return;
        }
        if !self.message.is_empty() || !ready {
            ui.horizontal_wrapped(|ui| {
                if let Some(worker) = &self.worker {
                    ui.spinner();
                    if ui.button("Durdur").clicked() {
                        worker
                            .stop
                            .store(true, std::sync::atomic::Ordering::Release);
                    }
                }
                ui.label(&self.message);
            });
        }
        let mut action = None;
        let total = self.plan.batches.iter().map(Batch::count).sum::<usize>();
        let errors = self
            .plan
            .batches
            .iter()
            .flat_map(|b| &b.databases)
            .filter(|d| d.failed())
            .count();
        ui.horizontal_wrapped(|ui| {
            ui.heading("Veritabanı yedekleri");
            if total > 0 {
                ui.selectable_value(&mut self.dashboard.failed, false, format!("Tümü  {total}"));
                let label = if errors > 0 {
                    RichText::new(format!("Hatalı  {errors}")).color(DANGER)
                } else {
                    RichText::new("Hatalı  0")
                };
                ui.selectable_value(&mut self.dashboard.failed, true, label);
                ui.add(
                    egui::TextEdit::singleline(&mut self.dashboard.filter)
                        .desired_width(168.)
                        .hint_text("Veritabanı ara"),
                );
            }
        });
        let sources = book.backup_servers(None);
        let filter = self.dashboard.filter.trim().to_lowercase();
        ScrollArea::vertical().id_salt("db_backups").show(ui,|ui|{
            if total==0{
                block(ui,|ui|{
                    ui.strong("İlk yedeğinizi oluşturun");
                    ui.label("Sunucuyu ve veritabanlarını seçin. Her veritabanı kendi klasörüne kaydedilir.");
                    if primary(ui,"＋  Veritabanı yedeği",ready,false){action=Some(Action::New);}
                });
            }else if self.dashboard.failed && errors==0{ui.colored_label(GREEN,"Hatalı yedek yok.");}
            let mut found=false;
            for (i,b) in self.plan.batches.iter().enumerate(){
                let matches=|db:&Database|(!self.dashboard.failed||db.failed()) && (filter.is_empty()||db.name.to_lowercase().contains(&filter)||b.name.to_lowercase().contains(&filter));
                if !b.databases.iter().any(matches){continue}
                found=true;
                let source=sources.iter().find(|(id,_)|id==&b.source);
                ui.push_id(i,|ui|block(ui,|ui|{
                    let compact=ui.available_width()<625.;
                    let heading=|ui:&mut Ui|{
                        ui.label(RichText::new(&b.name).strong().size(16.).color(INK));
                        ui.colored_label(BLUE,b.repeat.summary(b.enabled,b.hour,b.minute));
                    };
                    if compact{ui.horizontal_wrapped(heading);}
                    ui.horizontal_wrapped(|ui|{
                        if !compact{heading(ui);}
                        ui.horizontal(|ui|{
                            if primary(ui,"▶  Şimdi çalıştır",ready,false){action=Some(Action::Run(i,None));}
                            if ui.add_enabled(ready,egui::Button::new("Düzenle")).clicked(){action=Some(Action::Edit(i));}
                            ui.add_enabled_ui(ready,|ui|ui.menu_button("•••",|ui|{
                                if ui.button("Görevi sil").clicked(){action=Some(Action::Delete(i));ui.close();}
                            }));
                        });
                    });
                    ui.horizontal_wrapped(|ui|{
                        if let Some((_,s))=source{ui.weak(s);}else{ui.colored_label(DANGER,"Kaynak bağlantısı bulunamadı");}
                        ui.weak(format!("{}  ·  Son {} dosya",if b.zip{"ZIP"}else{"SQL"},b.keep));
                        if !b.target.is_empty(){
                            if let Some((_,s))=sources.iter().find(|(id,_)|id==&b.target){ui.weak(format!("Kopya → {s}"));}
                            else{ui.colored_label(DANGER,"Hedef bulunamadı");}
                        }
                        if ui.link(&b.folder).on_hover_text("Klasörü aç").clicked(){
                            let folder=std::path::Path::new(&b.folder);
                            if crate::remote::jobs::runner::safe_dir(folder).is_ok() && folder.is_dir(){
                                if let Err(e)=crate::win_ffi::shell_open(&b.folder){self.message=e.to_string();}
                            }else{self.message="Klasör bulunamadı. İlk yedeklemede oluşturulur.".into();}
                        }
                    });
                    ui.separator();
                    for (n,db) in b.databases.iter().enumerate().filter(|(_,db)|matches(db)){
                        let running=self.backing==Some((i,n));
                        let (state,color)=if running{("Çalışıyor",BLUE)}else if db.failed(){("Hata",DANGER)}else if db.saved.is_empty(){("Bekliyor",MUTED)}else{("Başarılı",GREEN)};
                        let when=if db.saved.is_empty(){"Henüz yok"}else{&db.saved};
                        let width=ui.available_width();
                        ui.horizontal(|ui|{
                            ui.allocate_ui_with_layout(vec2(88.,30.),egui::Layout::left_to_right(egui::Align::Center),|ui|{
                                ui.set_min_width(88.);
                                ui.label(RichText::new(format!("●  {state}")).color(color).strong());
                            });
                            let w=if compact{width-252.}else{width-482.};
                            ui.allocate_ui_with_layout(vec2(w.max(54.),30.),egui::Layout::left_to_right(egui::Align::Center),|ui|{
                                ui.set_min_width(w.max(54.));
                                ui.add(egui::Label::new(RichText::new(&db.name).strong()).truncate()).on_hover_text(&db.name);
                            });
                            if !compact{
                                ui.allocate_ui_with_layout(vec2(222.,30.),egui::Layout::left_to_right(egui::Align::Center),|ui|{
                                    ui.set_min_width(222.);
                                    ui.label(format!("Son yedek   {when}"));
                                });
                            }
                            if ui.add_enabled(ready,egui::Button::new(if db.failed(){"Tekrar dene"}else{"Yedekle"}).min_size(vec2(101.,30.))).clicked(){action=Some(Action::Run(i,Some(n)));}
                            if let Some(log)=&db.last{
                                ui.label("ⓘ").on_hover_text(format!("{} · {}",log.stamp,log.detail));
                            }
                        });
                        if compact{ui.weak(format!("Son yedek   {when}"));}
                        if let Some(log)=&db.last && !log.success{ui.colored_label(DANGER,format!("{} · {}",log.stamp,log.detail));}
                    }
                }));
            }
            if !found && total>0 && (!self.dashboard.failed||errors>0){ui.weak("Eşleşen veritabanı yok.");}
        });
        if let Some(a) = action {
            self.task_action(a, ui);
        }
    }
}
