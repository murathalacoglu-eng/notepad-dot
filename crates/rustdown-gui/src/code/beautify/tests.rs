#![allow(clippy::unwrap_used, clippy::literal_string_with_formatting_args)]
use super::*;
#[test]
fn native_sql_preserves_identifiers_and_strings() {
    let style = Preferences::default().for_lang("SQL");
    for query in [
        "select a,b from c;",
        "select id,name from users where name='Ä  İ'",
        "select id from users;\nselect id,name from c;",
    ] {
        let output = structural::sql(query, style, "sql").unwrap();
        assert!(output.starts_with("SELECT"), "{output}");
        assert_eq!(
            structural::sql(&output, style, "sql").as_deref(),
            Some(output.as_str())
        );
    }
}
#[test]
fn native_languages() {
    for (lang, s) in [
        ("C#", "class C{void Test(){int n=1;}}"),
        ("C", "int main(){return 0;}"),
        ("Rust", "fn main(){let x=1;}"),
        ("Python", "def f(x):\n  if x:\n     return x+1"),
        ("JSON", "{\"x\":1,\"x\":9007199254740993}"),
        ("Go", "package main\nfunc main(){println(1)}"),
        ("C++", "int main(){return 1;}"),
        ("Java", "class C{int x=0;}"),
    ] {
        let style = Preferences::default().for_lang(lang);
        let output = structural::native(lang, s, style).unwrap();
        eprintln!("{lang} {output:?}");
        assert_eq!(structural::native(lang, &output, style).unwrap(), output);
    }
}

