//! A single catalogue for F1, the keyboard button and Settings.
use super::{
    AppCommand as C, Binding, RustdownApp, Shortcuts, Target, Tool, commands, display, name,
};
use crate::help;
use egui::{
    Align, Align2, Color32, FontId, Key, Layout, Rect, RichText, Sense, StrokeKind, Ui, vec2,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(super) enum Group {
    #[default]
    All,
    Files,
    Edit,
    Search,
    Code,
    Markdown,
    Text,
    View,
    Changed,
    Unbound,
}

impl Group {
    const ALL: [Self; 10] = [
        Self::All,
        Self::Files,
        Self::Edit,
        Self::Search,
        Self::Code,
        Self::Markdown,
        Self::Text,
        Self::View,
        Self::Changed,
        Self::Unbound,
    ];

    fn title(self) -> &'static str {
        match self {
            Self::All => tr!("All shortcuts", "Tüm kısayollar"),
            Self::Files => tr!("Files and tabs", "Dosya ve sekmeler"),
            Self::Edit => tr!("Edit", "Düzenle"),
            Self::Search => tr!("Search and navigation", "Arama ve gezinme"),
            Self::Code => tr!("Code", "Kod"),
            Self::Markdown => "Markdown",
            Self::View => tr!("View", "Görünüm"),
            Self::Text => tr!("Text tools", "Metin işlemleri"),
            Self::Changed => tr!("Customized", "Değiştirdiklerim"),
            Self::Unbound => tr!("Unassigned", "Atanmamış"),
        }
    }

    const fn of(command: &C) -> Self {
        use Tool as T;
        match command {
            C::NewTab
            | C::OpenDialog
            | C::Save
            | C::SaveAs
            | C::SaveAll
            | C::NextTab
            | C::PrevTab
            | C::CloseActiveTab
            | C::ReopenClosedTab
            | C::OpenBundled(_)
            | C::Explorer(crate::explorer::ExplorerCommand::TogglePanel) => Self::Files,
            C::Find
            | C::FindNext
            | C::FindPrevious
            | C::Replace
            | C::QuickOpen
            | C::Explorer(_)
            | C::GoToLine
            | C::Tool(
                T::Advanced
                | T::Bookmark
                | T::NextMark
                | T::PreviousMark
                | T::Marks
                | T::Back
                | T::Forward
                | T::Last
                | T::Match
                | T::Palette,
            ) => Self::Search,
            C::FormatDocument => Self::Code,
            C::Format(_) | C::CopyFormatted => Self::Markdown,
            C::Help
            | C::ZoomIn
            | C::ZoomOut
            | C::ZoomReset
            | C::ToggleNumbers
            | C::ToggleFocusMode
            | C::ToggleWordWrap
            | C::CycleMode
            | C::Tool(T::Settings) => Self::View,
            #[cfg(windows)]
            C::QuickAccess => Self::Files,
            #[cfg(windows)]
            C::ToggleTerminal | C::ToggleSsh => Self::Code,
            C::Tool(
                T::Complete
                | T::Definition
                | T::Rename
                | T::Fix
                | T::NextError
                | T::PrevError
                | T::Problems
                | T::Symbols
                | T::Workspace
                | T::References
                | T::Changes
                | T::Extract
                | T::Apply
                | T::Service
                | T::Runner
                | T::FormatCode
                | T::Color
                | T::SqlView
                | T::Peek
                | T::Fold
                | T::Unfold
                | T::Comment
                | T::Block,
            ) => Self::Code,
            C::Tool(
                T::Indent
                | T::Outdent
                | T::Up
                | T::Down
                | T::CopyUp
                | T::CopyDown
                | T::Remove
                | T::Above
                | T::Below
                | T::Select
                | T::Expand
                | T::Shrink
                | T::Next
                | T::MoreUp
                | T::MoreDown
                | T::Less
                | T::Plain
                | T::Clips,
            ) => Self::Edit,
            C::Tool(_) => Self::Text,
            _ => Self::Edit,
        }
    }

    fn includes(self, row: &Row) -> bool {
        match self {
            Self::All => true,
            Self::Changed => row.changed,
            Self::Unbound => row.keys.is_empty(),
            _ => self == row.group,
        }
    }
}

