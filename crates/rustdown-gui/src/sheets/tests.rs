use super::*;

#[test]
fn portable_table_hides_text_and_password_is_optional() -> Result<()> {
    let root = tempfile::tempdir().map_err(err)?;
    let path = root.path().join("A.table");
    create_at(&path)?;
    let mut sheet = Sheet::open(&path).map_err(err)?;
    let mut changed = sheet.data.column(0);
    changed.name = "OrnekKolon_2026".into();
    sheet.configure(&path, 0, changed)?;
    sheet.paste(&path, "OrnekHucre_2026\t123\t=B1*3")?;
    let previous = store::previous(
        &path,
        sheet.rev,
        sheet.key.as_ref().ok_or("key")?,
        &sheet.data,
    )?;
    assert!(previous.rows.is_empty());
    assert_eq!(previous.cols, sheet.data.cols);
    let plain = snapshot(&path)?;
    for word in ["OrnekKolon_2026", "OrnekHucre_2026", "=B1*3"] {
        assert!(!plain.windows(word.len()).any(|w| w == word.as_bytes()));
    }
    validate_snapshot(&plain)?;
    assert_eq!(Sheet::open(&path).map_err(err)?.data.rows, sheet.data.rows);
    let pass = "sentetik-parola-01";
    sheet.change_password(&path, Some(pass))?;
    let backup = snapshot(&path)?;
    validate_snapshot(&backup)?;
    assert!(Sheet::open(&path).map_err(err)?.locked);
    assert!(Sheet::read(&path, Some("wrong")).is_err());
    let copy = root.path().join("B.table");
    sheet.save_to(&copy)?;
    assert!(Sheet::open(&copy).map_err(err)?.locked);
    let mut other = Sheet::read(&copy, Some(pass))?;
    assert_eq!(other.data.rows, sheet.data.rows);
    other.change_password(&copy, None)?;
    assert_eq!(Sheet::open(&copy).map_err(err)?.data.rows, other.data.rows);
    assert!(Sheet::open(&path).map_err(err)?.locked);
    assert!(other.save_to(&path).is_err());
    assert_eq!(snapshot(&path)?, backup);
    Ok(())
}

#[test]
fn legacy_copy_preserves_original_and_bad_records_are_rejected() -> Result<()> {
    let dir = tempfile::tempdir().map_err(err)?;
    let source = backup_fixture(dir.path())?;
    let before = std::fs::read(&source).map_err(err)?;
    let mut sheet = Sheet::open(&source).map_err(err)?;
    sheet.paste(&source, "Deneme2")?;
    assert!(sheet.dirty());
    let target = dir.path().join("Takip.table");
    sheet.save_to(&target)?;
    assert_eq!(std::fs::read(&source).map_err(err)?, before);
    assert_eq!(store::load(&target)?.1.rows, sheet.data.rows);
    let conn = rusqlite::Connection::open(&target).map_err(err)?;
    conn.execute("UPDATE records SET cells=x'01' WHERE pos=0", [])
        .map_err(err)?;
    assert!(Sheet::open(&target).is_err());
    Ok(())
}

#[test]
fn text_auto_save_never_prompts_for_tables_or_finishes_cell_edits() -> Result<()> {
    let dir = tempfile::tempdir().map_err(err)?;
    let legacy = backup_fixture(dir.path())?;
    let current = dir.path().join("Güncel.table");
    create_at(&current)?;
    let ctx = crate::test_harness::Harness::new().ctx;
    for path in [legacy, current] {
        let before = snapshot(&path)?;
        let mut tab = crate::tab::Tab::from_path(path.clone()).map_err(err)?;
        let sheet = tab.sheet.as_mut().ok_or("missing table")?;
        if sheet.key.is_none() {
            sheet.paste(&path, "Bekleyen değişiklik")?;
        }
        sheet.editor = Some(Editor {
            r: 0,
            c: 0,
            text: "Yazılıyor".into(),
            focus: false,
        });
        tab.doc.dirty = sheet.dirty();
        tab.tick_auto_save(&ctx, true);
        assert!(tab.auto_save_due_at.is_none());
        for enabled in [true, false, true] {
            tab.auto_save_due_at = Some(std::time::Instant::now());
            tab.tick_auto_save(&ctx, enabled);
            assert!(tab.auto_save_due_at.is_none());
            assert!(tab.doc.dirty);
            assert_eq!(snapshot(&path)?, before);
        }
        let sheet = tab.sheet.as_ref().ok_or("missing table")?;
        assert_eq!(sheet.editor.as_ref().ok_or("edit lost")?.text, "Yazılıyor");
        tab.flush_draft();
        if path.extension().is_some_and(|ext| ext == "table") {
            assert!(!tab.doc.dirty);
            assert_eq!(store::load(&path)?.1.raw(0, 0), "Yazılıyor");
        } else {
            assert!(tab.doc.dirty);
            assert_eq!(snapshot(&path)?, before);
        }
    }
    Ok(())
}

