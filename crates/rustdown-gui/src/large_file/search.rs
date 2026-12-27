//! Bounded, bidirectional literal search. Each block owns possible match starts
//! and reads enough of the next block to match a query spanning the seam.
use super::{Chunk, Encoding, PAGE, disk_revision, read_through};
use eframe::egui;
use std::{
    fs::File,
    io::{self, Read as _, Seek as _, SeekFrom},
    ops::Range,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
};

const BLOCK: u64 = 1024 * 1024;
struct Hit {
    chunk: Chunk,
    offset: u64,
}

fn scan(
    path: &Path,
    query: &str,
    start: u64,
    forward: bool,
    cancel: &AtomicBool,
) -> io::Result<Option<Hit>> {
    let rev = disk_revision(path)?;
    if query.is_empty() || rev.len == 0 {
        return Ok(None);
    }
    let mut file = File::open(path)?;
    let enc = Encoding::sample(path, &mut file)?;
    let needle = enc.checked(query)?;
    let size = needle.len() as u64;
    let first = enc.bom().len() as u64;
    if size + first > rev.len {
        return Ok(None);
    }
    let limit = rev.len - size + 1;
    let at = start.clamp(first, limit);
    let ranges = if forward {
        [at..limit, first..at]
    } else {
        [first..at, at..limit]
    };
    // Preprocess the needle once for the entire scan (including wraparound).
    let mut next = None;
    let mut previous = None;
    let mut bytes = Vec::new();
    for mut range in ranges {
        while !range.is_empty() {
            if cancel.load(Ordering::Relaxed) {
                return Ok(None);
            }
            let block = if forward {
                let end = (range.start + BLOCK).min(range.end);
                let old = std::mem::replace(&mut range.start, end);
                old..end
            } else {
                let begin = range.end.saturating_sub(BLOCK).max(range.start);
                let old = std::mem::replace(&mut range.end, begin);
                begin..old
            };
            file.seek(SeekFrom::Start(block.start))?;
            bytes.resize((block.end - block.start + size - 1) as usize, 0);
            file.read_exact(&mut bytes)?;
            // UTF-16 byte matches starting on an odd offset are not characters.
            let valid = |i: usize| (block.start + i as u64).is_multiple_of(enc.width() as u64);
            let mut lo = 0;
            let mut hi = bytes.len();
            while lo < hi {
                let pos = if forward {
                    next.get_or_insert_with(|| memchr::memmem::Finder::new(&needle))
                        .find(&bytes[lo..hi])
                } else {
                    previous
                        .get_or_insert_with(|| memchr::memmem::FinderRev::new(&needle))
                        .rfind(&bytes[lo..hi])
                };
                let Some(i) = pos.map(|i| i + lo) else {
                    break;
                };
                if valid(i) {
                    let offset = block.start + i as u64;
                    let chunk = read_through(path, offset / PAGE, offset + size)?;
                    if chunk.revision != rev {
                        return Err(super::edit::changed());
                    }
                    return Ok(Some(Hit { chunk, offset }));
                }
                if forward {
                    lo = i + 1;
                } else {
                    hi = i + needle.len() - 1;
                }
            }
        }
    }
    Ok(None)
}

struct Job {
    rx: mpsc::Receiver<io::Result<Option<Hit>>>,
    cancel: Arc<AtomicBool>,
}
impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

#[derive(Default)]
pub(crate) struct Search {
    query: String,
    focus: bool,
    direction: Option<bool>,
    job: Option<Job>,
    offset: Option<u64>,
    highlight: Option<Range<usize>>,
    reveal: bool,
    missing: bool,
    error: Option<String>,
}

impl Search {
    pub(super) fn reset(&mut self) {
        self.job = None;
        self.highlight = None;
        self.offset = None;
        self.error = None;
        self.missing = false;
        self.reveal = false;
        self.direction = None;
    }

    pub(crate) const fn request(&mut self, direction: Option<bool>) {
        self.focus = direction.is_none() || self.query.is_empty();
        self.direction = direction;
    }