struct Row {
    target: Option<Target>,
    group: Group,
    title: &'static str,
    note: &'static str,
    keys: String,
    changed: bool,
}

fn note(command: &C, group: Group) -> &'static str {
    match command {
        C::Find | C::Replace => tr!("Current document", "Geçerli belge"),
        C::QuickOpen => tr!("Find a file by name or path", "Dosya adı veya yoluyla ara"),
        C::Explorer(crate::explorer::ExplorerCommand::SearchInFolder(_)) => {
            tr!(
                "Find files and folders by name",
                "Dosya ve klasörleri ada göre bul"
            )
        }
        C::SelectOccurrences => tr!(
            "Edit every match at once",
            "Tüm eşleşmeleri aynı anda düzenle"
        ),
        C::Duplicate => tr!(
            "Copy the current line or selection",
            "Satırı veya seçili metni çoğalt"
        ),
        C::Tool(Tool::Rename) => tr!(
            "Rename a variable or function",
            "Değişken veya fonksiyon adını değiştir"
        ),
        C::Tool(Tool::Palette) => tr!("Find and run a command", "Komut ara ve çalıştır"),
        #[cfg(windows)]
        C::ToggleTerminal => tr!("Local folder", "Yerel klasör"),
        _ => group.title(),
    }
}

impl Row {
    fn command(ctx: &egui::Context, cmd: &C, target: Option<Target>, key: Option<Binding>) -> Self {
        let group = Group::of(cmd);
        let title = name(cmd);
        let description = note(cmd, group);
        Self {
            title,
            group,
            target,
            note: if description == title {
                group.title()
            } else {
                description
            },
            keys: key.map_or_else(String::new, |k| display(ctx, k)),
            changed: target.is_some() && key.is_some_and(|k| Some(Target::Bound(k)) != target),
        }
    }

    fn matches(&self, q: &str) -> bool {
        q.is_empty()
            || [
                self.title,
                self.note,
                self.keys.as_str(),
                self.group.title(),
            ]
            .iter()
            .any(|text| normalize(text).contains(q))
    }
}

fn normalize(text: &str) -> String {
    let key = text
        .to_lowercase()
        .replace([' ', '\u{307}'], "")
        .replace('ı', "i");
    if let Some(prefix) = key.strip_suffix('+') {
        return prefix.replace('+', "") + "+";
    }
    key.replace('+', "")
}

impl Shortcuts {
    fn rows(&self, ctx: &egui::Context) -> Vec<Row> {
        let defaults = commands::bound_shortcuts();
        let mut rows: Vec<_> = defaults
            .iter()
            .map(|(key, cmd)| {
                Row::command(
                    ctx,
                    cmd,
                    Some(Target::Bound(*key)),
                    Some(self.bindings.get(*key)),
                )
            })
            .collect();
        for &tool in Tool::ALL {
            if !defaults.iter().any(|(_, cmd)| *cmd == C::Tool(tool)) {
                let key = self
                    .bindings
                    .1
                    .iter()
                    .find_map(|&(t, k)| (t == tool).then_some(k));
                rows.push(Row::command(
                    ctx,
                    &C::Tool(tool),
                    Some(Target::Extra(tool)),
                    key,
                ));
            }
        }
        for (key, cmd) in commands::editor_handled_shortcuts() {
            rows.push(Row::command(ctx, &cmd, None, Some(key)));
        }
        for (keys, title) in help::contextual() {
            let group = if matches!(keys, "Delete" | "F2" | "F5") {
                Group::Files
            } else {
                Group::Edit
            };
            rows.push(Row {
                title,
                keys: keys.into(),
                target: None,
                changed: false,
                group,
                note: if group == Group::Files {
                    tr!("Explorer", "Dosya gezgini")
                } else {
                    group.title()
                },
            });
        }
        rows.sort_by_cached_key(|r| (r.keys.is_empty(), normalize(r.title)));
        rows
    }

    pub(crate) fn open_window(&mut self) {
        self.open = true;
        self.guide = false;
        self.group = Group::All;
        self.filter.clear();
        self.focus_filter = true;
        self.cancel_capture();
    }