fn fixture(columns: &[(&str, Kind, &str)]) -> Data {
    let mut data = Data {
        cols: columns
            .iter()
            .map(|(n, k, r)| Column::new(n, *k, r))
            .collect(),
        rows: Vec::new(),
    };
    data.add_row();
    data
}

#[test]
fn blank_grid_and_a1_references_follow_structural_edits() -> Result<()> {
    let path = create()?;
    let mut sheet = Sheet::open(&path).map_err(err)?;
    assert!(sheet.data.rows.is_empty());
    assert_eq!(sheet.data.column(26).name, "AA");
    sheet.select((19, 0), false);
    let gap = "\t".repeat(10);
    sheet.paste(
        &path,
        &format!("{gap}2\t3\t=K20*L20\n{gap}5\t7\t=TOPLA(K20:L21)"),
    )?;
    assert_eq!(sheet.data.display(19, 12, 0), "6");
    assert_eq!(sheet.data.display(20, 12, 0), "17");
    sheet.structure(&path, false, 10, true)?;
    assert_eq!(sheet.data.raw(19, 13), "=L20*M20");
    sheet.structure(&path, true, 0, true)?;
    assert_eq!(sheet.data.raw(20, 13), "=L21*M21");
    sheet.structure(&path, false, 10, false)?;
    sheet.structure(&path, true, 0, false)?;
    sheet.size_column(&path, 10, 177)?;
    sheet.select((19, 10), false);
    sheet.toggle_style(&path, 1)?;
    let loaded = Sheet::open(&path).map_err(err)?;
    assert_eq!(loaded.data.cols[10].width, 177);
    assert_eq!(loaded.data.rows[19][10].style, 1);
    assert_eq!(loaded.data.display(20, 12, 0), "17");
    sheet.select((19, 12), false);
    sheet.fill_range(&path, 20, 12)?;
    assert_eq!(sheet.data.raw(20, 12), "=K21*L21");
    assert_eq!(sheet.data.display(20, 12, 0), "35");
    assert_eq!(loaded.data.calculate("=AVERAGE(K20:L21)"), Some(4.25));
    assert_eq!(loaded.data.calculate("=1/0"), None);
    assert!(sheet.data.ensure(model::MAX_ROWS, 0).is_err());
    sheet.select((0, 0), false);
    sheet.paste(&path, "=A1")?;
    assert_eq!(sheet.data.display(0, 0, 0), "#HATA");
    Ok(())
}

#[test]
fn compact_toolbar_search_and_clear_keep_data_intact() -> Result<()> {
    use crate::test_harness::{Harness, SCREEN, find_text};
    use egui::{Event, Modifiers, PointerButton};
    let path = create()?;
    let mut sheet = Sheet::open(&path).map_err(err)?;
    sheet.paste(&path, "Çay\t12\nKahve\t24")?;
    let ctx = Harness::new().ctx;
    let remote = Remote::default();
    let frame = |sheet: &mut Sheet, events| {
        ctx.run(
            egui::RawInput {
                screen_rect: Some(SCREEN),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    assert!(sheet.show(ui, &path, &remote, &mut None).is_ok());
                });
            },
        )
    };
    frame(&mut sheet, vec![]);
    let output = frame(&mut sheet, vec![]);
    for label in [
        "+ Satır",
        "+ Sütun",
        "Sütun ayarları",
        "Dışa aktar…",
        "Temizle",
        "2 / 2 satır",
        "Otomatik kayıt",
    ] {
        assert!(find_text(&output, label).is_some(), "{label}");
    }
    for label in ["A   Ad", "B   Değer", "C   Açıklama"] {
        assert!(find_text(&output, label).is_some(), "{label}");
    }
    assert!(find_text(&output, "D").is_none());
    sheet.select((0, 2), false);
    sheet.step(egui::Key::ArrowRight, false, false);
    assert_eq!(sheet.selected, (0, 2));
    sheet.step(egui::Key::Tab, false, false);
    assert_eq!(sheet.selected, (1, 0));
    sheet.step(egui::Key::Tab, true, false);
    assert_eq!(sheet.selected, (0, 2));
    sheet.command(&crate::AppCommand::Find, &path, &ctx);
    frame(&mut sheet, vec![]);
    let output = frame(&mut sheet, vec![Event::Text("çay".into())]);
    assert_eq!(sheet.view, [0]);
    assert!(find_text(&output, "1 / 2 satır").is_some());
    let pos = find_text(&output, "Temizle").ok_or("clear")?.center();
    frame(&mut sheet, vec![Event::PointerMoved(pos)]);
    for pressed in [true, false] {
        frame(
            &mut sheet,
            vec![Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            }],
        );
    }
    assert!(sheet.search.is_empty());
    assert_eq!(sheet.view, [0, 1]);
    assert_eq!(sheet.data.raw(1, 0), "Kahve");
    Ok(())
}

