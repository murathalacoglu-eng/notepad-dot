use super::{Action, Editor, P, R, Surface, Tool, output, paint};
use crate::desktop_tools::{Binding, Capture, Settings};
type Test = Result<(), Box<dyn std::error::Error>>;
#[test]
fn old_preferences_gain_capture_shortcuts_without_reset() -> Test {
    let mut old = serde_json::to_value(Settings::default())?;
    old.as_object_mut().ok_or("settings")?.remove("capture");
    old["limit"] = serde_json::json!(28);
    let mut s: Settings = serde_json::from_value(old)?;
    s.normalize();
    assert_eq!(s.limit, 28);
    assert!(s.capture.jpeg);
    assert_eq!(s.capture.quality, 80);
    let mut previous = serde_json::to_value(&s)?;
    previous["capture"]["preset"] = "Web".into();
    previous["capture"]["quality"] = 93.into();
    previous["capture"]["jpeg"] = false.into();
    let mut upgraded: Settings = serde_json::from_value(previous)?;
    upgraded.normalize();
    assert!(!upgraded.capture.jpeg);
    assert_eq!(upgraded.capture.quality, 93);
    assert!(
        serde_json::to_value(upgraded)?["capture"]
            .get("preset")
            .is_none()
    );
    assert_eq!(s.capture.keys.map(Binding::label), ["Shift+F2", "Shift+F1"]);
    assert_eq!(s.bindings().count(), 6);
    s.capture.keys[0].key = 121;
    s.normalize();
    assert_eq!(s.capture.keys[0].label(), "Shift+F10");
    Ok(())
}
#[test]
fn resize_move_and_shortcut_copy() {
    let b = R::new(0, 0, 2400, 1200);
    let mut e = Editor::new(b, b, R::default());
    e.down(P::new(600, 400), true);
    assert_eq!(e.up(P::new(200, 100)), Some(Action::Copy));
    let base = R::new(200, 100, 400, 300);
    assert_eq!(e.area, base);
    for (i, p) in base.handles().into_iter().enumerate() {
        e.area = base;
        e.down(p, false);
        e.up(p.offset(15, 17));
        assert_ne!(e.area, base, "handle {i}");
    }
    e.area = base;
    e.down(base.mid(), false);
    e.up(P::new(2500, 1250));
    assert_eq!(e.area, R::new(2000, 900, 400, 300));
}
#[test]
fn buttons_fit_on_offset_monitors() {
    let b = R::new(0, 0, 3840, 1080);
    let view = R::new(1920, 0, 1920, 1080);
    for area in [R::new(1930, 10, 20, 20), R::new(3400, 800, 425, 270), view] {
        let e = Editor::new(b, view, area);
        let buttons = e.buttons();
        assert_eq!(buttons.len(), 18);
        for (r, _) in &buttons {
            assert_eq!(*r, r.fit(view));
            assert_eq!(
                buttons
                    .iter()
                    .filter(|(other, _)| other.has(r.mid()))
                    .count(),
                1
            );
        }
    }
}
#[test]
fn offline_qr_fixture() -> Test {
    // Version 1 QR encoding NOTEPAD, 21 modules per row.
    let rows: [u32; 21] = [
        0x001f_c07f,
        0x0010_4b41,
        0x0017_535d,
        0x0017_525d,
        0x0017_435d,
        0x0010_4c41,
        0x001f_d57f,
        0x0f00,
        0x0003_680c,
        0x0015_b812,
        0x001a_e0d9,
        0x001c_bbc5,
        0x0012_dbcf,
        0x1a8b,
        0x001f_d439,
        0x0010_4d56,
        0x0017_5425,
        0x0017_59d8,
        0x0017_4133,
        0x0010_44aa,
        0x001f_c246,
    ];
    let image = Surface::new(174, 174).ok_or("surface")?;
    paint::fill(image.dc, image.bounds, 0x00ff_ffff);
    for (j, row) in (0..).zip(rows) {
        for i in 0..21 {
            if row & (1 << (20 - i)) != 0 {
                paint::fill(image.dc, R::new(i * 6 + 24, j * 6 + 24, 6, 6), 0);
            }
        }
    }
    assert_eq!(output::qr(&image.pixels().ok_or("pixels")?)?, "NOTEPAD");
    Ok(())
}
#[test]
fn synthetic_editor_export_excludes_handles_and_saves_unique_files() -> Test {
    let source = Surface::new(800, 600).ok_or("source")?;
    let buffer = Surface::new(800, 600).ok_or("edit")?;
    let area = R::new(105, 115, 320, 190);
    let mut e = Editor::new(source.bounds, source.bounds, area);
    paint::fill(source.dc, source.bounds, 0x00ff_ffff);
    e.choose(Action::Tool(Tool::Line));
    e.down(P::new(130, 155), false);
    e.up(P::new(250, 155));
    assert_eq!(e.marks.len(), 1);
    e.choose(Action::Undo);
    assert!(e.marks.is_empty());
    e.choose(Action::Redo);
    paint::render(&source, &buffer, &e, &mut vec![source.bounds]);
    let crop = paint::export(&source, &buffer, &e).ok_or("crop")?;
    let pixels = crop.pixels().ok_or("pixels")?;
    assert_eq!((pixels.width, pixels.height), (320, 190));
    assert_eq!(&pixels.data[..3], &[255, 255, 255]);
    let offset = (320 * 40 + 75) * 4;
    assert_eq!(&pixels.data[offset..offset + 3], &[38, 52, 239]);
    let dib = output::dib(&pixels, 96);
    assert_eq!(dib.len(), 40 + 320 * 190 * 4);
    assert_eq!(&dib[40 + (320 * 149 + 75) * 4..][..4], &[38, 52, 239, 255]);
    let dir = tempfile::tempdir()?;
    let mut config = Capture {
        folder: dir.path().to_owned(),
        jpeg: false,
        ..Capture::default()
    };
    let path = output::save(&pixels, &config, None)?;
    let second = output::save(&pixels, &config, None)?;
    assert_ne!(path, second);
    let png = image::open(path)?.to_rgb8();
    assert_eq!(png.get_pixel(75, 40).0, [239, 52, 38]);
    config.jpeg = true;
    let jpg = image::open(output::save(&pixels, &config, None)?)?;
    assert_eq!((jpg.width(), jpg.height()), (320, 190));
    Ok(())
}