    pub(crate) fn close_window(&mut self) {
        self.open = false;
        self.cancel_capture();
    }

    fn cancel_capture(&mut self) {
        self.recording = None;
        self.reset_pending = false;
        self.message.clear();
    }

    fn navigation(&mut self, ui: &mut Ui, rows: &[Row]) {
        for group in Group::ALL {
            if group == Group::Changed {
                ui.add_space(6.);
                ui.separator();
                ui.add_space(6.);
            }
            let count = rows.iter().filter(|r| group.includes(r)).count();
            let (rect, response) =
                ui.allocate_exact_size(vec2(ui.available_width(), 32.), Sense::click());
            let selected = self.group == group;
            let ink = ui.visuals().text_color();
            let accent = ui.visuals().hyperlink_color;
            if selected || response.hovered() {
                let fill = if selected {
                    ui.visuals().hyperlink_color.gamma_multiply(0.16)
                } else {
                    ui.visuals().widgets.hovered.weak_bg_fill
                };
                ui.painter().rect_filled(rect, 5., fill);
            }
            if selected {
                ui.painter().rect_filled(
                    Rect::from_center_size(rect.left_center() + vec2(2., 0.), vec2(3., 16.)),
                    2.,
                    accent,
                );
            }
            let color = if selected {
                ui.visuals().strong_text_color()
            } else {
                ink
            };
            line(
                ui,
                rect.left_center() + vec2(11., 0.),
                rect.width() - 47.,
                group.title(),
                13.5,
                color,
            );
            ui.painter().text(
                rect.right_center() - vec2(9., 0.),
                Align2::RIGHT_CENTER,
                count.to_string(),
                FontId::proportional(12.),
                color,
            );
            if response.clicked() {
                self.group = group;
                self.cancel_capture();
            }
            response.on_hover_text(group.title());
        }
    }