#[test]
fn grid_select_paste_edit_and_reopen() -> Result<()> {
    use egui::{Event, Key, Modifiers, PointerButton};
    let path = create()?;
    let mut sheet = Sheet::open(&path).map_err(err)?;
    sheet.paste(&path, "Kayıt\tHücre")?;
    let mut app = RustdownApp::default();
    app.open_from_explorer(path.clone());
    assert!(app.tab().sheet.is_some());
    let ctx = crate::test_harness::Harness::new().ctx;
    let mut frame = |events| {
        let input = egui::RawInput {
            screen_rect: Some(crate::test_harness::SCREEN),
            events,
            ..Default::default()
        };
        ctx.run(input, |ctx| app.show_content_panels(ctx))
    };
    frame(vec![]);
    let out = frame(vec![]);
    let pos = crate::test_harness::find_text(&out, "Hücre")
        .ok_or("cell")?
        .center();
    frame(vec![Event::PointerMoved(pos)]);
    for pressed in [true, false] {
        frame(vec![Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }]);
    }
    frame(vec![Event::Paste("İki\tÜç\nBeş\tAltı".into())]);
    let (_, saved) = store::load(&path)?;
    assert_eq!(saved.rows[0][1].v, "İki");
    assert_eq!(saved.rows[1][2].v, "Altı");
    let key = |key| Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    frame(vec![key(Key::F2)]);
    frame(vec![Event::Text("!".into())]);
    frame(vec![key(Key::Enter)]);
    let (_, saved) = store::load(&path)?;
    assert_eq!(saved.rows[0][1].v, "İki!");
    frame(vec![Event::Text("Yeni".into())]);
    frame(vec![key(Key::Tab)]);
    let (_, saved) = store::load(&path)?;
    assert_eq!(saved.raw(1, 1), "Yeni");
    let out = frame(vec![]);
    assert!(crate::test_harness::find_text(&out, "D").is_none());
    let add = crate::test_harness::find_text(&out, "+ Sütun")
        .ok_or("missing column action")?
        .center();
    let click = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    frame(vec![Event::PointerMoved(add)]);
    frame(vec![click(add, true)]);
    frame(vec![click(add, false)]);
    let out = frame(vec![]);
    let header = crate::test_harness::find_text(&out, "D")
        .ok_or("missing D")?
        .center();
    assert!(crate::test_harness::find_text(&out, "E").is_none());
    let point = header + egui::vec2(0., 29.);
    frame(vec![Event::Text("=A1+2".into())]);
    frame(vec![key(Key::Enter)]);
    let (_, saved) = store::load(&path)?;
    assert_eq!(saved.raw(0, 3), "=A1+2");
    frame(vec![Event::PointerMoved(point)]);
    frame(vec![click(point, true)]);
    frame(vec![click(point, false)]);
    let corner = point + egui::vec2(76., 14.5);
    let drag_to = corner + egui::vec2(0., 35.);
    frame(vec![Event::PointerMoved(corner)]);
    frame(vec![click(corner, true)]);
    frame(vec![Event::PointerMoved(drag_to)]);
    frame(vec![click(drag_to, false)]);
    let (_, saved) = store::load(&path)?;
    assert_eq!(saved.raw(2, 3), "=A3+2");
    let edge = header + egui::vec2(76., 0.);
    let stop = edge + egui::vec2(44., 0.);
    frame(vec![Event::PointerMoved(edge)]);
    frame(vec![click(edge, true)]);
    frame(vec![Event::PointerMoved(stop)]);
    frame(vec![click(stop, false)]);
    let (_, saved) = store::load(&path)?;
    assert!(
        (192..=200).contains(&saved.cols[3].width),
        "{}",
        saved.cols[3].width
    );
    Ok(())
}

#[test]
fn removing_or_undoing_the_last_column_keeps_selection_in_bounds() -> Result<()> {
    let path = create()?;
    let mut sheet = Sheet::open(&path).map_err(err)?;
    sheet.structure(&path, false, 3, true)?;
    sheet.history(&path, false)?;
    assert_eq!(sheet.selected.1, 2);
    sheet.history(&path, true)?;
    sheet.structure(&path, false, 3, false)?;
    assert_eq!(sheet.selected.1, 2);
    assert_eq!(sheet.anchor, sheet.selected);
    assert_eq!(Sheet::open(&path).map_err(err)?.data.cols.len(), 3);
    Ok(())
}

