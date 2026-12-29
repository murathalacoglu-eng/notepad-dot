use super::{Files, bridge, browser::Pane, egui};
use crate::ui_style::controls::Controls as _;
use serde::{Deserialize, Serialize};
#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Eq)]
#[serde(default)]
pub(in crate::remote::work) struct FileView {
    local: Location,
    remote: Location,
    split: u16,
    density: i8,
    expanded: bool,
    keys: Vec<(String, u8)>,
}
#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Eq)]
#[serde(default)]
pub(super) struct Location {
    pub recent: Vec<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub startup: String,
    pub favorites: Vec<String>,
    pub widths: [u16; 3],
    pub sort: usize,
    pub desc: bool,
    pub hidden: bool,
    pub target: String,
}
impl Pane {
    fn restore(&mut self, mut location: Location, remote: bool) {
        let valid = |s: &String| {
            if remote {
                bridge::remote_path(s).is_some_and(|d| d == *s)
            } else {
                let b = s.as_bytes();
                b.len() > 2
                    && b[0].is_ascii_alphabetic()
                    && b[1] == b':'
                    && b[2] == b'\\'
                    && !s.chars().any(char::is_control)
            }
        };
        if !valid(&location.startup) {
            location.startup.clear();
        }
        location.favorites.retain(valid);
        location.favorites.truncate(100);
        location.recent.retain(valid);
        location.recent.truncate(10);
        if !valid(&location.target) {
            location.target.clear();
        }
        self.initial = location.recent.first().cloned();
        self.sort = location.sort.min(3);
        self.desc = location.desc;
        self.view = location;
    }
    fn snapshot(&mut self) -> Location {
        self.view.sort = self.sort;
        self.view.desc = self.desc;
        self.view.clone()
    }
    pub fn star(&mut self, path: String) {
        if let Some(i) = self.view.favorites.iter().position(|s| *s == path) {
            self.view.favorites.remove(i);
        } else if !path.is_empty() {
            self.view.favorites.insert(0, path);
            self.view.favorites.truncate(100);
        }
    }
}
impl Files {
    pub(in crate::remote::work) fn for_profile(p: &crate::remote::work::Profile) -> Self {
        let mut f = Self {
            user: p.user.clone(),
            host: if p.name.is_empty() || p.name == p.host {
                p.host.clone()
            } else {
                format!("{} · {}", p.name, p.host)
            },
            ..Self::default()
        };
        if let Some(v) = p.file_view.clone() {
            f.saved = Some(v.clone());
            f.browser.local.restore(v.local, false);
            f.browser.remote.restore(v.remote, true);
            if v.split > 0 {
                f.browser.fraction = (f32::from(v.split) / 1000.).clamp(0.27, 0.73);
            }
            f.browser.density = v.density.clamp(-1, 2);
            f.queue.expanded = v.expanded;
            f.keys = v.keys;
            if !f.keys.is_empty() {
                for (_, key, _, mask) in super::panes::BINDINGS.iter().skip(f.keys.len()) {
                    if f.keys.iter().any(|(k, m)| k == key && m == mask) {
                        f.keys.push((String::new(), 0));
                    } else {
                        f.keys.push(((*key).into(), *mask));
                    }
                }
            }
        }
        f
    }
    pub(super) fn remember(&mut self, ui: &egui::Ui) {
        if ui.input(|i| i.pointer.any_down()) {
            return;
        }
        let b = &mut self.browser;
        let current = FileView {
            local: b.local.snapshot(),
            remote: b.remote.snapshot(),
            split: (b.fraction * 1000.).round() as u16,
            density: b.density,
            expanded: self.queue.expanded,
            keys: self.keys.clone(),
        };
        if self.saved.as_ref() != Some(&current) {
            self.saved = Some(current.clone());
            self.changed = Some(current);
        }
    }
    pub(in crate::remote::work::viewer) fn options(&mut self, ui: &mut egui::Ui) {
        let b = &mut self.browser;
        if ui
            .check(
                &mut b.compare,
                tr!("Compare folders", "Klasörleri karşılaştır"),
            )
            .on_hover_text(tr!(
                "Current lists only · name, size and date",
                "Açık klasörlerde ad, boyut ve tarih karşılaştırılır"
            ))
            .changed()
        {
            b.local.dirty = true;
            if !b.compare {
                b.only = false;
            }
        }
        if ui
            .check(&mut b.only, tr!("Differences only", "Yalnızca farklar"))
            .changed()
        {
            b.local.dirty = true;
            if b.only {
                b.compare = true;
            }
        }
        let mut hidden = b.local.view.hidden;
        if ui
            .check(
                &mut hidden,
                tr!("Show hidden items", "Gizli öğeleri göster"),
            )
            .on_hover_text(tr!(
                "Remote lists expose dot files only",
                "Uzak listede yalnızca noktayla başlayan adlar ayırt edilir"
            ))
            .changed()
        {
            for p in [&mut b.local, &mut b.remote] {
                p.view.hidden = hidden;
                p.order();
            }
        }
        ui.horizontal(|ui| {
            ui.label(tr!("Row height", "Satır boyu"));
            for (v, t) in [(-1, "22"), (0, "25"), (1, "28"), (2, "31")] {
                ui.selectable_value(&mut b.density, v, t);
            }
        });
        self.shortcuts(ui);
    }
}