#[test]
fn remember_is_enabled_once_and_respects_later_changes() -> Test {
    let mut saved = serde_json::to_value(Settings::default())?;
    assert_eq!(saved["capture"]["remember"], true);
    saved
        .as_object_mut()
        .ok_or("settings")?
        .remove("capture_v2");
    saved["capture"]["remember"] = false.into();
    let mut old: Settings = serde_json::from_value(saved)?;
    old.normalize();
    assert!(old.capture.remember);
    old.capture.remember = false;
    let mut reloaded: Settings = serde_json::from_value(serde_json::to_value(old)?)?;
    reloaded.normalize();
    assert!(!reloaded.capture.remember);
    Ok(())
}

#[test]
fn clipboard_preserves_text_and_single_pixels_at_monitor_scale() -> Test {
    let source = Surface::new(1040, 770).ok_or("source")?;
    let buffer = Surface::new(1040, 770).ok_or("buffer")?;
    paint::fill(source.dc, source.bounds, 0x00fa_f7f3);
    let area = R::new(92, 85, 762, 579);
    paint::fill(source.dc, area, 0x00ff_ffff);
    paint::label(
        source.dc,
        R::new(130, 110, 650, 60),
        "Notepad.    /    Ekran görüntüsü",
        0x0042_2816,
        30,
        false,
    );
    for row in 0..6 {
        let y = 195 + row * 64;
        paint::label(
            source.dc,
            R::new(130, y, 650, 40),
            "İnce yazılar, küçük harfler ve 1 piksel çizgiler  ·  0123456789",
            0x003c_2b1e,
            15 + row,
            false,
        );
        paint::fill(source.dc, R::new(130, y + 32, 84, 1), 0x001c_2bc4);
    }
    for col in 0..340 {
        paint::fill(source.dc, R::new(130 + col * 2, 598, 1, 23), 0x005c_3a18);
    }
    for (dpi, density) in [(96, 3780_i32), (120, 4724), (144, 5669)] {
        let mut editor = Editor::new(source.bounds, source.bounds, area);
        editor.dpi = dpi;
        paint::render(&source, &buffer, &editor, &mut vec![source.bounds]);
        let preview = buffer.pixels().ok_or("preview")?;
        if dpi == 120
            && let Some(file) = std::env::var_os("MDNP_SHOT_PREVIEW")
        {
            std::fs::write(file, output::encode_png(&preview, None)?)?;
        }
        let original = source.pixels().ok_or("source pixels")?;
        let crop = paint::export(&source, &buffer, &editor)
            .ok_or("selection")?
            .pixels()
            .ok_or("pixels")?;
        let png = output::encode_png(&crop, Some(dpi))?;
        let info = png::Decoder::new(std::io::Cursor::new(&png)).read_info()?;
        let dimensions = info.info().pixel_dims.ok_or("missing resolution")?;
        assert_eq!(
            (dimensions.xppu, dimensions.yppu),
            (density.cast_unsigned(), density.cast_unsigned())
        );
        let decoded = image::load_from_memory(&png)?.to_rgb8();
        assert_eq!(decoded.dimensions(), (762, 579));
        let bitmap = output::dib(&crop, dpi);
        assert_eq!(&bitmap[24..28], &density.to_le_bytes());
        assert_eq!(&bitmap[28..32], &density.to_le_bytes());
        for (x, y, pixel) in decoded.enumerate_pixels() {
            let index = 4 * ((y as usize + 85) * 1040 + x as usize + 92);
            let rgb = &original.data[index..index + 3];
            assert_eq!(pixel.0, [rgb[2], rgb[1], rgb[0]]);
            let offset = 40 + ((578 - y) as usize * 762 + x as usize) * 4;
            assert_eq!(&bitmap[offset..offset + 3], rgb);
            if (6..756).contains(&x) && (6..573).contains(&y) {
                assert_eq!(&preview.data[index..index + 3], rgb);
            }
        }
    }
    Ok(())
}

