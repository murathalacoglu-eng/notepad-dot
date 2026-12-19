use super::*;
use egui::Event;

fn report(lang: &'static str, s: &str) -> Report {
    let source = Arc::new(s.to_owned());
    Report::build(source.clone(), source, lang, None)
}
#[test]
fn grammar_and_incremental_repairs() {
    for (lang, source) in [
        ("PHP", "<?php function sum($a, $b) { return $a + $b; }"),
        ("Python", "def çarp(a,b):\n    return a*b\n"),
        ("SQL", "SELECT id FROM users WHERE id = 1;"),
        ("JavaScript", "const a = 3;"),
        ("TypeScript", "let b: string = 'ok';"),
        ("TSX", "const title = <span>Test</span>;"),
        ("HTML", "<p>abc</p>"),
        ("XML", "<root><a/></root>"),
        ("CSS", "p {color: red;}"),
        ("JSON", r#"{"n":1}"#),
    ] {
        let v = report(lang, source);
        assert!(v.tree.is_some() && !v.tokens.is_empty(), "{lang}");
        assert!(v.errors.is_empty(), "{lang}: {:?}", v.errors);
    }
    let bad = report("Python", "def selam(ş:\r\n  print('🌎')\r\n");
    assert!(!bad.errors.is_empty());
    let new = Arc::new("def selam(ş):\r\n  print('🌎')\r\n".into());
    let repaired = Report::build(new, bad.source.clone(), "Python", Some(&bad));
    assert!(repaired.errors.is_empty());
    assert_eq!(repaired.changes.len(), 1);
}
#[test]
fn mixed_file_and_lexer_ranges_are_correct() {
    let s = "<main><?php $fiyat = 7; // 'abc\r\necho $fiyat; ?><script>function test() {return 3;}</script><style>a{color:red}</style></main>";
    let r = report("PHP", s);
    let kind = |w: &str, k| r.tokens.iter().any(|t| s[t.r.clone()] == *w && t.kind == k);
    assert!(
        kind("main", Kind::Tag)
            && kind("$fiyat", Kind::Variable)
            && kind("test", Kind::Function)
            && kind("color", Kind::Key)
    );
    assert_eq!(
        r.tokens
            .iter()
            .filter(|t| &s[t.r.clone()] == "$fiyat")
            .count(),
        2
    );
    for pair in r.tokens.windows(2) {
        assert!(pair[0].r.end <= pair[1].r.start);
    }
    let mut parts = crate::editor::raw_sections(&egui::Style::default(), s);
    colorize(&mut parts, &r.tokens, false);
    assert_eq!(
        parts
            .iter()
            .map(|p| &s[p.byte_range.clone()])
            .collect::<String>(),
        s
    );
    assert!(report("JavaScript", &"x".repeat(70000)).reduced);
}
#[test]
fn extensions_bare_names_and_unicode() {
    for (path, expected) in [
        (".env.production", "dotenv"),
        ("Dockerfile", "Dockerfile"),
        ("Örnek.PHP", "PHP"),
        ("index.jsx", "JavaScript"),
        ("nginx.conf", "Nginx"),
        ("app.tsx", "TSX"),
        ("README", "Text"),
    ] {
        assert_eq!(
            language::detect(&language::key(Path::new(path)), ""),
            expected
        );
    }
    assert_eq!(
        language::detect("run", "#!/usr/bin/env python3\n"),
        "Python"
    );
    let s = "🌎 $ürün.test";
    assert_eq!(&s[input::word(s, 8)], "$ürün");
}
pub(super) fn editor(lang: &'static str, s: &str) -> (RustdownApp, egui::Context) {
    let ctx = egui::Context::default();
    assert!(crate::ui_style::configure_fonts(&ctx).is_ok());
    let mut app = RustdownApp {
        mode: crate::Mode::Raw,
        ..Default::default()
    };
    let r = report(lang, s);
    app.tab_mut().doc.text = r.source.clone();
    app.tab_mut().doc.base_text = r.base.clone();
    app.choose_language(Some(lang));
    app.tab_mut().code.report = Some(Arc::new(r));
    frame(&mut app, &ctx, vec![]);
    (app, ctx)
}
pub(super) fn frame(app: &mut RustdownApp, ctx: &egui::Context, events: Vec<Event>) {
    let mut raw = crate::diagnostics::diagnostics_raw_input();
    raw.events = events;
    let _ = ctx.run(raw, |ctx| {
        app.handle_keyboard_shortcuts(ctx);
        egui::CentralPanel::default().show(ctx, |ui| app.show_editor(ui));
        app.code_windows(ctx);
    });
}
fn key(k: Key) -> Event {
    Event::Key {
        key: k,
        modifiers: M::NONE,
        pressed: true,
        repeat: false,
        physical_key: None,
    }
}
#[test]
fn click_places_caret_and_double_click_selects_code_token() {
    for (lang, text, token) in [
        ("PHP", "<?php $price = 1;", "$price"),
        ("JavaScript", "const total_cost = 1;", "total_cost"),
        ("Python", "def hesapla(x):", "hesapla"),
        ("SQL", "SELECT user_id FROM users", "user_id"),
        ("CSS", "p { background-color: red; }", "background-color"),
        ("Python", "def değişken(x):", "değişken"),
        ("JavaScript", "let a=price-tax;", "price"),
        ("HTML", "<div data-name=\"abc\">", "data-name"),
    ] {
        let (mut app, ctx) = editor(lang, text);
        let start = text
            .split_once(token)
            .map_or(0, |(prefix, _)| prefix.chars().count());
        let end = start + token.chars().count();
        let pos = egui::pos2(8.0f32.mul_add(8., 62.), 16.);
        for count in 1..=3 {
            for pressed in [true, false] {
                frame(
                    &mut app,
                    &ctx,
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
            let selection = app.editor_selection(&ctx);
            match count {
                1 => assert!(
                    selection.is_empty() && (start..end).contains(&selection.start),
                    "{lang} {selection:?}"
                ),
                2 => assert_eq!(selection, start..end, "{lang}"),
                _ => assert_eq!(selection, 0..text.chars().count(), "{lang}"),
            }
        }
    }
}
#[test]
fn snippets_and_tag_pairing_use_undoable_edits() {
    let (mut app, ctx) = editor("Python", "de");
    app.select_in_editor(&ctx, 2..2);
    frame(&mut app, &ctx, vec![]);
    app.suggest(&ctx, true);
    frame(&mut app, &ctx, vec![key(Key::Tab)]);
    assert!(
        app.tab().doc.text.starts_with("def name("),
        "{}",
        app.tab().doc.text
    );
    frame(&mut app, &ctx, vec![Event::Text("selam".into())]);
    frame(&mut app, &ctx, vec![key(Key::Tab)]);
    assert_eq!(app.editor_selection(&ctx), 10..14);
    let (mut app, ctx) = editor("HTML", "<div");
    app.select_in_editor(&ctx, 4..4);
    frame(&mut app, &ctx, vec![]);
    frame(&mut app, &ctx, vec![Event::Text(">".into())]);
    assert_eq!(app.tab().doc.text.as_str(), "<div></div>");
}
#[test]
fn drafts_keep_the_original_and_check_its_version() {
    let (mut app, ctx) = editor("JavaScript", "let a = 3;");
    app.select_in_editor(&ctx, 4..5);
    app.code_tool(&ctx, Tool::Extract);
    assert_eq!(app.tab().doc.text.as_str(), "a");
    app.change(&ctx, 0..1, "abc", 3..3, false);
    app.code_tool(&ctx, Tool::Apply);
    let Some(review) = app.code.review.as_ref() else {
        unreachable!()
    };
    assert_eq!(review.new, "abc");
    assert_eq!(review.r, 4..5);
    assert_eq!(app.tabs[0].doc.text.as_str(), "let a = 3;");
}

#[test]
fn syntax_colors_stay_on_utf8_boundaries_and_markup_pairs_are_scoped() {
    let r = report("HTML", "<div><div>ş</div></div>");
    assert_eq!(r.paired_tag(&(1..4)), Some(20..23));
    for text in ["<span>🌍</span>", "<div><div>😊</div></div>", "<div>", ""] {
        let mut parts = crate::editor::raw_sections(&egui::Style::default(), text);
        colorize(&mut parts, &r.shifted(text), true);
        assert_eq!(
            parts
                .iter()
                .map(|p| &text[p.byte_range.clone()])
                .collect::<String>(),
            text
        );
    }
}
#[test]
fn code_chrome_problems_and_review_render_in_one_window() {
    let (mut app, ctx) = editor("JavaScript", "const x = ;");
    app.code.symbols = true;
    app.code.dock = Some(Tool::Problems);
    for tool in [
        Tool::Symbols,
        Tool::Color,
        Tool::Rename,
        Tool::SqlView,
        Tool::Peek,
        Tool::Runner,
    ] {
        app.code_tool(&ctx, tool);
        let _ = ctx.run(crate::diagnostics::diagnostics_raw_input(), |ctx| {
            app.show_menu_bar(ctx);
            app.show_status_bar(ctx);
            app.code_panels(ctx);
            app.show_content_panels(ctx);
            app.code_windows(ctx);
        });
        app.code.window = None;
    }
    app.review(
        app.tab().id,
        app.tab().doc.text.clone(),
        10..10,
        "42".into(),
    );
    frame(&mut app, &ctx, vec![key(Key::Escape)]);
    assert_eq!(app.tab().doc.text.as_str(), "const x = ;");
}
#[test]
fn file_drop_on_code_inserts_path_and_undo_restores_clean_state() {
    let (mut app, ctx) = editor("Python", "a = ''");
    app.tab_mut().doc.base_text = app.tab().doc.text.clone();
    let mut raw = crate::diagnostics::diagnostics_raw_input();
    let path = std::env::temp_dir().join("örnek klasör").join("resim.png");
    raw.dropped_files.push(egui::DroppedFile {
        path: Some(path.clone()),
        ..Default::default()
    });
    raw.events.push(Event::PointerMoved(egui::pos2(180., 17.)));
    let _ = ctx.run(raw, |ctx| {
        app.handle_keyboard_shortcuts(ctx);
    });
    assert_eq!(
        app.tab().doc.text.as_str(),
        format!("a = ''{}", path.display())
    );
    assert!(app.tab().doc.dirty);
    frame(&mut app, &ctx, vec![]);
    let mut undo = key(Key::Z);
    if let Event::Key { modifiers, .. } = &mut undo {
        *modifiers = M::COMMAND;
    }
    frame(&mut app, &ctx, vec![undo]);
    assert_eq!(app.tab().doc.text.as_str(), "a = ''");
    assert!(!app.tab().doc.dirty);
}
#[test]
fn tab_accepts_the_first_automatic_suggestion() {
    let (mut app, ctx) = editor("Python", "d");
    app.select_in_editor(&ctx, 1..1);
    frame(&mut app, &ctx, vec![]);
    frame(&mut app, &ctx, vec![Event::Text("e".into())]);
    frame(&mut app, &ctx, vec![key(Key::Tab)]);
    assert!(app.tab().doc.text.starts_with("def name("));
}
#[test]
fn line_numbers_follow_document_type_and_persist() {
    let (mut app, ctx) = editor("Python", "a");
    app.execute(crate::AppCommand::ToggleNumbers, &ctx);
    assert!(app.preferences().code_settings.hide_numbers);
    app.choose_language(Some("Text"));
    app.execute(crate::AppCommand::ToggleNumbers, &ctx);
    let prefs = app.preferences();
    assert!(prefs.editor_options.numbers && prefs.code_settings.hide_numbers);
}
#[test]
fn automatic_completion_after_typing_and_cancel() {
    let (mut app, ctx) = editor("Python", "d");
    app.select_in_editor(&ctx, 1..1);
    frame(&mut app, &ctx, vec![]);
    frame(&mut app, &ctx, vec![Event::Text("e".into())]);
    assert!(
        app.code
            .completion
            .as_ref()
            .is_some_and(|p| p.items.iter().any(|v| v.label == "def"))
    );
    frame(&mut app, &ctx, vec![key(Key::Escape)]);
    assert!(app.code.completion.is_none());
    assert_eq!(app.tab().doc.text.as_str(), "de");
}
#[test]
#[ignore = "performance measurements on release builds"]
fn code_typing_timing() {
    let mut data = "const cost = (n) => n * 1.18;\n".repeat(3600);
    data.truncate(102_400);
    let (mut app, ctx) = editor("JavaScript", &data);
    app.select_in_editor(&ctx, 6..6);
    frame(&mut app, &ctx, vec![]);
    let mut samples = Vec::new();
    for _ in 0..24 {
        let now = std::time::Instant::now();
        frame(&mut app, &ctx, vec![Event::Text("k".into())]);
        samples.push(now.elapsed());
    }
    samples.sort_unstable();
    eprintln!(
        "100 KiB JS, editor input+layout (no OS/GPU): median {:?}, p95 {:?}",
        samples[12], samples[22]
    );
}