#[test]
fn edits_persist_atomically_and_keep_formula_references() -> Result<()> {
    let dir = tempfile::tempdir().map_err(err)?;
    let path = store::create(
        dir.path(),
        "Stok",
        &fixture(&[
            ("Ürün", Kind::Text, ""),
            ("Adet", Kind::Number, ""),
            ("Fiyat", Kind::Money, ""),
            ("Toplam", Kind::Formula, "=B*C"),
            ("Kod", Kind::Text, ""),
        ]),
    )?;
    let mut sheet = Sheet::open(&path).map_err(err)?;
    let mut stale = Sheet::open(&path).map_err(err)?;
    sheet.paste(&path, "Çay\t3\t12,50\t\t00123\r\nKahve\t12\t2\t\tABC")?;
    assert!(stale.paste(&path, "Sil").is_err());
    assert_eq!(sheet.data.display(0, 3, 0), "37,5");
    assert!(sheet.paste(&path, "Sil\t3\nSil\tgeçersiz").is_err());
    assert_eq!(sheet.data.rows[0][0].v, "Çay");
    sheet.sort = Some((1, true));
    sheet.rebuild();
    assert_eq!(sheet.view, [1, 0]);
    sheet.search = "çay".into();
    sheet.rebuild();
    assert_eq!(sheet.view, [0]);
    let mut next = sheet.data.clone();
    next.swap_columns(1, 3)?;
    next.rows.swap(0, 1);
    sheet.commit(&path, next)?;
    assert_eq!(sheet.data.cols[1].rule, "=D*C");
    assert_eq!(sheet.data.display(1, 1, 0), "37,5");
    sheet.history(&path, false)?;
    assert_eq!(sheet.data.rows[0][4].v, "00123");
    sheet.history(&path, true)?;
    let (_, loaded) = store::load(&path)?;
    assert_eq!(loaded.rows, sheet.data.rows);
    assert_eq!(loaded.cols, sheet.data.cols);
    Ok(())
}

#[test]
fn transfer_omits_private_fields_and_exports_only_visible_rows() -> Result<()> {
    let dir = tempfile::tempdir().map_err(err)?;
    let path = store::create(
        dir.path(),
        "Sunucu",
        &fixture(&[
            ("Ad", Kind::Text, ""),
            ("IP", Kind::Ip, ""),
            ("Bağlantı", Kind::Connect, ""),
            ("Kasa", Kind::Vault, ""),
            ("Bakım", Kind::Date, ""),
            ("Not", Kind::Text, ""),
        ]),
    )?;
    let mut sheet = Sheet::open(&path).map_err(err)?;
    sheet.paste(&path, "Özel\t192.168.1.2\nDiğer\t10.0.0.1")?;
    assert!(sheet.paste(&path, "A\t10.0.0.1\t\ta:profile").is_err());
    let mut data = sheet.data.clone();
    let row = Arc::make_mut(&mut data.rows[0]);
    row[2].v = "w:profile".into();
    row[3].v = "a:profile".into();
    sheet.commit(&path, data)?;
    sheet.select((0, 5), true);
    assert!(!sheet.copy()?.contains("profile"));
    for ext in ["xlsx", "csv", "tsv"] {
        let target = dir.path().join(format!("Sunucu.{ext}"));
        transfer::export(&sheet.data, &[0], &target, 0)?;
        let rows = if ext == "xlsx" {
            use calamine::Reader as _;
            let mut file = calamine::open_workbook_auto(&target).map_err(err)?;
            file.worksheet_range_at(0)
                .ok_or("sheet")?
                .map_err(err)?
                .rows()
                .map(|r| r.iter().map(ToString::to_string).collect())
                .collect()
        } else {
            transfer::parse(
                &std::fs::read(&target).map_err(err)?,
                if ext == "csv" { b';' } else { b'\t' },
            )?
        };
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].len(), 4);
        assert_eq!(rows[1][0], "Özel");
        assert_eq!(rows[1][1], "192.168.1.2");
        assert!(transfer::export(&sheet.data, &[1], &target, 0).is_err());
    }
    Ok(())
}

#[test]
fn legacy_column_rules_still_work() -> Result<()> {
    let mut sheet = fixture(&[
        ("Ad", Kind::Text, ""),
        ("Firma", Kind::Text, ""),
        ("Bitiş", Kind::Date, ""),
        ("Gün", Kind::Days, "C"),
    ]);
    Arc::make_mut(&mut sheet.rows[0])[2].v = "01.03.2028".into();
    assert_eq!(
        sheet.display(0, 3, model::date("28.02.2028").ok_or("date")?),
        "2"
    );
    assert!(model::date("29.02.2027").is_none());
    Ok(())
}
