//! Paged random access for large text files. Never put a page in Document:
//! the save, session and Markdown pipelines must never mistake it for a whole file.
use std::{
    fs::File,
    io::{self, Read as _, Seek as _, SeekFrom},
    path::Path,
    sync::mpsc,
};

use crate::disk::io::{DiskRevision, disk_revision};
use crate::encoding::Encoding;
use eframe::egui;
mod edit;
mod search;

pub(crate) const THRESHOLD: u64 = 8 * 1024 * 1024;
const PAGE: u64 = 32 * 1024;

pub(crate) fn save_as_notice() -> &'static str {
    tr!(
        "File grew too large. Use Save as to keep your edits.",
        "Dosya büyüdü. Değişikliklerinizi Farklı kaydet ile koruyun."
    )
}

#[derive(Clone)]
struct Chunk {
    number: u64,
    revision: DiskRevision,
    encoding: Encoding,
    start: u64,
    text: String,
}

pub(crate) struct Reader {
    pub(crate) saved: bool,
    len: u64,
    target: u64,
    current: Option<Chunk>,
    edit: Option<edit::Edit>,
    pub(crate) search: search::Search,
    pending: Option<(u64, mpsc::Receiver<io::Result<Chunk>>)>,
    error: Option<io::Error>,
}

// Both neighbours make the same choice at a seam. Move back at most three
// bytes for a UTF-8 scalar, or one for a Windows line break.
fn boundary(bytes: &[u8], mut at: usize) -> usize {
    if at == bytes.len() {
        return at;
    }
    if at > 0 && bytes[at] == b'\n' && bytes[at - 1] == b'\r' {
        return at - 1;
    }
    let limit = at.saturating_sub(3);
    while at > limit && bytes[at] & 0xc0 == 0x80 {
        at -= 1;
    }
    at
}

fn read_chunk(path: &Path, number: u64) -> io::Result<Chunk> {
    read_through(path, number, 0)
}
fn read_through(path: &Path, number: u64, through: u64) -> io::Result<Chunk> {
    let revision = disk_revision(path)?;
    let mut file = File::open(path)?;
    let len = revision.len;
    let number = number.min(len.saturating_sub(1) / PAGE);
    let offset = number * PAGE;
    let encoding = Encoding::sample(path, &mut file)?;
    let start = offset.saturating_sub(4);
    let end = offset.saturating_add(PAGE).max(through).min(len);
    let stop = end.saturating_add(4).min(len);
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = vec![0; (stop - start) as usize];
    file.read_exact(&mut bytes)?;
    let split = |at: u64| {
        let index = (at - start) as usize;
        if encoding.is_utf8() {
            boundary(&bytes, index)
        } else {
            encoding.boundary(&bytes, index)
        }
    };
    let from = if offset == 0 {
        encoding.bom().len()
    } else {
        split(offset)
    };
    let to = split(end);
    let text = encoding.decode(&bytes[from..to])?;
    if disk_revision(path)? != revision {
        return Err(edit::changed());
    }
    Ok(Chunk {
        number,
        revision,
        encoding,
        start: start + from as u64,
        text,
    })
}

impl Reader {
    pub(crate) fn new(len: u64) -> Self {
        Self {
            len,
            saved: false,
            target: 0,
            current: None,
            edit: None,
            search: search::Search::default(),
            pending: None,
            error: None,
        }
    }

    pub(crate) const fn editing(&self) -> bool {
        self.edit.is_some()
    }