    fn header(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().button_padding = vec2(10., 6.);
            let changed = ui
                .selectable_value(
                    &mut self.guide,
                    false,
                    tr!("Keyboard shortcuts", "Klavye kısayolları"),
                )
                .changed();
            let guide_changed = ui
                .selectable_value(&mut self.guide, true, tr!("Quick guide", "Kısa kılavuz"))
                .changed();
            if changed || guide_changed {
                self.filter.clear();
                self.cancel_capture();
                self.focus_filter = true;
            }
            if !self.guide {
                ui.menu_button(tr!("Settings", "Ayarlar"), |ui| self.tools(ui));
            }
        });
        ui.add_space(7.);
        ui.horizontal(|ui| {
            let hint = if self.guide {
                tr!("Search", "Ara")
            } else {
                tr!("Search commands or keys", "Komut veya tuş ara")
            };
            let response = ui.add_enabled(
                self.recording.is_none(),
                egui::TextEdit::singleline(&mut self.filter)
                    .id(egui::Id::new("key_filter"))
                    .hint_text(hint)
                    .margin(egui::Margin::symmetric(10, 7))
                    .desired_width((ui.available_width() - 62.).max(100.)),
            );
            if std::mem::take(&mut self.focus_filter) {
                response.request_focus();
            }
            if !self.filter.is_empty()
                && ui
                    .button("×")
                    .on_hover_text(tr!("Clear", "Temizle"))
                    .clicked()
            {
                self.filter.clear();
                self.focus_filter = true;
            }
        });
        ui.add_space(5.);
        if self.guide {
            return;
        }
        if self.reset_pending {
            ui.horizontal_wrapped(|ui| {
                ui.strong(tr!(
                    "Reset all shortcuts?",
                    "Tüm kısayollar sıfırlansın mı?"
                ));
                if ui.button(tr!("Reset all", "Tümünü sıfırla")).clicked() {
                    self.bindings = super::Bindings::default();
                    self.synced = false;
                    self.group = Group::All;
                    self.cancel_capture();
                }
                if ui.button(tr!("Cancel", "İptal")).clicked() {
                    self.cancel_capture();
                }
            });
        } else if self.recording.is_some() {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(
                    ui.visuals().hyperlink_color,
                    tr!(
                        "Press a shortcut · Esc to cancel",
                        "Tuşlara basın · İptal için Esc"
                    ),
                );
                if ui.small_button(tr!("Cancel", "İptal")).clicked() {
                    self.cancel_capture();
                }
            });
        } else {
            ui.weak(tr!(
                "Click a shortcut to change it",
                "Değiştirmek için kısayola tıklayın"
            ));
        }
        if !self.message.is_empty() {
            let color = if self.message == "✓" {
                ui.visuals().hyperlink_color
            } else {
                ui.visuals().error_fg_color
            };
            ui.colored_label(color, &self.message);
        }
        ui.add_space(5.);
        ui.separator();
    }

    fn body(&mut self, ui: &mut Ui) {
        self.header(ui);
        let q = normalize(&self.filter);
        if self.guide {
            egui::ScrollArea::vertical()
                .id_salt("user_guide")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let mut count = 0;
                    #[cfg(windows)]
                    {
                    let title=tr!("Database","Veritabanı");
                    let body=tr!("Add a connection with +. Double-click a table. Edit with F2 and review with Ctrl+S. Run SQL with Ctrl+Enter.","Sağdaki DB sekmesinde + ile bağlantı ekleyin. Tabloyu çift tıklayın. F2 ile düzenleyin, Ctrl+S ile inceleyin. SQL sekmesinde Ctrl+Enter ile çalıştırın.");
                    if normalize(title).contains(&q)||normalize(body).contains(&q){count+=1;ui.strong(title);ui.label(body);ui.separator();}
                    }
                    for (title, body, command) in help::guide() {
                        if !normalize(title).contains(&q) && !normalize(body).contains(&q) {
                            continue;
                        }
                        count += 1;
                        ui.add_space(8.);
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(title).strong().size(15.));
                            if let Some(key) = self.shortcut_for(&command) {
                                ui.code(display(ui.ctx(), key));
                            }
                        });
                        ui.label(body);
                        ui.add_space(8.);
                        ui.separator();
                    }
                    if count == 0 {
                        ui.weak(tr!("No results", "Sonuç yok"));
                    }
                });
            return;
        }
        let mut rows = self.rows(ui.ctx());
        rows.retain(|r| r.matches(&q));
        if ui.available_width() < 650. {
            let prev = self.group;
            crate::ui_style::controls::Choice::from_id_salt("shortcut_group")
                .selected_text(self.group.title())
                .show_ui(ui, |ui| {
                    for group in Group::ALL {
                        ui.selectable_value(&mut self.group, group, group.title());
                    }
                });
            if self.group != prev {
                self.cancel_capture();
            }
            self.list(ui, &mut rows, &q);
        } else {
            ui.horizontal_top(|ui| {
                let height = ui.available_height();
                ui.allocate_ui_with_layout(
                    vec2(186., height),
                    Layout::top_down(Align::Min),
                    |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("shortcut_sections")
                            .auto_shrink([false, false])
                            .show(ui, |ui| self.navigation(ui, &rows));
                    },
                );
                ui.separator();
                ui.allocate_ui_with_layout(
                    ui.available_size(),
                    Layout::top_down(Align::Min),
                    |ui| self.list(ui, &mut rows, &q),
                );
            });
        }
    }
}

fn line(ui: &Ui, pos: egui::Pos2, width: f32, text: &str, size: f32, color: Color32) {
    let mut job = egui::text::LayoutJob::simple_singleline(
        text.to_owned(),
        FontId::proportional(size),
        color,
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(1.));
    let galley = ui.painter().layout_job(job);
    ui.painter()
        .galley(pos - vec2(0., galley.size().y * 0.5), galley, color);
}

