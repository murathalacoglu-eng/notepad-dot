use super::*;
use egui::Event;

#[test]
fn navigation_marks_only_whole_code_tokens_and_respects_php_scope() {
    let text = "<?php function a() { $ip = 1; } function b($ip) { echo $ip; echo $ip2; echo '$ip'; /* $ip */ }";
    let r = report("PHP", text);
    let pos = text.find("echo $ip").unwrap_or_else(|| unreachable!()) + 5;
    let found: Vec<_> = r.occurrences(pos + 3, 0..text.len()).collect();
    assert_eq!(found.len(), 3);
    assert_eq!(r.local_definition("$ip", pos), Some(found[1].clone()));
    assert_eq!(
        r.occurrences(pos, pos..text.len()).collect::<Vec<_>>(),
        std::iter::once(pos..pos + 3).collect::<Vec<_>>()
    );
    assert_eq!(
        r.occurrences(
            text.find("/*").unwrap_or_else(|| unreachable!()) + 4,
            0..text.len()
        )
        .count(),
        0
    );
    for (lang, source, name) in [
        ("Python", "değer = 1\nprint(değer, değer2)", "değer"),
        ("JavaScript", "let sum = 1; sum++; // sum", "sum"),
        ("SQL", "SELECT UserId FROM users WHERE userid=3", "UserId"),
    ] {
        let report = report(lang, source);
        assert_eq!(
            report
                .occurrences(
                    source.find(name).unwrap_or_else(|| unreachable!()),
                    0..source.len()
                )
                .count(),
            2,
            "{lang}"
        );
    }
}

#[test]
fn navigation_ctrl_hover_and_click_follow_a_php_variable() {
    let text = "<?php $mikrotik->show();\n$mikrotik = new Client();";
    let (mut app, ctx) = editor("PHP", text);
    let pos = egui::pos2(126., 16.);
    for press in [None, Some(true), Some(false)] {
        let mut raw = crate::diagnostics::diagnostics_raw_input();
        raw.modifiers = M::CTRL | M::COMMAND;
        raw.events.push(Event::PointerMoved(pos));
        if let Some(pressed) = press {
            raw.events.push(Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: raw.modifiers,
            });
        }
        let result = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.show_editor(ui));
        });
        if press.is_none() {
            assert_eq!(
                result.platform_output.cursor_icon,
                egui::CursorIcon::PointingHand
            );
        }
    }
    let start = text.rfind("$mikrotik").unwrap_or_else(|| unreachable!());
    assert_eq!(app.editor_selection(&ctx), start..start + 9);
    assert!(!app.tab().doc.dirty);
}

#[test]
fn navigation_follows_a_single_external_definition_without_a_folder_panel() -> std::io::Result<()> {
    let temp = tempfile::tempdir()?;
    let target = temp.path().join("client.php");
    let source = "<?php\nclass Client {\n public function printSearchMikrotik() {}\n}";
    std::fs::write(&target, source)?;
    let call = "<?php $mikrotik->printSearchMikrotik();";
    let (mut app, ctx) = editor("PHP", call);
    app.tab_mut().doc.path = Some(temp.path().join("index.php"));
    let start = call
        .find("printSearchMikrotik")
        .unwrap_or_else(|| unreachable!());
    app.definition(&ctx, start, false);
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while app.code.project.lookup.is_some() {
        assert!(std::time::Instant::now() < deadline);
        app.index_project(&ctx, false);
        std::thread::sleep(Duration::from_millis(4));
    }
    assert!(app.tab().has_path(&crate::tab::canonical_path(&target)));
    assert_eq!(&source[app.editor_selection(&ctx)], "printSearchMikrotik");
    assert!(app.code.window.is_none());
    Ok(())
}

