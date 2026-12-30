//! File → Quick open (Ctrl+P): type part of a file's name to jump to it.
//! Lists the open tabs' files and the open folder's documents (Markdown
//! and text files; every file with "Show all files"), which a background
//! thread finds, so a big folder never holds up the window.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::mpsc,
    thread,
};

use eframe::egui;

use crate::RustdownApp;

/// Most files listed from a folder (a huge tree stops there).
const MAX_FILES: usize = 20_000;
/// Most matches shown.
const MAX_RESULTS: usize = 50;
/// Folders not searched (besides hidden ones, whose names start with `.`).
const SKIPPED_DIRS: [&str; 3] = ["node_modules", "target", "__pycache__"];
/// Width of the quick open box.
const WIDTH: f32 = 560.0;
/// Height of a result row.
const ROW_HEIGHT: f32 = 44.0;

/// What the quick open box asks the app to do.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// Still open.
    Open,
    /// Closed without choosing.
    Cancelled,
    /// Open this file.
    Chosen(PathBuf),
}

/// Normalize each displayed path once, not on each keystroke or frame.
struct Entry {
    path: PathBuf,
    search: String,
    name_start: usize,
}

impl Entry {
    fn new(path: PathBuf, root: Option<&Path>) -> Self {
        let shown = root
            .and_then(|dir| path.strip_prefix(dir).ok())
            .unwrap_or(&path);
        let search = shown.to_string_lossy().to_lowercase();
        let name_start = search.rfind(['/', '\\']).map_or(0, |i| i + 1);
        Self {
            path,
            search,
            name_start,
        }
    }
}

/// The open quick open box.
pub(crate) struct QuickOpen {
    query: String,
    /// Index of the highlighted match.
    selected: usize,
    /// Every file to match, open tabs' first.
    files: Vec<Entry>,
    /// Indices into files. Rebuilt only on input or when the scan completes.
    results: Vec<usize>,
    // All matches, including the ones below the visible top 50.
    prefix: String,
    candidates: Vec<(std::cmp::Reverse<i32>, usize)>,
    /// The folder scan, until it has reported.
    scan: Option<mpsc::Receiver<Vec<Entry>>>,
}

impl QuickOpen {
    /// Open the box over the open tabs' `tab_files` and, when a folder is
    /// open, the documents under `root` (all files with `show_all`).
    fn new(
        ctx: &egui::Context,
        root: Option<&Path>,
        show_all: bool,
        tab_files: Vec<PathBuf>,
    ) -> Self {
        let scan = root.map(|root| {
            let (tx, rx) = mpsc::channel();
            let root = root.to_path_buf();
            let tabs = tab_files.clone();
            let repaint = ctx.clone();
            let _ = thread::Builder::new()
                .name("quick-open-scan".to_owned())
                .spawn(move || {
                    let found = scan_folder(&root, show_all);
                    let entries = index_scan(&root, tabs, found);
                    if tx.send(entries).is_ok() {
                        repaint.request_repaint();
                    }
                });
            rx
        });
        let mut dialog = Self {
            query: String::new(),
            selected: 0,
            files: tab_files
                .into_iter()
                .map(|path| Entry::new(path, root))
                .collect(),
            results: Vec::new(),
            prefix: String::new(),
            candidates: Vec::new(),
            scan,
        };
        dialog.refresh_results();
        dialog
    }

    fn poll_scan(&mut self) {
        let Some(scan) = &self.scan else {
            return;
        };
        match scan.try_recv() {
            Ok(found) => {
                self.files.extend(found);
                self.prefix.clear();
                self.scan = None;
                self.refresh_results();
            }
            Err(mpsc::TryRecvError::Empty) => {}
            Err(mpsc::TryRecvError::Disconnected) => self.scan = None,
        }
    }

    fn refresh_results(&mut self) {
        let query = self.query.trim().to_lowercase();
        let files = &self.files;
        let rank = |index: usize| {
            let entry = &files[index];
            let path = &entry.search;
            score(&query, path, &path[entry.name_start..])
                .map(|value| (std::cmp::Reverse(value), index))
        };
        let ranked = &mut self.candidates;
        // Every substring or ordered-letter match also matches all prefixes.
        // Backspace, a different query or a completed scan requires a full pass.
        if !self.prefix.is_empty() && query.starts_with(&self.prefix) {
            ranked.retain_mut(|pair| {
                if let Some(next) = rank(pair.1) {
                    *pair = next;
                    true
                } else {
                    false
                }
            });
        } else {
            ranked.clear();
            ranked.extend((0..files.len()).filter_map(rank));
        }
        self.prefix = query;
        // The original index breaks ties in favour of open tabs.
        let top = if ranked.len() > MAX_RESULTS {
            ranked.select_nth_unstable(MAX_RESULTS).0
        } else {
            ranked.as_mut_slice()
        };
        top.sort_unstable();
        self.results.clear();
        self.results.extend(top.iter().map(|pair| pair.1));
        self.selected = self.selected.min(self.results.len().saturating_sub(1));
    }

