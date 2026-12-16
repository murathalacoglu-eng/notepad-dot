//! Read-only remote downloads. Decode visible pages here and hand off audio/video
//! to the system player only on an explicit open or play action.
use super::{Arc, Path, Result, err};
use egui::{ColorImage, TextureHandle};
use std::sync::mpsc;

pub(super) fn supported(path: &Path) -> bool {
    // SVG is editable XML. Do not interpret active markup or follow linked resources.
    crate::explorer::viewer_file(path)
        && !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("svg") || ext.eq_ignore_ascii_case("svgz"))
}

struct Frame {
    image: ColorImage,
    count: u32,
}

fn render(
    path: &Path,
    page: u32,
    limit: u32,
) -> std::result::Result<Frame, Box<dyn std::error::Error>> {
    use image::{ImageDecoder, ImageReader};
    if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
    {
        return pdf_page(path, page, limit.min(2400));
    }
    // Probe the header before allocating a pixel buffer. Keep the original bytes
    // on disk for Save local copy, including the other frames of animated GIFs.
    let mut src = ImageReader::open(path)?.with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(256 * 1024 * 1024);
    src.limits(limits);
    let mut decoder = src.into_decoder()?;
    let (w, h) = decoder.dimensions();
    if w == 0
        || h == 0
        || u64::from(w) * u64::from(h) > 48_000_000
        || decoder.total_bytes() > 256 * 1024 * 1024
    {
        return Err(format!("{w} × {h} px").into());
    }
    let orientation = decoder.orientation()?;
    let mut bitmap = image::DynamicImage::from_decoder(decoder)?;
    bitmap.apply_orientation(orientation);
    if w.max(h) > limit {
        bitmap = bitmap.thumbnail(limit, limit);
    }
    let data = bitmap.into_rgba8();
    let dims = [data.width() as usize, data.height() as usize];
    Ok(Frame {
        image: ColorImage::from_rgba_unmultiplied(dims, &data),
        count: 1,
    })
}

// CPU rasterization avoids a browser, an external viewer and the system PDF
// renderer's GPU device. Never execute embedded actions or open hyperlinks.
fn pdf_page(
    path: &Path,
    page: u32,
    limit: u32,
) -> std::result::Result<Frame, Box<dyn std::error::Error>> {
    use hayro::{
        PixmapSettings, RenderCache, RenderSettings, hayro_interpret::InterpreterSettings,
        hayro_syntax::Pdf,
    };
    if path.metadata()?.len() > 128 * 1024 * 1024 {
        return Err("PDF > 128 MiB".into());
    }
    let pdf = Pdf::new(std::fs::read(path)?)?;
    let pages = pdf.pages();
    let count = u32::try_from(pages.len())?;
    let sheet = pages.get(page as usize).ok_or("PDF")?;
    let (w, h) = sheet.render_dimensions();
    let scale = limit as f32 / w.max(h);
    if !(scale.is_finite() && scale > 0. && w * scale >= 1. && h * scale >= 1.) {
        return Err("PDF".into());
    }
    let bitmap = hayro::render(
        sheet,
        &RenderCache::new(),
        &InterpreterSettings::default(),
        &RenderSettings::default(),
        &PixmapSettings {
            x_scale: scale,
            y_scale: scale,
            bg_color: hayro::vello_cpu::color::palette::css::WHITE,
        },
    );
    let dims = [usize::from(bitmap.width()), usize::from(bitmap.height())];
    Ok(Frame {
        image: ColorImage::from_rgba_premultiplied(dims, bitmap.data_as_u8_slice()),
        count,
    })
}

#[derive(Default)]
pub(crate) struct Viewer {
    page: u32,
    count: u32,
    pending: Option<mpsc::Receiver<Result<Frame>>>,
    texture: Option<TextureHandle>,
    error: Option<String>,
    zoom: Option<f32>,
    fit: f32,
}
impl Viewer {
    pub(super) fn play_if_media(&mut self, path: &Path) {
        if !crate::explorer::playable_file(path) {
            return;
        }
        self.error = None;
        #[cfg(all(windows, not(test)))]
        if let Err(error) = crate::win_ffi::shell_open(&crate::explorer_fs::display_path(path)) {
            self.error = Some(error.to_string());
        }
    }

