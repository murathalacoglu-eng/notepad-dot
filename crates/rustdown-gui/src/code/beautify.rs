//! One nonblocking entry point for the menu, command palette and keyboard.
mod abbreviation;
mod engine;
mod indent;
use engine::Engine;
mod options;
mod structural;
#[cfg(windows)]
pub(crate) fn database_sql(text: &str, postgres: bool) -> Option<String> {
    structural::sql(
        text,
        Style::default(),
        if postgres { "postgresql" } else { "sql" },
    )
}
#[cfg(test)]
mod tests;
mod tool;
mod transaction;
mod worker;

use super::{RustdownApp, Span, Tool, scan};
use crate::line_ending::{self, EndOfLine};
pub(super) use options::Preferences;
use options::Style;
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
use transaction::{Output, Selections};

#[cfg(test)]
fn measure(stage: &str, lang: &str, start: Instant) {
    if std::env::var_os("NOTEPAD_BENCH_STAGES").is_some() {
        eprintln!("STAGE {lang} {stage} {:?}", start.elapsed());
    }
}

fn invalid() -> String {
    tr!("Syntax error", "Sözdizimi hatası").to_owned()
}

fn parser(lang: &str) -> Option<&'static str> {
    Some(match lang {
        "JavaScript" | "Google Apps Script" => "babel",
        "TypeScript" | "TSX" => "typescript",
        "JSONC" => "jsonc",
        "SQL" => "sql",
        "PHP" => "php",
        "HTML" => "html",
        "Vue" => "vue",
        "CSS" => "css",
        "SCSS" => "scss",
        "Less" => "less",
        "XML" => "xml",
        "GraphQL" => "graphql",
        "YAML" | "Kubernetes" => "yaml",
        "JSON" | "C" | "C++" | "C#" | "Java" | "Rust" | "Go" | "Python" => "native",
        "Kotlin" | "Swift" | "Dart" | "R" | "Perl" | "Scala" | "PowerShell" | "Nginx"
        | "Groovy" | "Zig" | "Bash" | "Ruby" | "Lua" | "Elixir" | "Julia" | "CMake" | "Apache"
        | "LaTeX" | "Pascal" | "Visual Basic" | "Clojure" | "Batch" => "indent",
        _ => return None,
    })
}

// Only guess on an explicit format request in a new, unnamed document.
fn pasted_language(s: &str) -> Option<&'static str> {
    let head = &s[..s.floor_char_boundary(s.len().min(2048))];
    let detected = super::language::detect("", head);
    if detected != "Text" {
        return Some(detected);
    }
    let head = head.trim_start();
    let lower = head.to_ascii_lowercase();
    let first = lower.split_ascii_whitespace().next()?;
    if head.starts_with('{') && head[1..].trim_start().starts_with(['"', '}'])
        || head.starts_with('[')
            && head[1..].trim_start().starts_with([
                '{', '[', '"', ']', '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', '-',
            ])
            && s.trim_end().ends_with(']')
    {
        Some("JSON")
    } else if (first == "select" && lower.split_ascii_whitespace().any(|w| w == "from"))
        || lower.starts_with("insert into ")
        || lower.starts_with("create table ")
        || lower.starts_with("delete from ")
    {
        Some("SQL")
    } else if head.starts_with('<') && head.contains("</") && s.trim_end().ends_with('>') {
        Some("HTML")
    } else if matches!(
        first,
        "const" | "var" | "let" | "function" | "export" | "async"
    ) && head.contains(['=', '{'])
    {
        Some("JavaScript")
    } else if matches!(first, "def" | "class" | "async")
        && head.lines().next()?.trim_end().ends_with(':')
    {
        Some("Python")
    } else if head.starts_with("fn ") && head.contains('{') {
        Some("Rust")
    } else if head.starts_with("using System;") {
        Some("C#")
    } else if head.starts_with(['.', '#', '@'])
        && head.contains('{')
        && head.contains(':')
        && s.trim_end().ends_with('}')
    {
        Some("CSS")
    } else {
        None
    }
}