    /// Draw the box; Up / Down pick, Enter opens, Escape or a click
    /// outside closes.
    pub(crate) fn show(&mut self, ctx: &egui::Context) -> Outcome {
        self.poll_scan();
        let (up, down, enter, escape) = ctx.input_mut(|input| {
            let none = egui::Modifiers::NONE;
            (
                input.consume_key(none, egui::Key::ArrowUp),
                input.consume_key(none, egui::Key::ArrowDown),
                input.consume_key(none, egui::Key::Enter),
                input.consume_key(none, egui::Key::Escape),
            )
        });
        if escape {
            return Outcome::Cancelled;
        }
        let mut chosen = None;
        let area = egui::Area::new(egui::Id::new("quick_open"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 72.0))
            .show(ctx, |ui| {
                crate::dialog::form(ui);
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(WIDTH.min((ctx.content_rect().width() - 40.0).max(120.0)));
                    // Arrow navigation can move egui focus to a result row.
                    // Restore it before handling text so the first key isn't lost.
                    let input_id = ui.make_persistent_id("quick_open_query");
                    ui.memory_mut(|memory| memory.request_focus(input_id));
                    let edit = ui.add(
                        egui::TextEdit::singleline(&mut self.query)
                            .id(input_id)
                            .hint_text(tr!(
                                "Type part of a file name",
                                "Dosya adının bir kısmını yazın"
                            ))
                            .desired_width(f32::INFINITY),
                    );
                    if edit.changed() {
                        self.selected = 0;
                        self.refresh_results();
                    }
                    if down {
                        self.selected =
                            (self.selected + 1).min(self.results.len().saturating_sub(1));
                    }
                    if up {
                        self.selected = self.selected.saturating_sub(1);
                    }
                    if enter && let Some(&index) = self.results.get(self.selected) {
                        chosen = Some(self.files[index].path.clone());
                        return;
                    }
                    ui.add_space(4.0);
                    if self.results.is_empty() {
                        let note = if self.scan.is_some() {
                            tr!("Looking through the folder…", "Klasör taranıyor…")
                        } else if self.files.is_empty() {
                            tr!(
                                "Open a folder to find its files here.",
                                "Dosyaları burada aramak için bir klasör açın."
                            )
                        } else {
                            tr!("No matching files.", "Eşleşen dosya yok.")
                        };
                        ui.weak(note);
                    }
                    let max_height = (ctx.content_rect().bottom() - ui.cursor().top() - 20.0)
                        .clamp(ROW_HEIGHT, 12.0 * ROW_HEIGHT);
                    egui::ScrollArea::vertical()
                        .max_height(max_height)
                        .show(ui, |ui| {
                            for (row, &index) in self.results.iter().enumerate() {
                                let path = &self.files[index].path;
                                let selected = row == self.selected;
                                let response = Self::result_row(ui, path, selected);
                                if selected && (up || down || edit.changed()) {
                                    response.scroll_to_me(None);
                                }
                                if response.clicked() {
                                    chosen = Some(path.clone());
                                }
                            }
                        });
                });
            });
        if let Some(path) = chosen {
            return Outcome::Chosen(path);
        }
        let clicked_outside = ctx.input(|input| {
            input.pointer.any_pressed()
                && input
                    .pointer
                    .interact_pos()
                    .is_some_and(|pos| !area.response.rect.contains(pos))
        });
        if clicked_outside {
            Outcome::Cancelled
        } else {
            Outcome::Open
        }
    }

    /// One clickable result with the full path below its name.
    fn result_row(ui: &mut egui::Ui, path: &Path, selected: bool) -> egui::Response {
        let (rect, response) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), ROW_HEIGHT),
            egui::Sense::click(),
        );
        if !ui.is_rect_visible(rect) {
            return response;
        }
        let visuals = ui.visuals();
        if selected || response.hovered() {
            let fill = if selected {
                visuals.selection.bg_fill.gamma_multiply(0.3)
            } else {
                visuals.widgets.hovered.weak_bg_fill
            };
            ui.painter().rect_filled(rect, 4.0, fill);
        }
        let name = crate::explorer_fs::folder_display_name(path);
        let full = if path.is_absolute() {
            crate::explorer_fs::display_path(path)
        } else {
            crate::explorer_fs::display_path(&crate::explorer_fs::normalize_root(path))
        };
        let font = egui::TextStyle::Body.resolve(ui.style());
        let small = egui::TextStyle::Small.resolve(ui.style());
        let painter = ui.painter();
        let inner = rect.shrink2(egui::vec2(8.0, 3.0));
        let strong = visuals.strong_text_color();
        let weak = visuals.weak_text_color();
        let mut job = egui::text::LayoutJob::simple_singleline(name, font, strong);
        job.wrap = egui::text::TextWrapping::truncate_at_width(inner.width());
        let title = painter.layout_job(job);
        let detail = painter.layout_no_wrap(full.clone(), small.clone(), weak);
        let top = inner.center().y - (title.size().y + detail.size().y + 1.0) / 2.0;
        let y = top + title.size().y + 1.0;
        painter.galley(egui::pos2(inner.left(), top), title, strong);
        // Keep the distinguishing end of deep paths visible without wrapping.
        if detail.size().x > inner.width() {
            let dots = painter.text(
                egui::pos2(inner.left(), y),
                egui::Align2::LEFT_TOP,
                "…",
                small,
                weak,
            );
            let clip = egui::Rect::from_min_max(dots.right_top(), inner.right_bottom());
            painter.with_clip_rect(clip).galley(
                egui::pos2(inner.right() - detail.size().x, y),
                detail,
                weak,
            );
        } else {
            painter.galley(egui::pos2(inner.left(), y), detail, weak);
        }
        response.on_hover_text(full)
    }
}

