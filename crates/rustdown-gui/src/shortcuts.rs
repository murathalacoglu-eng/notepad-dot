//! Shortcut assignments are stored by their original key, independent of translated labels.
use crate::editing::Tool;
use crate::{AppCommand, BundledDoc, RustdownApp, commands};
use eframe::egui::{self, Event, Key, KeyboardShortcut as Binding, Modifiers};
use std::collections::BTreeMap;

mod browser;
#[cfg(test)]
pub(crate) use browser::catalog_labels;

pub(crate) type Saved = BTreeMap<String, String>;
#[derive(Clone, Default)]
struct Bindings(Vec<(Binding, Binding)>, Vec<(Tool, Binding)>);

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Target {
    Bound(Binding),
    Extra(Tool),
}

#[derive(Default)]
#[allow(clippy::struct_excessive_bools)]
pub(crate) struct Shortcuts {
    pub(crate) open: bool,
    pub(crate) guide: bool,
    group: browser::Group,
    focus_filter: bool,
    reset_pending: bool,
    filter: String,
    recording: Option<Target>,
    message: String,
    bindings: Bindings,
    synced: bool,
}

fn id() -> egui::Id {
    egui::Id::new("active_bindings")
}
fn encode(key: Binding) -> String {
    let m = key.modifiers;
    format!(
        "{}{}{}{}",
        if m.command { "Ctrl+" } else { "" },
        if m.alt { "Alt+" } else { "" },
        if m.shift { "Shift+" } else { "" },
        key.logical_key.name()
    )
}
fn decode(text: &str) -> Option<Binding> {
    let mut m = Modifiers::NONE;
    let mut parts = text.split('+');
    let name = parts.next_back()?;
    for part in parts {
        match part {
            "Ctrl" => m.command = true,
            "Shift" => m.shift = true,
            "Alt" => m.alt = true,
            _ => return None,
        }
    }
    Some(Binding::new(m, Key::from_name(name)?))
}
pub(crate) fn name(cmd: &AppCommand) -> &'static str {
    use AppCommand as C;
    match cmd {
        C::NewTab => tr!("New tab", "Yeni sekme"),
        C::Help => tr!("Shortcuts and help", "Kısayollar ve yardım"),
        C::ToggleNumbers => tr!("Line numbers", "Satır numaraları"),
        C::OpenDialog => tr!("Open…", "Aç…"),
        C::Save => tr!("Save", "Kaydet"),
        C::SaveAs => tr!("Save as…", "Farklı kaydet…"),
        C::SaveAll => tr!("Save all", "Tümünü kaydet"),
        C::CloseActiveTab => tr!("Close tab", "Sekmeyi kapat"),
        C::QuickOpen => tr!("Quick open…", "Hızlı aç…"),
        #[cfg(windows)]
        C::QuickAccess => crate::quick_access::title(),
        C::NextTab => tr!("Next tab", "Sonraki sekme"),
        C::PrevTab => tr!("Previous tab", "Önceki sekme"),
        C::Tool(t) => t.label(),
        C::CycleMode => tr!("Switch view", "Görünümü değiştir"),
        C::ToggleFocusMode => tr!("Focus mode", "Odak modu"),
        C::ToggleWordWrap => tr!("Word wrap", "Satır kaydırma"),
        C::ReopenClosedTab => tr!("Reopen closed tab", "Kapatılan sekmeyi geri aç"),
        C::ZoomIn => tr!("Zoom in", "Yakınlaştır"),
        C::ZoomOut => tr!("Zoom out", "Uzaklaştır"),
        C::ZoomReset => tr!("Restore default zoom", "Yakınlaştırmayı sıfırla"),
        C::Explorer(crate::explorer::ExplorerCommand::SearchInFolder(_)) => {
            tr!("Search in folder", "Klasörde ara")
        }
        C::Explorer(_) => tr!("Explorer", "Dosya gezgini"),
        C::Format(format) => crate::format_toolbar::command_label(*format),
        C::OpenBundled(BundledDoc::Demo) => tr!("Demo document", "Örnek belge"),
        C::OpenBundled(BundledDoc::Verification) => {
            tr!("Verification document", "Doğrulama belgesi")
        }
        #[cfg(windows)]
        C::ToggleTerminal => "CMD",
        #[cfg(windows)]
        C::ToggleSsh => "SSH",
        _ => crate::menu::EDIT_MENU_GROUPS
            .iter()
            .flat_map(|group| group.iter())
            .find_map(|(label, action)| (action == cmd).then_some(crate::i18n::menu_label(label)))
            .unwrap_or("—"),
    }
}

