use super::{
    super::{clipboard, ocr::Pixels, window},
    model::Action,
    surface::Surface,
};
use crate::desktop_tools::Capture;
use std::{
    cell::RefCell,
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::mpsc,
};
use windows_sys::Win32::{
    Foundation::GlobalFree,
    Graphics::Gdi::{
        BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteDC, GetDeviceCaps, HALFTONE, HORZRES,
        SRCCOPY, SetStretchBltMode, StretchDIBits, VERTRES,
    },
    Storage::Xps::{AbortDoc, DOCINFOW, EndDoc, EndPage, StartDocW, StartPage},
    System::Ole::CF_DIB,
    UI::Controls::Dialogs::{PD_NOPAGENUMS, PD_NOSELECTION, PD_RETURNDC, PRINTDLGW, PrintDlgW},
};
use zeroize::Zeroizing;

pub(super) fn dib(p: &Pixels, dpi: i32) -> Zeroizing<Vec<u8>> {
    let mut out = Zeroizing::new(vec![0; 40]);
    let density = pixels_per_meter(dpi);
    for (offset, value) in [
        (0, 40),
        (4, p.width),
        (8, p.height),
        (12, 0x0020_0001),
        (20, p.width * p.height * 4),
        (24, density),
        (28, density),
    ] {
        out[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    out.reserve(p.data.len());
    for row in p.data.chunks_exact(p.width as usize * 4).rev() {
        out.extend_from_slice(row);
    }
    for byte in out[43..].iter_mut().step_by(4) {
        *byte = 255;
    }
    out
}
const fn pixels_per_meter(dpi: i32) -> i32 {
    (dpi * 10_000 + 127) / 254
}
fn copy(p: &Pixels, dpi: i32) {
    let bitmap = dib(p, dpi);
    let png = crate::win_ffi::clipboard_format("PNG");
    let encoded = encode_png(p, Some(dpi)).ok().map(Zeroizing::new);
    let copied = if let Some(bytes) = encoded {
        clipboard::publish_formats(&[(png, &bytes), (u32::from(CF_DIB), &bitmap)])
    } else {
        clipboard::publish(u32::from(CF_DIB), &bitmap)
    };
    if copied {
        window::notice(&format!(
            "Panoya kopyalandı  ·  {} × {} px",
            p.width, p.height
        ));
    } else {
        window::notice("Pano meşgul. Görüntü kopyalanamadı.");
    }
}

pub(super) fn qr(p: &Pixels) -> Result<String, String> {
    let gray = Zeroizing::new(
        p.data
            .chunks_exact(4)
            .map(|c| {
                ((u32::from(c[0]) * 29 + u32::from(c[1]) * 150 + u32::from(c[2]) * 77) / 256) as u8
            })
            .collect::<Vec<_>>(),
    );
    let mut scanner = quircs::Quirc::default();
    let codes: Vec<String> = scanner
        .identify(p.width as usize, p.height as usize, &gray)
        .flatten()
        .filter_map(|code| String::from_utf8(code.decode().ok()?.payload).ok())
        .filter(|s| !s.is_empty() && !s.contains('\0'))
        .collect();
    if codes.is_empty() {
        return Err("QR kodu okunamadı.".into());
    }
    Ok(codes.join("\r\n"))
}
// Keep text and colored edges at full chroma resolution. Optimized Huffman
// tables change how the quantized coefficients are stored, not their values.
pub(super) fn encode_jpg(p: &Pixels, quality: u8, optimize: bool) -> io::Result<Vec<u8>> {
    use jpeg_encoder::{ColorType, Encoder, SamplingFactor};
    let width = u16::try_from(p.width).map_err(io::Error::other)?;
    let height = u16::try_from(p.height).map_err(io::Error::other)?;
    let mut bytes = Vec::new();
    let mut encoder = Encoder::new(&mut bytes, quality);
    encoder.set_sampling_factor(SamplingFactor::F_1_1);
    encoder.set_optimized_huffman_tables(optimize);
    encoder
        .encode(&p.data, width, height, ColorType::Bgra)
        .map_err(io::Error::other)?;
    Ok(bytes)
}

pub(super) fn encode_png(p: &Pixels, dpi: Option<i32>) -> io::Result<Vec<u8>> {
    let rgb = Zeroizing::new(
        p.data
            .chunks_exact(4)
            .flat_map(|c| [c[2], c[1], c[0]])
            .collect::<Vec<_>>(),
    );
    let mut bytes = Vec::new();
    let mut enc = png::Encoder::new(&mut bytes, p.width as u32, p.height as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    if let Some(d) = dpi {
        let density = pixels_per_meter(d).cast_unsigned();
        enc.set_pixel_dims(Some(png::PixelDimensions {
            xppu: density,
            yppu: density,
            unit: png::Unit::Meter,
        }));
        enc.set_compression(png::Compression::Fast);
        enc.set_filter(png::Filter::Sub);
    }
    let mut writer = enc.write_header().map_err(io::Error::other)?;
    writer.write_image_data(&rgb).map_err(io::Error::other)?;
    writer.finish().map_err(io::Error::other)?;
    Ok(bytes)
}

fn optimized_png(p: &Pixels) -> io::Result<Zeroizing<Vec<u8>>> {
    // The file worker can try different filters, palettes and bit depths.
    // Leave immediate clipboard copies on the fast path.
    let original = Zeroizing::new(encode_png(p, None)?);
    let options = oxipng::Options {
        timeout: Some(std::time::Duration::from_secs(2)),
        ..oxipng::Options::default()
    };
    match oxipng::optimize_from_memory(&original, &options) {
        Ok(smaller) if smaller.len() < original.len() => Ok(Zeroizing::new(smaller)),
        _ => Ok(original),
    }
}
fn filename(jpeg: bool) -> String {
    let t = crate::edit_ops::now_local();
    let ext = if jpeg { "jpg" } else { "png" };
    format!(
        "Ekran-{:04}{:02}{:02}-{:02}{:02}.{ext}",
        t.year, t.month, t.day, t.hour, t.minute
    )
}
pub(super) fn save(p: &Pixels, settings: &Capture, chosen: Option<&Path>) -> io::Result<PathBuf> {
    let jpeg = chosen.map_or(settings.jpeg, |path| {
        path.extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("jpg") || x.eq_ignore_ascii_case("jpeg"))
    });
    let data = if jpeg {
        Zeroizing::new(encode_jpg(p, settings.quality, true)?)
    } else {
        optimized_png(p)?
    };
    if let Some(path) = chosen {
        fs::write(path, &data)?;
        return Ok(path.to_owned());
    }
    if !settings.folder.is_dir() {
        return Err(io::Error::other("Kayıt klasörü bulunamadı"));
    }
    let name = filename(jpeg);
    let (base, ext) = name
        .rsplit_once('.')
        .ok_or_else(|| io::Error::other("Dosya adı"))?;
    for i in 0..10000 {
        let path = if i == 0 {
            settings.folder.join(&name)
        } else {
            settings.folder.join(format!("{base}-{i}.{ext}"))
        };
        match File::create_new(&path) {
            Ok(mut file) => {
                file.write_all(&data)?;
                return Ok(path);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => (),
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::other("Kayıt adı bulunamadı"))
}

#[allow(unsafe_code)]
fn print(p: &Pixels) -> bool {
    let mut dialog = PRINTDLGW {
        lStructSize: std::mem::size_of::<PRINTDLGW>() as u32,
        Flags: PD_RETURNDC | PD_NOSELECTION | PD_NOPAGENUMS,
        nCopies: 1,
        ..Default::default()
    };
    let name = crate::win_ffi::wide("Notepad. · Ekran görüntüsü");
    let doc = DOCINFOW {
        cbSize: i32::try_from(std::mem::size_of::<DOCINFOW>()).unwrap_or_default(),
        lpszDocName: name.as_ptr(),
        ..Default::default()
    };
    let bitmap = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: 40,
            biWidth: p.width,
            biHeight: -p.height,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    // SAFETY: modal dialog runs on the UI thread. The immutable top-down DIB and
    // document title live until printing ends. The dialog handles are ours to free.
    unsafe {
        let accepted = PrintDlgW(&raw mut dialog) != 0;
        if !dialog.hDevMode.is_null() {
            GlobalFree(dialog.hDevMode);
        }
        if !dialog.hDevNames.is_null() {
            GlobalFree(dialog.hDevNames);
        }
        let dc = dialog.hDC;
        if !accepted || dc.is_null() {
            return !accepted;
        }
        let w = GetDeviceCaps(dc, HORZRES.cast_signed());
        let h = GetDeviceCaps(dc, VERTRES.cast_signed());
        let ratio = (f64::from(w) / f64::from(p.width)).min(f64::from(h) / f64::from(p.height));
        let dw = (f64::from(p.width) * ratio) as i32;
        let dh = (f64::from(p.height) * ratio) as i32;
        let mut ok = StartDocW(dc, &raw const doc) > 0;
        if ok {
            SetStretchBltMode(dc, HALFTONE);
            ok = StartPage(dc) > 0
                && StretchDIBits(
                    dc,
                    (w - dw) / 2,
                    (h - dh) / 2,
                    dw,
                    dh,
                    0,
                    0,
                    p.width,
                    p.height,
                    p.data.as_ptr().cast(),
                    &raw const bitmap,
                    DIB_RGB_COLORS,
                    SRCCOPY,
                ) > 0
                && EndPage(dc) > 0;
            if ok {
                ok = EndDoc(dc) > 0;
            } else {
                AbortDoc(dc);
            }
        }
        DeleteDC(dc);
        ok
    }
}

enum Done {
    Code(String),
    Saved(String),
}
type Receiver = mpsc::Receiver<Result<Done, String>>;
thread_local! {static WORK:RefCell<Option<Receiver>>=const{RefCell::new(None)};}
pub(super) fn busy() -> bool {
    WORK.with_borrow(Option::is_some)
}
pub(in crate::win_ffi::desktop) fn finish() {
    let Some(rx) = WORK.take() else {
        return;
    };
    match rx.try_recv() {
        Ok(Ok(Done::Code(s))) => clipboard::copy(&s, "QR metni kopyalandı."),
        Ok(Ok(Done::Saved(s))) => {
            if !s.is_empty() {
                window::notice(&s);
            }
        }
        Ok(Err(s)) => window::notice(&s),
        Err(mpsc::TryRecvError::Empty) => {
            WORK.set(Some(rx));
            return;
        }
        Err(mpsc::TryRecvError::Disconnected) => window::notice("Görüntü işlenemedi."),
    }
    super::super::cancel_timer(super::super::SHOT_TIMER);
}
pub(super) fn send(out: Surface, action: Action, settings: Capture, dpi: i32) {
    let Some(p) = out.pixels() else {
        window::notice("Görüntü okunamadı.");
        return;
    };
    drop(out);
    let mut path = None;
    match action {
        Action::Copy => return copy(&p, dpi),
        Action::Ocr => {
            if super::super::RESULT.with_borrow(Option::is_some) {
                window::notice("Önceki OCR işlemi sürüyor.");
                return;
            }
            window::notice("Metin okunuyor…");
            super::super::recognize(p);
            return;
        }
        Action::Print => {
            if !print(&p) {
                window::notice("Yazdırma başarısız.");
            }
            return;
        }
        Action::Save => {
            let ext = if settings.jpeg { "jpg" } else { "png" };
            let mut picker = rfd::FileDialog::new()
                .set_directory(&settings.folder)
                .set_file_name(filename(settings.jpeg));
            picker = if settings.jpeg {
                picker
                    .add_filter("JPEG", &["jpg", "jpeg"])
                    .add_filter("PNG", &["png"])
            } else {
                picker
                    .add_filter("PNG", &["png"])
                    .add_filter("JPEG", &["jpg", "jpeg"])
            };
            let Some(mut file) = picker.save_file() else {
                return;
            };
            if file.extension().is_none() {
                file.set_extension(ext);
            }
            if !file.extension().is_some_and(|x| {
                ["png", "jpg", "jpeg"]
                    .iter()
                    .any(|e| x.eq_ignore_ascii_case(e))
            }) {
                window::notice("PNG veya JPEG seçin.");
                return;
            }
            path = Some(file);
        }
        Action::Quick | Action::Qr => (),
        _ => return,
    }
    let (tx, rx) = mpsc::channel();
    let owner = super::super::MAIN.get();
    if std::thread::Builder::new()
        .name("capture-output".into())
        .spawn(move || {
            let result = if action == Action::Qr {
                qr(&p).map(Done::Code)
            } else {
                save(&p, &settings, path.as_deref())
                    .map(|file| {
                        Done::Saved(if settings.notices {
                            let (w, h) = (p.width, p.height);
                            let size = file
                                .metadata()
                                .map(|info| format!(" · {} KB", info.len().div_ceil(1024)))
                                .unwrap_or_default();
                            format!(
                                "Kaydedildi · {w} × {h} px{size} · {}",
                                file.file_name().unwrap_or_default().to_string_lossy()
                            )
                        } else {
                            String::new()
                        })
                    })
                    .map_err(|e| format!("Kaydedilemedi · {e}"))
            };
            if tx.send(result).is_ok() {
                super::super::notify(owner, super::super::SHOT_READY);
            }
        })
        .is_err()
    {
        window::notice("İşlem başlatılamadı.");
        return;
    }
    WORK.set(Some(rx));
    super::super::timer(super::super::SHOT_TIMER, 1000);
}