impl RustdownApp {
    /// File → Quick open: over the open folder (if any) and the tabs'
    /// files.
    pub(crate) fn open_quick_open(&mut self, ctx: &egui::Context) {
        let root = self
            .explorer
            .tree
            .as_ref()
            .map(|tree| tree.root().to_path_buf());
        self.remote.index_files(&self.tabs);
        let tab_files = self
            .tabs
            .iter()
            .filter(|tab| tab.remote.is_none())
            .filter_map(|tab| tab.doc.path.clone())
            .chain(self.remote.quick.keys().cloned())
            .collect();
        self.quick_open = Some(QuickOpen::new(
            ctx,
            root.as_deref(),
            self.explorer.show_all_files,
            tab_files,
        ));
    }

    /// The quick open box while it is open; opens the chosen file.
    pub(crate) fn show_quick_open(&mut self, ctx: &egui::Context) {
        let Some(quick_open) = self.quick_open.as_mut() else {
            return;
        };
        let outcome = quick_open.show(ctx);
        if quick_open.query.starts_with(['@', '#']) && outcome != Outcome::Cancelled {
            let project = quick_open.query.starts_with('#');
            let query = quick_open.query[1..].to_owned();
            self.quick_open = None;
            self.open_symbols(ctx, project, query);
            return;
        }
        match outcome {
            Outcome::Open => {}
            Outcome::Cancelled => {
                self.quick_open = None;
                // Back to typing where the caret was.
                self.focus_editor = true;
            }
            Outcome::Chosen(path) => {
                self.quick_open = None;
                if let Some((id, remote)) = self.remote.quick.get(&path).cloned() {
                    self.open_remote(&id, remote);
                } else {
                    self.open_from_explorer(path);
                }
            }
        }
    }
}

/// The directory walk visits each path once. Only open tabs can overlap
/// with the scanned list, so the set stays proportional to the tab count.
fn index_scan(root: &Path, tabs: Vec<PathBuf>, found: Vec<PathBuf>) -> Vec<Entry> {
    let tabs: HashSet<_> = tabs.into_iter().collect();
    found
        .into_iter()
        .filter(|path| !tabs.contains(path))
        .map(|path| Entry::new(path, Some(root)))
        .collect()
}

/// Whether quick open lists `path`: Markdown and text files, or every
/// file with `show_all`.
fn wanted(path: &Path, show_all: bool) -> bool {
    show_all || crate::is_markdown_path(path) || crate::is_text_path(path)
}

