use super::{Arc, Key, RustdownApp, Span, VecDeque, edit_line, egui, start};
use regex::{Regex, RegexBuilder};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
};
#[derive(Default)]
#[allow(clippy::struct_excessive_bools)]
pub(super) struct Search {
    query: String,
    replace: String,
    regex: bool,
    exact: bool,
    word: bool,
    scope: u8,
    selection: Span,
    history: VecDeque<String>,
    remember: bool,
    rx: Option<mpsc::Receiver<Report>>,
    stop: Arc<AtomicBool>,
    report: Option<Report>,
    error: String,
}
struct Source {
    id: Option<u64>,
    path: Option<PathBuf>,
    text: Arc<String>,
}
struct Row {
    id: Option<u64>,
    path: Option<PathBuf>,
    line: usize,
    excerpt: String,
}
#[derive(Default)]
struct Report {
    total: usize,
    rows: Vec<Row>,
    skipped: usize,
    source: Option<(Source, Span)>,
    highlights: Vec<Span>,
    original: String,
    excerpt: String,
    preview: Option<String>,
    matches: String,
    filtered: String,
}
pub(crate) fn find(query: &str, regex: bool, exact: bool, word: bool) -> Result<Regex, String> {
    let mut p = if regex {
        query.to_owned()
    } else {
        regex::escape(query)
    };
    if word {
        p = format!(r"\b(?:{p})\b");
    }
    RegexBuilder::new(&p)
        .multi_line(true)
        .case_insensitive(!exact)
        .build()
        .map_err(|e| e.to_string())
}
impl Report {
    fn scan(
        &mut self,
        source: Source,
        pattern: &Regex,
        region: Span,
        stop: &AtomicBool,
        replace: Option<&str>,
        captures: bool,
    ) {
        let input = &source.text[region.clone()];
        let mut offset = 0;
        let mut line = edit_line(&source.text, region.start);
        let mut last_row = 0;
        let mut last = 0;
        let mut output = String::new();
        let mut allowed = replace.is_some();
        let mut painted = 0;
        let mut chars = if allowed {
            source.text[..region.start].chars().count()
        } else {
            0
        };
        for cap in pattern.captures_iter(input) {
            if stop.load(Ordering::Relaxed) {
                return;
            }
            let Some(matched) = cap.get(0) else {
                continue;
            };
            let begin = matched.start();
            let finish = matched.end();
            self.total += 1;
            if self.rows.len() < 2000 {
                line += memchr::memchr_iter(b'\n', &input.as_bytes()[offset..begin]).count();
                offset = begin;
                let pos = begin.saturating_sub(45);
                let snippet = input[input.ceil_char_boundary(pos)..]
                    .chars()
                    .take(150)
                    .collect::<String>();
                let excerpt = snippet
                    .split('\n')
                    .find(|s| s.contains(matched.as_str()))
                    .unwrap_or(&snippet)
                    .trim()
                    .to_owned();
                self.rows.push(Row {
                    id: source.id,
                    path: source.path.clone(),
                    line,
                    excerpt,
                });
            }
            if let Some(to) = replace {
                if begin < finish && self.highlights.len() < 10_000 {
                    chars += input[painted..begin].chars().count();
                    let end = chars + matched.as_str().chars().count();
                    self.highlights.push(chars..end);
                    chars = end;
                    painted = finish;
                }
                if begin >= last_row {
                    let a = start(input, begin);
                    let z = input[finish..]
                        .find('\n')
                        .map_or(input.len(), |n| finish + n + 1);
                    if a >= last_row {
                        self.filtered.push_str(&input[last_row..a]);
                        self.matches.push_str(&input[a..z]);
                    }
                    last_row = z;
                }
                if allowed {
                    output.push_str(&input[last..begin]);
                    if captures {
                        cap.expand(to, &mut output);
                    } else {
                        output.push_str(to);
                    }
                    if output.len() > 32 * 1024 * 1024 {
                        allowed = false;
                    }
                    last = finish;
                }
            }
        }
        if replace.is_some() {
            self.filtered.push_str(&input[last_row..]);
            if allowed {
                output.push_str(&input[last..]);
                let difference = input
                    .bytes()
                    .zip(output.bytes())
                    .take_while(|(a, begin)| a == begin)
                    .count();
                let pos = input.floor_char_boundary(difference.saturating_sub(20));
                self.original = input[pos..].chars().take(150).collect();
                let after = output.floor_char_boundary(difference.saturating_sub(20));
                self.excerpt = output[after..].chars().take(150).collect();
                self.preview = Some(output);
            }
            self.source = Some((source, region));
        }
    }
}
impl Search {
    pub(super) fn highlights(&self, text: &Arc<String>) -> Option<&Vec<Span>> {
        let report = self.report.as_ref()?;
        let (source, _) = report.source.as_ref()?;
        Arc::ptr_eq(text, &source.text).then_some(&report.highlights)
    }
    pub(super) fn begin(&mut self, query: &str, selected: &str, r: Span) {
        self.stop();
        if !selected.is_empty() && selected.len() < 512 && !selected.contains('\n') {
            selected.clone_into(&mut self.query);
        } else if self.query.is_empty() {
            query.clone_into(&mut self.query);
        }
        self.selection = r;
        self.scope = 0;
        self.error.clear();
    }
    pub(super) fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.rx = None;
        self.report = None;
    }
    fn run(&mut self, ctx: &egui::Context, docs: Vec<Source>, folder: Option<PathBuf>) {
        self.stop();
        let pattern = match find(&self.query, self.regex, self.exact, self.word) {
            Ok(p) => p,
            Err(e) => {
                self.error = e;
                return;
            }
        };
        self.error.clear();
        if self.remember {
            self.history.retain(|v| v != &self.query);
            self.history.push_front(self.query.clone());
            self.history.truncate(20);
        }
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.stop = Arc::default();
        let stop = self.stop.clone();
        let repaint = ctx.clone();
        let scope = self.scope;
        let r = self.selection.clone();
        let captures = self.regex;
        let replace = self.replace.clone();
        std::thread::spawn(move || {
            let mut report = Report::default();
            for doc in docs {
                let region = if scope == 1 {
                    r.clone()
                } else {
                    0..doc.text.len()
                };
                if doc.text.get(region.clone()).is_some() {
                    report.scan(
                        doc,
                        &pattern,
                        region,
                        &stop,
                        (scope < 2).then_some(replace.as_str()),
                        captures,
                    );
                }
                if stop.load(Ordering::Relaxed) {
                    return;
                }
            }
            if let Some(root) = folder {
                for path in crate::quick_open::scan_folder(&root, true) {
                    if stop.load(Ordering::Relaxed) {
                        return;
                    }
                    if !path
                        .metadata()
                        .is_ok_and(|m| m.len() < crate::large_file::THRESHOLD)
                        || crate::explorer_fs::check_text_file(&path).is_err()
                    {
                        report.skipped += 1;
                        continue;
                    }
                    let Ok(raw) = std::fs::read(&path) else {
                        report.skipped += 1;
                        continue;
                    };
                    let Ok(text) = crate::encoding::Encoding::detect(&path, &raw).decode(&raw)
                    else {
                        report.skipped += 1;
                        continue;
                    };
                    let n = text.len();
                    report.scan(
                        Source {
                            id: None,
                            path: Some(path),
                            text: Arc::new(text),
                        },
                        &pattern,
                        0..n,
                        &stop,
                        None,
                        false,
                    );
                }
            }
            let _ = tx.send(report);
            repaint.request_repaint();
        });
    }
}
impl RustdownApp {
    pub(super) fn advanced_search(&mut self, ui: &mut egui::Ui) -> bool {
        let ctx = &ui.ctx().clone();
        let tab = &self.tabs[self.active];
        let folder = self
            .explorer
            .tree
            .as_ref()
            .map(|tree| tree.root().to_owned());
        let search = &mut self.desk.search;
        let mut changed = false;
        let response = ui.add(
            egui::TextEdit::singleline(&mut search.query)
                .hint_text(tr!("Search", "Ara"))
                .desired_width(f32::INFINITY),
        );
        if std::mem::take(&mut self.desk.focus) {
            response.request_focus();
        }
        changed |= response.changed();
        ui.horizontal_wrapped(|ui| {
            for (i, title) in [
                (0, tr!("Entire document", "Tüm belge")),
                (1, tr!("Selection", "Seçim")),
                (2, tr!("All tabs", "Tüm sekmeler")),
                (3, tr!("Folder", "Klasör")),
            ] {
                if !(i == 1 && search.selection.is_empty() || i == 3 && folder.is_none()) {
                    changed |= ui.selectable_value(&mut search.scope, i, title).changed();
                }
            }
        });
        if search.scope < 2 {
            changed |= ui
                .add(
                    egui::TextEdit::singleline(&mut search.replace)
                        .hint_text(tr!("Replace", "Değiştir"))
                        .desired_width(f32::INFINITY),
                )
                .changed();
        }
        ui.horizontal_wrapped(|ui| {
            changed |= ui.checkbox(&mut search.regex, "Regex").changed();
            changed |= ui
                .checkbox(&mut search.exact, "Aa")
                .on_hover_text(tr!("Match case", "Büyük/küçük harf"))
                .changed();
            changed |= ui
                .checkbox(&mut search.word, tr!("Whole word", "Tam kelime"))
                .changed();
            if ui
                .checkbox(&mut search.remember, tr!("History", "Geçmiş"))
                .changed()
                && !search.remember
            {
                search.history.clear();
            }
            if search.remember {
                ui.menu_button("▾", |ui| {
                    for q in &search.history {
                        if ui.button(q).clicked() {
                            search.query.clone_from(q);
                            changed = true;
                            ui.close();
                        }
                    }
                });
            }
        });
        if changed {
            search.stop();
            search.error.clear();
        }
        if !search.query.is_empty()
            && (ui.button(tr!("Search", "Ara")).clicked()
                || ui.input(|i| i.key_pressed(Key::Enter)))
        {
            let docs = self
                .tabs
                .iter()
                .filter(|t| {
                    t.text_editor() && (search.scope == 2 || search.scope < 2 && t.id == tab.id)
                })
                .map(|t| Source {
                    id: Some(t.id),
                    path: t.doc.path.clone(),
                    text: t.doc.text.clone(),
                })
                .collect();
            search.run(ctx, docs, folder.filter(|_| search.scope == 3));
        }
        if !search.error.is_empty() {
            ui.colored_label(ui.visuals().error_fg_color, &search.error);
        }
        if let Some(rx) = &search.rx {
            match rx.try_recv() {
                Ok(report) => {
                    search.report = Some(report);
                    search.rx = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => search.stop(),
                Err(mpsc::TryRecvError::Empty) => {
                    ui.spinner();
                    if ui.button(tr!("Cancel", "İptal")).clicked() {
                        search.stop();
                    }
                }
            }
        }
        let Some(report) = &search.report else {
            return false;
        };
        ui.separator();
        ui.strong(format!(
            "{} · {} / {}    {} · {}",
            tr!("Matches", "Eşleşmeler"),
            report.rows.len(),
            report.total,
            tr!("Skipped", "Atlanan"),
            report.skipped
        ));
        let mut jump = None;
        egui::ScrollArea::vertical()
            .max_height(195.)
            .show(ui, |ui| {
                for (i, item) in report.rows.iter().enumerate() {
                    let name = item.path.as_ref().and_then(|p| p.file_name()).map_or_else(
                        || format!("#{}", item.id.unwrap_or_default()),
                        |name| name.to_string_lossy().into_owned(),
                    );
                    if ui
                        .selectable_label(false, format!("{name}  {}  {}", item.line, item.excerpt))
                        .clicked()
                    {
                        jump = Some(i);
                    }
                }
            });
        if let Some(i) = jump {
            let row = &report.rows[i];
            let line = row.line;
            let path = row.path.clone();
            if let Some(id) = row.id {
                if let Some(index) = self.tab_index(id) {
                    self.activate_tab(index);
                } else {
                    return false;
                }
            } else if let Some(path) = path {
                self.open_path(path);
            }
            self.go_to_line(ctx, line);
            return true;
        }
        let mut result = None;
        let mut change = None;
        if let Some((source, region)) = &report.source {
            if report.total == 0
                || source.id != Some(tab.id)
                || !Arc::ptr_eq(&source.text, &tab.doc.text)
            {
                return false;
            }
            if report.preview.is_some() {
                ui.label(tr!("Preview changes", "Değişiklikleri önizle"));
                ui.weak(&report.original);
                ui.monospace(&report.excerpt);
            }
            ui.horizontal_wrapped(|ui| {
                if let Some(preview) = &report.preview
                    && ui.button(tr!("Replace all", "Tümünü değiştir")).clicked()
                {
                    change = Some((region.clone(), preview.clone()));
                }
                if ui.button(tr!("Copy", "Kopyala")).clicked() {
                    ctx.copy_text(report.matches.clone());
                }
                if ui.button(tr!("New tab", "Yeni sekme")).clicked() {
                    result = Some(report.matches.clone());
                }
                if ui
                    .button(tr!("Delete matching lines", "Eşleşen satırları sil"))
                    .clicked()
                {
                    change = Some((region.clone(), report.filtered.clone()));
                }
                if ui
                    .button(tr!("Keep matching lines", "Eşleşen satırları tut"))
                    .clicked()
                {
                    change = Some((region.clone(), report.matches.clone()));
                }
            });
        } else if ui.button(tr!("New tab", "Yeni sekme")).clicked() {
            result = Some(
                report
                    .rows
                    .iter()
                    .map(|r| {
                        format!(
                            "{}:{}  {}",
                            r.path.as_ref().map_or_else(
                                || format!("#{}", r.id.unwrap_or_default()),
                                |p| p.display().to_string()
                            ),
                            r.line,
                            r.excerpt
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n"),
            );
        }
        if let Some(s) = result {
            self.results_tab(ctx, &s);
            return true;
        }
        if let Some((r, value)) = change {
            let s = crate::line_ending::normalize(&value, tab.doc.line_ending);
            let target = r.start..r.start + s.len();
            self.change(ctx, r, &s, target, false);
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn regex_preview_selection_and_cancellation() -> Result<(), String> {
        let text = Arc::new("🌎\r\nş1 ş2\r\natla\r\nş3\r\nson".to_owned());
        let source = || Source {
            id: Some(7),
            path: None,
            text: text.clone(),
        };
        let region = "🌎\r\n".len()..text.len() - 3;
        let pattern = find(r"ş(\d)", true, true, true)?;
        let mut report = Report::default();
        report.scan(
            source(),
            &pattern,
            region.clone(),
            &AtomicBool::new(false),
            Some("a$1"),
            true,
        );
        assert_eq!(report.total, 3);
        assert_eq!(report.rows[2].line, 4);
        assert_eq!(report.highlights, vec![3..5, 6..8, 16..18]);
        assert_eq!(report.preview.as_deref(), Some("a1 a2\r\natla\r\na3\r\n"));
        assert_eq!(report.matches, "ş1 ş2\r\nş3\r\n");
        assert_eq!(report.filtered, "atla\r\n");
        report.scan(
            source(),
            &pattern,
            region,
            &AtomicBool::new(true),
            None,
            false,
        );
        assert_eq!(report.total, 3);
        Ok(())
    }
}