#[test]
fn navigation_never_picks_an_ambiguous_target_or_steals_a_moved_caret() -> std::io::Result<()> {
    let temp = tempfile::tempdir()?;
    let call = "calculate();";
    let (mut app, ctx) = editor("JavaScript", call);
    app.tab_mut().doc.path = Some(temp.path().join("main.js"));
    for file in ["first.js", "second.js"] {
        std::fs::write(temp.path().join(file), "export function calculate() {}")?;
    }
    app.definition(&ctx, 0, false);
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while app.code.project.lookup.is_some() {
        assert!(std::time::Instant::now() < deadline);
        app.index_project(&ctx, false);
        std::thread::sleep(Duration::from_millis(4));
    }
    assert!(app.code.window == Some(Tool::Workspace));
    assert_eq!(app.tabs.len(), 1);
    app.code.window = None;
    std::fs::remove_file(temp.path().join("second.js"))?;
    app.definition(&ctx, 0, false);
    app.select_in_editor(&ctx, 8..8);
    while app.code.project.lookup.is_some() {
        assert!(std::time::Instant::now() < deadline);
        app.index_project(&ctx, false);
        std::thread::sleep(Duration::from_millis(4));
    }
    assert_eq!(app.tabs.len(), 1);
    assert!(app.code.window.is_none());
    Ok(())
}

fn report(lang: &'static str, s: &str) -> Report {
    let source = Arc::new(s.to_owned());
    Report::build(source.clone(), source, lang, None)
}
#[test]
fn new_lines_remain_in_diff_without_a_gutter_bar() {
    let text = "<html>\n</html>";
    let ctx = egui::Context::default();
    assert!(crate::ui_style::configure_fonts(&ctx).is_ok());
    for (base, expect_bar) in [("", false), ("<div>\n</div>", true)] {
        let report = Report::build(Arc::new(text.into()), Arc::new(base.into()), "HTML", None);
        assert_eq!(report.changes.len(), 1);
        let output = ctx.run(crate::diagnostics::diagnostics_raw_input(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let mut value = text.to_owned();
                let mut edit = egui::TextEdit::multiline(&mut value).show(ui);
                input::paint(ui, &mut edit, &report, &[], false);
            });
        });
        let has_bar = output.shapes.iter().any(|s| {
            matches!(&s.shape,
            egui::Shape::Rect(rect) if rect.fill == Color32::from_rgb(49, 177, 112)
                || rect.fill == Color32::from_rgb(69, 157, 225))
        });
        assert_eq!(has_bar, expect_bar, "{:?}", report.changes);
    }
}