fn valid(k: Binding) -> bool {
    let m = k.modifiers;
    let key = k.logical_key;
    let function = key
        .name()
        .strip_prefix('F')
        .is_some_and(|n| n.parse::<u8>().is_ok());
    (m.command || m.alt || function)
        && key != Key::Escape
        && !(m.command && matches!(key, Key::C | Key::V | Key::X))
        && !(m.alt && matches!(key, Key::F4 | Key::Tab))
        && !(m.alt && m.command && key == Key::Delete)
}

impl Bindings {
    fn get(&self, base: Binding) -> Binding {
        self.0
            .iter()
            .find_map(|(a, b)| (*a == base).then_some(*b))
            .unwrap_or(base)
    }
    fn validate(&self, target: Target, key: Binding) -> Result<(), String> {
        let conflict = commands::bound_shortcuts()
            .into_iter()
            .chain(commands::editor_handled_shortcuts())
            .find_map(|(k, cmd)| {
                (target != Target::Bound(k) && self.get(k) == key).then(|| name(&cmd))
            })
            .or_else(|| {
                self.1.iter().find_map(|&(tool, k)| {
                    (target != Target::Extra(tool) && k == key).then(|| tool.label())
                })
            });
        if let Some(label) = conflict {
            return Err(format!(
                "{} · {label}",
                tr!("Already assigned", "Zaten atanmış")
            ));
        }
        if !valid(key) {
            return Err(tr!(
                "Use Ctrl, Alt or a function key",
                "Ctrl, Alt veya bir işlev tuşu kullanın"
            )
            .to_owned());
        }
        Ok(())
    }
    fn set_extra(&mut self, tool: Tool, key: Binding) -> Result<(), String> {
        self.validate(Target::Extra(tool), key)?;
        self.1.retain(|(t, _)| *t != tool);
        self.1.push((tool, key));
        Ok(())
    }

    fn set(&mut self, base: Binding, key: Binding) -> Result<(), String> {
        self.validate(Target::Bound(base), key)?;
        self.0.retain(|(k, _)| *k != base);
        if key != base {
            self.0.push((base, key));
        }
        Ok(())
    }
}

pub(crate) fn map_table(ctx: &egui::Context, table: &mut Vec<(Binding, AppCommand)>) {
    if let Some(b) = ctx.data(|data| data.get_temp::<Bindings>(id())) {
        for (key, _) in &mut *table {
            *key = b.get(*key);
        }
        table.extend(b.1.iter().map(|&(tool, key)| (key, AppCommand::Tool(tool))));
    }
}

pub(crate) fn mapped(ctx: &egui::Context, base: Binding) -> Binding {
    ctx.data(|data| data.get_temp::<Bindings>(id()))
        .map_or(base, |b| b.get(base))
}

pub(crate) fn display(ctx: &egui::Context, key: Binding) -> String {
    if key == Binding::new(Modifiers::COMMAND, Key::Quote) {
        return "Ctrl+\"".into();
    }
    ctx.format_shortcut(&key)
}

impl Shortcuts {
    #[cfg(windows)]
    pub(crate) fn binding(&self, base: Binding) -> Binding {
        self.bindings.get(base)
    }

