use super::{Arc, Duration, Engine, RustdownApp, Span, mpsc};
use crate::code::input::{Popup, Suggestion};
use egui::{Key, Modifiers};

pub(super) struct Expansion {
    id: u64,
    source: Arc<String>,
    range: Span,
    rx: mpsc::Receiver<Option<String>>,
}
fn candidate<'a>(line: &'a str, lang: &str) -> Option<(&'a str, &'static str)> {
    let s = line.trim_start();
    if s.is_empty() || s.len() > 160 || s.contains(['<', ';', '"', '\'', ' ', '\t', '«', '»', '/'])
    {
        return None;
    }
    let css = matches!(lang, "CSS" | "SCSS" | "Less");
    if css {
        if !matches!(
            s,
            "df" | "db" | "dn" | "dib" | "posa" | "posr" | "tac" | "fl" | "ovh"
        ) && !s.contains(|c: char| c.is_ascii_digit())
        {
            return None;
        }
    } else if !matches!(lang, "HTML" | "Vue" | "Svelte" | "PHP")
        || !(s.contains(['!', '>', '.', '#', '*', '+', '[', ':'])
            || matches!(
                s,
                "div"
                    | "span"
                    | "p"
                    | "ul"
                    | "li"
                    | "input"
                    | "header"
                    | "footer"
                    | "section"
                    | "article"
                    | "table"
                    | "img"
                    | "button"
                    | "a"
                    | "form"
                    | "br"
                    | "main"
                    | "nav"
                    | "script"
                    | "style"
                    | "h1"
                    | "h2"
            ))
    {
        return None;
    }
    // Bound expansion before passing an abbreviation to the library.
    let mut total = 1usize;
    for part in s.split('*').skip(1) {
        let n = part
            .split(|c: char| !c.is_ascii_digit())
            .next()?
            .parse::<usize>()
            .ok()?;
        total = total.checked_mul(n)?;
        if n == 0 || total > 256 {
            return None;
        }
    }
    Some((s, if css { "emmet-css" } else { "emmet" }))
}
impl RustdownApp {
    pub(in crate::code) fn emmet_key(&mut self, ctx: &egui::Context) -> bool {
        if !ctx.input(|i| i.modifiers.is_none() && i.key_pressed(Key::Tab))
            || !self.editor_selection(ctx).is_empty()
            || !self.tab().code.fields.is_empty()
            || self
                .code
                .completion
                .as_ref()
                .is_some_and(|p| p.index.is_some())
        {
            return false;
        }
        let at = self.caret(ctx);
        let tab = self.tab();
        let text = &tab.doc.text;
        let lang = tab
            .analysis()
            .map_or_else(|| self.language(), |r| r.mode(at));
        if lang == "PHP"
            && text[..at]
                .rfind("<?")
                .is_some_and(|i| !text[i..at].contains("?>"))
        {
            return false;
        }
        let Some((input, engine)) =
            candidate(text[..at].rsplit('\n').next().unwrap_or_default(), lang)
        else {
            return false;
        };
        let range = at - input.len()..at;
        let indent = tab
            .local
            .custom
            .unwrap_or_else(|| self.default_code_indent(lang));
        let input = input.to_owned();
        let (tx, rx) = mpsc::channel();
        let wake = ctx.clone();
        let job = Expansion {
            id: tab.id,
            source: text.clone(),
            range,
            rx,
        };
        if std::thread::Builder::new()
            .stack_size(12 * 1024 * 1024)
            .spawn(move || {
                let value = Engine::new(engine, Arc::default())
                    .and_then(|e| e.format(&input, indent.width as u8, indent.tabs, 100, "sql"))
                    .ok()
                    .filter(|s| s.len() < 128 * 1024);
                let _ = tx.send(value);
                wake.request_repaint();
            })
            .is_err()
        {
            return false;
        }
        self.code.formatter.expansion = Some(job);
        self.code.completion = None;
        ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Tab))
    }
    pub(super) fn expansion_tick(&mut self, ctx: &egui::Context) {
        let Some(job) = self.code.formatter.expansion.take() else {
            return;
        };
        if self.tab().id != job.id
            || !Arc::ptr_eq(&self.tab().doc.text, &job.source)
            || self.caret(ctx) != job.range.end
            || ctx.input(|i| i.key_pressed(Key::Escape))
        {
            return;
        }
        match job.rx.try_recv() {
            Ok(Some(text)) => {
                self.code.completion = Some(Popup {
                    source: job.source,
                    r: job.range,
                    items: vec![Suggestion {
                        label: "Emmet".into(),
                        detail: String::new(),
                        text,
                    }],
                    index: None,
                });
                self.accept(ctx, 0);
            }
            Err(mpsc::TryRecvError::Empty) => {
                self.code.formatter.expansion = Some(job);
                ctx.request_repaint_after(Duration::from_millis(20));
            }
            _ => self.format_message(ctx, format!("Emmet · {}", super::invalid())),
        }
    }
}
#[test]
fn abbreviation_guards() {
    for s in [
        "ul.menu>li*3>a",
        "!",
        "table>tr*3>td*4",
        "div#header",
        "input:text",
    ] {
        assert!(candidate(s, "HTML").is_some());
    }
    assert!(candidate("li*9999999", "HTML").is_none());
    assert!(candidate("x + 1", "PHP").is_none());
    assert!(candidate("m10", "CSS").is_some());
}
