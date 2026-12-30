//! Staged edits for one local or remote collection. No filesystem operations.
use super::{display_path, fold_name, folder_display_name, name_matches, navigation::Bookmark};
use crate::{
    menu::Symbol,
    remote::desktop::{FavoriteInfo, Places},
};
use eframe::egui::{self, Id, RichText, Sense, Stroke, Ui, vec2};

struct Item {
    key: usize,
    local: Option<std::path::PathBuf>,
    path: String,
    name: String,
    info: FavoriteInfo,
}
pub(super) struct Library {
    account: Option<String>,
    title: String,
    query: String,
    items: Vec<Item>,
    removed: Vec<(usize, Item)>,
    focus: Option<usize>,
}
#[derive(Clone)]
struct Drag(usize);
#[derive(Clone, Copy)]
enum Change {
    Move(usize, usize),
    Remove(usize),
}
impl Library {
    pub(super) fn local(places: &Places, selected: Option<&std::path::Path>) -> Self {
        let items = places
            .favorites
            .iter()
            .enumerate()
            .map(|(key, p)| {
                let info = places
                    .view
                    .details
                    .iter()
                    .find(|m| m.path == *p)
                    .map_or_else(FavoriteInfo::default, |m| FavoriteInfo {
                        label: m.label.clone(),
                        group: m.group.clone(),
                        pinned: m.pinned,
                    });
                Item {
                    key,
                    local: Some(p.clone()),
                    path: display_path(p),
                    name: folder_display_name(p),
                    info,
                }
            })
            .collect();
        let focus = places
            .favorites
            .iter()
            .position(|p| Some(p.as_path()) == selected);
        Self {
            items,
            focus,
            title: tr!("Local folders", "Yerel klasörler").into(),
            account: None,
            query: String::new(),
            removed: vec![],
        }
    }
    pub(super) fn remote(
        places: &Places,
        id: String,
        title: String,
        selected: Option<&str>,
    ) -> Self {
        let tags = places.remote_tags.get(&id);
        let items: Vec<_> = places
            .remote
            .get(&id)
            .into_iter()
            .flatten()
            .enumerate()
            .map(|(key, p)| {
                let info = tags.and_then(|m| m.get(p)).cloned().unwrap_or_default();
                let name = p
                    .rsplit('/')
                    .next()
                    .filter(|s| !s.is_empty())
                    .unwrap_or("/")
                    .to_owned();
                Item {
                    key,
                    local: None,
                    path: p.clone(),
                    name,
                    info,
                }
            })
            .collect();
        let focus = items.iter().position(|m| Some(m.path.as_str()) == selected);
        Self {
            items,
            focus,
            title,
            account: Some(id),
            query: String::new(),
            removed: vec![],
        }
    }
    pub(super) fn commit(self, places: &mut Places) {
        if let Some(id) = self.account {
            let mut list = Vec::new();
            let mut tags = std::collections::HashMap::new();
            for mut item in self.items {
                trim(&mut item.info);
                if item.info != FavoriteInfo::default() {
                    tags.insert(item.path.clone(), item.info);
                }
                list.push(item.path);
            }
            places.remote.insert(id.clone(), list);
            places.remote_tags.insert(id, tags);
        } else {
            places.favorites.clear();
            places.view.details.clear();
            for mut item in self.items {
                let Some(path) = item.local else {
                    continue;
                };
                trim(&mut item.info);
                places.favorites.push(path.clone());
                if item.info != FavoriteInfo::default() {
                    if item.info.pinned {
                        places.view.hide_pins = false;
                    }
                    places.view.details.push(Bookmark {
                        path,
                        label: item.info.label,
                        group: item.info.group,
                        pinned: item.info.pinned,
                    });
                }
            }
        }
    }
    fn apply(&mut self, action: Change) {
        match action {
            Change::Remove(i) => self.removed.push((i, self.items.remove(i))),
            Change::Move(i, j) => {
                let row = self.items.remove(i);
                self.items.insert(j, row);
            }
        }
    }
    fn undo(&mut self) {
        if let Some((i, item)) = self.removed.pop() {
            self.focus = Some(item.key);
            self.query.clear();
            self.items.insert(i.min(self.items.len()), item);
        }
    }
    pub(super) fn show(&mut self, ctx: &egui::Context) -> Option<bool> {
        let mut save = false;
        let mut cancel = false;
        let modal = crate::dialog::modal(Id::new("folder_favorite_editor")).show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 52.).clamp(320., 690.));
            ui.heading(tr!("Manage favorites", "Favorileri yönet"));
            ui.add(
                egui::Label::new(
                    RichText::new(format!("{}   ·   {}", self.title, self.items.len())).weak(),
                )
                .truncate(),
            );
            ui.add_space(5.);
            super::filter_input(
                ui,
                Id::new("library_filter"),
                &mut self.query,
                tr!("Search name, group or path…", "Ad, grup veya yol ara…"),
            );
            ui.add_space(4.);
            let needle = fold_name(self.query.trim());
            let count = self.items.len();
            let mut change = None;
            let mut any = false;
            let height = (ctx.content_rect().height() - 235.).clamp(90., 360.);
            egui::ScrollArea::vertical()
                .id_salt("favorites_list")
                .max_height(height)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for (i, item) in self.items.iter_mut().enumerate() {
                        if !needle.is_empty()
                            && !name_matches(
                                &format!("{} {} {}", item.path, item.info.label, item.info.group),
                                &needle,
                            )
                        {
                            continue;
                        }
                        any = true;
                        let focus = self.focus == Some(item.key);
                        let row = ui.push_id(item.key, |ui| {
                            if let Some(action) = item.draw(ui, i, count, focus, needle.is_empty())
                            {
                                change = Some(action);
                            }
                            ui.separator();
                        });
                        if focus {
                            row.response.scroll_to_me(Some(egui::Align::Center));
                            self.focus = None;
                        }
                    }
                    if !any {
                        ui.add_space(18.);
                        ui.vertical_centered(|ui| {
                            ui.weak(if count == 0 {
                                tr!(
                                    "Use the star to add a folder.",
                                    "Klasör eklemek için yıldız simgesini kullanın."
                                )
                            } else {
                                tr!("No matching favorites", "Eşleşen favori yok")
                            });
                        });
                    }
                });
            if let Some(action) = change {
                self.apply(action);
            }
            ui.separator();
            if self.removed.is_empty() {
                ui.weak(tr!(
                    "Names and groups are only used in favorites.",
                    "Ad ve grup değişiklikleri yalnızca favorilerde görünür."
                ));
            } else {
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .button(tr!("Undo removal", "Kaldırmayı geri al"))
                        .clicked()
                    {
                        self.undo();
                    }
                    ui.weak(tr!("Folders stay in place.", "Klasörler silinmez."));
                });
            }
            ui.horizontal(|ui| {
                save = crate::ui_style::fluent::primary(ui, tr!("Save", "Kaydet"), true, false);
                cancel = ui.button(tr!("Cancel", "İptal")).clicked();
            });
        });
        (save || cancel || modal.should_close()).then_some(save)
    }
}
fn trim(info: &mut FavoriteInfo) {
    for field in [&mut info.group, &mut info.label] {
        field.truncate(field.trim_end().len());
        field.drain(..field.len() - field.trim_start().len());
    }
}
impl Item {
    fn draw(
        &mut self,
        ui: &mut Ui,
        i: usize,
        count: usize,
        focus: bool,
        sorting: bool,
    ) -> Option<Change> {
        let mut change = None;
        let compact = ui.available_width() < 520.;
        let row = ui
            .vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.;
                    let (rect, drag) = ui.allocate_exact_size(vec2(20., 28.), Sense::drag());
                    Symbol::Move.draw(ui.painter(), rect.center(), ui.visuals().weak_text_color());
                    if sorting {
                        drag.dnd_set_drag_payload(Drag(i));
                        drag.on_hover_cursor(egui::CursorIcon::Grab)
                            .on_hover_text(tr!("Drag to reorder", "Sıralamak için sürükleyin"));
                    }
                    let w = (ui.available_width() - if compact { 0. } else { 220. }).max(125.);
                    let edit = ui.add(
                        egui::TextEdit::singleline(&mut self.info.label)
                            .hint_text(&self.name)
                            .desired_width(w.mul_add(0.55, -10.))
                            .char_limit(60),
                    );
                    if focus {
                        edit.request_focus();
                    }
                    edit.on_hover_text(tr!("Display name", "Görünen ad"));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.info.group)
                            .hint_text(tr!("Group", "Grup"))
                            .desired_width(w.mul_add(0.45, -15.))
                            .char_limit(40),
                    );
                    if !compact {
                        change = self.controls(ui, i, count, sorting);
                    }
                });
                ui.horizontal(|ui| {
                    ui.add_space(24.);
                    ui.add(egui::Label::new(RichText::new(&self.path).small().weak()).truncate())
                        .on_hover_text(&self.path);
                });
                if compact {
                    ui.horizontal(|ui| {
                        change = self.controls(ui, i, count, sorting);
                    });
                }
            })
            .response;
        if sorting
            && let Some(src) = row.dnd_hover_payload::<Drag>()
            && src.0 != i
            && src.0 < count
        {
            let y = if src.0 < i {
                row.rect.bottom()
            } else {
                row.rect.top()
            };
            ui.painter()
                .hline(row.rect.x_range(), y, ui.visuals().selection.stroke);
            if row.dnd_release_payload::<Drag>().is_some() {
                change = Some(Change::Move(src.0, i));
            }
        }
        change
    }
    fn controls(&mut self, ui: &mut Ui, i: usize, count: usize, sorting: bool) -> Option<Change> {
        ui.spacing_mut().item_spacing.x = 2.;
        ui.checkbox(&mut self.info.pinned, tr!("Pin", "Sabitle"))
            .on_hover_text(tr!("Show below search", "Arama kutusunun altında göster"));
        let mut change = None;
        for up in [true, false] {
            let enabled = sorting && if up { i > 0 } else { i + 1 < count };
            let hint = if up {
                tr!("Move up", "Yukarı taşı")
            } else {
                tr!("Move down", "Aşağı taşı")
            };
            let r = ui
                .add_enabled_ui(enabled, |ui| {
                    let (rect, response) = ui.allocate_exact_size(vec2(30., 30.), Sense::click());
                    if response.hovered() {
                        ui.painter().rect_filled(
                            rect,
                            4.,
                            ui.visuals().widgets.hovered.weak_bg_fill,
                        );
                    }
                    let c = rect.center();
                    let v = if up { -1. } else { 1. };
                    ui.painter().add(egui::Shape::line(
                        vec![
                            c + vec2(-5., -v * 2.),
                            c + vec2(0., v * 3.),
                            c + vec2(5., -v * 2.),
                        ],
                        Stroke::new(1.6, ui.visuals().text_color()),
                    ));
                    response
                })
                .inner;
            if r.on_hover_text(hint)
                .on_disabled_hover_text(if sorting {
                    hint
                } else {
                    tr!(
                        "Clear search to reorder",
                        "Sıralamak için aramayı temizleyin"
                    )
                })
                .clicked()
            {
                change = Some(Change::Move(i, if up { i - 1 } else { i + 1 }));
            }
        }
        if ui
            .add(
                egui::Button::new(
                    RichText::new(tr!("Remove", "Kaldır")).color(ui.visuals().error_fg_color),
                )
                .frame(false),
            )
            .on_hover_text(tr!(
                "Remove from favorites only",
                "Yalnızca favorilerden kaldır"
            ))
            .clicked()
        {
            change = Some(Change::Remove(i));
        }
        change
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn remote_edits_are_staged_and_account_scoped() {
        let mut places = Places::default();
        for account in ["alpha", "beta"] {
            places
                .remote
                .insert(account.into(), vec!["/Web".into(), "/web".into()]);
        }
        let before = places.clone();
        let mut draft = Library::remote(&places, "alpha".into(), "Örnek".into(), Some("/web"));
        assert_eq!(draft.focus, Some(1));
        draft.items[1].info = FavoriteInfo {
            label: "  Canlı ".into(),
            group: " Siteler ".into(),
            pinned: true,
        };
        draft.apply(Change::Move(1, 0));
        draft.apply(Change::Remove(0));
        draft.undo();
        assert_eq!(draft.items[0].path, "/web");
        draft.apply(Change::Remove(1));
        assert_eq!(places, before);
        draft.commit(&mut places);
        assert_eq!(places.remote["alpha"], ["/web"]);
        assert_eq!(places.remote["beta"], ["/Web", "/web"]);
        assert_eq!(places.remote_tags["alpha"]["/web"].label, "Canlı");
        assert!(places.remote_tags["alpha"]["/web"].pinned);
        assert_eq!(places.remote_tags["alpha"]["/web"].group, "Siteler");
        assert!(!places.remote_tags.contains_key("beta"));
    }
    #[test]
    fn local_removal_only_edits_the_list() -> std::io::Result<()> {
        let mut places = Places::default();
        let dir = tempfile::tempdir()?;
        places.favorites.push(dir.path().to_owned());
        let mut draft = Library::local(&places, None);
        draft.apply(Change::Remove(0));
        draft.commit(&mut places);
        assert!(dir.path().is_dir());
        assert!(places.favorites.is_empty());
        Ok(())
    }
    #[test]
    fn editable_rows_and_footer_fit_narrow_and_wide_dialogs() {
        let ctx = crate::test_harness::Harness::new().ctx;
        let mut places = Places::default();
        places
            .favorites
            .push(std::path::PathBuf::from("örnek").join("abc".repeat(80)));
        for width in [390., 590., 890.] {
            let mut draft = Library::local(&places, None);
            let mut out = egui::FullOutput::default();
            for _ in 0..4 {
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        vec2(width, 520.),
                    )),
                    ..Default::default()
                };
                out = ctx.run(input, |ctx| {
                    assert!(draft.show(ctx).is_none());
                });
            }
            for text in ["Kaydet", "İptal", "Favorileri yönet"] {
                let label = crate::test_harness::find_text(&out, text);
                assert!(
                    label.is_some_and(|r| r.left() >= 0.
                        && r.right() <= width
                        && r.bottom() <= 520.),
                    "{width} {text} {label:?}"
                );
            }
        }
    }
}