struct Work {
    external: Option<PathBuf>,
    id: u64,
    lang: &'static str,
    path: Option<PathBuf>,
    parser: &'static str,
    source: Arc<String>,
    selection: Selections,
    style: Style,
    custom: Option<crate::editing::Indent>,
    eol: EndOfLine,
    dialect: &'static str,
    cancel: Arc<AtomicBool>,
}
impl Work {
    fn run(&self, save: bool, engines: &mut worker::Session) -> Result<Output, String> {
        if self.lang == "JSON" {
            serde_json::from_str::<serde::de::IgnoredAny>(&self.source)
                .map_err(|e| e.to_string())?;
        }
        if !save
            && self.selection.iter().any(|(r, _)| !r.is_empty())
            && super::language::grammar(self.lang).is_some()
        {
            structural::check_boundaries(self.lang, &self.source, &self.selection)?;
        }
        let mut verified = false;
        let format = |s: &str| -> Result<String, String> {
            if self.cancel.load(Ordering::Relaxed) {
                return Err(tr!("Cancelled", "İptal edildi").into());
            }
            let value = if let Some(exe) = &self.external {
                tool::run(exe, self.lang, self.style, s, &self.cancel)?
            } else if let Some(flat) = structural::flat(self.lang, s, self.style) {
                // Native statement formatting has already parsed and compared both trees.
                verified = self.lang != "CSS" && s.len() == self.source.len();
                flat
            } else if self.lang == "SQL"
                && let Some(output) = structural::sql(s, self.style, self.dialect)
            {
                output
            } else if !matches!(self.parser, "native" | "indent") {
                let js =
                    engine::Engine::cached(&mut engines.code, self.parser, self.cancel.clone())?;
                let partial = self.lang == "PHP" && !s.contains("<?") && self.source.contains("<?");
                let input = if partial {
                    format!("<?php\n{s}")
                } else if self.lang == "PHP" && s.contains("?>") {
                    structural::mixed(s, self.style, &self.cancel, &mut engines.html)?
                } else {
                    s.into()
                };
                #[cfg(test)]
                let formatting = Instant::now();
                let formatted = js.styled(&input, self.style, self.dialect)?;
                #[cfg(test)]
                measure("parse-format", self.lang, formatting);
                if partial {
                    formatted
                        .strip_prefix("<?php")
                        .ok_or_else(invalid)?
                        .trim_start()
                        .to_owned()
                } else {
                    formatted
                }
            } else if self.parser == "indent" {
                indent::format(self.lang, s, self.style)?
            } else {
                structural::native(self.lang, s, self.style)?
            };
            if value.len() > 8 * 1024 * 1024 || !s.trim().is_empty() && value.trim().is_empty() {
                return Err(invalid());
            }
            Ok(value)
        };
        let out = transaction::transform(&self.source, &self.selection, self.eol, save, format)?;
        if verified && (save || self.selection.iter().all(|(r, _)| r.is_empty())) {
            return Ok(out);
        }
        #[cfg(test)]
        let validation = Instant::now();
        if self.parser == "native"
            || matches!(
                self.lang,
                "PHP"
                    | "HTML"
                    | "XML"
                    | "JavaScript"
                    | "Google Apps Script"
                    | "TypeScript"
                    | "TSX"
                    | "CSS"
            )
        {
            if self.parser != "native" && (save || self.selection.iter().all(|(r, _)| r.is_empty()))
            {
                structural::tree(self.lang, &self.source)?;
            }
            if self.external.is_some()
                || self.parser != "native"
                || !save && self.selection.iter().any(|(r, _)| !r.is_empty())
            {
                structural::tree(self.lang, &out.text)?;
            }
        }
        #[cfg(test)]
        measure("validate", self.lang, validation);
        Ok(out)
    }
}

#[derive(PartialEq, Eq)]
struct RequestSettings {
    style: Style,
    custom: Option<crate::editing::Indent>,
    eol: EndOfLine,
    dialect: usize,
    external: Option<PathBuf>,
    path: Option<PathBuf>,
}
struct Job {
    settings: RequestSettings,
    original_lang: &'static str,
    id: u64,
    seq: u64,
    source: Arc<String>,
    lang: &'static str,
    cancel: Arc<AtomicBool>,
    rx: mpsc::Receiver<Result<Output, String>>,
    start: Instant,
    save: bool,
    selection: Selections,
}
impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}
#[derive(Default)]
pub(super) struct State {
    external: std::collections::BTreeMap<String, PathBuf>,
    worker: Option<worker::Worker>,
    expansion: Option<abbreviation::Expansion>,
    job: Option<Job>,
    toast: Option<(Instant, String)>,
    settings: bool,
    per_language: bool,
    snippet: (String, String, String),
}
impl RustdownApp {
    fn format_message(&mut self, ctx: &egui::Context, msg: String) {
        self.code.formatter.toast = Some((Instant::now(), msg));
        ctx.request_repaint();
    }
    pub(crate) fn format_before_save(&mut self, ctx: &egui::Context) -> bool {
        if self
            .code
            .formatter
            .job
            .as_ref()
            .is_some_and(|j| j.id == self.tab().id && j.seq == self.tab().doc.edit_seq)
        {
            if let Some(job) = &mut self.code.formatter.job {
                job.save = true;
            }
            return true;
        }
        if !self.coding()
            || !self.tab().doc.dirty
            || !self.code.settings.formatting.save
            || parser(self.language()).is_none()
        {
            return false;
        }
        self.smart_format(ctx, true);
        true
    }

