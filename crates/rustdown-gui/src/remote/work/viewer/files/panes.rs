use super::{
    Files, Instant,
    browser::{Pane, fold},
    egui::{self, Key, Ui},
};
use crate::menu::Symbol;
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Cmd {
    Open,
    Up,
    Refresh,
    Back,
    Forward,
    Go,
    Copy,
    Cut,
    Desktop,
    Paste,
    PasteInto,
    Relocate(Option<usize>, bool),
    Transfer,
    New,
    Rename,
    Delete,
    Path,
    Drop(Option<usize>, bool),
    Name,
    Favorite,
    Info,
    Last,
    Search,
    Address,
    Switch,
    All,
    Toggle,
}
pub(super) const BINDINGS: &[(Cmd, &str, &str, u8)] = &[
    (Cmd::Transfer, "F5", "", 0),
    (Cmd::Refresh, "R", "Ctrl+", 1),
    (Cmd::Rename, "F2", "", 0),
    (Cmd::New, "N", "Ctrl+Shift+", 3),
    (Cmd::Delete, "Delete", "", 0),
    (Cmd::Info, "Enter", "Alt+", 4),
    (Cmd::Copy, "C", "Ctrl+", 1),
    (Cmd::Paste, "V", "Ctrl+", 1),
    (Cmd::All, "A", "Ctrl+", 1),
    (Cmd::Search, "F", "Ctrl+", 1),
    (Cmd::Address, "L", "Ctrl+", 1),
    (Cmd::Up, "ArrowUp", "Alt+", 4),
    (Cmd::Back, "ArrowLeft", "Alt+", 4),
    (Cmd::Forward, "ArrowRight", "Alt+", 4),
    (Cmd::Switch, "Tab", "", 0),
    (Cmd::Toggle, "Space", "", 0),
    (Cmd::Open, "Enter", "", 0),
    (Cmd::Cut, "X", "Ctrl+", 1),
];
fn mask(m: egui::Modifiers) -> u8 {
    u8::from(m.ctrl) + 2 * u8::from(m.shift) + 4 * u8::from(m.alt)
}
impl Cmd {
    pub(super) fn label(self, right: bool) -> (&'static str, Symbol) {
        match self {
            Self::Open => (tr!("Open folder", "Klasörü aç"), Symbol::Open),
            Self::Cut => (tr!("Cut", "Kes"), Symbol::Cut),
            Self::Copy => (tr!("Copy", "Kopyala"), Symbol::Copy),
            Self::PasteInto => (tr!("Paste into folder", "Klasöre yapıştır"), Symbol::Paste),
            Self::Paste => (tr!("Paste", "Yapıştır"), Symbol::Paste),
            Self::Transfer if right => (tr!("Download", "İndir"), Symbol::Download),
            Self::Transfer => (tr!("Send", "Gönder"), Symbol::Upload),
            Self::New => (tr!("New folder", "Yeni klasör"), Symbol::NewFolder),
            Self::Rename => (tr!("Rename", "Adını değiştir"), Symbol::Rename),
            Self::Delete => (tr!("Delete", "Sil"), Symbol::Delete),
            Self::Path => (tr!("Copy path", "Tam yolu kopyala"), Symbol::Path),
            Self::Name => (tr!("Copy name", "Adı kopyala"), Symbol::Copy),
            Self::Favorite => (
                tr!("Toggle favorite", "Favorilere ekle veya çıkar"),
                Symbol::Favorite,
            ),
            Self::Info => (tr!("Properties", "Özellikler"), Symbol::Info),
            Self::Last => (
                tr!("Copy to last destination", "Son hedefe kopyala"),
                Symbol::Clock,
            ),
            Self::Search => (tr!("Find", "Ara"), Symbol::Search),
            Self::Address => (tr!("Address", "Adres"), Symbol::Path),
            Self::All => (tr!("Select all", "Tümünü seç"), Symbol::SelectAll),
            Self::Toggle => (
                tr!("Toggle selection", "Seçimi değiştir"),
                Symbol::SelectAll,
            ),
            Self::Switch => (tr!("Switch pane", "Panel değiştir"), Symbol::Move),
            Self::Back => (tr!("Back", "Geri"), Symbol::Undo),
            Self::Forward => (tr!("Forward", "İleri"), Symbol::Redo),
            Self::Up => (tr!("Parent", "Üst klasör"), Symbol::Folder),
            _ => (tr!("Refresh", "Yenile"), Symbol::Refresh),
        }
    }
    pub fn shortcut(self, keys: &[(String, u8)]) -> String {
        let Some(n) = BINDINGS.iter().position(|b| b.0 == self) else {
            return String::new();
        };
        if let Some((key, m)) = keys.get(n) {
            format!(
                "{}{}{}{key}",
                if m & 1 != 0 { "Ctrl+" } else { "" },
                if m & 2 != 0 { "Shift+" } else { "" },
                if m & 4 != 0 { "Alt+" } else { "" }
            )
        } else {
            format!("{}{}", BINDINGS[n].2, BINDINGS[n].1)
        }
    }
}
fn key_event(ui: &Ui) -> Option<(String, u8)> {
    ui.input(|i| {
        i.events.iter().find_map(|e| {
            if let egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } = e
            {
                Some((format!("{key:?}"), mask(*modifiers)))
            } else {
                None
            }
        })
    })
}
impl Files {
    pub(super) fn shortcuts(&mut self, ui: &mut Ui) {
        ui.menu_button(tr!("File shortcuts", "Dosya kısayolları"), |ui| {
            if ui
                .button(tr!("Reset to defaults", "Varsayılana dön"))
                .clicked()
            {
                self.keys.clear();
                self.capture = None;
            }
            for (n, (cmd, ..)) in BINDINGS.iter().enumerate() {
                let (title, symbol) = cmd.label(true);
                let label = if cmd == &Cmd::Transfer {
                    tr!("Copy across", "Karşı panele kopyala")
                } else {
                    title
                };
                if symbol.key(
                    ui,
                    label,
                    &if self.capture == Some(n) {
                        "…".to_owned()
                    } else {
                        cmd.shortcut(&self.keys)
                    },
                    true,
                ) {
                    self.capture = Some(n);
                }
            }
            if let Some(idx) = self.capture
                && let Some((name, m)) = key_event(ui)
            {
                self.capture = None;
                if name == "Escape" {
                    return;
                }
                if self.keys.len() != BINDINGS.len() {
                    self.keys = BINDINGS
                        .iter()
                        .map(|(_, k, _, m)| (k.to_string(), *m))
                        .collect();
                }
                let new = (name, m);
                if let Some(i) = self.keys.iter().position(|b| b == &new) {
                    self.keys.swap(i, idx);
                } else {
                    self.keys[idx] = new;
                }
            }
        });
    }
}
pub(super) fn menu(
    ui: &mut Ui,
    right: bool,
    pane: &Pane,
    blank: bool,
    keys: &[(String, u8)],
    last: &str,
) -> Option<Cmd> {
    use Cmd::{
        Copy, Delete, Favorite, Info, Last, Name, New, Open, Paste, Path, Refresh, Rename, Transfer,
    };
    crate::menu::popup_style(ui.style_mut());
    let folder =
        pane.selected.len() == 1 && pane.selected.first().is_some_and(|i| pane.entries[*i].dir);
    let mut groups = Vec::new();
    if blank {
        groups.push(vec![Paste]);
    } else {
        let mut first = vec![Transfer];
        if folder {
            first.insert(0, Open);
        }
        if !last.is_empty() {
            first.push(Last);
        }
        groups.push(first);
        groups.push(vec![
            Cmd::Cut,
            Copy,
            if folder { Cmd::PasteInto } else { Paste },
            Name,
            Path,
        ]);
    }
    let mut options = vec![New];
    if !blank && pane.selected.len() == 1 {
        options.push(Rename);
    }
    if blank || folder {
        options.push(Favorite);
    }
    options.push(Refresh);
    if !blank {
        options.push(Info);
    }
    groups.push(options);
    if !blank {
        groups.push(vec![Delete]);
    }
    for (n, g) in groups.into_iter().enumerate() {
        if n > 0 {
            crate::menu::separator(ui);
        }
        for c in g {
            let (label, icon) = c.label(right);
            if icon.key(ui, label, &c.shortcut(keys), true) {
                ui.close();
                return Some(c);
            }
            if c == Last {
                ui.small(super::navigation::display(last));
            }
        }
    }
    None
}
impl Pane {
    pub fn hotkey(&mut self, ui: &Ui, paste_down: &mut bool, keys: &[(String, u8)]) -> Option<Cmd> {
        if !ui.input(|i| i.focused)
            || egui::Popup::is_any_open(ui.ctx())
            || ui.ctx().wants_keyboard_input()
                && !self.focus.is_some_and(|id| ui.memory(|m| m.has_focus(id)))
        {
            return None;
        }
        let event = key_event(ui);
        ui.input(|i| {
            let down = crate::win_ffi::ctrl_v_down()
                || i.events.iter().any(|e| matches!(e, egui::Event::Paste(_)));
            let paste = !std::mem::replace(paste_down, down) && down;
            for (n, (c, k, _, m)) in BINDINGS.iter().enumerate() {
                let (key, mods) = keys.get(n).map_or((*k, *m), |(k, m)| (k.as_str(), *m));
                if (key == "C" && mods == 1 && i.events.contains(&egui::Event::Copy))
                    || (key == "X" && mods == 1 && i.events.contains(&egui::Event::Cut))
                    || (key == "V" && mods == 1 && paste)
                    || event.as_ref().is_some_and(|(s, b)| s == key && *b == mods)
                {
                    return Some(*c);
                }
            }
            if i.key_pressed(Key::Backspace) {
                return Some(Cmd::Up);
            }
            if i.modifiers.alt && i.key_pressed(Key::D) {
                return Some(Cmd::Address);
            }
            if self.rows.is_empty() {
                return None;
            }
            let mut to = if i.key_pressed(Key::ArrowUp) {
                Some(self.cursor.unwrap_or(0).saturating_sub(1))
            } else if i.key_pressed(Key::ArrowDown) {
                Some(self.cursor.map_or(0, |n| n + 1).min(self.rows.len() - 1))
            } else if i.key_pressed(Key::Home) {
                Some(0)
            } else if i.key_pressed(Key::End) {
                Some(self.rows.len() - 1)
            } else {
                None
            };
            if !i.modifiers.ctrl && !i.modifiers.alt {
                for ev in &i.events {
                    if let egui::Event::Text(text) = ev
                        && !text.trim().is_empty()
                    {
                        if self.typed.is_none_or(|t| t.elapsed().as_millis() > 850) {
                            self.typing.clear();
                        }
                        self.typed = Some(Instant::now());
                        self.typing.push_str(&fold(text));
                        to = self
                            .rows
                            .iter()
                            .position(|n| fold(&self.entries[*n].name).starts_with(&self.typing));
                    }
                }
            }
            if let Some(n) = to {
                self.select(n, i.modifiers);
                self.seek = Some(n);
            }
            None
        })
    }
}
