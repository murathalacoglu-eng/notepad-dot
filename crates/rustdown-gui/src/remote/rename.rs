//! Rename only the display name, without reopening a connection or editing credentials.
use eframe::egui;

pub(super) use crate::explorer_ui::rename_key as key;

pub(super) fn account_label(ui: &mut egui::Ui, name: &str, text: egui::RichText) -> bool {
    let row = ui
        .add(
            egui::Label::new(text)
                .truncate()
                .sense(egui::Sense::click()),
        )
        .on_hover_text(format!(
            "{name}\nF2 · {}",
            tr!("Rename", "Yeniden adlandır")
        ));
    if row.has_focus() {
        ui.painter().hline(
            row.rect.x_range(),
            row.rect.bottom(),
            (1., ui.visuals().hyperlink_color),
        );
    }
    let mut rename = key(&row);
    crate::menu::context_menu(&row, |ui| rename |= menu(ui));
    rename
}

pub(super) fn menu(ui: &mut egui::Ui) -> bool {
    crate::menu::Symbol::Rename.key(ui, tr!("Rename", "Yeniden adlandır"), "F2", true)
}

pub(super) struct Prompt {
    id: String,
    name: String,
    focus: bool,
}

impl Prompt {
    pub(super) fn new(id: &str, name: &str) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            focus: true,
        }
    }

    pub(super) fn show(
        ctx: &egui::Context,
        pending: &mut Option<Self>,
    ) -> Option<(String, String)> {
        use crate::dialog::{self, Role};
        let edit = pending.as_mut()?;
        let mut enter = false;
        let choice = dialog::show(
            ctx,
            "rename_connection",
            tr!("Rename", "Yeniden adlandır"),
            |ui| {
                dialog::field_label(ui, tr!("New name", "Yeni ad"));
                enter = crate::explorer_ui::label_input(
                    ui,
                    &mut edit.name,
                    std::mem::take(&mut edit.focus),
                );
            },
            &[
                (tr!("Save", "Kaydet"), Role::Primary),
                (tr!("Cancel", "İptal"), Role::Secondary),
            ],
            Some(1),
        );
        if choice == Some(1) {
            *pending = None;
        } else if enter || choice == Some(0) {
            let value = edit.name.trim();
            if !value.is_empty() && !value.chars().any(char::is_control) {
                let changed = (edit.id.clone(), value.to_owned());
                *pending = None;
                return Some(changed);
            }
            edit.focus = true;
        }
        None
    }
}