    fn playback_panel(&mut self, ui: &mut egui::Ui, path: &Path, remote_path: &str) {
        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() * 0.25).min(120.));
            ui.heading(remote_path.rsplit('/').next().unwrap_or(remote_path));
            ui.weak(tr!("Read only", "Salt okunur"));
            ui.add_space(10.);
            if ui
                .button(tr!("Play in Windows", "Windows’ta oynat"))
                .clicked()
            {
                self.play_if_media(path);
            }
            ui.add_space(8.);
            ui.label(tr!(
                "Keep this tab open during playback.",
                "Oynatma sırasında bu sekmeyi açık tutun."
            ));
            if let Some(error) = &self.error {
                ui.colored_label(ui.visuals().error_fg_color, error);
            }
        });
    }

    pub(crate) fn adjust(&mut self, factor: f32) {
        self.zoom = if factor == 0. {
            None
        } else {
            Some((self.zoom.unwrap_or(self.fit) * factor).clamp(0.025, 8.))
        };
    }

    fn load(&mut self, ctx: &egui::Context, path: &Path, folder: &Arc<tempfile::TempDir>) {
        let (send, recv) = mpsc::channel();
        let path = path.to_owned();
        let owner = folder.clone();
        let context = ctx.clone();
        let limit = ctx.input(|i| i.max_texture_side.clamp(1, 3072) as u32);
        let page = self.page;
        let worker = std::thread::Builder::new()
            .name("remote-preview".into())
            .stack_size(8 * 1024 * 1024)
            .spawn(move || {
                let result = render(&path, page, limit).map_err(err);
                // Keep the download alive if its tab closes during decoding.
                drop(owner);
                let _ = send.send(result);
                context.request_repaint();
            });
        match worker {
            Ok(_) => self.pending = Some(recv),
            Err(e) => self.error = Some(err(e)),
        }
    }

    pub(crate) fn show(
        &mut self,
        ui: &mut egui::Ui,
        path: &Path,
        folder: &Arc<tempfile::TempDir>,
        remote_path: &str,
        id: crate::tab::TabId,
    ) {
        if crate::explorer::playable_file(path) {
            self.playback_panel(ui, path, remote_path);
            return;
        }
        if let Some(recv) = &self.pending {
            let result = match recv.try_recv() {
                Ok(r) => Some(r),
                Err(mpsc::TryRecvError::Disconnected) => {
                    Some(Err(tr!("Preview", "Önizleme").to_owned()))
                }
                Err(mpsc::TryRecvError::Empty) => None,
            };
            if let Some(result) = result {
                self.pending = None;
                match result {
                    Ok(frame) => {
                        self.count = frame.count;
                        self.texture = Some(ui.ctx().load_texture(
                            format!("remote-{id}-{}", self.page),
                            frame.image,
                            egui::TextureOptions::LINEAR,
                        ));
                    }
                    Err(e) => self.error = Some(e),
                }
            }
        }
        if let Some(tex) = &self.texture {
            let available = ui.available_size() - egui::vec2(22., 60.);
            let size = tex.size_vec2();
            self.fit = (available.x / size.x)
                .min(available.y / size.y)
                .clamp(0.025, 1.);
        }
        let old = self.page;
        ui.horizontal_wrapped(|ui| {
            ui.strong(tr!("Preview", "Önizleme"));
            ui.weak(tr!("Read only", "Salt okunur"));
            if self.count > 1 {
                ui.separator();
                ui.add_enabled_ui(self.pending.is_none(), |ui| {
                    if ui
                        .add_enabled(self.page > 0, egui::Button::new("‹"))
                        .on_hover_text(tr!("Previous page", "Önceki sayfa"))
                        .clicked()
                    {
                        self.page = self.page.saturating_sub(1);
                    }
                    let mut current = self.page + 1;
                    if ui
                        .add(egui::DragValue::new(&mut current).range(1..=self.count))
                        .changed()
                    {
                        self.page = current.saturating_sub(1);
                    }
                    ui.label(format!("/ {}", self.count));
                    if ui
                        .add_enabled(self.page + 1 < self.count, egui::Button::new("›"))
                        .on_hover_text(tr!("Next page", "Sonraki sayfa"))
                        .clicked()
                    {
                        self.page += 1;
                    }
                });
            }
            if self.texture.is_some() {
                ui.separator();
                if ui
                    .button("−")
                    .on_hover_text(tr!("Zoom out", "Uzaklaştır"))
                    .clicked()
                {
                    self.adjust(0.8);
                }
                if ui
                    .button(format!("{:.0}%", 100. * self.zoom.unwrap_or(self.fit)))
                    .on_hover_text("100%")
                    .clicked()
                {
                    self.zoom = Some(1.);
                }
                if ui
                    .button("+")
                    .on_hover_text(tr!("Zoom in", "Yakınlaştır"))
                    .clicked()
                {
                    self.adjust(1.25);
                }
                if ui
                    .selectable_label(
                        self.zoom.is_none(),
                        tr!("Fit to window", "Pencereye sığdır"),
                    )
                    .clicked()
                {
                    self.adjust(0.);
                }
            }
        });
        ui.separator();
        if old != self.page {
            self.texture = None;
            self.error = None;
        }
        if let Some(err) = &self.error {
            ui.colored_label(
                ui.visuals().error_fg_color,
                tr_format!([err], "Open failed: {err}", "Açılamadı: {err}"),
            );
            if ui.button(tr!("Retry", "Yeniden dene")).clicked() {
                self.error = None;
                ui.ctx().request_repaint();
            }
        } else if let Some(tex) = &self.texture {
            let size = tex.size_vec2() * self.zoom.unwrap_or(self.fit);
            egui::ScrollArea::both()
                .id_salt(("remote-view", id, self.page))
                .auto_shrink([false; 2])
                .show(ui, |ui| {
                    let area = ui.available_size().max(size);
                    let (r, _) = ui.allocate_exact_size(area, egui::Sense::hover());
                    let dest = egui::Rect::from_center_size(r.center(), size);
                    egui::Image::new((tex.id(), size)).paint_at(ui, dest);
                });
        } else {
            if self.pending.is_none() {
                self.load(ui.ctx(), path, folder);
            }
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(tr!("Loading…", "Yükleniyor…"));
            });
        }
    }
}

