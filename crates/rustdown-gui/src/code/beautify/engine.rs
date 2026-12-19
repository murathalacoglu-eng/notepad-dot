use flate2::read::GzDecoder;
use rquickjs::{CatchResultExt, Context, Function, Promise, Runtime};
use std::{
    io::Read,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

pub(super) struct Engine {
    ctx: Context,
    parser: &'static str,
}

impl Engine {
    pub(super) fn new(parser: &'static str, cancel: Arc<AtomicBool>) -> Result<Self, String> {
        let rt = Runtime::new().map_err(|e| e.to_string())?;
        rt.set_memory_limit(160 * 1024 * 1024);
        rt.set_max_stack_size(6 * 1024 * 1024);
        let start = Instant::now();
        rt.set_interrupt_handler(Some(Box::new(move || {
            cancel.load(Ordering::Relaxed) || start.elapsed() > Duration::from_secs(12)
        })));
        let ctx = Context::full(&rt).map_err(|e| e.to_string())?;
        ctx.with(|js| -> Result<(), String> {
            let eval = |source: &[u8]| {
                js.eval::<(), _>(source)
                    .catch(&js)
                    .map_err(|e| e.to_string())
            };
            eval(include_bytes!("../../../../../assets/formatter/run.js"))?;
            let load = |packed: &[u8]| -> Result<(), String> {
                let mut source = Vec::new();
                GzDecoder::new(packed)
                    .read_to_end(&mut source)
                    .map_err(|e| e.to_string())?;
                eval(&source)
            };
            macro_rules! plugin {
                ($name:literal) => {
                    load(include_bytes!(concat!(
                        "../../../../../assets/formatter/",
                        $name,
                        ".js.gz"
                    )))?
                };
            }
            if !matches!(parser, "emmet" | "emmet-css" | "sql") {
                plugin!("base");
            }
            match parser {
                "emmet" | "emmet-css" => plugin!("emmet"),
                "sql" => plugin!("sql"),
                "xml" => plugin!("xml"),
                "graphql" => plugin!("graphql"),
                "php" => plugin!("php"),
                "yaml" => plugin!("yaml"),
                "scss" | "css" | "less" => plugin!("postcss"),
                "typescript" => {
                    plugin!("typescript");
                    plugin!("estree");
                }
                "html" | "vue" => {
                    plugin!("html");
                    plugin!("estree");
                    plugin!("babel");
                    plugin!("postcss");
                    if parser == "vue" {
                        plugin!("typescript");
                    }
                }
                _ => {
                    plugin!("babel");
                    plugin!("estree");
                }
            }
            Ok(())
        })?;
        Ok(Self { ctx, parser })
    }
    pub(super) fn format(
        &self,
        text: &str,
        width: u8,
        tabs: bool,
        columns: u16,
        dialect: &str,
    ) -> Result<String, String> {
        self.ctx.with(|js| {
            let run = || -> rquickjs::Result<String> {
                let fun: Function = js.globals().get("formatBuffer")?;
                let result: Promise =
                    fun.call((text, self.parser, width, tabs, columns, dialect))?;
                result.finish()
            };
            run().catch(&js).map_err(|e| e.to_string())
        })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::literal_string_with_formatting_args)]
    use super::*;
    #[test]
    fn offline_engines() {
        std::thread::Builder::new()
            .stack_size(12 * 1024 * 1024)
            .spawn(smoke)
            .unwrap()
            .join()
            .unwrap();
    }
    fn smoke() {
        let mut failures = Vec::new();
        for (lang, source) in [
            ("babel", "function test(a,b){return a+b;}"),
            ("typescript", "function foo(n:number){return n+1;}"),
            ("sql", "select id,name from users where id=1"),
            ("php", "<?php if($x){echo 'İstanbul';}"),
            (
                "html",
                "<html><body><script>let x=1;</script><style>a{color:red}</style></body></html>",
            ),
            ("xml", "<r><a b='1'/></r>"),
            ("css", "a{color:red}"),
            ("yaml", "foo: [1,2,3]"),
            ("graphql", "query{user{id}}"),
            ("emmet", "ul.menu>li*3>a"),
            ("emmet-css", "p20"),
            ("vue", "<template><div>{{msg}}</div></template>"),
        ] {
            match Engine::new(lang, Arc::default())
                .and_then(|e| e.format(source, 2, false, 100, "sql"))
            {
                Ok(out) => {
                    assert!(!out.is_empty());
                    eprintln!("{lang}: {out:?}");
                }
                Err(e) => failures.push((lang, e)),
            }
        }
        assert!(failures.is_empty(), "{failures:?}");
    }
}