use crate::code::tests::{editor, frame};
use egui::{Key, Modifiers as M};
fn press(k: Key, modifiers: M) -> egui::Event {
    egui::Event::Key {
        key: k,
        modifiers,
        pressed: true,
        repeat: false,
        physical_key: None,
    }
}
fn finish(app: &mut RustdownApp, ctx: &egui::Context) {
    let start = Instant::now();
    while app.code.formatter.job.is_some() || app.code.formatter.expansion.is_some() {
        assert!(start.elapsed() < Duration::from_secs(18));
        let _ = ctx.run(crate::diagnostics::diagnostics_raw_input(), |ctx| {
            app.format_tick(ctx);
            egui::CentralPanel::default().show(ctx, |ui| app.show_editor(ui));
        });
        std::thread::sleep(Duration::from_millis(10));
    }
}
#[test]
fn tab_expands_html() {
    let s = "ul.menu>li*3>a";
    let (mut app, ctx) = editor("HTML", s);
    app.select_in_editor(&ctx, s.len()..s.len());
    frame(&mut app, &ctx, vec![press(Key::Tab, M::NONE)]);
    finish(&mut app, &ctx);
    assert_eq!(
        app.tab().doc.text.matches("<li>").count(),
        3,
        "{}",
        app.tab().doc.text
    );
}
#[test]
fn aliases_and_undo() {
    for (key, m) in [
        (Key::F6, M::ALT),
        (Key::F, M::ALT | M::SHIFT),
        (Key::F, M::ALT | M::COMMAND),
    ] {
        let data = r#"{"city":"İzmir","n":1234567890123456789,"n":2}"#;
        let (mut app, ctx) = editor("JSON", data);
        app.select_in_editor(&ctx, 3..3);
        frame(&mut app, &ctx, vec![press(key, m)]);
        assert!(app.code.formatter.job.is_some(), "{key:?}");
        finish(&mut app, &ctx);
        assert!(app.tab().doc.text.contains("\r\n  \"city\": \"İzmir\""));
        assert!(app.tab().doc.text.contains("1234567890123456789"));
        assert_eq!(app.tab().doc.text.matches("\"n\"").count(), 2);
        assert!(app.tab().doc.dirty);
        frame(&mut app, &ctx, vec![press(Key::Z, M::COMMAND)]);
        assert_eq!(app.tab().doc.text.as_str(), data);
        assert!(!app.tab().doc.dirty);
        frame(&mut app, &ctx, vec![press(Key::Y, M::COMMAND)]);
        assert!(app.tab().doc.dirty);
    }
}
#[test]
fn real_formats_are_stable() {
    for (lang, s) in [
        (
            "PHP",
            "<?php if($user){foreach($users as $item){if($item->active){echo $item->name;}}}",
        ),
        (
            "PHP",
            "<?php if($aktif){ ?><div><script>const fiyat=100;</script><style>.menu{color:red}</style></div><?php } ?>",
        ),
        ("JavaScript", "function sum(a,b){return a+b;}"),
        (
            "Google Apps Script",
            "function onOpen(){SpreadsheetApp.getUi();}",
        ),
        ("SQL", "select id,name from users where name='Ä  İ'"),
        ("CSS", ".menu{color:red}"),
        ("HTML", "<html><body><div><p>text</p></div></body></html>"),
        ("Python", "def f(x):\n  return x+3"),
        ("Rust", "fn main(){let x=2;}"),
        ("C#", "class C{int x=1;}"),
    ] {
        let (mut app, ctx) = editor(lang, s);
        frame(&mut app, &ctx, vec![]);
        app.smart_format(&ctx, false);
        finish(&mut app, &ctx);
        let result = app.tab().doc.text.clone();
        eprintln!("{lang} {:?} {:?}", result, app.code.formatter.toast);
        assert_ne!(result.as_str(), s);
        if s.contains("<script>") {
            assert!(result.contains("const fiyat = 100;") && result.contains("color: red;"));
        }
        app.smart_format(&ctx, false);
        finish(&mut app, &ctx);
        assert_eq!(app.tab().doc.text, result);
    }
}
#[test]
fn invalid_and_stale_results_do_not_apply() {
    let (mut app, ctx) = editor("JSON", "{bad");
    app.smart_format(&ctx, false);
    finish(&mut app, &ctx);
    assert!(!app.tab().doc.dirty && !app.tab().history.available().0);
    let (mut app, ctx) = editor("JavaScript", "let x=1;");
    app.smart_format(&ctx, false);
    app.tab_mut().doc.text = Arc::new("let x=2;".into());
    finish(&mut app, &ctx);
    assert_eq!(app.tab().doc.text.as_str(), "let x=2;");
}
#[test]
fn selected_blocks_remain_selected() {
    let (mut app, ctx) = editor("JavaScript", "let x=1;\nlet y=2;\nlet z=3;");
    let tab = app.tab_mut();
    tab.multi.set_directed(
        &ctx,
        tab.editor_id(),
        &tab.doc.text,
        vec![(0..8, false), (18..26, true)],
    );
    app.smart_format(&ctx, false);
    finish(&mut app, &ctx);
    assert_eq!(
        app.tab().doc.text.as_str(),
        "let x = 1;\nlet y=2;\nlet z = 3;"
    );
    assert_eq!(app.tab().multi.count(), 2);
    frame(&mut app, &ctx, vec![press(Key::Z, M::COMMAND)]);
    assert_eq!(app.tab().multi.count(), 2);
    assert!(!app.tab().doc.dirty);
}

#[test]
fn enter_indent_by_language() {
    for (lang, s, pos, expected) in [
        ("Python", "if ready:", 9, "if ready:\r\n    "),
        ("HTML", "<div></div>", 5, "<div>\r\n  \r\n</div>"),
        ("SQL", "SELECT", 6, "SELECT\r\n  "),
        ("JavaScript", "{}", 1, "{\r\n  \r\n}"),
    ] {
        let (mut app, ctx) = editor(lang, s);
        app.select_in_editor(&ctx, pos..pos);
        frame(&mut app, &ctx, vec![press(Key::Enter, M::NONE)]);
        assert_eq!(app.tab().doc.text.as_str(), expected, "{lang}");
    }
}
#[test]
fn block_languages_keep_strings() {
    for (lang, s) in [
        ("Kotlin", "fun f() {\nprintln(\"}\")\n}"),
        ("Lua", "function f()\nprint(1)\nend"),
        ("Nginx", "server {\nlisten 80;\n}"),
        ("Bash", "if true; then\necho OK\nfi"),
        ("Ruby", "def hello\nputs 'hello'\nend"),
    ] {
        let style = Preferences::default().for_lang(lang);
        let output = indent::format(lang, s, style).unwrap();
        assert!(output.contains("\n  "), "{lang}: {output}");
        assert_eq!(indent::format(lang, &output, style).unwrap(), output);
    }
    assert!(indent::format("Bash", "cat <<EOF\n x\nEOF", Style::default()).is_err());
}

