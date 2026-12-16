//! Shortcut assignments are stored by their original key, independent of translated labels.
use crate::editing::Tool;
use crate::{AppCommand, BundledDoc, RustdownApp, commands, dialog};
use eframe::egui::{self, Event, Key, KeyboardShortcut as Binding, Modifiers};
use std::collections::BTreeMap;

pub(crate) type Saved = BTreeMap<String, String>;
#[derive(Clone, Default)]
struct Bindings(Vec<(Binding, Binding)>, Vec<(Tool, Binding)>);

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Target {
    Bound(Binding),
    Extra(Tool),
}

#[derive(Default)]
pub(crate) struct Shortcuts {
    pub(crate) open: bool,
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
    fn set_extra(&mut self, tool: Tool, key: Binding) -> Result<(), String> {
        if !valid(key)
            || commands::bound_shortcuts()
                .into_iter()
                .chain(commands::editor_handled_shortcuts())
                .any(|(k, _)| self.get(k) == key)
            || self.1.iter().any(|(t, k)| *t != tool && *k == key)
        {
            return Err(tr!("Already assigned", "Zaten atanmış").into());
        }
        self.1.retain(|(t, _)| *t != tool);
        self.1.push((tool, key));
        Ok(())
    }

    fn set(&mut self, base: Binding, key: Binding) -> Result<(), String> {
        if self.1.iter().any(|(_, k)| *k == key) {
            return Err(tr!("Already assigned", "Zaten atanmış").into());
        }
        if let Some((_, cmd)) = commands::bound_shortcuts()
            .into_iter()
            .chain(commands::editor_handled_shortcuts())
            .find(|(other, _)| *other != base && self.get(*other) == key)
        {
            return Err(format!(
                "{} · {}",
                tr!("Already assigned", "Zaten atanmış"),
                name(&cmd)
            ));
        }
        if !valid(key) {
            return Err(tr!(
                "Use Ctrl, Alt or a function key",
                "Ctrl, Alt veya bir işlev tuşu kullanın"
            )
            .to_owned());
        }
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
                        && matches!(c,AppCommand::Tool(t) if (*t as usize)<Tool::Palette as usize)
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
                        self.message = tr!("Already assigned", "Zaten atanmış").into();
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

    fn body(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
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
                    self.message = tr!(
                        "Check password or file",
                        "Parolayı veya dosyayı kontrol edin"
                    )
                    .into();
                }
            }
            if ui
                .add_enabled(
                    !self.bindings.0.is_empty() || !self.bindings.1.is_empty(),
                    egui::Button::new(tr!("Reset all", "Tümünü sıfırla")),
                )
                .clicked()
            {
                self.bindings = Bindings::default();
                self.recording = None;
                self.message.clear();
                self.synced = false;
            }
            ui.add_enabled(
                self.recording.is_none(),
                egui::TextEdit::singleline(&mut self.filter)
                    .hint_text(tr!("Search", "Ara"))
                    .desired_width(f32::INFINITY),
            );
        });
        if self.message.is_empty() {
            ui.weak(if self.recording.is_some() {
                tr!(
                    "Press a shortcut · Esc to cancel",
                    "Tuşlara basın · İptal için Esc"
                )
            } else {
                tr!(
                    "Click a shortcut to change it",
                    "Değiştirmek için kısayola tıklayın"
                )
            });
        } else {
            ui.colored_label(ui.visuals().error_fg_color, &self.message);
        }
        let filter = self.filter.trim().to_lowercase();
        let defaults = commands::bound_shortcuts();
        let mut rows: Vec<_> = defaults
            .iter()
            .map(|(key, cmd)| (Target::Bound(*key), cmd.clone()))
            .collect();
        for &tool in Tool::ALL {
            if !defaults.iter().any(|(_, c)| *c == AppCommand::Tool(tool)) {
                rows.push((Target::Extra(tool), AppCommand::Tool(tool)));
            }
        }
        rows.sort_by_cached_key(|(_, cmd)| name(cmd).to_lowercase());
        egui::ScrollArea::vertical()
            .max_height((ui.ctx().content_rect().height() - 230.0).clamp(110.0, 420.0))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                for (base, cmd, locked) in rows.into_iter().map(|(k, c)| (k, c, false)).chain(
                    commands::editor_handled_shortcuts().map(|(k, c)| (Target::Bound(k), c, true)),
                ) {
                    let key = match base {
                        Target::Bound(k) => Some(self.bindings.get(k)),
                        Target::Extra(t) => self
                            .bindings
                            .1
                            .iter()
                            .find_map(|(tool, k)| (*tool == t).then_some(*k)),
                    };
                    let title = name(&cmd);
                    let keys = key.map_or_else(|| "＋".into(), |k| display(ui.ctx(), k));
                    if !filter.is_empty()
                        && !title.to_lowercase().contains(&filter)
                        && !keys.to_lowercase().contains(&filter)
                    {
                        continue;
                    }
                    ui.push_id(base, |ui| {
                        ui.horizontal(|ui| {
                            let width = (ui.available_width() - 214.0).max(65.0);
                            ui.add_sized(
                                [width, 27.0],
                                egui::Label::new(title).truncate().halign(egui::Align::Min),
                            )
                            .on_hover_text(title);
                            let active = self.recording == Some(base);
                            let button = egui::Button::new(if active { "…" } else { &keys })
                                .selected(active)
                                .min_size(egui::vec2(135.0, 26.0));
                            if ui.add_enabled(!locked, button).clicked() {
                                self.recording = (!active).then_some(base);
                                self.message.clear();
                            }
                            if locked {
                                ui.weak("🔒");
                            } else if key.is_some_and(|key| Target::Bound(key) != base)
                                && ui.small_button("↺").clicked()
                            {
                                match base {
                                    Target::Bound(original) => self.assign(base, original),
                                    Target::Extra(t) => {
                                        self.bindings.1.retain(|(tool, _)| *tool != t);
                                        self.synced = false;
                                        self.recording = None;
                                    }
                                }
                            }
                        })
                    });
                }
            });
    }
}

impl RustdownApp {
    pub(crate) fn show_shortcuts(&mut self, ctx: &egui::Context) {
        if !self.shortcuts.open {
            return;
        }
        let close = dialog::show_wide(
            ctx,
            "key_bindings",
            ctx.content_rect().width().min(570.0),
            tr!("Keyboard shortcuts", "Klavye kısayolları"),
            |ui| self.shortcuts.body(ui),
            &[(tr!("Close", "Kapat"), dialog::Role::Primary)],
            Some(0),
        );
        if close.is_some() {
            self.shortcuts.open = false;
            self.shortcuts.recording = None;
            self.shortcuts.message.clear();
        }
        if !self.shortcuts.synced {
            self.shortcuts.sync(ctx);
            self.save_preferences();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
