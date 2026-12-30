//! Share the same decision between the pointer preview and the actual drop.
use super::{Action, Directory, Id, KINDS, Ui, egui, fold, join, key, leaf, parent, send, within};
use crate::remote::{desktop::Kind, drag};

pub(super) enum Payload {
    Folder(String),
    Accounts {
        keys: Vec<String>,
        source: Option<String>,
        profile: Option<(String, bool)>,
    },
}
pub(super) fn active(ui: &Ui) -> bool {
    egui::DragAndDrop::has_payload_of_type::<Payload>(ui.ctx())
}
pub(crate) fn scroll_drag(ui: &Ui) {
    if active(ui) {
        drag::scroll_list(ui);
    }
}
pub(in crate::remote) fn drag_api(r: &egui::Response, ids: &[String]) {
    r.dnd_set_drag_payload(Payload::Accounts {
        keys: ids.iter().map(|id| key(super::API, id)).collect(),
        source: None,
        profile: None,
    });
}
pub(crate) fn drag_account(r: &egui::Response, id: &str, group: &str, temporary: bool) {
    if let Some(view) = r
        .ctx
        .data(|d| d.get_temp::<super::View>(Id::new("connection-directory")))
    {
        let i = view.scope;
        r.dnd_set_drag_payload(Payload::Accounts {
            keys: vec![key(i, id)],
            source: (!temporary).then(|| group.to_owned()),
            profile: (i < KINDS.len()).then(|| (id.to_owned(), temporary)),
        });
    }
}

fn decision(
    payload: &Payload,
    g: &str,
    ctrl: bool,
    d: &Directory,
) -> (Kind, usize, Option<&'static str>) {
    let same = Some(tr!("Already here", "Zaten burada"));
    match payload {
        Payload::Folder(src) => {
            if within(g, src) {
                return (
                    Kind::Invalid,
                    1,
                    Some(tr!(
                        "Cannot move a folder into itself or a subfolder",
                        "Klasör kendisine veya alt klasörüne taşınamaz"
                    )),
                );
            }
            if parent(src) == g {
                return (Kind::Invalid, 1, same);
            }
            let new = fold(&join(g, leaf(src)));
            if d.nodes.keys().any(|p| fold(p) == new) {
                return (
                    Kind::Invalid,
                    1,
                    Some(tr!("Folder name already in use", "Aynı adlı klasör var")),
                );
            }
            (
                Kind::Move,
                1,
                Some(tr!("All connection panels", "Tüm bağlantı panellerinde")),
            )
        }
        Payload::Accounts {
            keys,
            source,
            profile,
        } => {
            if ctrl && profile.is_some() {
                return (Kind::Copy, keys.len(), None);
            }
            let hint = profile
                .is_some()
                .then(|| tr!("Ctrl to copy", "Ctrl ile kopyala"));
            if source.as_deref() == Some(g) {
                return (
                    Kind::Invalid,
                    keys.len(),
                    if hint.is_some() {
                        Some(tr!(
                            "Already here · Ctrl to copy",
                            "Zaten burada · Ctrl ile kopyala"
                        ))
                    } else {
                        same
                    },
                );
            }
            (Kind::Move, keys.len(), hint)
        }
    }
}
pub(super) fn remember_height(ui: &Ui, i: usize, h: f32) {
    ui.data_mut(|d| d.insert_temp(Id::new(("directory-height", i)), h));
}
pub(super) fn root(ui: &mut Ui, i: usize, d: &Directory) {
    let h = ui
        .data(|v| v.get_temp::<f32>(Id::new(("directory-height", i))))
        .unwrap_or_else(|| ui.spacing().interact_size.y);
    let r = drag::root(ui, h);
    target(ui, &r, i, "", false, d);
}
pub(super) fn target(
    ui: &Ui,
    response: &egui::Response,
    scope: usize,
    group: &str,
    closed: bool,
    directory: &Directory,
) {
    let Some(payload) = response.dnd_hover_payload::<Payload>() else {
        return;
    };
    let (kind, count, hint) = decision(&payload, group, ui.input(|s| s.modifiers.ctrl), directory);
    let path = if group.is_empty() {
        tr!("Root", "Ana liste")
    } else {
        group
    };
    drag::feedback(ui, response.rect, kind, path, count, hint);
    if kind == Kind::Invalid {
        return;
    }
    if response.dnd_release_payload::<Payload>().is_some() {
        let action = match payload.as_ref() {
            Payload::Folder(src) => Action::Move(src.clone(), group.into()),
            Payload::Accounts {
                profile: Some((id, temporary)),
                ..
            } if *temporary || kind == Kind::Copy => {
                Action::SaveProfile(id.clone(), group.into(), kind == Kind::Copy)
            }
            Payload::Accounts { keys, .. } => Action::Send(keys.clone(), group.into()),
        };
        send(ui.ctx(), scope, action);
    } else if closed && drag::dwell_list(ui, response.rect, group) {
        send(ui.ctx(), scope, Action::Hover(group.into()));
    }
}