fn keycaps(ui: &Ui, right: egui::Pos2, keys: &str, active: bool) -> f32 {
    let ink = if active {
        ui.visuals().hyperlink_color
    } else {
        ui.visuals().strong_text_color()
    };
    let fill = ui.visuals().extreme_bg_color;
    let border = ui.visuals().widgets.noninteractive.bg_stroke.color;
    let mut edge = right.x;
    let mut rest = keys;
    let mut parts = Vec::with_capacity(4);
    while let Some((part, next)) = rest.split_once('+') {
        if part.is_empty() || next.is_empty() {
            break;
        }
        parts.push(part.trim());
        rest = next;
    }
    parts.push(rest.trim());
    for part in parts.into_iter().rev() {
        let glyph = ui
            .painter()
            .layout_no_wrap(part.to_owned(), FontId::proportional(13.), ink);
        let width = (glyph.size().x + 14.).max(25.);
        let pill =
            Rect::from_center_size(egui::pos2(edge - width * 0.5, right.y), vec2(width, 24.));
        let painter = ui.painter();
        painter.rect_filled(pill.translate(vec2(0., 1.5)), 5., border);
        painter.rect_filled(pill, 5., fill);
        painter.rect_stroke(
            pill,
            5.,
            (1., if active { ink } else { border }),
            StrokeKind::Inside,
        );
        painter.galley(pill.center() - glyph.size() * 0.5, glyph, ink);
        edge = pill.left() - 4.;
    }
    edge
}

impl Shortcuts {
    fn list(&mut self, ui: &mut Ui, rows: &mut Vec<Row>, q: &str) {
        rows.retain(|r| self.group.includes(r));
        if rows.is_empty() {
            ui.add_space(32.);
            ui.vertical_centered(|ui| {
                ui.weak(tr!("No results", "Sonuç yok"));
                if ui.button(tr!("All shortcuts", "Tüm kısayollar")).clicked() {
                    self.filter.clear();
                    self.group = Group::All;
                    self.cancel_capture();
                }
            });
            return;
        }
        ui.horizontal(|ui| {
            ui.strong(self.group.title());
            ui.weak(rows.len().to_string());
        });
        ui.add_space(5.);
        let height = if ui.available_width() < 395. {
            78.
        } else {
            52.
        };
        ui.spacing_mut().item_spacing.y = 2.;
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt(("shortcut_rows", self.group))
            .auto_shrink([false, false]);
        let id = ui.make_persistent_id("shortcut_last_query");
        let start = ui.data_mut(|d| {
            let different = d.get_temp::<String>(id).as_deref() != Some(q);
            if different {
                d.insert_temp(id, q.to_owned());
            }
            different
        });
        if start {
            scroll = scroll.vertical_scroll_offset(0.);
        }
        scroll.show_rows(ui, height, rows.len(), |ui, visible| {
            for r in &rows[visible] {
                self.row(ui, r, height);
            }
        });
    }