/// The files under `root` that quick open lists (at most [`MAX_FILES`]),
/// sorted; hidden and build folders are skipped, links not followed.
pub(crate) fn scan_folder(root: &Path, show_all: bool) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if kind.is_dir() {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                if !name.starts_with('.') && !SKIPPED_DIRS.contains(&name.as_ref()) {
                    folders.push(path);
                }
            } else if kind.is_file() && wanted(&path, show_all) {
                found.push(path);
                if found.len() >= MAX_FILES {
                    found.sort();
                    return found;
                }
            }
        }
    }
    found.sort();
    found
}

/// How well `query` matches a file shown as `path` with file name `name`;
/// `None` when it does not.  Case is ignored.  Best: the name starts with
/// the query, then the name contains it, then the path contains it, then
/// the query's characters appear in order in the path (runs of them in a
/// row count more).  Shorter paths win ties.
fn score(query: &str, path_lower: &str, name_lower: &str) -> Option<i32> {
    let length_penalty = i32::try_from(path_lower.len().min(1000)).unwrap_or(1000) / 8;
    if query.is_empty() {
        return Some(-length_penalty);
    }
    let base = if name_lower.starts_with(query) {
        3000
    } else if name_lower.contains(query) {
        2000
    } else if path_lower.contains(query) {
        1000
    } else {
        // In order, not necessarily together.
        let mut rest = query.chars().peekable();
        let mut run = 0;
        let mut bonus = 0;
        for c in path_lower.chars() {
            if rest.peek() == Some(&c) {
                rest.next();
                run += 1;
                bonus += run;
                if rest.peek().is_none() {
                    break;
                }
            } else {
                run = 0;
            }
        }
        if rest.peek().is_some() {
            return None;
        }
        bonus
    };
    Some(base - length_penalty)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quick_open_places_the_full_path_below_the_name() {
        let ctx = egui::Context::default();
        assert!(crate::ui_style::configure_fonts(&ctx).is_ok());
        crate::ui_style::configure_style(&ctx);
        let path = std::env::temp_dir().join("Belgeler").join("örnek.md");
        let output = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                QuickOpen::result_row(ui, &path, true);
            });
        });
        let name = crate::test_harness::find_text(&output, "örnek.md");
        let detail =
            crate::test_harness::find_text(&output, &crate::explorer_fs::display_path(&path));
        let (name, detail) = name.zip(detail).unwrap_or_else(|| unreachable!());
        assert!(
            name.bottom() <= detail.top(),
            "{name:?} overlaps {detail:?}"
        );
        // Different glyphs can have the same ink height at different sizes.
        let full = crate::explorer_fs::display_path(&path);
        let name_font = crate::text_size_tests::font_in(&output, "örnek.md", "örnek.md");
        let path_font = crate::text_size_tests::font_in(&output, &full, "örnek.md");
        assert!(path_font.size < name_font.size);
    }

    #[test]
    fn ctrl_p_opens_and_escape_returns_to_the_editor() {
        let ctx = egui::Context::default();
        assert!(crate::ui_style::configure_fonts(&ctx).is_ok());
        let mut app = RustdownApp::default();
        for (key, modifiers, open) in [
            (egui::Key::P, egui::Modifiers::COMMAND, true),
            (egui::Key::Escape, egui::Modifiers::NONE, false),
        ] {
            let input = egui::RawInput {
                screen_rect: Some(crate::test_harness::SCREEN),
                modifiers,
                events: vec![egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers,
                }],
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                app.handle_keyboard_shortcuts(ctx);
                app.show_quick_open(ctx);
            });
            assert_eq!(app.quick_open.is_some(), open);
        }
        assert!(app.focus_editor);
    }

    #[test]
    fn large_scan_keeps_open_tabs_first_and_filters_immediately() {
        let ctx = egui::Context::default();
        assert!(crate::ui_style::configure_fonts(&ctx).is_ok());
        let root = Path::new("docs");
        let paths: Vec<_> = (0..MAX_FILES)
            .map(|n| root.join(format!("Dosya-{n:05}.md")))
            .collect();
        let tab = paths[MAX_FILES - 1].clone();
        let mut dialog = QuickOpen::new(&ctx, None, false, vec![tab.clone()]);
        dialog.files[0] = Entry::new(tab.clone(), Some(root));
        let (tx, rx) = mpsc::channel();
        dialog.scan = Some(rx);
        let indexed = index_scan(root, vec![tab.clone()], paths);
        assert!(tx.send(indexed).is_ok());
        let frame = |dialog: &mut QuickOpen, events| {
            let mut result = Outcome::Open;
            let input = egui::RawInput {
                screen_rect: Some(crate::test_harness::SCREEN),
                events,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| result = dialog.show(ctx));
            result
        };
        let start = std::time::Instant::now();
        assert_eq!(frame(&mut dialog, vec![]), Outcome::Open);
        eprintln!(
            "First frame with {MAX_FILES} results: {:?}",
            start.elapsed()
        );
        assert_eq!(dialog.files.len(), MAX_FILES);
        assert_eq!(dialog.results.len(), MAX_RESULTS);
        assert_eq!(dialog.results[0], 0);
        assert_eq!(frame(&mut dialog, vec![]), Outcome::Open);
        let key = |key| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        assert_eq!(
            frame(&mut dialog, vec![key(egui::Key::ArrowDown)]),
            Outcome::Open
        );
        assert_eq!(dialog.selected, 1);
        let start = std::time::Instant::now();
        assert_eq!(
            frame(
                &mut dialog,
                vec![egui::Event::Text("DOSYA-19999".to_owned())]
            ),
            Outcome::Open
        );
        eprintln!("Filter frame: {:?}", start.elapsed());
        assert_eq!(dialog.results, [0]);
        assert_eq!(dialog.selected, 0);
        assert_eq!(
            frame(&mut dialog, vec![key(egui::Key::Enter)]),
            Outcome::Chosen(tab)
        );
        assert_eq!(
            frame(&mut dialog, vec![key(egui::Key::Escape)]),
            Outcome::Cancelled
        );
    }

    #[test]
    fn incremental_search_keeps_hidden_matches_and_resets_on_scan_or_backspace() {
        let ctx = egui::Context::default();
        let paths = (0..120)
            .map(|i| PathBuf::from(format!("A/file{i:03}.txt")))
            .collect();
        let mut q = QuickOpen::new(&ctx, None, true, paths);
        for term in ["f", "fi", "fi1", "fi119", "fi", "a", "x", "z"] {
            q.query = term.into();
            q.refresh_results();
            let narrowed = q.results.clone();
            q.prefix.clear();
            q.refresh_results();
            assert_eq!(narrowed, q.results);
            if term == "fi119" {
                assert_eq!(narrowed, [119]);
            }
        }
        let (tx, rx) = mpsc::channel();
        q.scan = Some(rx);
        assert!(tx.send(vec![Entry::new("zzz.md".into(), None)]).is_ok());
        q.poll_scan();
        assert_eq!(q.results, [120]);
    }

    #[test]
    fn names_beat_paths_and_in_order_letters_still_match() {
        let starts = score("read", "docs/readme.md", "readme.md");
        let contains = score("me", "docs/readme.md", "readme.md");
        let in_path = score("docs", "docs/readme.md", "readme.md");
        let scattered = score("dcrm", "docs/readme.md", "readme.md");
        assert!(starts > contains && contains > in_path && in_path > scattered);
        assert!(scattered.is_some());
        assert_eq!(score("zzz", "docs/readme.md", "readme.md"), None);
        // Shorter paths first among equals; an empty query lists all.
        assert!(score("a", "a.md", "a.md") > score("a", "x/y/z/a.md", "a.md"));
        assert!(score("", "a.md", "a.md").is_some());
    }

    #[test]
    fn scan_finds_documents_and_skips_hidden_and_build_folders() {
        let root =
            std::env::temp_dir().join(format!("notepaddot-quick-open-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for dir in ["docs", ".git", "target", "node_modules"] {
            let _ = std::fs::create_dir_all(root.join(dir));
        }
        for file in [
            "a.md",
            "notes.txt",
            "image.png",
            "index.php",
            "script.js",
            "docs/b.markdown",
            ".git/c.md",
            "target/d.md",
            "node_modules/e.md",
        ] {
            let _ = std::fs::write(root.join(file), "x");
        }
        let names = |show_all| -> Vec<String> {
            scan_folder(&root, show_all)
                .iter()
                .filter_map(|path| path.strip_prefix(&root).ok())
                .map(|path| path.to_string_lossy().replace('\\', "/"))
                .collect()
        };
        assert_eq!(
            names(false),
            [
                "a.md",
                "docs/b.markdown",
                "index.php",
                "notes.txt",
                "script.js"
            ]
        );
        assert_eq!(
            names(true),
            [
                "a.md",
                "docs/b.markdown",
                "image.png",
                "index.php",
                "notes.txt",
                "script.js"
            ]
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
