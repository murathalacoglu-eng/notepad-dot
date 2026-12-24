//! Code documents keep editor history, encodings, storage and remote saves on the
//! existing tab. Analysis only reads immutable versions and never writes files.
pub(crate) mod beautify;
mod colors;
pub(crate) mod input;
mod language;
mod lsp;
mod panels;
mod panes;
mod php;
mod project;
pub(crate) mod scan;
#[cfg(test)]
mod tests;

use crate::{
    RustdownApp, Tab,
    edit_ops::{byte_to_char, char_to_byte},
    editing::Tool,
};
use egui::{Color32, Key, Modifiers as M};
use scan::{Kind, Report, Token};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{Arc, mpsc},
    time::Duration,
};
type Span = std::ops::Range<usize>;

#[derive(Default, Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(crate) struct Settings {
    pub(crate) formatting: beautify::Preferences,
    pub associations: BTreeMap<String, String>,
    pub hide_numbers: bool,
    pub disable_auto: bool,
    pub hide_path: bool,
    pub runners: BTreeMap<PathBuf, String>,
}
#[derive(Default)]
pub(crate) struct Local {
    pub(crate) chunks: crate::editor::Chunks,
    lang: Option<&'static str>,
    pub(crate) report: Option<Arc<Report>>,
    fields: Vec<Span>,
    field: usize,
    draft: Option<(u64, Arc<String>, Span)>,
    dialect: usize,
}
#[derive(Default)]
pub(crate) struct Code {
    pair: Option<panes::Pair>,
    formatter: beautify::State,
    pub(crate) settings: Settings,
    pending: Option<mpsc::Receiver<(u64, Report)>>,
    active: Option<u64>,
    completion: Option<input::Popup>,
    sync_completion: bool,
    pub(crate) window: Option<Tool>,
    dock: Option<Tool>,
    project: project::Index,
    filter: String,
    value: String,
    target: Option<(u64, Arc<String>, Span)>,
    review: Option<panels::Review>,
    related: Vec<panels::Review>,
    sql: Option<Report>,