#[test]
fn native_save_preserves_large_dimensions_and_respects_save_as_format() -> Test {
    let dir = tempfile::tempdir()?;
    let settings = Capture {
        folder: dir.path().to_owned(),
        jpeg: true,
        ..Capture::default()
    };
    let source = Surface::new(2560, 320).ok_or("image")?;
    for x in 0..2560 {
        paint::fill(
            source.dc,
            R::new(x, 0, 1, 320),
            if x % 4 == 0 { 0x00ff_ffff } else { 0x003c_2b1e },
        );
    }
    let pixels = source.pixels().ok_or("pixels")?;
    for ext in ["png", "jpg"] {
        let dest = dir.path().join(format!("test.{ext}"));
        let file = output::save(&pixels, &settings, Some(&dest))?;
        assert_eq!(image::image_dimensions(&file)?, (2560, 320));
        let compressed = std::fs::read(file)?;
        let reference = if ext == "png" {
            output::encode_png(&pixels, None)?
        } else {
            output::encode_jpg(&pixels, 80, false)?
        };
        assert!(compressed.len() <= reference.len());
        assert!(
            image::load_from_memory(&compressed)?.to_rgb8()
                == image::load_from_memory(&reference)?.to_rgb8()
        );
    }
    Ok(())
}

#[test]
fn lossless_png_preserves_colors_across_palette_boundary() -> Test {
    let dir = tempfile::tempdir()?;
    let config = Capture {
        folder: dir.path().to_owned(),
        jpeg: false,
        ..Capture::default()
    };
    for width in [256, 257] {
        let source = Surface::new(width, 5).ok_or("image")?;
        for x in 0..width {
            paint::fill(source.dc, R::new(x, 0, 1, 5), x.cast_unsigned());
        }
        let img = source.pixels().ok_or("pixels")?;
        let path = output::save(&img, &config, None)?;
        let data = std::fs::read(path)?;
        assert!(data.len() <= output::encode_png(&img, None)?.len());
        let decoded = image::load_from_memory(&data)?.to_rgb8();
        for (x, _, pixel) in decoded.enumerate_pixels() {
            assert_eq!(pixel.0, [x as u8, (x >> 8) as u8, 0]);
        }
    }
    Ok(())
}

#[test]
fn reference_image_survives_native_125_percent_copy() -> Test {
    use hayro::vello_cpu::{Pixmap, color::PremulRgba8};
    let Some(file) = std::env::var_os("MDNP_REFERENCE_PNG") else {
        return Ok(());
    };
    let original = image::open(file)?.to_rgb8();
    let mut map = Pixmap::new(original.width().try_into()?, original.height().try_into()?);
    for (dst, src) in map.data_mut().iter_mut().zip(original.pixels()) {
        *dst = PremulRgba8 {
            r: src[0],
            g: src[1],
            b: src[2],
            a: 255,
        };
    }
    let source = Surface::toolbar(&map).ok_or("reference")?;
    let bounds = source.bounds;
    let buffer = Surface::new(bounds.w, bounds.h).ok_or("buffer")?;
    let mut editor = Editor::new(bounds, bounds, bounds);
    editor.dpi = 120;
    paint::render(&source, &buffer, &editor, &mut vec![bounds]);
    let crop = paint::export(&source, &buffer, &editor)
        .ok_or("export")?
        .pixels()
        .ok_or("read")?;
    let decoded = image::load_from_memory(&output::encode_png(&crop, Some(120))?)?.to_rgb8();
    assert!(original == decoded);
    let dir = tempfile::tempdir()?;
    for jpeg in [false, true] {
        let settings = Capture {
            folder: dir.path().to_owned(),
            jpeg,
            ..Capture::default()
        };
        let reference = if jpeg {
            output::encode_jpg(&crop, 80, false)?
        } else {
            output::encode_png(&crop, None)?
        };
        let file = output::save(&crop, &settings, None)?;
        let saved = image::open(&file)?.to_rgb8();
        eprintln!(
            "Native jpeg={jpeg} original={} optimized={}",
            reference.len(),
            file.metadata()?.len()
        );
        assert!(saved == image::load_from_memory(&reference)?.to_rgb8());
        if !jpeg {
            assert!(original == saved);
        }
    }
    let dib = output::dib(&crop, 120);
    for (x, y, pixel) in original.enumerate_pixels() {
        let index = 40 + 4 * ((original.height() - 1 - y) * original.width() + x) as usize;
        assert_eq!(&dib[index..index + 3], &[pixel[2], pixel[1], pixel[0]]);
    }
    Ok(())
}