    fn begin(&mut self, ctx: &egui::Context, path: &Path, target: u64, forward: bool) {
        if self.query.is_empty() {
            self.focus = true;
            return;
        }
        let start = self.offset.map_or_else(
            || {
                if forward {
                    target * PAGE
                } else {
                    (target + 1) * PAGE
                }
            },
            |offset| offset + u64::from(forward),
        );
        self.missing = false;
        self.error = None;
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = Arc::clone(&cancel);
        let path = path.to_owned();
        let query = self.query.clone();
        let repaint = ctx.clone();
        match std::thread::Builder::new().spawn(move || {
            let _ = tx.send(scan(&path, &query, start, forward, &stop));
            repaint.request_repaint();
        }) {
            Ok(_) => self.job = Some(Job { rx, cancel }),
            Err(err) => self.error = Some(err.to_string()),
        }
    }

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        path: &Path,
        target: u64,
        id: u64,
    ) -> Option<Chunk> {
        let input_id = egui::Id::new(("paged_find", id));
        if std::mem::take(&mut self.focus) {
            crate::search::focus_query(ui.ctx(), input_id, &self.query);
        }
        crate::search::right_row(ui, |ui| {
            for (label, forward, hint) in [
                ("↓", true, tr!("Find next (F3)", "Sonrakini bul (F3)")),
                (
                    "↑",
                    false,
                    tr!("Find previous (Shift+F3)", "Öncekini bul (Shift+F3)"),
                ),
            ] {
                if ui
                    .add_enabled(!self.query.is_empty(), egui::Button::new(label))
                    .on_hover_text(hint)
                    .clicked()
                {
                    self.direction = Some(forward);
                }
            }
            let response = ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .id(input_id)
                    .hint_text(tr!("Search", "Ara"))
                    .desired_width(235.0)
                    .char_limit(4096),
            );
            if response.changed() {
                self.reset();
            }
            if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                self.direction = Some(!ui.input(|i| i.modifiers.shift));
                response.request_focus();
            }
            if let Some(forward) = self.direction.take() {
                self.begin(ui.ctx(), path, target, forward);
            }
            if self.job.is_some() {
                ui.spinner();
                if ui.button(tr!("Cancel", "İptal")).clicked() {
                    self.reset();
                }
            } else if self.missing {
                let matches = 0;
                ui.weak(tr_format!(
                    [matches],
                    "{matches} matches",
                    "{matches} eşleşme"
                ));
            } else if let Some(err) = &self.error {
                ui.colored_label(ui.visuals().error_fg_color, err);
            }
        });
        let result = self.job.as_ref()?.rx.try_recv();
        match result {
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(err) => self.error = Some(err.to_string()),
            Ok(Err(err)) => self.error = Some(err.to_string()),
            Ok(Ok(None)) => {
                self.missing = true;
                self.highlight = None;
                self.offset = None;
            }
            Ok(Ok(Some(Hit { chunk, offset }))) => {
                self.job = None;
                self.offset = Some(offset);
                let relative = (offset - chunk.start) as usize;
                let start = if chunk.encoding.is_utf8() {
                    relative
                } else {
                    let bytes = chunk.encoding.encode(&chunk.text);
                    chunk.encoding.decode(bytes.get(..relative)?).ok()?.len()
                };
                self.highlight = Some(start..start + self.query.len());
                self.reveal = true;
                ui.ctx().request_repaint();
                return Some(chunk);
            }
        }
        self.job = None;
        ui.ctx().request_repaint();
        None
    }

    pub(super) fn label(&mut self, ui: &mut egui::Ui, chunk: &Chunk, mode: egui::TextWrapMode) {
        let text = &chunk.text;
        let Some(range) = self
            .highlight
            .as_ref()
            .filter(|r| text.get((*r).clone()) == Some(self.query.as_str()))
        else {
            let response = ui.add(
                egui::Label::new(egui::RichText::new(text).monospace())
                    .wrap_mode(mode)
                    .selectable(true),
            );
            crate::app_scroll::scroll_selection(ui, &response);
            return;
        };
        let mut job = egui::text::LayoutJob::default();
        let format = egui::TextFormat {
            font_id: egui::TextStyle::Monospace.resolve(ui.style()),
            color: ui.visuals().text_color(),
            ..Default::default()
        };
        job.append(&text[..range.start], 0.0, format.clone());
        job.append(
            &text[range.clone()],
            0.0,
            egui::TextFormat {
                background: egui::Color32::from_rgb(255, 204, 75),
                color: egui::Color32::BLACK,
                ..format.clone()
            },
        );
        job.append(&text[range.end..], 0.0, format);
        job.wrap.max_width = if mode == egui::TextWrapMode::Wrap {
            ui.available_width()
        } else {
            f32::INFINITY
        };
        let galley = ui.painter().layout_job(job);
        let response = ui.add(egui::Label::new(galley.clone()).selectable(true));
        crate::app_scroll::scroll_selection(ui, &response);
        if std::mem::take(&mut self.reveal) {
            let cursor = egui::text::CCursor::new(text[..range.start].chars().count());
            let rect = galley
                .pos_from_cursor(cursor)
                .translate(response.rect.min.to_vec2());
            ui.scroll_to_rect_animation(
                rect,
                Some(egui::Align::Center),
                egui::style::ScrollAnimation::none(),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::explorer_fs::test_temp_dir;

    #[test]
    fn ctrl_f_replaces_the_previous_large_file_query() {
        let ctx = egui::Context::default();
        let mut search = Search {
            query: "İğne📝".into(),
            ..Default::default()
        };
        search.request(None);
        for events in [vec![], vec![egui::Event::Text("yeni".into())]] {
            let _ = ctx.run(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        search.show(ui, Path::new("sample.log"), 0, 1);
                    });
                },
            );
        }
        assert_eq!(search.query, "yeni");
    }

    #[test]
    fn forward_backward_wrap_and_cross_block_matches() -> io::Result<()> {
        let dir = test_temp_dir("paged-search");
        let path = dir.join("search.log");
        let stop = AtomicBool::new(false);
        for enc in [Encoding::Utf8, Encoding::Little, Encoding::Big] {
            let width = if enc == Encoding::Utf8 { 1 } else { 2 };
            let key = "İğne📝";
            let prefix = "a".repeat((BLOCK as usize - 2) / width);
            let text = format!("{prefix}{key} ... {key}");
            std::fs::write(&path, [enc.bom(), &enc.encode(&text)].concat())?;
            let get = |from, forward| {
                scan(&path, key, from, forward, &stop)?.ok_or_else(|| io::Error::other("no hit"))
            };
            let one = get(0, true)?;
            assert!(one.chunk.text.contains(key));
            let two = get(one.offset + 1, true)?;
            assert!(two.offset > one.offset);
            assert_eq!(get(two.offset + 1, true)?.offset, one.offset);
            assert_eq!(get(two.offset, false)?.offset, one.offset);
            assert_eq!(get(one.offset, false)?.offset, two.offset);
            assert!(scan(&path, "olmayan", 0, true, &stop)?.is_none());
        }
        stop.store(true, Ordering::Relaxed);
        assert!(scan(&path, "a", 0, true, &stop)?.is_none());
        std::fs::remove_dir_all(dir)
    }
}