    pub(crate) fn shortcut_for(&self, cmd: &AppCommand) -> Option<Binding> {
        if let AppCommand::Tool(t) = cmd
            && let Some((_, key)) = self.bindings.1.iter().find(|(tool, _)| t == tool)
        {
            return Some(*key);
        }
        cmd.shortcut().map(|k| self.bindings.get(k))
    }
    pub(crate) fn load(saved: &Saved) -> Self {
        let mut result = Self::default();
        let defaults = commands::bound_shortcuts();
        let mut pending: Vec<_> = saved
            .iter()
            .filter_map(|(a, b)| {
                // Older profiles used Ctrl+Shift+L as the task-list identifier.
                let base = match a.as_str() {
                    "Ctrl+Space" => "Ctrl+Shift+Space",
                    "quick_access" => "Ctrl+Space",
                    "Ctrl+Shift+P" => "Ctrl+Alt+P",
                    "command_palette" => "Ctrl+Shift+P",
                    "Ctrl+Shift+L" => "Alt+Shift+L",
                    "select_occurrences_alt" => "Ctrl+Shift+L",
                    _ => a,
                };
                Some((decode(base)?, decode(b)?))
            })
            .filter(|(k, _)| defaults.iter().any(|(base, _)| base == k))
            .collect();
        // An older profile may already use a new code shortcut. Keep that
        // assignment and move the new tool to the freed binding.
        for &(base, key) in &pending {
            if base != key
                && valid(key)
                && !pending.iter().any(|(a, b)| *a == key || *b == base)
                && defaults.iter().any(|(k, c)| {
                    *k == key
                        && (matches!(c,AppCommand::Tool(t) if (*t as usize)<Tool::Palette as usize)
                            || matches!(c, AppCommand::FormatDocument))
                })
                && !result
                    .bindings
                    .0
                    .iter()
                    .any(|(a, b)| *a == key || *b == base)
            {
                result.bindings.0.push((key, base));
            }
        }
        // A freed key may have been assigned to another command.
        while !pending.is_empty() {
            let before = pending.len();
            pending.retain(|&(a, b)| result.bindings.set(a, b).is_err());
            if pending.len() == before {
                // Swaps emitted by the migration above are a complete cycle.
                for &(a, b) in &pending {
                    if valid(a)
                        && valid(b)
                        && pending.contains(&(b, a))
                        && !result.bindings.0.iter().any(|(k, v)| *k == a || *v == b)
                    {
                        result.bindings.0.push((a, b));
                    }
                }
                break;
            }
        }
        for &t in Tool::ALL {
            if !defaults.iter().any(|(_, cmd)| *cmd == AppCommand::Tool(t))
                && let Some(key) = saved.get(&format!("tool_{t:?}")).and_then(|k| decode(k))
            {
                let _ = result.bindings.set_extra(t, key);
            }
        }
        result
    }

    pub(crate) fn save(&self) -> Saved {
        self.bindings
            .0
            .iter()
            .map(|&(a, b)| {
                let mut base = encode(a);
                if base == "Ctrl+Space" {
                    "quick_access".clone_into(&mut base);
                }
                if base == "Ctrl+Shift+P" {
                    "command_palette".clone_into(&mut base);
                }
                if base == "Ctrl+Shift+L" {
                    "select_occurrences_alt".clone_into(&mut base);
                }
                (base, encode(b))
            })
            .chain(
                self.bindings
                    .1
                    .iter()
                    .map(|(tool, key)| (format!("tool_{tool:?}"), encode(*key))),
            )
            .collect()
    }

    pub(crate) fn sync(&mut self, ctx: &egui::Context) {
        if !self.synced {
            ctx.data_mut(|data| data.insert_temp(id(), self.bindings.clone()));
            self.synced = true;
        }
    }

    pub(crate) fn capture(&mut self, ctx: &egui::Context) {
        let Some(base) = self.recording else {
            return;
        };
        let mut chosen = None;
        ctx.input_mut(|i| {
            i.events.retain(|event| {
                match event {
                    Event::Key {
                        key,
                        modifiers,
                        pressed: true,
                        repeat: false,
                        ..
                    } => {
                        let mut m = *modifiers;
                        m.command |= m.ctrl;
                        m.ctrl = false;
                        m.mac_cmd = false;
                        chosen = Some(Binding::new(m, *key));
                    }
                    Event::Copy | Event::Cut | Event::Paste(_) => {
                        let cmd = match event {
                            Event::Copy => AppCommand::Copy,
                            Event::Cut => AppCommand::Cut,
                            _ => AppCommand::Paste,
                        };
                        self.message = format!(
                            "{} · {}",
                            tr!("Already assigned", "Zaten atanmış"),
                            name(&cmd)
                        );
                    }
                    Event::Key { .. } | Event::Text(_) => {}
                    _ => return true,
                }
                false
            });
        });
        if let Some(key) = chosen {
            if key.logical_key == Key::Escape {
                self.recording = None;
                self.message.clear();
            } else {
                self.assign(base, key);
            }
        }
    }

    fn assign(&mut self, base: Target, key: Binding) {
        let result = match base {
            Target::Bound(old) => self.bindings.set(old, key),
            Target::Extra(t) => self.bindings.set_extra(t, key),
        };
        match result {
            Ok(()) => {
                self.synced = false;
                self.recording = None;
                self.message.clear();
            }
            Err(err) => self.message = err,
        }
    }