#[test]
fn apps_script_highlights_and_completes_service_calls() {
    let lang = "Google Apps Script";
    let source = "function onOpen() { const sayfa = SpreadsheetApp.getActiveSheet(); }";
    let r = report(lang, source);
    assert!(r.tree.is_some() && r.errors.is_empty());
    for (name, kind) in [
        ("function", Kind::Key),
        ("SpreadsheetApp", Kind::Name),
        ("getActiveSheet", Kind::Function),
    ] {
        assert!(
            r.tokens
                .iter()
                .any(|t| &source[t.r.clone()] == name && t.kind == kind),
            "{name}"
        );
    }
    for (prefix, completed) in [
        ("Spreadsh", "SpreadsheetApp"),
        (
            "SpreadsheetApp.getActiveSh",
            "SpreadsheetApp.getActiveSheet",
        ),
        ("GmailApp.sendE", "GmailApp.sendEmail"),
    ] {
        let (mut app, ctx) = editor(lang, prefix);
        app.select_in_editor(&ctx, prefix.len()..prefix.len());
        app.suggest(&ctx, false);
        frame(&mut app, &ctx, vec![key(Key::Tab)]);
        assert_eq!(app.tab().doc.text.as_str(), completed);
    }
}
#[test]
fn apps_script_paste_respects_markdown_and_explicit_language() {
    let source = "function onOpen() { SpreadsheetApp.getUi(); }";
    assert!(!language::apps_script_paste("// SpreadsheetApp.getUi()"));
    assert!(!language::apps_script_paste(
        "~~~gs\nSpreadsheetApp.getUi()\n~~~"
    ));
    assert!(!language::apps_script_paste(
        "const text = 'GmailApp.search()';"
    ));
    assert!(!language::apps_script_paste("A note\nLogger.log('test');"));
    assert!(language::apps_script_paste(
        "// örnek\nconst ss = SpreadsheetApp.getActiveSpreadsheet();"
    ));
    for (choice, expected) in [(None, "Google Apps Script"), (Some("Markdown"), "Markdown")] {
        let (mut app, ctx) = editor("Markdown", "");
        app.choose_language(choice);
        app.select_in_editor(&ctx, 0..0);
        frame(&mut app, &ctx, vec![Event::Paste(source.into())]);
        assert_eq!(app.tab().doc.text.as_str(), source);
        assert_eq!(app.language(), expected);
    }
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
fn reopening_uses_each_files_own_language() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let mut app = RustdownApp::default();
    for (name, lang) in [
        ("sayfa.HTML", "HTML"),
        ("a.htm", "HTML"),
        ("a.js", "JavaScript"),
        ("a.css", "CSS"),
        ("a.php", "PHP"),
        ("a.gs", "Google Apps Script"),
        ("a.py", "Python"),
        ("a.sql", "SQL"),
        ("a.json", "JSON"),
        ("a.md", "Markdown"),
        ("a.txt", "Text"),
    ] {
        let path = dir.path().join(name);
        std::fs::write(&path, "<html>")?;
        app.open_path(path);
        assert_eq!(app.language(), lang, "{name}");
    }
    let file = dir.path().join("a.txt");
    app.select_document_language(Some("HTML"));
    let saved = toml::to_string(&app.code.settings)?;
    let mut fresh = RustdownApp::default();
    fresh.code.settings = toml::from_str(&saved)?;
    fresh.open_path(crate::tab::canonical_path(&file));
    assert_eq!(fresh.language(), "HTML");
    assert!(fresh.coding());
    fresh.open_path(dir.path().join("b.txt"));
    assert_eq!(fresh.language(), "Text");
    fresh.open_path(file);
    fresh.select_document_language(None);
    assert_eq!(fresh.language(), "Text");
    assert!(fresh.code.settings.file_languages.is_empty());
    Ok(())
}

#[test]
fn language_choice_follows_the_file_between_alias_and_full_path()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let folder = dir.path().join("folder");
    std::fs::create_dir(&folder)?;
    let file = dir.path().join("template.txt");
    std::fs::write(&file, "content")?;
    let alias = folder.join("..").join("template.txt");
    for (source, dest) in [(&alias, &file), (&file, &alias)] {
        let mut app = RustdownApp::default();
        app.open_path(source.clone());
        app.select_document_language(Some("HTML"));
        let mut fresh = RustdownApp::default();
        fresh.code.settings = app.code.settings;
        fresh.open_path(dest.clone());
        assert_eq!(fresh.language(), "HTML");
        assert_eq!(fresh.tab().doc.path.as_ref(), Some(dest));
        fresh.select_document_language(None);
        assert_eq!(fresh.language(), "Text");
        assert!(fresh.code.settings.file_languages.is_empty());
    }
    Ok(())
}

#[test]
fn unnamed_html_and_changes_to_a_known_extension() {
    let mut app = RustdownApp::default();
    app.tab_mut().doc.text = Arc::new("\u{feff}  <HTML lang=\"tr\">".into());
    assert_eq!(app.language(), "HTML");
    app.tab_mut().doc.text = Arc::new("<html-example>".into());
    assert_eq!(app.language(), "Markdown");
    app.select_document_language(Some("HTML"));
    assert_eq!(app.tab().selected_extension(), Some("html"));
    app.tab_mut().doc.path = Some("script.JS".into());
    app.tab_mut().adopt_file_extension();
    assert_eq!(app.language(), "JavaScript");
}