#[test]
fn unnamed_paste_and_explicit_language() {
    let s = r#"{"message":"Merhaba Türkçe"}"#;
    let (mut app, ctx) = editor("Markdown", s);
    app.choose_language(None);
    assert_eq!(app.language(), "Markdown");
    frame(&mut app, &ctx, vec![press(Key::F6, M::ALT)]);
    finish(&mut app, &ctx);
    assert_eq!(app.language(), "JSON");
    assert!(
        app.tab()
            .doc
            .text
            .contains("  \"message\": \"Merhaba Türkçe\"")
    );
    assert_eq!(pasted_language("# Bir başlık"), None);
    assert_eq!(pasted_language("SELECT id FROM kitap"), Some("SQL"));
    assert_eq!(pasted_language("<?php echo 2;"), Some("PHP"));
}
#[test]
fn do_not_format_inside_a_string() {
    let s = "const sample='let i=2;';";
    let (mut app, ctx) = editor("JavaScript", s);
    app.select_in_editor(&ctx, 14..22);
    app.smart_format(&ctx, false);
    finish(&mut app, &ctx);
    assert_eq!(app.tab().doc.text.as_str(), s);
    assert!(!app.tab().doc.dirty);
}
#[test]
fn save_formats_once_and_preserves_eol() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("format.json");
    let s = "{\"a\":1}";
    std::fs::write(&path, s).unwrap();
    std::fs::write(
        dir.path().join(".editorconfig"),
        "root = true\n[*.json]\nindent_size = 4\n",
    )
    .unwrap();
    let (mut app, ctx) = editor("JSON", s);
    app.tab_mut().doc.path = Some(path.clone());
    app.tab_mut().doc.line_ending = EndOfLine::Lf;
    app.tab_mut().doc.dirty = true;
    app.code.settings.formatting.save = true;
    frame(&mut app, &ctx, vec![press(Key::S, M::COMMAND)]);
    finish(&mut app, &ctx);
    assert_eq!(std::fs::read_to_string(path).unwrap(), "{\n    \"a\": 1\n}");
    assert!(!app.tab().doc.dirty);
}

#[test]
fn user_snippet_accepts_tab_and_restores_fields() {
    let (mut app, ctx) = editor("JavaScript", "ya");
    app.code
        .settings
        .formatting
        .snippets
        .entry("JavaScript".into())
        .or_default()
        .insert("yazdir".into(), "console.log(«değer»);".into());
    app.select_in_editor(&ctx, 2..2);
    frame(&mut app, &ctx, vec![]);
    frame(&mut app, &ctx, vec![egui::Event::Text("z".into())]);
    frame(&mut app, &ctx, vec![press(Key::Tab, M::NONE)]);
    assert_eq!(app.tab().doc.text.as_str(), "console.log(değer);");
    assert_eq!(app.editor_selection(&ctx), 12..17);
    let saved = toml::to_string(&app.preferences().code_settings).unwrap();
    let loaded: crate::code::Settings = toml::from_str(&saved).unwrap();
    assert_eq!(
        loaded.formatting.snippets["JavaScript"]["yazdir"],
        "console.log(«değer»);"
    );
}

