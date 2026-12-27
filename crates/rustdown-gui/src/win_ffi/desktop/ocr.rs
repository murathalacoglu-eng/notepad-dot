mod prepare;
use std::ptr;
use windows_sys::Win32::{
    Foundation::RECT,
    Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CAPTUREBLT, CreateCompatibleDC,
        CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GdiFlush, GetDC, HDC, ReleaseDC,
        SRCCOPY, SelectObject,
    },
};

pub(super) struct Pixels {
    pub(super) width: i32,
    pub(super) height: i32,
    pub(super) data: zeroize::Zeroizing<Vec<u8>>,
}
const LIMIT: &str = "Daha küçük bir metin alanı seçin.";

pub(super) fn selected(area: RECT) -> Result<Pixels, &'static str> {
    let width = area.right - area.left;
    let height = area.bottom - area.top;
    if width < 4 || height < 4 {
        return Err("Metni kapsayan bir alan seçin.");
    }
    bitmap(width, height, |dc| {
        // SAFETY: read only the user-selected rectangle into its matching memory DC.
        #[allow(unsafe_code)]
        unsafe {
            let screen = GetDC(ptr::null_mut());
            if screen.is_null() {
                return false;
            }
            let ok = BitBlt(
                dc,
                0,
                0,
                width,
                height,
                screen,
                area.left,
                area.top,
                SRCCOPY | CAPTUREBLT,
            ) != 0;
            ReleaseDC(ptr::null_mut(), screen);
            ok
        }
    })
}

#[allow(unsafe_code)]
fn bitmap(
    width: i32,
    height: i32,
    paint: impl FnOnce(HDC) -> bool,
) -> Result<Pixels, &'static str> {
    if !(1..=8192).contains(&width) || !(1..=8192).contains(&height) || width * height > 12_000_000
    {
        return Err(LIMIT);
    }
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits = ptr::null_mut();
    // SAFETY: 32-bit top-down DIB has exactly width*height*4 bytes. Copy only
    // after GDI completes, restore the previous bitmap before deleting the DIB.
    unsafe {
        let dc = CreateCompatibleDC(ptr::null_mut());
        if dc.is_null() {
            return Err("Görüntü alanı oluşturulamadı.");
        }
        let dib = CreateDIBSection(
            dc,
            &raw const info,
            DIB_RGB_COLORS,
            &raw mut bits,
            ptr::null_mut(),
            0,
        );
        if dib.is_null() || bits.is_null() {
            DeleteDC(dc);
            return Err("Seçim okunamadı.");
        }
        let previous = SelectObject(dc, dib);
        let result = if !previous.is_null() && paint(dc) && GdiFlush() != 0 {
            let data = std::slice::from_raw_parts(bits.cast::<u8>(), (width * height * 4) as usize)
                .to_vec();
            Ok(Pixels {
                width,
                height,
                data: zeroize::Zeroizing::new(data),
            })
        } else {
            Err("Seçilen alan okunamadı.")
        };
        SelectObject(dc, previous);
        DeleteObject(dib);
        DeleteDC(dc);
        result
    }
}

#[allow(unsafe_code)]
pub(super) fn read(p: &Pixels, language: &str) -> Result<String, String> {
    use windows::{
        Graphics::Imaging::BitmapPixelFormat,
        Media::Ocr::OcrEngine,
        Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
    };
    // SAFETY: a short-lived worker initializes and balances its WinRT apartment.
    unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.map_err(|e| e.to_string())?;
    let result = (|| {
        let engine = if language.is_empty() {
            OcrEngine::TryCreateFromUserProfileLanguages().or_else(|_| {
                let first = OcrEngine::AvailableRecognizerLanguages()?.GetAt(0)?;
                OcrEngine::TryCreateFromLanguage(&first)
            })
        } else {
            windows::Globalization::Language::CreateLanguage(&windows::core::HSTRING::from(
                language,
            ))
            .and_then(|lang| OcrEngine::TryCreateFromLanguage(&lang))
        }
        .map_err(|_| "OCR dili bulunamadı. Windows dil ayarlarını kontrol edin.".to_owned())?;
        let max = OcrEngine::MaxImageDimension().map_err(|e| e.to_string())?;
        if p.width.max(p.height) as u32 > max {
            return Err(LIMIT.to_owned());
        }
        if let Some(prepared) = prepare::prepare(p, max) {
            let enhanced = recognize(&engine, &prepared, BitmapPixelFormat::Gray8);
            if let Ok(text) = &enhanced
                && text.chars().filter(|c| c.is_alphanumeric()).take(3).count() >= 3
            {
                return enhanced;
            }
            return recognize(&engine, p, BitmapPixelFormat::Bgra8).or(enhanced);
        }
        recognize(&engine, p, BitmapPixelFormat::Bgra8)
    })();
    // SAFETY: all apartment-bound objects have been dropped on this thread.
    unsafe {
        RoUninitialize();
    }
    result
}