    fn poll(&mut self, ctx: &egui::Context, path: &Path) {
        if let Some((requested, rx)) = &self.pending {
            let result = match rx.try_recv() {
                Ok(result) => result,
                Err(mpsc::TryRecvError::Empty) => return,
                Err(err) => Err(io::Error::other(err)),
            };
            if *requested == self.target {
                match result {
                    Ok(chunk) => {
                        self.len = chunk.revision.len;
                        self.target = chunk.number;
                        self.current = Some(chunk);
                    }
                    Err(err) => self.error = Some(err),
                }
            }
            self.pending = None;
        }
        if self.error.is_some()
            || self
                .current
                .as_ref()
                .is_some_and(|c| c.number == self.target)
        {
            return;
        }
        let number = self.target;
        let (tx, rx) = mpsc::channel();
        let repaint = ctx.clone();
        let path = path.to_owned();
        match std::thread::Builder::new().spawn(move || {
            let _ = tx.send(read_chunk(&path, number));
            repaint.request_repaint();
        }) {
            Ok(_) => self.pending = Some((number, rx)),
            Err(err) => self.error = Some(err),
        }
    }

    pub(crate) fn show(&mut self, ui: &mut egui::Ui, path: &Path, id: u64, wrap: bool) {
        if let (Some(edit), Some(chunk)) = (&mut self.edit, &self.current) {
            match edit.show(ui.ctx(), path, chunk, id) {
                edit::Action::Stay => {}
                edit::Action::Cancel => self.edit = None,
                edit::Action::Saved => {
                    self.saved = true;
                    self.edit = None;
                    self.search.reset();
                    self.current = None;
                    self.error = None;
                }
            }
            if self.edit.is_none() {
                ui.ctx().request_repaint();
            }
            return;
        }
        let pages = self.len.div_ceil(PAGE).max(1);
        let mut page = self.target + 1;
        ui.horizontal_wrapped(|ui| {
            ui.strong(tr!("Large file", "Büyük dosya"));
            ui.weak(format!("{:.1} MiB", self.len as f64 / 1_048_576.0));
            if ui.add_enabled(page > 1, egui::Button::new("|<")).clicked() {
                page = 1;
            }
            if ui.add_enabled(page > 1, egui::Button::new("<")).clicked() {
                page -= 1;
            }
            ui.add(egui::Slider::new(&mut page, 1..=pages).integer());
            ui.label(format!("/ {pages}"));
            if ui
                .add_enabled(page < pages, egui::Button::new(">"))
                .clicked()
            {
                page += 1;
            }
            if ui
                .add_enabled(page < pages, egui::Button::new(">|"))
                .clicked()
            {
                page = pages;
            }
            if let Some(chunk) = &self.current
                && chunk.number + 1 == page
                && self.error.is_none()
                && self.pending.is_none()
                && ui.button(tr!("Edit section", "Bölümü düzenle")).clicked()
            {
                self.search.reset();
                self.edit = Some(edit::Edit::new(chunk));
                ui.ctx().request_repaint();
            }
            if ui.button(tr!("Refresh", "Yenile")).clicked() {
                self.search.reset();
                self.current = None;
                self.error = None;
            }
        });
        if page != self.target + 1 {
            self.search.reset();
            self.target = page - 1;
            self.error = None;
        }
        if let Some(hit) = self.search.show(ui, path, self.target, id) {
            self.target = hit.number;
            self.len = hit.revision.len;
            self.current = Some(hit);
            self.error = None;
            self.pending = None;
        }
        self.poll(ui.ctx(), path);
        ui.separator();
        if let Some(err) = &self.error {
            ui.colored_label(ui.visuals().error_fg_color, err.to_string());
        } else if let Some(chunk) = &self.current
            && chunk.number == self.target
        {
            let area = if wrap {
                egui::ScrollArea::vertical()
            } else {
                egui::ScrollArea::both()
            };
            area.id_salt(("large_file", id, chunk.number))
                .animated(ui.ctx().dragged_id().is_none())
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let mode = if wrap {
                        egui::TextWrapMode::Wrap
                    } else {
                        egui::TextWrapMode::Extend
                    };
                    self.search.label(ui, chunk, mode);
                });
        } else {
            ui.spinner();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{RustdownApp, commands::AppCommand, explorer_fs::test_temp_dir};
    use std::io::Write as _;

    #[test]
    fn seams_keep_utf8_and_windows_line_breaks_intact() -> io::Result<()> {
        let dir = test_temp_dir("page-seams");
        let path = dir.join("utf8.txt");
        for (tail, width) in [
            ("📝son", 1),
            ("📝son", 2),
            ("📝son", 3),
            ("ğü", 1),
            ("\r\nson", 1),
        ] {
            let original = "x".repeat(PAGE as usize - width) + tail;
            std::fs::write(&path, &original)?;
            let left = read_chunk(&path, 0)?;
            let right = read_chunk(&path, 1)?;
            assert_eq!(right.text, tail);
            assert_eq!(left.text + &right.text, original);
        }
        std::fs::remove_dir_all(dir)
    }

    #[test]
    fn external_growth_does_not_overwrite_local_edits_or_the_file() -> io::Result<()> {
        let dir = test_temp_dir("grown-log");
        let path = dir.join("log.txt");
        std::fs::write(&path, "start")?;
        let mut clean = crate::tab::Tab::from_path(path.clone())?;
        let mut dirty = crate::tab::Tab::from_path(path.clone())?;
        dirty.doc.text = std::sync::Arc::new("my edits".to_owned());
        dirty.note_text_changed(false);
        File::create(&path)?.set_len(THRESHOLD)?;
        assert!(!dirty.save_doc(false));
        assert_eq!(dirty.doc.text.as_str(), "my edits");
        assert_eq!(std::fs::metadata(&path)?.len(), THRESHOLD);
        let now = std::time::Instant::now();
        clean.disk.pending_reload_at = Some(now);
        let ctx = egui::Context::default();
        while clean.reader.is_none() && now.elapsed().as_secs() < 10 {
            clean.tick_disk_sync(&ctx);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(clean.reader.is_some());
        assert!(clean.doc.text.is_empty());
        drop(clean);
        std::fs::remove_dir_all(dir)
    }

    #[test]
    fn gigabyte_file_opens_without_loading_or_overwriting_the_document() -> io::Result<()> {
        let dir = test_temp_dir("gigabyte");
        let path = dir.join("test.log");
        let size = 1_u64 << 30;
        let mut file = File::create(&path)?;
        file.write_all(&vec![b'a'; PAGE as usize])?;
        file.seek(SeekFrom::Start(size / 2))?;
        file.write_all(b"middle")?;
        file.seek(SeekFrom::Start(size - 3))?;
        file.write_all(b"end")?;
        drop(file);
        let mut app = RustdownApp::default();
        app.open_from_explorer(path.clone());
        assert!(app.tab().reader.is_some());
        assert!(app.tab().doc.text.is_empty());
        let ctx = egui::Context::default();
        app.tick_disk_sync(&ctx);
        app.execute(AppCommand::Duplicate, &ctx);
        app.execute(AppCommand::Save, &ctx);
        assert!(!app.tab_mut().save_doc(false));
        assert!(!app.tab().doc.dirty);
        assert_eq!(std::fs::metadata(&path)?.len(), size);
        // Let the real viewer open the page on a worker and paint the first frame.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        assert!(crate::ui_style::configure_fonts(&ctx).is_ok());
        loop {
            let output = ctx.run(
                egui::RawInput {
                    screen_rect: Some(crate::test_harness::SCREEN),
                    ..Default::default()
                },
                |ctx| app.show_content_panels(ctx),
            );
            if app
                .tab()
                .reader
                .as_ref()
                .is_some_and(|r| r.current.is_some())
            {
                assert!(
                    crate::test_harness::find_text(&output, &"a".repeat(PAGE as usize)).is_some()
                );
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "reader did not paint the first page"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(read_chunk(&path, 0)?.text.len(), PAGE as usize);
        assert!(
            read_chunk(&path, size / 2 / PAGE)?
                .text
                .starts_with("middle")
        );
        assert!(read_chunk(&path, u64::MAX)?.text.ends_with("end"));
        std::fs::write(&path, "short")?;
        assert_eq!(read_chunk(&path, 200)?.text, "short");
        std::fs::remove_dir_all(dir)
    }
}