impl RustdownApp {
    pub(in crate::code) fn wait_format_for_bench(&mut self, ctx: &egui::Context) {
        while self.code.formatter.job.is_some() {
            std::thread::sleep(Duration::from_millis(1));
            let _ = ctx.run(crate::diagnostics::diagnostics_raw_input(), |ctx| {
                self.format_tick(ctx);
                egui::CentralPanel::default().show(ctx, |ui| self.show_editor(ui));
            });
        }
    }
}

#[test]
fn project_style_and_warm_cache_are_isolated() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = dir.path().join(".prettierrc");
    let original = "const a = \"merhaba\";";
    let (mut app, ctx) = editor("JavaScript", original);
    app.tab_mut().doc.path = Some(dir.path().join("örnek.js"));
    for single in [true, false, true] {
        std::fs::write(
            &cfg,
            format!(r#"{{"singleQuote":{single},"semi":{}}}"#, !single),
        )
        .unwrap();
        app.smart_format(&ctx, false);
        finish(&mut app, &ctx);
        assert_eq!(
            app.tab().doc.text.as_str(),
            if single {
                "const a = 'merhaba'"
            } else {
                original
            }
        );
        if single {
            frame(&mut app, &ctx, vec![press(Key::Z, M::COMMAND)]);
        }
    }
}
#[test]
fn switching_tabs_discards_formatting() {
    let original = "const x=1;";
    let (mut app, ctx) = editor("JavaScript", original);
    app.smart_format(&ctx, false);
    app.new_tab();
    finish(&mut app, &ctx);
    assert!(app.tab().doc.text.is_empty());
    assert_eq!(app.tabs[0].doc.text.as_str(), original);
}
#[test]
fn changing_format_options_invalidates_pending_work() {
    let original = "const x=1;";
    let (mut app, ctx) = editor("JavaScript", original);
    app.smart_format(&ctx, false);
    app.tab_mut().local.custom = Some(crate::editing::Indent {
        width: 3,
        tabs: false,
    });
    finish(&mut app, &ctx);
    assert_eq!(app.tab().doc.text.as_str(), original);
    app.smart_format(&ctx, false);
    finish(&mut app, &ctx);
    assert_eq!(app.tab().doc.text.as_str(), "const x = 1;");
}
#[test]
fn code_format_cancellation_uses_latest_request() {
    let (mut app, ctx) = editor("JavaScript", "function eski(){ return 1; }");
    for i in 0..20 {
        app.tab_mut().doc.text = Arc::new(format!("const a={i};"));
        app.tab_mut().bump_edit_seq();
        app.smart_format(&ctx, false);
    }
    finish(&mut app, &ctx);
    assert_eq!(app.tab().doc.text.as_str(), "const a = 19;");
}
#[test]
fn large_file_selection_keeps_rest_exact() {
    let prefix = "let n=1;";
    let src = Arc::new(format!("{prefix}\n/*{}*/", "ş".repeat(2_100_000)));
    let mut session = worker::Session::default();
    let work = Work {
        id: 12,
        lang: "JavaScript",
        path: None,
        external: None,
        parser: "babel",
        source: src.clone(),
        selection: vec![(0..prefix.len(), false)],
        style: Preferences::default().for_lang("JavaScript"),
        custom: None,
        eol: EndOfLine::Lf,
        dialect: "sql",
        cancel: Arc::default(),
    };
    assert!(
        session
            .run(work, false)
            .is_ok_and(|out| out.text.strip_prefix("let n = 1;") == src.strip_prefix(prefix))
    );
}
#[test]
fn trusted_tool_selection() {
    assert!(!tool::valid(std::path::Path::new("rustfmt.exe"), "Rust"));
    if let Some(path) = std::env::var_os("NOTEPAD_TEST_RUSTFMT") {
        let exe = PathBuf::from(path);
        assert!(!tool::valid(&exe, "Python"));
        let out = tool::run(
            &exe,
            "Rust",
            Preferences::default().for_lang("Rust"),
            "fn main(){let x=2;}",
            &AtomicBool::default(),
        )
        .unwrap();
        assert!(out.contains("let x = 2;"));
    }
}