    fn request_settings(&self, lang: &str) -> RequestSettings {
        let tab = self.tab();
        RequestSettings {
            style: self.code.settings.formatting.for_lang(lang),
            custom: tab.local.custom,
            eol: tab.doc.line_ending,
            dialect: tab.code.dialect,
            external: self.code.formatter.external.get(lang).cloned(),
            path: tab.doc.path.clone().filter(|_| tab.remote.is_none()),
        }
    }
    pub(crate) fn smart_format(&mut self, ctx: &egui::Context, save: bool) {
        let original_lang = self.language();
        let lang = if self.tab().code_path().is_none()
            && self.tab().code.lang.is_none()
            && !save
            && self.tab().doc.text.len() <= 4 * 1024 * 1024
        {
            pasted_language(&self.tab().doc.text).unwrap_or(original_lang)
        } else {
            original_lang
        };
        if !self.tab().text_editor() || !self.mode.uses_editor() {
            return;
        }
        if self
            .tab()
            .remote
            .as_ref()
            .is_some_and(|o| self.remote.read_only_account(&o.account))
        {
            self.format_message(ctx, tr!("Read only", "Salt okunur").into());
            return;
        }
        let selection = transaction::selection(ctx, self.tab());
        if lang == "Markdown" {
            if selection.len() == 1 && selection[0].0.is_empty() {
                self.tab_mut().format_document();
            } else {
                self.format_markdown_ranges(ctx, &selection);
            }
            return;
        }
        let Some(engine) = parser(lang) else {
            if self.coding()
                && !self.tab().multi.active()
                && self.ask_service(ctx, Tool::FormatCode, self.caret(ctx))
            {
                return;
            }
            self.format_message(
                ctx,
                format!(
                    "{lang} · {}",
                    tr!("Formatter required", "Biçimlendirici gerekli")
                ),
            );
            return;
        };
        if engine == "indent"
            && !save
            && !self.tab().multi.active()
            && self.ask_service(ctx, Tool::FormatCode, self.caret(ctx))
        {
            return;
        }
        if self.tab().doc.text.trim().is_empty() {
            if save {
                self.save_formatted();
            }
            return;
        }
        let large = self.tab().doc.text.len() > 4 * 1024 * 1024;
        let safe_range = !save
            && super::language::grammar(lang).is_some()
            && selection.iter().any(|(r, _)| !r.is_empty())
            && selection.iter().map(|(r, _)| r.len()).sum::<usize>() <= 256 * 1024;
        if large && !safe_range || selection.len() > 256 {
            self.format_message(
                ctx,
                if large && super::language::grammar(lang).is_some() {
                    tr!(
                        "Select a complete code block up to 256 KiB.",
                        "En fazla 256 KiB boyutunda tam bir kod bloğu seçin."
                    )
                } else {
                    tr!(
                        "Formatting limit reached",
                        "Biçimlendirme sınırına ulaşıldı"
                    )
                }
                .into(),
            );
            return;
        }
        let settings = self.request_settings(lang);
        if let Some(job) = &self.code.formatter.job
            && settings == job.settings
            && job.id == self.tabs[self.active].id
            && job.seq == self.tabs[self.active].doc.edit_seq
            && job.lang == lang
            && job.selection == selection
            && job.save == save
        {
            return;
        }
        self.code.completion = None;
        self.code.formatter.job = None;
        self.code.formatter.toast = None;
        let cancel = Arc::<AtomicBool>::default();
        let tab = self.tab();
        let source = tab.doc.text.clone();
        let task = Work {
            external: settings.external.clone().filter(|_| {
                tab.remote.is_none() && (save || selection.iter().all(|(r, _)| r.is_empty()))
            }),
            id: tab.id,
            lang,
            parser: engine,
            source: source.clone(),
            selection: selection.clone(),
            path: settings.path.clone(),
            custom: settings.custom,
            style: settings.style,
            eol: settings.eol,
            cancel: cancel.clone(),
            dialect: ["sql", "mysql", "postgresql", "sqlite", "transactsql"][tab.code.dialect],
        };
        let (tx, rx) = mpsc::channel();
        let wake = ctx.clone();
        let job = Job {
            settings,
            original_lang,
            id: tab.id,
            seq: tab.doc.edit_seq,
            source,
            lang,
            cancel,
            rx,
            start: Instant::now(),
            save,
            selection,
        };
        let result = (|| {
            let worker = &mut self.code.formatter.worker;
            if worker.is_none() {
                *worker = Some(worker::Worker::start()?);
            }
            worker
                .as_ref()
                .ok_or_else(invalid)?
                .schedule(task, save, tx, wake)
        })();
        if let Err(e) = result {
            self.code.formatter.worker = None;
            self.format_message(ctx, e);
            return;
        }
        self.code.formatter.job = Some(job);
        ctx.request_repaint();
    }
    fn save_formatted(&mut self) {
        if self.tab().remote.is_some() {
            self.remote_save(self.active);
        } else if self.tab_mut().save_doc(false) {
            self.note_saved_file();
        }
    }
    pub(super) fn format_tick(&mut self, ctx: &egui::Context) {
        self.expansion_tick(ctx);
        self.format_settings(ctx);
        if let Some(job) = self.code.formatter.job.take() {
            if job.id != self.tab().id
                || job.seq != self.tab().doc.edit_seq
                || !Arc::ptr_eq(&job.source, &self.tab().doc.text)
                || self.language() != job.original_lang
                || self.request_settings(job.lang) != job.settings
                || ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
            {
                self.format_message(ctx, tr!("Cancelled", "İptal edildi").into());
            } else {
                match job.rx.try_recv() {
                    Ok(Ok(mut out)) => {
                        let current = transaction::selection(ctx, self.tab());
                        if current != job.selection {
                            if !job.save
                                && (current.iter().any(|(r, _)| !r.is_empty())
                                    || job.selection.iter().any(|(r, _)| !r.is_empty()))
                            {
                                self.format_message(ctx, tr!("Cancelled", "İptal edildi").into());
                                return;
                            }
                            out.selection = transaction::restore(&job.source, &out.text, &current);
                        }
                        let changed = out.text != *job.source;
                        if job.original_lang != job.lang {
                            self.choose_language(Some(job.lang));
                        }
                        if changed {
                            #[cfg(test)]
                            let applying = Instant::now();
                            self.apply_format(ctx, out);
                            #[cfg(test)]
                            measure("apply", job.lang, applying);
                        }
                        let label = if changed {
                            tr!("Format code", "Kodu biçimlendir")
                        } else {
                            tr!("No changes", "Değişiklik yok")
                        };
                        self.format_message(
                            ctx,
                            format!(
                                "✓ {} · {label} · {} ms",
                                job.lang,
                                job.start.elapsed().as_millis()
                            ),
                        );
                        if job.save {
                            self.save_formatted();
                        }
                    }
                    Ok(Err(err)) => {
                        let reason = err
                            .lines()
                            .next()
                            .unwrap_or_default()
                            .chars()
                            .take(145)
                            .collect::<String>();
                        let message =
                            format!("{} · {reason}", tr!("Operation failed", "İşlem başarısız"));
                        if job.save {
                            self.tab_mut().error = Some(message.clone());
                        }
                        self.format_message(ctx, message);
                    }
                    Err(mpsc::TryRecvError::Empty)
                        if job.start.elapsed() < Duration::from_secs(15) =>
                    {
                        self.code.formatter.job = Some(job);
                        ctx.request_repaint_after(Duration::from_millis(100));
                    }
                    Err(_) => {
                        self.format_message(ctx, tr!("Operation failed", "İşlem başarısız").into());
                    }
                }
            }
        }
        let pending = self.code.formatter.job.is_some();
        if let Some((start, _)) = &self.code.formatter.toast {
            if let Some(wait) = Duration::from_secs(4).checked_sub(start.elapsed()) {
                ctx.request_repaint_after(wait);
            } else {
                self.code.formatter.toast = None;
            }
        }
        if !pending && self.code.formatter.toast.is_none() {
            return;
        }
        egui::Area::new(egui::Id::new("format-status"))
            .anchor(egui::Align2::RIGHT_BOTTOM, [-14., -38.])
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_max_width(390.);
                    if pending {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(Tool::FormatCode.label());
                            if ui.small_button(tr!("Cancel", "İptal")).clicked() {
                                self.code.formatter.job = None;
                            }
                        });
                    } else if let Some((_, message)) = &self.code.formatter.toast {
                        ui.label(message);
                    }
                });
            });
    }
}