    focused: bool,
    service: Option<lsp::Service>,
    info: String,
}
pub(crate) fn known_code_file(path: &Path) -> bool {
    !matches!(
        language::detect(&language::key(path), ""),
        "Text" | "Markdown"
    )
}
impl Tab {
    pub(crate) fn code_path(&self) -> Option<&Path> {
        self.remote
            .as_ref()
            .map(|o| Path::new(&o.path))
            .or(self.doc.path.as_deref())
    }
    pub(crate) fn key(&self) -> String {
        self.code_path().map(language::key).unwrap_or_default()
    }
    pub(crate) fn syntax(&self, prefs: &Settings) -> &'static str {
        if let Some(lang) = self.code.lang {
            return lang;
        }
        let key = self.key();
        if let Some(choice) = prefs.associations.get(&key)
            && let Some((lang, _)) = language::LANGS.iter().find(|(name, _)| *name == choice)
        {
            return lang;
        }
        if self.code_path().is_none() {
            return "Markdown";
        }
        language::detect(&key, &self.doc.text)
    }
    pub(crate) fn analysis(&self) -> Option<&Report> {
        self.code
            .report
            .as_deref()
            .filter(|r| Arc::ptr_eq(&r.source, &self.doc.text))
    }
}
impl RustdownApp {
    pub(crate) fn language(&self) -> &'static str {
        self.tab().syntax(&self.code.settings)
    }
    pub(crate) fn coding(&self) -> bool {
        self.tab().text_editor() && !matches!(self.language(), "Markdown" | "Text")
    }
    fn caret(&self, ctx: &egui::Context) -> usize {
        let tab = self.tab();
        egui::TextEdit::load_state(ctx, tab.editor_id())
            .and_then(|state| state.cursor.char_range())
            .map_or(0, |r| char_to_byte(&tab.doc.text, r.primary.index))
    }
    fn span_at_caret(&self, ctx: &egui::Context) -> Span {
        let r = self.editor_selection(ctx);
        let s = &self.tab().doc.text;
        char_to_byte(s, r.start)..char_to_byte(s, r.end)
    }
    pub(crate) fn code_tick(&mut self, ctx: &egui::Context) {
        self.format_tick(ctx);
        let id = self.tab().id;
        if self.code.active != Some(id) {
            self.code.active = Some(id);
            self.code.sync_completion = false;
            self.code.completion = None;
            self.code.window = None;
            self.code.target = None;
            self.code.review = None;
            self.code.related.clear();
            self.code.sql = None;
            self.code.value.clear();
            self.code.info.clear();

            self.code.service = None;
            for tab in &mut self.tabs {
                if tab.id != id && (tab.code.report.take().is_some() || !tab.code.chunks.is_empty())
                {
                    tab.code.chunks = crate::editor::Chunks::default();
                    tab.doc.editor_galley_cache = None;
                }
            }
        }
        if let Some(rx) = &self.code.pending {
            match rx.try_recv() {
                Ok((owner, result)) => {
                    self.code.pending = None;
                    if owner == id
                        && Arc::ptr_eq(&result.source, &self.tab().doc.text)
                        && result.lang == self.language()
                        && Arc::ptr_eq(&result.base, &self.tab().doc.base_text)
                    {
                        let tab = self.tab_mut();
                        tab.local.folds.retain(|body| {
                            let line = result.lines.partition_point(|&n| n < body.start);
                            result.block_on_line(line) == Some(body)
                        });
                        tab.code.report = Some(Arc::new(result));
                        tab.doc.editor_galley_cache = None;
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => self.code.pending = None,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if !self.coding() {
            return;
        }
        if self.code.project.active()
            || self.code.project.root.as_deref().is_some_and(|root| {
                self.explorer
                    .tree
                    .as_ref()
                    .map(crate::explorer_tree::ExplorerTree::root)
                    != Some(root)
            })
        {
            self.index_project(ctx, false);
        }
        self.service_tick(ctx);
        let tab = self.tab();
        let lang = self.language();
        if self.code.pending.is_some()
            || tab
                .analysis()
                .is_some_and(|r| r.lang == lang && Arc::ptr_eq(&r.base, &tab.doc.base_text))
        {
            return;
        }
        if let Some(wait) = tab.doc.debounce_remaining(Duration::from_millis(100)) {
            ctx.request_repaint_after(wait);
            return;
        }
        let old = tab.code.report.clone();
        let text = tab.doc.text.clone();
        let base = tab.doc.base_text.clone();
        let (tx, rx) = mpsc::channel();
        let repaint = ctx.clone();
        self.code.pending = Some(rx);
        std::thread::spawn(move || {
            let result = Report::build(text, base, lang, old.as_deref());
            if tx.send((id, result)).is_ok() {
                repaint.request_repaint();
            }
        });
    }
    fn choose_language(&mut self, lang: Option<&'static str>) {
        let tab = self.tab_mut();
        tab.local.folds.clear();
        tab.code.lang = lang;
        tab.code.report = None;
        tab.doc.clear_editor_caches();
        self.code.service = None;
        self.code.completion = None;
        self.focus_editor = true;
    }
}

pub(crate) fn colorize(
    sections: &mut Vec<egui::text::LayoutSection>,
    tokens: &[Token],
    dark: bool,
) {
    if tokens.is_empty() {
        return;
    }
    let mut result = Vec::with_capacity(tokens.len() * 2 + sections.len());
    let mut i = 0;
    for section in sections.drain(..) {
        if section.format.color == Color32::TRANSPARENT {
            result.push(section);
            continue;
        }
        let mut at = section.byte_range.start;
        let end = section.byte_range.end;
        while i < tokens.len() && tokens[i].r.end <= at {
            i += 1;
        }
        while let Some(t) = tokens.get(i).filter(|t| t.r.start < end) {
            if t.r.start > at {
                let mut plain = section.clone();
                plain.byte_range = at..t.r.start;
                result.push(plain);
            }
            let (light, night) = match t.kind {
                Kind::Key => (0x81_29_9b, 0xd9_95_e7),
                Kind::Bracket(0) => (0x86_53_00, 0xff_d7_62),
                Kind::Bracket(1) => (0x91_37_97, 0xe6_94_f8),
                Kind::Bracket(2) => (0x00_62_aa, 0x68_d6_ff),
                Kind::Bracket(_) => (0xbb_1f_22, 0xff_80_76),
                Kind::String => (0x9b_36_1b, 0xe8_ae_89),
                Kind::Comment => (0x36_70_44, 0x86_b8_79),
                Kind::Number => (0x08_78_63, 0xb5_ce_a8),
                Kind::Function => (0x80_55_00, 0xe8_d7_9d),
                Kind::Name => (0x00_75_72, 0x4e_c9_b0),
                Kind::Tag => (0x16_4f_c3, 0x68_ab_ff),
                Kind::Attribute => (0x9c_32_10, 0x9c_dc_fe),
                Kind::Property => (0x81_4e_17, 0xdc_b8_85),
                Kind::Add => (0x05_63_3c, 0x72_db_98),
                Kind::Remove => (0xac_28_28, 0xff_8c_82),
                Kind::Variable | Kind::Word => (0x12_57_96, 0x9c_dc_fe),
            };
            let c = if dark { night } else { light };
            let mut piece = section.clone();
            piece.byte_range = t.r.start.max(at)..t.r.end.min(end);
            piece.format.color = Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8);
            result.push(piece);
            at = t.r.end.min(end);
            if t.r.end > end {
                break;
            }
            i += 1;
        }
        if at < end {
            let mut tail = section;
            tail.byte_range = at..end;
            result.push(tail);
        }
    }
    *sections = result;
}