    fn row(&mut self, ui: &mut Ui, row: &Row, height: f32) {
        let (_, rect) = ui.allocate_space(vec2(ui.available_width(), height));
        let edit_id = ui.make_persistent_id(("shortcut", row.target, row.title, &row.keys));
        let reset_space = if row.changed { 38. } else { 0. };
        let body = Rect::from_min_max(rect.min, rect.max - vec2(reset_space, 0.));
        let active = row.target.is_some() && self.recording == row.target;
        let response = ui.interact(
            body,
            edit_id,
            if row.target.is_some() {
                Sense::click()
            } else {
                Sense::hover()
            },
        );
        response.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::Button,
                row.target.is_some(),
                format!("{} {}", row.title, row.keys),
            )
        });
        let accent = ui.visuals().hyperlink_color;
        let muted = ui.visuals().weak_text_color();
        let ink = ui.visuals().strong_text_color();
        if active || response.hovered() || response.has_focus() {
            let fill = if active {
                ui.visuals().hyperlink_color.gamma_multiply(0.16)
            } else {
                ui.visuals().widgets.hovered.weak_bg_fill
            };
            ui.painter().rect_filled(rect, 6., fill);
        }
        if row.changed || active {
            ui.painter().rect_filled(
                Rect::from_center_size(rect.left_center() + vec2(2., 0.), vec2(3., 21.)),
                2.,
                accent,
            );
        }
        let keys = if active {
            "…"
        } else if row.keys.is_empty() {
            tr!("Assign", "Tuş ata")
        } else {
            &row.keys
        };
        let stacked = height > 60.;
        let anchor = if stacked {
            body.right_bottom() - vec2(8., 17.)
        } else {
            body.right_center() - vec2(8., 0.)
        };
        let left = keycaps(ui, anchor, keys, active);
        let width = if stacked {
            body.width() - 20.
        } else {
            left - body.left() - 18.
        };
        let origin = body.left_top() + vec2(11., 15.);
        line(ui, origin, width, row.title, 14.5, ink);
        let detail = if row.target.is_none() {
            format!("{}  ·  {}", row.note, tr!("Fixed", "Sabit"))
        } else {
            row.note.to_owned()
        };
        line(ui, origin + vec2(0., 20.), width, &detail, 12.5, muted);
        if let Some(target) = row.target {
            if response.clicked() {
                self.cancel_capture();
                self.recording = (!active).then_some(target);
            }
            if row.changed {
                let area =
                    Rect::from_center_size(rect.right_center() - vec2(18., 0.), vec2(30., 30.));
                let reset = ui.interact(area, edit_id.with("reset"), Sense::click());
                if reset.hovered() {
                    ui.painter()
                        .rect_filled(area, 5., ui.visuals().widgets.hovered.weak_bg_fill);
                }
                ui.painter().text(
                    area.center(),
                    Align2::CENTER_CENTER,
                    "↺",
                    FontId::proportional(18.),
                    accent,
                );
                let mut hint = tr!("Reset", "Sıfırla").to_owned();
                if let Target::Bound(original) = target {
                    hint.push_str("  ·  ");
                    hint.push_str(&display(ui.ctx(), original));
                }
                if reset.on_hover_text(hint).clicked() {
                    self.cancel_capture();
                    match target {
                        Target::Bound(original) => self.assign(target, original),
                        Target::Extra(tool) => {
                            self.bindings.1.retain(|(t, _)| *t != tool);
                            self.synced = false;
                        }
                    }
                }
            }
        }
        response.on_hover_text(format!("{}\n{detail}", row.title));
    }
}

impl RustdownApp {
    pub(crate) fn show_shortcuts(&mut self, ctx: &egui::Context) {
        if !self.shortcuts.open {
            return;
        }
        let mut open = true;
        let screen = ctx.content_rect();
        let size = vec2(850., 610.).min((screen.size() - vec2(42., 90.)).max(vec2(260., 215.)));
        let at = screen.center() - size * 0.5 - vec2(0., 16.);
        egui::Window::new(name(&C::Help))
            .id(egui::Id::new("keyboard_shortcuts"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .min_size(vec2(300., 245.).min(size))
            .default_pos(at)
            .default_size(size)
            .show(ctx, |ui| {
                crate::dialog::form(ui);
                self.shortcuts.body(ui);
            });
        if !open || ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.shortcuts.close_window();
        }
        if !self.shortcuts.synced {
            self.shortcuts.sync(ctx);
            self.save_preferences();
        }
    }
}

#[cfg(test)]
pub(crate) fn catalog_labels(ctx: &egui::Context) -> Vec<&'static str> {
    Shortcuts::default()
        .rows(ctx)
        .into_iter()
        .filter(|r| !r.keys.is_empty())
        .map(|r| r.title)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn filtering_finds_chords_categories_and_turkish_names() {
        let ctx = egui::Context::default();
        let mut keys = Shortcuts::default();
        let rows = keys.rows(&ctx);
        assert!(
            rows.iter()
                .any(|r| r.matches(&normalize("ctrl shift l")) && r.group == Group::Edit)
        );
        assert_eq!(normalize("İMLeÇ"), normalize("imleç"));
        assert!(rows.iter().any(|r| Group::Unbound.includes(r)));
        let base = Binding::new(egui::Modifiers::COMMAND, Key::D);
        keys.assign(
            Target::Bound(base),
            Binding::new(egui::Modifiers::NONE, Key::F9),
        );
        let changed: Vec<_> = keys
            .rows(&ctx)
            .into_iter()
            .filter(|r| Group::Changed.includes(r))
            .collect();
        assert_eq!(changed.len(), 1);
        assert_eq!(changed[0].keys, "F9");
        assert!(changed[0].matches("f9"));
    }
}