#[cfg(test)]
pub(super) fn sample_pdf() -> String {
    use std::fmt::Write as _;
    let mut pdf = String::from("%PDF-1.4\n");
    let mut offsets = vec![];
    for (i, obj) in [
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Count 2 /Kids [3 0 R 4 0 R] >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 120 240] /Resources << >> /Contents 5 0 R >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 240 120] /Resources << >> /Contents 5 0 R >>",
        "<< /Length 23 >>\nstream\n0 0 1 rg 0 0 90 90 re f\nendstream",
    ]
    .iter()
    .enumerate()
    {
        offsets.push(pdf.len());
        let _ = writeln!(pdf, "{} 0 obj\n{obj}\nendobj", i + 1);
    }
    let start = pdf.len();
    pdf.push_str("xref\n0 6\n0000000000 65535 f \n");
    for offset in offsets {
        let _ = writeln!(pdf, "{offset:010} 00000 n ");
    }
    let _ = writeln!(
        pdf,
        "trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{start}\n%%EOF"
    );
    pdf
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preview_worker_and_pdf_navigation() -> std::result::Result<(), Box<dyn std::error::Error>> {
        use crate::test_harness::{Harness, find_text};
        let folder = Arc::new(tempfile::tempdir()?);
        let path = folder.path().join("örnek.pdf");
        std::fs::write(&path, sample_pdf())?;
        let driver = Harness::new();
        let mut viewer = Viewer::default();
        let draw = |viewer: &mut Viewer, events| {
            let mut raw = crate::diagnostics::diagnostics_raw_input();
            raw.events = events;
            raw.max_texture_side = Some(1024);
            driver.ctx.run(raw, |ctx| {
                egui::CentralPanel::default()
                    .show(ctx, |ui| viewer.show(ui, &path, &folder, "/örnek.pdf", 1));
            })
        };
        for page in 0..2 {
            let start = std::time::Instant::now();
            while viewer.texture.is_none() && start.elapsed().as_secs() < 10 {
                let _ = draw(&mut viewer, vec![]);
                if let Some(ref e) = viewer.error {
                    return Err(e.clone().into());
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            assert_eq!(viewer.page, page);
            let size = viewer.texture.as_ref().ok_or("no texture")?.size();
            assert_eq!(size[0] < size[1], page == 0);
            if page == 0 {
                let output = draw(&mut viewer, vec![]);
                let pos = find_text(&output, "›")
                    .ok_or("missing page button")?
                    .center();
                for pressed in [true, false] {
                    let _ = draw(
                        &mut viewer,
                        vec![
                            egui::Event::PointerMoved(pos),
                            egui::Event::PointerButton {
                                pos,
                                button: egui::PointerButton::Primary,
                                pressed,
                                modifiers: egui::Modifiers::NONE,
                            },
                        ],
                    );
                }
            }
        }
        Ok(())
    }
    #[test]
    fn playback_shows_remote_name_without_image_decoding()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        use crate::test_harness::{Harness, find_text};
        let folder = Arc::new(tempfile::tempdir()?);
        let driver = Harness::new();
        for ext in ["MP3", "mp4", "wav", "mkv", "m4a", "webm", "flac", "ogg"] {
            let path = folder.path().join(format!("document.{ext}"));
            assert!(supported(&path));
            let name = format!("örnek.{ext}");
            let remote_path = format!("/assets/{name}");
            let mut viewer = Viewer::default();
            let output = driver
                .ctx
                .run(crate::diagnostics::diagnostics_raw_input(), |ctx| {
                    egui::CentralPanel::default()
                        .show(ctx, |ui| viewer.show(ui, &path, &folder, &remote_path, 1));
                });
            assert!(find_text(&output, &name).is_some());
            assert!(viewer.texture.is_none() && viewer.pending.is_none() && viewer.error.is_none());
        }
        Ok(())
    }
    #[test]
    fn preview_raster_formats() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let folder = tempfile::tempdir()?;
        for ext in ["jpg", "webp", "gif", "tiff", "bmp", "ico"] {
            let path = folder.path().join(format!("sample.{ext}"));
            let buffer = image::DynamicImage::new_rgba8(32, 32);
            if ext == "jpg" {
                buffer.to_rgb8().save(&path)?;
            } else {
                buffer.save(&path)?;
            }
            let frame = render(&path, 0, 256)?;
            assert_eq!(frame.image.size, [32, 32]);
        }
        Ok(())
    }
    #[test]
    fn preview_real_png_and_two_pdf_pages() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("örnek.PDF");
        std::fs::write(&path, sample_pdf())?;
        assert!(supported(&path));
        let a = render(&path, 0, 400)?;
        assert_eq!(a.count, 2);
        assert_eq!(a.image.size, [200, 400]);
        assert!(a.image.pixels.iter().any(|p| p.b() > 200 && p.r() < 80));
        let b = render(&path, 1, 400)?;
        assert_eq!(b.image.size, [400, 200]);
        assert!(render(&path, 2, 400).is_err());
        let path = dir.path().join("logo.PNG");
        std::fs::write(&path, include_bytes!("../../../../assets/icon.png"))?;
        let img = render(&path, 0, 120)?;
        assert_eq!(img.image.size, [120, 120]);
        assert_eq!(img.count, 1);
        std::fs::write(&path, b"broken")?;
        assert!(render(&path, 0, 120).is_err());
        assert!(!supported(Path::new("example.php")));
        Ok(())
    }
}
