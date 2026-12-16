use super::*;
use egui::Modifiers as M;

fn editor(text: &str, selection: Span) -> (RustdownApp, egui::Context) {
    let ctx = egui::Context::default();
    assert!(crate::ui_style::configure_fonts(&ctx).is_ok());
    let mut app = RustdownApp {
        mode: crate::Mode::Raw,
        ..Default::default()
    };
    app.tab_mut().doc.text = Arc::new(text.to_string());
    frame(&mut app, &ctx, vec![]);
    app.select_in_editor(&ctx, selection);
    frame(&mut app, &ctx, vec![]);
    (app, ctx)
}
fn frame(app: &mut RustdownApp, ctx: &egui::Context, events: Vec<Event>) {
    let mut raw = crate::diagnostics::diagnostics_raw_input();
    raw.modifiers = events
        .iter()
        .find_map(|e| {
            if let Event::Key { modifiers, .. } = e {
                Some(*modifiers)
            } else {
                None
            }
        })
        .unwrap_or_default();
    raw.events = events;
    let _ = ctx.run(raw, |ctx| {
        app.handle_keyboard_shortcuts(ctx);
        egui::CentralPanel::default().show(ctx, |ui| app.show_editor(ui));
        app.show_desk(ctx);
    });
}
fn key(app: &mut RustdownApp, ctx: &egui::Context, key: Key, modifiers: M) {
    frame(
        app,
        ctx,
        vec![Event::Key {
            key,
            physical_key: None,
            modifiers,
            pressed: true,
            repeat: false,
        }],
    );
}
#[test]
fn tab_selection_survives_indent_outdent_undo_redo() {
    let initial = "ağ\r\n🌍b\r\nson";
    let (mut app, ctx) = editor(initial, 0..8);
    key(&mut app, &ctx, Key::Tab, M::NONE);
    assert_eq!(app.tab().doc.text.as_str(), "    ağ\r\n    🌍b\r\nson");
    assert_eq!(app.editor_selection(&ctx), 4..16);
    key(&mut app, &ctx, Key::Tab, M::SHIFT);
    assert_eq!(app.tab().doc.text.as_str(), initial);
    key(&mut app, &ctx, Key::Z, M::COMMAND);
    assert_eq!(app.tab().doc.text.as_str(), "    ağ\r\n    🌍b\r\nson");
    key(&mut app, &ctx, Key::Y, M::COMMAND);
    assert_eq!(app.tab().doc.text.as_str(), initial);
    let reverse = directed(initial, 0..3, true);
    app.set_cursor(&ctx, reverse);
    key(&mut app, &ctx, Key::Tab, M::NONE);
    assert_eq!(cursor(&ctx, app.tab()).primary.index, 4);
}
#[test]
fn typing_pairs_smart_tab_home_and_block() {
    let (mut app, ctx) = editor("ş", 1..1);
    key(&mut app, &ctx, Key::Tab, M::NONE);
    assert_eq!(app.tab().doc.text.as_str(), "ş   ");
    frame(&mut app, &ctx, vec![Event::Text("{".into())]);
    assert_eq!(app.tab().doc.text.as_str(), "ş   {}");
    key(&mut app, &ctx, Key::Enter, M::NONE);
    assert_eq!(app.tab().doc.text.as_str(), "ş   {\r\n    \r\n}");
    key(&mut app, &ctx, Key::Home, M::NONE);
    assert_eq!(app.editor_selection(&ctx), 7..7);
    key(&mut app, &ctx, Key::Home, M::NONE);
    assert_eq!(app.editor_selection(&ctx), 11..11);
    key(&mut app, &ctx, Key::Backspace, M::NONE);
    assert_eq!(app.tab().doc.text.as_str(), "ş   {\r\n\r\n}");
}
#[test]
fn pairs_skip_generated_closer_and_wrap_selection() {
    let (mut app, ctx) = editor("", 0..0);
    for ch in ["(", "abc", ")"] {
        frame(&mut app, &ctx, vec![Event::Text(ch.into())]);
    }
    assert_eq!(app.tab().doc.text.as_str(), "(abc)");
    app.select_in_editor(&ctx, 1..4);
    frame(&mut app, &ctx, vec![Event::Text("\"".into())]);
    assert_eq!(app.tab().doc.text.as_str(), "(\"abc\")");
    assert_eq!(app.editor_selection(&ctx), 2..5);
}
#[test]
fn move_comment_transform_and_split_paste() {
    let (mut app, ctx) = editor("a\r\nb\r\nc", 0..4);
    key(&mut app, &ctx, Key::ArrowDown, M::ALT);
    assert_eq!(app.tab().doc.text.as_str(), "c\r\na\r\nb");
    app.run_tool(&ctx, Tool::Comment);
    assert_eq!(app.tab().doc.text.as_str(), "c\r\n// a\r\n// b");
    app.run_tool(&ctx, Tool::Comment);
    assert_eq!(app.tab().doc.text.as_str(), "c\r\na\r\nb");
    app.select_in_editor(&ctx, 0..7);
    app.execute(AppCommand::LineCursors, &ctx);
    frame(&mut app, &ctx, vec![Event::Paste("1\n2\n3".into())]);
    assert_eq!(app.tab().doc.text.as_str(), "c1\r\na2\r\nb3");
    key(&mut app, &ctx, Key::Z, M::COMMAND);
    assert_eq!(app.tab().multi.count(), 3);
}
#[test]
fn conversions_keep_unicode_and_final_newline() {
    let convert = |t, s: &str| {
        tools::convert(
            t,
            s,
            "=",
            Indent {
                tabs: false,
                width: 4,
            },
            true,
        )
    };
    assert_eq!(
        convert(Tool::Upper, "istanbul ı").as_deref(),
        Some("İSTANBUL I")
    );
    assert_eq!(convert(Tool::Lower, "İZMİR I").as_deref(), Some("izmir ı"));
    assert_eq!(
        convert(Tool::Natural, "v10\nv2\n").as_deref(),
        Some("v2\nv10\n")
    );
    assert_eq!(
        convert(Tool::Unique, "a\na\nb\n").as_deref(),
        Some("a\nb\n")
    );
    assert_eq!(
        convert(Tool::Align, "a=x\nbbb=y").as_deref(),
        Some("a   =x\nbbb =y")
    );
    for (encode, decode) in [
        (Tool::Url, Tool::Unurl),
        (Tool::B64, Tool::Unb64),
        (Tool::Html, Tool::Unhtml),
    ] {
        let s = "<Örnek /> • 🌍";
        assert_eq!(
            convert(encode, s)
                .and_then(|t| convert(decode, &t))
                .as_deref(),
            Some(s)
        );
    }
    let payload = r#"{"a":12345678901234567890123456789,"a":[{},1.00,"ş \" a"]}"#;
    let pretty = convert(Tool::Pretty, payload);
    assert!(
        pretty
            .as_ref()
            .is_some_and(|s| s.starts_with("{\n  \"a\": 123"))
    );
    assert_eq!(
        pretty.and_then(|s| convert(Tool::Compact, &s)).as_deref(),
        Some(payload)
    );
    assert!(convert(Tool::Pretty, "{").is_none());
    assert!(convert(Tool::Xml, "<a></b>").is_none());
}
#[test]
fn palette_can_open_and_run_filtered_action() {
    let (mut app, ctx) = editor("alpha", 0..5);
    key(&mut app, &ctx, Key::P, M::COMMAND | M::SHIFT);
    assert_eq!(app.desk.page, Some(Tool::Palette));
    frame(&mut app, &ctx, vec![]);
    frame(&mut app, &ctx, vec![Event::Text("indent lines".into())]);
    key(&mut app, &ctx, Key::Enter, M::NONE);
    assert_eq!(app.tab().doc.text.as_str(), "    alpha");
}
#[test]
fn folding_is_visual_and_keeps_the_source_intact() {
    let source = "fn example() {\r\n    hello\r\n    world\r\n}\r\n";
    let (mut app, ctx) = editor(source, 2..2);
    app.desk.prefs.numbers = true;
    app.desk.prefs.minimap = true;
    app.desk.prefs.guides = true;
    app.desk.prefs.spaces = true;
    app.run_tool(&ctx, Tool::Fold);
    frame(&mut app, &ctx, vec![]);
    assert_eq!(app.tab().local.folds.len(), 1);
    assert_eq!(app.tab().doc.text.as_str(), source);
    app.run_tool(&ctx, Tool::Unfold);
    assert!(app.tab().local.folds.is_empty());
    assert!(!app.tab().doc.dirty);
}