fn recognize(
    engine: &windows::Media::Ocr::OcrEngine,
    p: &Pixels,
    format: windows::Graphics::Imaging::BitmapPixelFormat,
) -> Result<String, String> {
    use windows::{
        Graphics::Imaging::{BitmapAlphaMode, SoftwareBitmap},
        Storage::Streams::DataWriter,
    };
    let writer = DataWriter::new().map_err(|e| e.to_string())?;
    writer.WriteBytes(&p.data).map_err(|e| e.to_string())?;
    let buf = writer.DetachBuffer().map_err(|e| e.to_string())?;
    let img = SoftwareBitmap::CreateCopyWithAlphaFromBuffer(
        &buf,
        format,
        p.width,
        p.height,
        BitmapAlphaMode::Ignore,
    )
    .map_err(|e| e.to_string())?;
    let lines = engine
        .RecognizeAsync(&img)
        .and_then(|op| op.join())
        .and_then(|res| res.Lines())
        .map_err(|e| e.to_string())?;
    let mut text = Vec::new();
    for line in lines {
        let s = line.Text().map_err(|e| e.to_string())?.to_string();
        if !s.trim().is_empty() {
            text.push(s);
        }
    }
    if text.is_empty() {
        return Err("Metin bulunamadı. Daha net bir alan seçin.".into());
    }
    Ok(text.join("\r\n"))
}

#[test]
#[ignore = "requires installed Windows Turkish OCR"]
#[allow(unsafe_code)]
fn small_turkish_text_on_both_backgrounds() -> Result<(), String> {
    use windows::Graphics::Imaging::BitmapPixelFormat;
    use windows::Media::Ocr::OcrEngine;
    use windows_sys::Win32::Graphics::Gdi::{
        BLACKNESS, CreateFontW, PatBlt, SetBkColor, SetTextColor, TextOutW, WHITENESS,
    };
    for dark in [false, true] {
        let p = bitmap(244, 28, |dc| {
            // SAFETY: this test paints only on its own in-memory bitmap.
            unsafe {
                PatBlt(dc, 0, 0, 244, 28, if dark { BLACKNESS } else { WHITENESS });
                SetBkColor(dc, if dark { 0 } else { 0x00ff_ffff });
                SetTextColor(dc, if dark { 0x00cc_cccc } else { 0x0044_4444 });
                let font = CreateFontW(
                    -14,
                    0,
                    0,
                    0,
                    400,
                    0,
                    0,
                    0,
                    1,
                    0,
                    0,
                    4,
                    0,
                    crate::win_ffi::wide("Segoe UI").as_ptr(),
                );
                let old = SelectObject(dc, font);
                let text = crate::win_ffi::wide("Türkçe bilgi işlem 12345");
                let ok = TextOutW(
                    dc,
                    4,
                    5,
                    text.as_ptr(),
                    i32::try_from(text.len() - 1).unwrap_or_default(),
                ) != 0;
                SelectObject(dc, old);
                DeleteObject(font);
                ok
            }
        })?;
        let lang =
            windows::Globalization::Language::CreateLanguage(&windows::core::HSTRING::from("tr"))
                .map_err(|e| e.to_string())?;
        let engine = OcrEngine::TryCreateFromLanguage(&lang).map_err(|e| e.to_string())?;
        let prepared = prepare::prepare(&p, 4096).ok_or("prepare")?;
        let raw = recognize(&engine, &p, BitmapPixelFormat::Bgra8);
        let improved = recognize(&engine, &prepared, BitmapPixelFormat::Gray8)?;
        println!("dark={dark} original={raw:?} enhanced={improved:?}");
        assert!(
            improved.contains("12345") && improved.contains("Türkçe"),
            "{improved}"
        );
    }
    Ok(())
}

#[test]
#[ignore = "requires installed Windows OCR language pack"]
#[allow(unsafe_code)]
fn reads_synthetic_local_text() -> Result<(), String> {
    use windows_sys::Win32::Graphics::Gdi::{CreateFontW, PatBlt, TextOutW, WHITENESS};
    let p = bitmap(700, 120, |dc| {
        // SAFETY: all GDI operations use the test's memory DC and local strings.
        unsafe {
            PatBlt(dc, 0, 0, 700, 120, WHITENESS);
            let font = CreateFontW(
                -46,
                0,
                0,
                0,
                500,
                0,
                0,
                0,
                1,
                0,
                0,
                4,
                0,
                crate::win_ffi::wide("Segoe UI").as_ptr(),
            );
            let old = SelectObject(dc, font);
            let s = crate::win_ffi::wide("Deneme 12345");
            let ok = TextOutW(
                dc,
                22,
                23,
                s.as_ptr(),
                i32::try_from(s.len() - 1).unwrap_or_default(),
            ) != 0;
            SelectObject(dc, old);
            DeleteObject(font);
            ok
        }
    })?;
    let s = read(&p, "")?;
    let languages = super::languages();
    assert!(!languages.is_empty());
    let selected = read(&p, &languages[0].0)?;
    assert!(selected.contains("12345"), "{selected}");
    assert!(s.contains("12345"), "{s}");
    Ok(())
}
