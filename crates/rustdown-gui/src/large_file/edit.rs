//! Save one edited page by streaming the two untouched ranges verbatim.
use std::{
    cell::Cell,
    fs::{self, File},
    io::{self, Read, Write as _},
    path::Path,
    sync::{Arc, mpsc},
};

use super::Chunk;
use crate::{
    disk::io::{disk_revision, temp_file_suffix},
    document::TrackedTextBuffer,
    line_ending::EndOfLine,
};
use eframe::egui;

pub(super) fn changed() -> io::Error {
    io::Error::other(tr!(
        "File changed. Copy your edits and refresh.",
        "Dosya değişti. Düzenlediğiniz metni kopyalayıp yenileyin."
    ))
}

fn replace_page(path: &Path, chunk: &Chunk, text: &str) -> io::Result<()> {
    let mut options = File::options();
    options.read(true);
    // Deny concurrent writers while copying. Allow our final rename.
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt as _;
        use windows_sys::Win32::Storage::FileSystem::{FILE_SHARE_DELETE, FILE_SHARE_READ};
        options.share_mode(FILE_SHARE_READ | FILE_SHARE_DELETE);
    }
    let mut source = options.open(path)?;
    if !path.symlink_metadata()?.is_file() || disk_revision(path)? != chunk.revision {
        return Err(changed());
    }
    let tmp = path.with_file_name(format!(".notepaddot-{}.tmp", temp_file_suffix(0)));
    // Coalesce small writes when streaming the two untouched ranges.
    let mut dest = io::BufWriter::with_capacity(1024 * 1024, File::create_new(&tmp)?);
    let result = (|| {
        if io::copy(&mut Read::by_ref(&mut source).take(chunk.start), &mut dest)? != chunk.start {
            return Err(changed());
        }
        let expected = chunk.encoding.encode(&chunk.text);
        let mut original = vec![0; expected.len()];
        source.read_exact(&mut original)?;
        if original != *expected {
            return Err(changed());
        }
        dest.write_all(&chunk.encoding.checked(text)?)?;
        let remaining = chunk.revision.len - chunk.start - expected.len() as u64;
        if io::copy(&mut Read::by_ref(&mut source).take(remaining), &mut dest)? != remaining {
            return Err(changed());
        }
        dest.flush()?;
        dest.get_ref().sync_all()?;
        drop(dest);
        if disk_revision(path)? != chunk.revision {
            return Err(changed());
        }
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

pub(super) struct Edit {
    text: Arc<String>,
    eol: EndOfLine,
    multi: crate::multi::Multi,
    history: crate::edit_history::History,
    pending: Option<mpsc::Receiver<io::Result<()>>>,
    error: Option<String>,
    focus: bool,
}

pub(super) enum Action {
    Stay,
    Cancel,
    Saved,
}

impl Edit {
    pub(super) fn new(chunk: &Chunk) -> Self {
        Self {
            text: Arc::new(chunk.text.clone()),
            multi: crate::multi::Multi::default(),
            history: crate::edit_history::History::default(),
            eol: EndOfLine::detect(&chunk.text).unwrap_or(EndOfLine::NEW_DOCUMENT),
            pending: None,
            error: None,
            focus: true,
        }
    }

    fn save(&mut self, ctx: &egui::Context, path: &Path, chunk: &Chunk) {
        let (tx, rx) = mpsc::channel();
        let repaint = ctx.clone();
        let file = path.to_owned();
        let page = chunk.clone();
        let text = Arc::clone(&self.text);
        self.error = None;
        match std::thread::Builder::new().spawn(move || {
            let _ = tx.send(replace_page(&file, &page, &text));
            repaint.request_repaint();
        }) {
            Ok(_) => self.pending = Some(rx),
            Err(err) => self.error = Some(err.to_string()),
        }
    }

    pub(super) fn show(
        &mut self,
        ctx: &egui::Context,
        path: &Path,
        chunk: &Chunk,
        id: u64,
    ) -> Action {
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(Ok(())) => return Action::Saved,
                Ok(Err(err)) => self.error = Some(err.to_string()),
                Err(mpsc::TryRecvError::Empty) => {}
                Err(err) => self.error = Some(err.to_string()),
            }
            if self.error.is_some() {
                self.pending = None;
            }
        }
        let mut action = Action::Stay;
        crate::dialog::movable(ctx, egui::Id::new(("page_edit", id))).show(ctx, |ui| {
            let size = ctx.content_rect().size();
            ui.set_width((size.x * 0.85).min(1000.0));
            let heading = ui.heading(format!(
                "{} · {}",
                tr!("Edit section", "Bölümü düzenle"),
                chunk.number + 1
            ));
            let mut title_bar = heading.rect;
            title_bar.max.x = ui.max_rect().right();
            crate::dialog::drag_title(ui, title_bar);
            ui.weak(crate::explorer_fs::display_path(path));
            if self.pending.is_some() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(tr!("Saving…", "Kaydediliyor…"));
                });
                return;
            }
            let editor_id = egui::Id::new(("page_text", id, chunk.number, chunk.revision.modified));
            for (lines, modifiers, key) in [
                (false, egui::Modifiers::COMMAND, egui::Key::F2),
                (
                    false,
                    egui::Modifiers::COMMAND.plus(egui::Modifiers::SHIFT),
                    egui::Key::L,
                ),
                (
                    true,
                    egui::Modifiers::ALT.plus(egui::Modifiers::SHIFT),
                    egui::Key::I,
                ),
            ] {
                let shortcut =
                    crate::shortcuts::mapped(ctx, egui::KeyboardShortcut::new(modifiers, key));
                if ui.input_mut(|i| i.consume_shortcut(&shortcut)) {
                    self.multi.select(ctx, editor_id, &self.text, lines);
                }
            }
            self.history
                .apply_keys(ctx, editor_id, &mut self.text, &mut self.multi);
            self.multi.input(
                ctx,
                editor_id,
                &mut self.text,
                self.eol,
                &mut self.history,
                crate::editing::Indent {
                    tabs: false,
                    width: 4,
                },
            );
            let old = self.text.clone();
            if let Some(msg) = self.multi.notice.take() {
                self.error = Some(msg.to_owned());
            }
            let before =
                egui::TextEdit::load_state(ctx, editor_id).and_then(|s| s.cursor.char_range());
            let seq = Cell::new(0);
            let mut buffer = TrackedTextBuffer {
                text: &mut self.text,
                seq: &seq,
                line_ending: self.eol,
            };
            egui::ScrollArea::vertical()
                .animated(!ctx.is_being_dragged(editor_id))
                .max_height(size.y * 0.6)
                .show(ui, |ui| {
                    let mut edit = egui::TextEdit::multiline(&mut buffer)
                        .id(editor_id)
                        .font(egui::TextStyle::Monospace)
                        .desired_rows(15)
                        .desired_width(f32::INFINITY)
                        .show(ui);
                    crate::ui_style::paste::literal(&edit.response);
                    edit.state.clear_undoer();
                    crate::app_scroll::scroll_selection(ui, &edit.response);
                    if edit.response.changed() {
                        self.history.record_input(
                            ctx,
                            &old,
                            before,
                            buffer.text,
                            edit.state.cursor.char_range(),
                        );
                    }
                    self.multi.paint(ui, &edit, buffer.text, before);
                    if std::mem::take(&mut self.focus) {
                        edit.response.request_focus();
                    }
                });
            if let Some(error) = &self.error {
                ui.colored_label(ui.visuals().error_fg_color, error);
            }
            ui.horizontal(|ui| {
                let dirty = *self.text != chunk.text;
                let save = ui
                    .add_enabled(dirty, egui::Button::new(tr!("Save", "Kaydet")))
                    .clicked();
                let cancel = if dirty {
                    tr!("Discard changes", "Değişiklikleri at")
                } else {
                    tr!("Cancel", "İptal")
                };
                if ui.button(cancel).clicked() {
                    action = Action::Cancel;
                } else if dirty
                    && (save
                        || ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::S)))
                {
                    self.save(ctx, path, chunk);
                }
            });
        });
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        explorer_fs::test_temp_dir,
        large_file::{PAGE, read_chunk},
    };

    #[test]
    fn ctrl_s_saves_a_section_of_a_gigabyte_file_in_the_background() -> io::Result<()> {
        use std::io::{Seek as _, SeekFrom};
        use std::time::{Duration, Instant};
        let dir = test_temp_dir("gb-edit");
        let path = dir.join("large.log");
        let size = 1_u64 << 30;
        let mut file = File::create(&path)?;
        file.write_all(b"begin")?;
        file.seek(SeekFrom::Start(size / 2))?;
        file.write_all(&vec![b'm'; PAGE as usize])?;
        file.seek(SeekFrom::Start(size - 3))?;
        file.write_all(b"end")?;
        drop(file);
        let mut app = crate::RustdownApp::default();
        app.open_path(path.clone());
        let number = size / 2 / PAGE;
        let chunk = read_chunk(&path, number)?;
        let mut edit = Edit::new(&chunk);
        Arc::make_mut(&mut edit.text).push_str("yeni");
        let Some(reader) = &mut app.tab_mut().reader else {
            return Err(io::Error::other("missing viewer"));
        };
        reader.target = number;
        reader.current = Some(chunk);
        reader.edit = Some(edit);
        assert!(!app.begin_window_close());
        let ctx = egui::Context::default();
        assert!(crate::ui_style::configure_fonts(&ctx).is_ok());
        let frame = |app: &mut crate::RustdownApp, events| {
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(crate::test_harness::SCREEN),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    app.handle_keyboard_shortcuts(ctx);
                    app.show_content_panels(ctx);
                },
            );
        };
        frame(&mut app, Vec::new());
        frame(
            &mut app,
            vec![egui::Event::Key {
                key: egui::Key::S,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::COMMAND,
            }],
        );
        let start = Instant::now();
        while app.editing_section() {
            let edit = app.tab().reader.as_ref().and_then(|r| r.edit.as_ref());
            assert!(
                edit.is_some_and(|e| e.pending.is_some()),
                "save did not start or failed: {:?}",
                edit.and_then(|e| e.error.as_deref())
            );
            assert!(start.elapsed() < Duration::from_secs(90));
            std::thread::sleep(Duration::from_millis(20));
            frame(&mut app, Vec::new());
        }
        assert_eq!(fs::metadata(&path)?.len(), size + 4);
        assert!(read_chunk(&path, 0)?.text.starts_with("begin"));
        assert!(read_chunk(&path, number + 1)?.text.starts_with("yeni"));
        assert!(read_chunk(&path, u64::MAX)?.text.ends_with("end"));
        fs::remove_dir_all(dir)
    }

    #[test]
    fn utf16_pages_preserve_bom_surrogates_and_line_breaks() -> io::Result<()> {
        let dir = test_temp_dir("reg-pages");
        let path = dir.join("file.reg");
        for enc in [
            crate::encoding::Encoding::Little,
            crate::encoding::Encoding::Big,
        ] {
            let prefix = "a".repeat(PAGE as usize / 2 - 2);
            for tail in ["📝end", "\r\nend"] {
                fs::write(
                    &path,
                    [enc.bom(), &enc.encode(&format!("{prefix}{tail}"))].concat(),
                )?;
                let page = read_chunk(&path, 1)?;
                assert_eq!(page.text, tail);
                assert_eq!(read_chunk(&path, 0)?.text, prefix);
                replace_page(&path, &page, "ğ")?;
                assert_eq!(
                    fs::read(&path)?,
                    [enc.bom(), &enc.encode(&format!("{prefix}ğ"))].concat()
                );
            }
        }
        fs::remove_dir_all(dir)
    }

    #[test]
    fn stream_save_preserves_neighbouring_bytes_and_rejects_stale_edits() -> io::Result<()> {
        let dir = test_temp_dir("edit-large");
        let path = dir.join("log.txt");
        let prefix = "x".repeat(PAGE as usize - 1);
        let middle = "📝".to_owned() + &"y".repeat(PAGE as usize - 4);
        let tail = "\r\nson\n";
        fs::write(&path, format!("{prefix}{middle}{tail}"))?;
        let page = read_chunk(&path, 1)?;
        assert_eq!(page.text, middle);
        replace_page(&path, &page, "yeni bölüm")?;
        let expected = format!("{prefix}yeni bölüm{tail}");
        assert_eq!(fs::read(&path)?, expected.as_bytes());
        assert!(replace_page(&path, &page, "overwrite").is_err());
        assert_eq!(fs::read(&path)?, expected.as_bytes());
        let last = read_chunk(&path, 1)?;
        replace_page(&path, &last, &"a".repeat(PAGE as usize + 10))?;
        let first = read_chunk(&path, 0)?;
        replace_page(&path, &first, "")?;
        assert_eq!(fs::read(&path)?, vec![b'a'; PAGE as usize + 10]);
        assert_eq!(fs::read_dir(&dir)?.count(), 1);
        fs::remove_dir_all(dir)
    }
}