#[test]
fn indent_many_ranges_on_one_line_preserves_every_selection() {
    let text = "a a\r\na";
    let (mut app, ctx) = editor(text, 0..1);
    app.execute(AppCommand::SelectOccurrences, &ctx);
    key(&mut app, &ctx, Key::Tab, M::NONE);
    assert_eq!(app.tab().doc.text.as_str(), "    a a\r\n    a");
    key(&mut app, &ctx, Key::Tab, M::SHIFT);
    assert_eq!(app.tab().doc.text.as_str(), text);
    frame(&mut app, &ctx, vec![Event::Text("b".into())]);
    assert_eq!(app.tab().doc.text.as_str(), "b b\r\nb");
}
#[test]
fn remove_most_recent_caret_above() {
    let (mut app, ctx) = editor("a\nb\nc", 5..5);
    for _ in 0..2 {
        app.run_tool(&ctx, Tool::MoreUp);
    }
    assert_eq!(app.tab().multi.count(), 3);
    app.run_tool(&ctx, Tool::Less);
    frame(&mut app, &ctx, vec![Event::Text("!".into())]);
    assert_eq!(app.tab().doc.text.as_str(), "a\nb!\nc!");
}

fn fold_fixture(source: &str) -> (RustdownApp, egui::Context) {
    let (mut app, ctx) = editor(source, 0..0);
    let tab = app.tab_mut();
    tab.doc.path = Some("test.js".into());
    let text = tab.doc.text.clone();
    tab.code.report = Some(Arc::new(crate::code::scan::Report::build(
        text.clone(),
        text,
        "JavaScript",
        None,
    )));
    tab.doc.editor_galley_cache = None;
    frame(&mut app, &ctx, vec![]);
    (app, ctx)
}
fn click_fold(app: &mut RustdownApp, ctx: &egui::Context, line: usize) -> Result<(), &'static str> {
    frame(app, ctx, vec![]);
    let id = app.tab().editor_id().with(("fold", line));
    let pos = ctx.read_response(id).ok_or("missing arrow")?.rect.center();
    frame(app, ctx, vec![Event::PointerMoved(pos)]);
    for pressed in [true, false] {
        frame(
            app,
            ctx,
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: M::NONE,
                },
            ],
        );
    }
    frame(app, ctx, vec![]);
    Ok(())
}
#[test]
fn folding_arrows_keep_nested_state_and_saved_bytes() -> Result<(), Box<dyn std::error::Error>> {
    let src =
        "function test() {\r\n  const list = [\r\n    \"} şğİ ]\", // }\r\n    2\r\n  ];\r\n}\r\n";
    let (mut app, ctx) = fold_fixture(src);
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("test.js");
    app.tab_mut().doc.path = Some(path.clone());
    let height = |app: &RustdownApp| {
        app.tab()
            .doc
            .editor_galley_cache
            .as_ref()
            .map_or(0., |c| c.galley.size().y)
    };
    let full = height(&app);
    click_fold(&mut app, &ctx, 2)?;
    assert_eq!(app.tab().local.folds.len(), 1);
    let inner = height(&app);
    assert!(inner + 10. < full, "{inner} {full}");
    click_fold(&mut app, &ctx, 1)?;
    assert_eq!(app.tab().local.folds.len(), 2);
    assert!(height(&app) + 10. < inner);
    assert_eq!(app.tab().history.available(), (false, false));
    assert!(!app.tab().doc.dirty);
    assert!(app.tab_mut().save_doc(false));
    assert_eq!(std::fs::read_to_string(path)?, src);
    click_fold(&mut app, &ctx, 1)?;
    assert_eq!(app.tab().local.folds.len(), 1);
    assert!((height(&app) - inner).abs() < 0.5);
    app.code.settings.hide_numbers = true;
    app.word_wrap = !app.word_wrap;
    frame(&mut app, &ctx, vec![]);
    click_fold(&mut app, &ctx, 2)?;
    assert!(
        app.tab().local.folds.is_empty(),
        "{:?}",
        app.tab().local.folds
    );
    Ok(())
}
#[test]
fn folding_keyboard_reveals_search_and_skips_non_code() -> Result<(), &'static str> {
    let src =
        "const text = '{'; // (\n/* [ \n test \n ] */\ncall(\n  'şehir',\n  2\n);\n{ }\n[\n}\n";
    let (mut app, ctx) = fold_fixture(src);
    let report = app.tab().analysis().ok_or("report")?;
    assert_eq!(report.blocks.len(), 1);
    assert_eq!(report.blocks[0].0, 5);
    let i = src.find("şehir").ok_or("word")?;
    app.select_span(&ctx, i..i, false);
    key(&mut app, &ctx, Key::B, M::COMMAND | M::CTRL | M::ALT);
    frame(&mut app, &ctx, vec![]);
    assert_eq!(app.tab().local.folds.len(), 1);
    assert_eq!(
        cursor(&ctx, app.tab()).primary.index,
        src.find("call(").ok_or("call")? + 5
    );
    app.search.visible = true;
    app.search.query = "şehir".into();
    app.select_span(&ctx, i..i + "şehir".len(), false);
    frame(&mut app, &ctx, vec![]);
    assert!(app.tab().local.folds.is_empty());
    assert_eq!(app.tab().doc.text.as_str(), src);
    Ok(())
}

#[test]
fn folding_shifts_on_unrelated_utf8_edits_and_undo_is_safe() -> Result<(), &'static str> {
    let src = "// test\nfunction f() {\n  alert('ş');\n}\n";
    let (mut app, ctx) = fold_fixture(src);
    click_fold(&mut app, &ctx, 2)?;
    let prefix = "öğ";
    app.select_span(&ctx, 0..0, false);
    frame(&mut app, &ctx, vec![Event::Text(prefix.into())]);
    assert_eq!(app.tab().local.folds.len(), 1);
    let range = app.tab().local.folds[0].clone();
    assert_eq!(&app.tab().doc.text[range], "  alert('ş');\n");
    key(&mut app, &ctx, Key::Z, M::COMMAND | M::CTRL);
    assert_eq!(app.tab().doc.text.as_str(), src);
    assert!(app.tab().local.folds.is_empty());
    Ok(())
}