#[test]
fn extensions_bare_names_and_unicode() {
    for (path, expected) in [
        (".env.production", "dotenv"),
        ("Dockerfile", "Dockerfile"),
        ("Örnek.PHP", "PHP"),
        ("index.jsx", "JavaScript"),
        ("İşlem.GS", "Google Apps Script"),
        ("appsscript.json", "JSON"),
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

#[test]
#[ignore = "Run in optimized builds without concurrent workloads"]
fn latency_suite() {
    use std::time::Instant;
    let root = tempfile::tempdir().unwrap_or_else(|_| unreachable!());
    for (lang, head, line) in [
        ("PHP", "<?php\n", "$cost = 1.18 * $amount;\n"),
        ("JavaScript", "", "const cost = (n) => n * 1.18;\n"),
    ] {
        for size in [102_400, 1_048_576] {
            let mut text = format!(
                "{head}{}\n",
                line.repeat((size - head.len() - 1) / line.len())
            );
            text.push_str(&" ".repeat(size - text.len()));
            let (mut app, ctx) = editor(lang, &text);
            app.select_in_editor(&ctx, head.len()..head.len());
            frame(&mut app, &ctx, vec![]);
            if std::env::var_os("NOTEPAD_BENCH_STAGES").is_some() && size == 102_400 {
                let t = Instant::now();
                let mut changed = text.clone();
                changed.insert(size / 2, 'x');
                let copy = t.elapsed();
                let t = Instant::now();
                let change = scan::edit(&text, &changed);
                let _ = std::hint::black_box((
                    lsp::position(&text, change.start_byte),
                    lsp::position(&text, change.old_end_byte),
                ));
                let sync = t.elapsed();
                let t = Instant::now();
                let _ =
                    std::hint::black_box(byte_to_char(&changed, char_to_byte(&changed, size / 2)));
                let position = t.elapsed();
                let t = Instant::now();
                let _ = std::hint::black_box(scan::diff(&text, &changed));
                let diff = t.elapsed();
                let old = app.tab().code.report.as_deref();
                let t = Instant::now();
                let _ = std::hint::black_box(old.map(|r| r.shifted(&changed)));
                let shift = t.elapsed();
                let t = Instant::now();
                let _ = std::hint::black_box(Report::build(
                    Arc::new(changed),
                    app.tab().doc.base_text.clone(),
                    lang,
                    old,
                ));
                eprintln!(
                    "STAGE {lang} copy {copy:?} sync {sync:?} position {position:?} diff {diff:?} shift {shift:?} report {:?}",
                    t.elapsed()
                );
            }
            let mut samples = Vec::new();
            for _ in 0..200 {
                let now = Instant::now();
                frame(&mut app, &ctx, vec![Event::Text("k".into())]);
                samples.push(now.elapsed());
            }
            assert_eq!(app.tab().doc.text.len(), size + 200);
            samples.sort_unstable();
            eprintln!(
                "INPUT {lang} {size} median {:?} p95 {:?}",
                samples[99], samples[189]
            );
        }
    }
    let (mut app, ctx) = editor("PHP", "<?php file_");
    app.select_in_editor(&ctx, 11..11);
    let path = Arc::new(root.path().to_owned());
    app.explorer.tree = Some(crate::explorer_tree::ExplorerTree::new((*path).clone()));
    app.code.project.root = Some((*path).clone());
    app.code.project.entries = (0..12000)
        .map(|n| project::Entry {
            path: path.clone(),
            line: n,
            name: format!("symbol_{n:05}"),
        })
        .collect();
    let mut times = Vec::new();
    for _ in 0..200 {
        let start = Instant::now();
        app.suggest(&ctx, false);
        frame(&mut app, &ctx, vec![]);
        times.push(start.elapsed());
        assert_eq!(
            app.code
                .completion
                .as_ref()
                .and_then(|c| c.items.first())
                .map(|s| s.label.as_str()),
            Some("file_get_contents")
        );
    }
    times.sort_unstable();
    eprintln!("SUGGEST file_ (12k) p95 {:?}", times[189]);
    times.clear();
    for _ in 0..200 {
        frame(&mut app, &ctx, vec![key(Key::Backspace)]);
        assert_eq!(app.tab().doc.text.as_str(), "<?php file");
        let start = Instant::now();
        frame(&mut app, &ctx, vec![Event::Text("_".into())]);
        times.push(start.elapsed());
        assert_eq!(
            app.code
                .completion
                .as_ref()
                .and_then(|c| c.items.first())
                .map(|s| s.label.as_str()),
            Some("file_get_contents")
        );
    }
    times.sort_unstable();
    eprintln!("INPUT underscore file_ (12k) p95 {:?}", times[189]);
    if std::env::var_os("NOTEPAD_BENCH_INPUT_ONLY").is_some() {
        return;
    }
    for (lang, head, line) in [
        ("PHP", "<?php\n", "$a=1;\n"),
        ("JavaScript", "", "a=1;\n"),
        ("JSON", "", "[1,2,3]"),
        ("CSS", "", "a{color:red}\n"),
        ("SQL", "", "select a,b from c;\n"),
    ] {
        let text = if lang == "JSON" {
            format!("[{}0]", "1234,".repeat(2048))
        } else {
            format!("{head}{}", line.repeat(10240 / line.len()))
        };
        let (mut app, ctx) = editor(lang, &text);
        let mut times = Vec::new();
        for i in 0..21 {
            let s = Instant::now();
            app.smart_format(&ctx, false);
            app.wait_format_for_bench(&ctx);
            assert_ne!(app.tab().doc.text.as_str(), text, "{lang}");
            if i == 0 {
                eprintln!("FORMAT {lang} first {:?}", s.elapsed());
            } else {
                times.push(s.elapsed());
            }
            frame(
                &mut app,
                &ctx,
                vec![Event::Key {
                    key: Key::Z,
                    modifiers: M::COMMAND,
                    pressed: true,
                    repeat: false,
                    physical_key: None,
                }],
            );
            assert_eq!(app.tab().doc.text.len(), text.len());
        }
        times.sort_unstable();
        eprintln!("FORMAT {lang} repeated input p95 {:?}", times[18]);
        times.clear();
        for i in 0..20 {
            let modified = match lang {
                "JSON" => text.replacen("1234", &(4000 + i).to_string(), 1),
                "SQL" => text.replacen("from c", &format!("from t{i}"), 1),
                "CSS" => text.replacen("red", &format!("#ff00{i:02}"), 1),
                _ => text.replacen('1', &(10 + i).to_string(), 1),
            };
            app.tab_mut().doc.text = Arc::new(modified.clone());
            app.tab_mut().bump_edit_seq();
            app.select_in_editor(&ctx, 0..0);
            let s = Instant::now();
            app.smart_format(&ctx, false);
            app.wait_format_for_bench(&ctx);
            assert_ne!(*app.tab().doc.text, modified);
            times.push(s.elapsed());
        }
        times.sort_unstable();
        eprintln!("FORMAT {lang} changed input p95 {:?}", times[18]);
    }
    let mut php = String::from("<?php\n");
    for n in 0..140 {
        use std::fmt::Write as _;
        assert!(
            writeln!(
                php,
                "function fiyat{n}($tutar,$adet){{return round($tutar*$adet*1.20,2);}}"
            )
            .is_ok()
        );
    }
    let (mut app, ctx) = editor("PHP", &php);
    for i in 0..3 {
        let src = php.replacen("1.20", &format!("1.2{i}"), 1);
        app.tab_mut().doc.text = Arc::new(src.clone());
        app.tab_mut().bump_edit_seq();
        app.select_in_editor(&ctx, 0..0);
        let start = Instant::now();
        app.smart_format(&ctx, false);
        app.wait_format_for_bench(&ctx);
        assert_ne!(*app.tab().doc.text, src);
        eprintln!(
            "FORMAT PHP functions {} bytes run {i} {:?}",
            src.len(),
            start.elapsed()
        );
    }
}

#[test]
fn php_file_templates_and_utf8_fields() {
    let (mut app, ctx) = editor("PHP", "<?php ");
    app.select_in_editor(&ctx, 6..6);
    for ch in "file_".chars() {
        frame(&mut app, &ctx, vec![Event::Text(ch.to_string())]);
    }
    let labels = app
        .code
        .completion
        .as_ref()
        .map(|p| p.items.iter().map(|s| s.label.as_str()).collect::<Vec<_>>())
        .unwrap_or_default();
    assert_eq!(
        labels.get(..3).unwrap_or_default(),
        ["file_get_contents", "file_put_contents", "file_exists"]
    );
    frame(&mut app, &ctx, vec![Event::Text("p".into())]);
    frame(&mut app, &ctx, vec![key(Key::Tab)]);
    assert_eq!(
        app.tab().doc.text.as_str(),
        "<?php file_put_contents($filename, $data)"
    );
    assert_eq!(app.editor_selection(&ctx), 24..33);
    frame(&mut app, &ctx, vec![Event::Text("'türkçe.txt'".into())]);
    frame(&mut app, &ctx, vec![key(Key::Tab)]);
    assert_eq!(
        app.tab()
            .doc
            .text
            .chars()
            .skip(app.editor_selection(&ctx).start)
            .take(5)
            .collect::<String>(),
        "$data"
    );
    frame(&mut app, &ctx, vec![Event::Text("$içerik".into())]);
    frame(&mut app, &ctx, vec![key(Key::Tab)]);
    assert_eq!(
        app.tab().doc.text.as_str(),
        "<?php file_put_contents('türkçe.txt', $içerik)"
    );
    assert_eq!(
        app.editor_selection(&ctx).start,
        app.tab().doc.text.chars().count()
    );
    assert!(app.tab().code.fields.is_empty());
}
#[test]
fn php_contexts() {
    let names = report("PHP", "<?php $Price = 10; $price = 11;").names;
    assert!(names.contains_key("$Price") && names.contains_key("$price"));
    for (s, result) in [
        ("file_", "file_get_contents"),
        ("<?php FILE_", "file_get_contents"),
        ("<?= file_", "file_get_contents"),
        ("<b><?php file_", "file_get_contents"),
        ("<?php // file_", ""),
        ("<?php 'file_", ""),
        ("<?php ?> <p>file_", ""),
        ("<?php $x->file_", ""),
        ("<?php $db = new PDO('x'); $db?->prep", "prepare"),
        ("<?php PDO::ATTR_AUTO", "ATTR_AUTOCOMMIT"),
    ] {
        let (mut app, ctx) = editor("PHP", s);
        app.select_in_editor(&ctx, s.len()..s.len());
        app.suggest(&ctx, false);
        let first = app
            .code
            .completion
            .as_ref()
            .and_then(|p| p.items.first())
            .map_or("", |s| s.label.as_str());
        assert_eq!(first, result, "{s}");
    }
    let s = "<?php file_put_contents('a,b',foo(1,2), ";
    assert_eq!(php::call(s, s.len()).map(|(_, i)| i), Some(2));
    let (mut app, ctx) = editor("PHP", "<?php file_g('a')");
    app.select_in_editor(&ctx, 12..12);
    app.suggest(&ctx, true);
    frame(&mut app, &ctx, vec![key(Key::Tab)]);
    assert_eq!(app.tab().doc.text.as_str(), "<?php file_get_contents('a')");
}
#[test]
fn php_catalog_for_large_file_and_undo() {
    let s = format!("<?php file_{}", "             \n".repeat(80000));
    let (mut app, ctx) = editor("PHP", &s);
    app.select_in_editor(&ctx, 11..11);
    app.suggest(&ctx, false);
    frame(&mut app, &ctx, vec![key(Key::Tab)]);
    assert!(
        app.tab()
            .doc
            .text
            .starts_with("<?php file_get_contents($filename)")
    );
    frame(
        &mut app,
        &ctx,
        vec![Event::Key {
            key: Key::Z,
            modifiers: M::COMMAND,
            pressed: true,
            repeat: false,
            physical_key: None,
        }],
    );
    assert_eq!(*app.tab().doc.text, s);
}