    fn tools(&mut self, ui: &mut egui::Ui) {
        if ui.button(tr!("Export", "Dışa aktar")).clicked()
            && let Some(path) = rfd::FileDialog::new()
                .set_file_name("Notepad-shortcuts.toml")
                .save_file()
        {
            self.message = match toml::to_string_pretty(&self.save())
                .map_err(|e| e.to_string())
                .and_then(|text| std::fs::write(path, text).map_err(|e| e.to_string()))
            {
                Ok(()) => "✓".into(),
                Err(e) => e,
            };
        }
        if ui.button(tr!("Import", "İçe aktar")).clicked()
            && let Some(path) = rfd::FileDialog::new()
                .add_filter("TOML", &["toml"])
                .pick_file()
        {
            let parsed = std::fs::read_to_string(path)
                .ok()
                .and_then(|raw| toml::from_str::<Saved>(&raw).ok());
            if let Some(saved) = parsed
                && let loaded = Self::load(&saved)
                && loaded.save().len() == saved.len()
            {
                self.bindings = loaded.bindings;
                self.recording = None;
                self.message.clear();
                self.synced = false;
            } else {
                self.message = tr!("Invalid shortcut file", "Geçersiz kısayol dosyası").into();
            }
        }
        if ui
            .add_enabled(
                !self.bindings.0.is_empty() || !self.bindings.1.is_empty(),
                egui::Button::new(tr!("Reset all", "Tümünü sıfırla")),
            )
            .clicked()
        {
            self.reset_pending = true;
            self.recording = None;
            self.message.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(windows)]
    #[test]
    fn legacy_completion_and_quick_access_keep_separate_assignments() {
        let saved = Saved::from([("Ctrl+Space".into(), "F9".into())]);
        let mut keys = Shortcuts::load(&saved);
        assert_eq!(
            keys.shortcut_for(&AppCommand::QuickAccess),
            decode("Ctrl+Space")
        );
        assert!(
            keys.bindings
                .set(
                    crate::quick_access::SHORTCUT,
                    Binding::new(Modifiers::ALT, Key::F9)
                )
                .is_ok()
        );
        let restored = Shortcuts::load(&keys.save());
        assert_eq!(
            restored.shortcut_for(&AppCommand::QuickAccess),
            decode("Alt+F9")
        );
        assert_eq!(
            restored.shortcut_for(&AppCommand::Tool(Tool::Complete)),
            decode("F9")
        );
    }

    #[test]
    fn code_defaults_preserve_existing_user_keys() {
        let saved = Saved::from([("Ctrl+D".into(), "F8".into())]);
        let loaded = Shortcuts::load(&saved);
        let restored = Shortcuts::load(&loaded.save());
        assert_eq!(restored.shortcut_for(&AppCommand::Duplicate), decode("F8"));
        assert_eq!(
            restored.shortcut_for(&AppCommand::Tool(Tool::NextError)),
            decode("Ctrl+D")
        );
    }
    #[test]
    fn custom_keys_persist_dispatch_and_reject_conflicts() {
        let mut keys = Shortcuts::default();
        let original = Binding::new(Modifiers::COMMAND, Key::D);
        let free = Binding::new(Modifiers::NONE, Key::F9);
        assert!(
            keys.bindings
                .set(original, Binding::new(Modifiers::COMMAND, Key::S))
                .is_err()
        );
        assert!(
            keys.bindings
                .set(original, Binding::new(Modifiers::NONE, Key::A))
                .is_err()
        );
        assert!(keys.bindings.set(original, free).is_ok());
        let mut loaded = Shortcuts::load(&keys.save());
        let ctx = egui::Context::default();
        loaded.sync(&ctx);
        assert_eq!(mapped(&ctx, original), free);
        let raw = egui::RawInput {
            events: vec![Event::Key {
                key: Key::F9,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
            ..Default::default()
        };
        let _ = ctx.run(raw, |ctx| {
            assert_eq!(RustdownApp::consume_shortcuts(ctx), [AppCommand::Duplicate]);
        });
        assert!(loaded.bindings.set(original, original).is_ok());
        assert!(loaded.save().is_empty());
        for (key, cmd) in commands::bound_shortcuts() {
            assert_eq!(decode(&encode(key)), Some(key));
            assert_ne!(name(&cmd), "—", "{cmd:?}");
        }
    }
}
