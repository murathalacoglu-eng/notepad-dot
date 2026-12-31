//! Explicit, session-only, local stdio servers. No automatic installation,
//! server commands, cross-document writes, workspace edits or shell invocation.
use super::{Arc, Path, RustdownApp, Span, Tool, input, mpsc, scan};
use serde_json::{Value as V, json};
use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Read, Write},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
use url::Url;
pub(super) struct Service {
    child: Child,
    send: mpsc::SyncSender<V>,
    recv: mpsc::Receiver<V>,
    pub uri: String,
    lang: String,
    version: u64,
    text: Arc<String>,
    id: u64,
    ready: bool,
    incremental: bool,
    requests: HashMap<u64, (Tool, u64, Instant)>,
    errors: Vec<scan::Problem>,
    start: Instant,
}
impl Drop for Service {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
fn message(input: &mut impl BufRead) -> Option<V> {
    let mut size = None;
    let mut line = String::new();
    let mut headers = 0;
    loop {
        line.clear();
        let n = input.take(8192).read_line(&mut line).ok()?;
        headers += n;
        if n == 0 || headers > 16384 {
            return None;
        }
        if line.trim().is_empty() {
            break;
        }
        if let Some((k, v)) = line.split_once(':')
            && k.eq_ignore_ascii_case("content-length")
        {
            size = Some(v.trim().parse::<usize>().ok()?);
        }
    }
    let mut bytes = vec![0; size.filter(|n| *n <= 8_388_608)?];
    input.read_exact(&mut bytes).ok()?;
    serde_json::from_slice(&bytes).ok()
}
pub(super) fn position(text: &str, n: usize) -> V {
    let left = &text[..n];
    json!({"line":memchr::memchr_iter(b'\n',left.as_bytes()).count(),"character":left.rsplit('\n').next().unwrap_or_default().encode_utf16().count()})
}
fn offset(text: &str, lines: &[usize], v: &V) -> Option<usize> {
    let start = *lines.get(usize::try_from(v["line"].as_u64()?).ok()?)?;
    let mut left = usize::try_from(v["character"].as_u64()?).ok()?;
    let mut n = start;
    for c in text[start..]
        .chars()
        .take_while(|c| !matches!(c, '\r' | '\n'))
    {
        if left == 0 {
            break;
        }
        left = left.checked_sub(c.len_utf16())?;
        n += c.len_utf8();
    }
    (left == 0).then_some(n)
}
fn range(text: &str, lines: &[usize], v: &V) -> Option<Span> {
    let r = offset(text, lines, &v["start"])?..offset(text, lines, &v["end"])?;
    (r.start <= r.end).then_some(r)
}
fn edits(text: &str, items: &V) -> Option<String> {
    let lines = scan::line_starts(text);
    let items = items.as_array()?;
    if items.len() > 10_000 {
        return None;
    }
    let mut edits = items
        .iter()
        .map(|item| {
            Some((
                range(text, &lines, &item["range"])?,
                item["newText"].as_str()?,
            ))
        })
        .collect::<Option<Vec<_>>>()?;
    edits.sort_by_key(|(r, _)| r.start);
    let mut pos = 0;
    let mut out = String::new();
    for (r, s) in edits {
        out.push_str(text.get(pos..r.start)?);
        out.push_str(s);
        pos = r.end;
    }
    out.push_str(&text[pos..]);
    Some(out)
}
impl Service {
    fn start(path: &Path, exe: &Path, args: &str, lang: &str, ctx: &egui::Context) -> Option<Self> {
        let uri = Url::from_file_path(path).ok()?.to_string();
        let mut command = Command::new(exe);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt as _;
            command.creation_flags(0x0800_0000);
        }
        let mut child = command
            .args(args.split_whitespace())
            .current_dir(path.parent()?)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let mut output = child.stdin.take()?;
        let mut input = BufReader::new(child.stdout.take()?);
        let (send, rx) = mpsc::sync_channel::<V>(16);
        let (tx, recv) = mpsc::sync_channel(64);
        let repaint = ctx.clone();
        std::thread::spawn(move || {
            while let Ok(msg) = rx.recv() {
                let data = msg.to_string();
                if write!(output, "Content-Length: {}\r\n\r\n{}", data.len(), data)
                    .and_then(|()| output.flush())
                    .is_err()
                {
                    break;
                }
            }
        });
        std::thread::spawn(move || {
            while let Some(msg) = message(&mut input) {
                if tx.send(msg).is_err() {
                    return;
                }
                repaint.request_repaint();
            }
            repaint.request_repaint();
        });
        let s = Self {
            child,
            send,
            recv,
            uri,
            version: 0,
            lang: if lang == "Google Apps Script" {
                "javascript".into()
            } else {
                lang.to_lowercase()
            },
            text: Arc::default(),
            id: 1,
            ready: false,
            incremental: false,
            requests: HashMap::new(),
            errors: vec![],
            start: Instant::now(),
        };
        s.emit(json!({"id":1,"method":"initialize","params":{"processId":std::process::id(),"rootUri":null,"capabilities":{"general":{"positionEncodings":["utf-16"]},"textDocument":{"publishDiagnostics":{"versionSupport":true}}}}}));
        Some(s)
    }
    fn emit(&self, mut msg: V) -> bool {
        msg["jsonrpc"] = json!("2.0");
        self.send.try_send(msg).is_ok()
    }
    fn sync(&mut self, text: &Arc<String>) -> bool {
        if !self.ready {
            return false;
        }
        if Arc::ptr_eq(&self.text, text) {
            return true;
        }
        let version = self.version + 1;
        let msg = if version == 1 {
            json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":self.uri,"languageId":self.lang,"version":version,"text":**text}}})
        } else {
            let change = if self.incremental {
                let e = scan::edit(&self.text, text);
                json!({"range":{"start":position(&self.text,e.start_byte),"end":position(&self.text,e.old_end_byte)},"text":&text[e.start_byte..e.new_end_byte]})
            } else {
                json!({"text":**text})
            };
            json!({"method":"textDocument/didChange","params":{"textDocument":{"uri":self.uri,"version":version},"contentChanges":[change]}})
        };
        if !self.emit(msg) {
            return false;
        }
        self.text = text.clone();
        self.version = version;
        self.errors.clear();
        true
    }
    fn receive(&mut self, msg: &V) -> Option<(Tool, V)> {
        if let Some(method) = msg["method"].as_str() {
            if method == "textDocument/publishDiagnostics"
                && msg["params"]["uri"] == self.uri
                && msg["params"]["version"]
                    .as_u64()
                    .is_none_or(|v| v == self.version)
            {
                let lines = scan::line_starts(&self.text);
                self.errors = msg["params"]["diagnostics"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .take(128)
                    .filter_map(|p| {
                        Some(scan::problem(
                            &self.text,
                            &lines,
                            range(&self.text, &lines, &p["range"])?,
                            p["message"].as_str()?.chars().take(500).collect(),
                            None,
                            p["severity"].as_u64().unwrap_or(1) as usize,
                        ))
                    })
                    .collect();
            } else if !msg["id"].is_null() {
                self.emit(
                    json!({"id":msg["id"],"error":{"code":-32601,"message":"Unsupported request"}}),
                );
            }
            return None;
        }
        let id = msg["id"].as_u64()?;
        if id == 1 && msg["result"].is_object() {
            let sync = &msg["result"]["capabilities"]["textDocumentSync"];
            self.incremental = sync == 2 || sync["change"] == 2;
            self.ready = self.emit(json!({"method":"initialized","params":{}}));
            return None;
        }
        let (tool, v, _) = self.requests.remove(&id)?;
        (v == self.version).then(|| (tool, msg["result"].clone()))
    }
}
impl RustdownApp {
    pub(super) fn server_window(&mut self, ui: &mut egui::Ui) -> bool {
        if self.tab().remote.is_some()
            || self.tab().doc.path.is_none()
            || self.tab().key() == "env"
            || self.tab().doc.text.len() > 1024 * 1024
        {
            ui.weak(tr!("Local files only", "Yalnızca yerel dosyalar"));
            return false;
        }
        if self.code.service.is_some() {
            if ui.button(tr!("Stop", "Durdur")).clicked() {
                self.code.service = None;
                self.code.info.clear();
                return true;
            }
        } else {
            ui.label(tr!(
                "Choose a trusted local language server. It can read your files.",
                "Güvendiğiniz yerel dil sunucusunu seçin. Dosyalarınızı okuyabilir."
            ));
            ui.label(format!("{}   ·   stdio", self.language()));
            ui.add(egui::TextEdit::singleline(&mut self.code.value).hint_text("--stdio"));
            if ui
                .button(tr!("Choose and run", "Seç ve çalıştır"))
                .clicked()
                && let Some(exe) = rfd::FileDialog::new()
                    .add_filter("EXE", &["exe"])
                    .pick_file()
                && let Some(path) = &self.tab().doc.path
            {
                self.code.service =
                    Service::start(path, &exe, &self.code.value, self.language(), ui.ctx());
                if self.code.service.is_none() {
                    self.notify(ui.ctx(), tr!("Cannot start", "Başlatılamadı"));
                } else {
                    self.code.info = "LSP …".into();
                }
                return true;
            }
        }
        false
    }
    pub(crate) fn service_errors(&self) -> Vec<scan::Problem> {
        self.code
            .service
            .as_ref()
            .filter(|s| Arc::ptr_eq(&s.text, &self.tab().doc.text))
            .map(|s| s.errors.clone())
            .unwrap_or_default()
    }
    pub(super) fn ask_service(&mut self, ctx: &egui::Context, tool: Tool, pos: usize) -> bool {
        let text = self.tab().doc.text.clone();
        let selection = self.span_at_caret(ctx);
        let indent = self.tab().local.indent(self.desk.prefs);
        let Some(s) = self.code.service.as_mut() else {
            return false;
        };
        if !s.sync(&text) {
            return false;
        }
        let mut p = json!({"textDocument":{"uri":s.uri},"position":position(&text,pos)});
        let method = match tool {
            Tool::Complete => "completion",
            Tool::Definition => "definition",
            Tool::Rename => {
                p["newName"] = json!(self.code.value);
                "rename"
            }
            Tool::FormatCode => {
                p["options"] = json!({"tabSize":indent.width,"insertSpaces":!indent.tabs});
                if selection.is_empty() {
                    "formatting"
                } else {
                    p["range"] = json!({"start":position(&text,selection.start),"end":position(&text,selection.end)});
                    "rangeFormatting"
                }
            }
            Tool::Fix => {
                p["context"] = json!({"diagnostics":[],"only":["quickfix"]});
                p["range"] = json!({"start":position(&text,pos),"end":position(&text,pos)});
                "codeAction"
            }
            _ => return false,
        };
        s.id += 1;
        if s.emit(json!({"id":s.id,"method":format!("textDocument/{method}"),"params":p})) {
            s.requests.insert(s.id, (tool, s.version, Instant::now()));
            true
        } else {
            false
        }
    }
    fn review_workspace(&mut self, changes: &V, uri: &str) -> Option<()> {
        let entries = changes.as_object()?;
        if !entries.contains_key(uri) || entries.len() > 20 {
            return None;
        }
        let mut extra: Vec<super::panels::Review> = vec![];
        let mut total = 0;
        for (path, items) in entries {
            if path == uri {
                continue;
            }
            let url = Url::parse(path).ok()?;
            if url.scheme() != "file" || url.host().is_some() {
                return None;
            }
            let path = url.to_file_path().ok()?;
            // Windows can give us an 8.3 path and the server its long form.
            // Resolve both exactly as when activating an already open file.
            let canonical = crate::tab::canonical_path(&path);
            let tab = self.tabs.iter().find(|tab| {
                tab.remote.is_none() && tab.reader.is_none() && tab.has_path(&canonical)
            })?;
            if tab.id == self.tab().id
                || tab.doc.dirty
                || tab.key() == "env"
                || super::language::key(&canonical) == "env"
                || tab.doc.text.len() > 1024 * 1024
                || extra.iter().any(|r| r.id == tab.id)
            {
                return None;
            }
            let out = edits(&tab.doc.text, items)?;
            let new = crate::line_ending::normalize(&out, tab.doc.line_ending).into_owned();
            total += new.len();
            if total > 4 * 1024 * 1024 {
                return None;
            }
            extra.push(super::panels::Review::new(
                tab.id,
                tab.doc.text.clone(),
                0..tab.doc.text.len(),
                new,
            ));
        }
        let tab = self.tab();
        let old = tab.doc.text.clone();
        let out = edits(&old, &entries[uri])?;
        let new = crate::line_ending::normalize(&out, tab.doc.line_ending).into_owned();
        self.review(tab.id, old.clone(), 0..old.len(), new);
        self.code.related = extra;
        Some(())
    }
    pub(super) fn service_tick(&mut self, ctx: &egui::Context) {
        let text = self.tab().doc.text.clone();
        let wait = self
            .tab()
            .doc
            .debounce_remaining(Duration::from_millis(180));
        let Some(server) = &mut self.code.service else {
            return;
        };
        if self.tabs[self.active].remote.is_some()
            || self.tabs[self.active].key() == "env"
            || self.tabs[self.active]
                .doc
                .path
                .as_ref()
                .and_then(|path| Url::from_file_path(path).ok())
                .is_none_or(|url| url.as_str() != server.uri)
            || text.len() > 1024 * 1024
            || (!server.ready && server.start.elapsed() > Duration::from_secs(15))
            || server.child.try_wait().ok().flatten().is_some()
        {
            self.code.service = None;
            self.code.info = "LSP ×".into();
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(400));
        server
            .requests
            .retain(|_, (_, _, t)| t.elapsed() < Duration::from_secs(10));
        if let Some(delay) = wait {
            ctx.request_repaint_after(delay);
        } else {
            server.sync(&text);
        }
        let mut replies = vec![];
        for _ in 0..16 {
            let Ok(msg) = server.recv.try_recv() else {
                break;
            };
            if let Some(v) = server.receive(&msg)
                && Arc::ptr_eq(&text, &server.text)
            {
                replies.push(v);
            }
        }
        if server.ready {
            self.code.info = "LSP".into();
        }
        let uri = server.uri.clone();
        if wait.is_none()
            && server.ready
            && std::mem::take(&mut self.code.sync_completion)
            && self
                .code
                .completion
                .as_ref()
                .is_some_and(|p| Arc::ptr_eq(&p.source, &text))
        {
            self.ask_service(ctx, Tool::Complete, self.caret(ctx));
        }
        for (tool, result) in replies {
            match tool {
                Tool::Complete => {
                    if let Some(p) = &mut self.code.completion
                        && Arc::ptr_eq(&p.source, &text)
                    {
                        let suggestions: Vec<_> = result
                            .as_array()
                            .or_else(|| result["items"].as_array())
                            .into_iter()
                            .flatten()
                            .take(60)
                            .filter_map(|v| {
                                let label = v["label"].as_str()?;
                                if v["insertTextFormat"] == 2 {
                                    return None;
                                }
                                Some(input::Suggestion {
                                    label: label.into(),
                                    text: v["insertText"].as_str().unwrap_or(label).into(),
                                    detail: "LSP".into(),
                                })
                            })
                            .collect();
                        for item in suggestions {
                            if !p.items.iter().any(|s| s.label == item.label) {
                                p.items.push(item);
                            }
                        }
                    }
                }
                Tool::Definition => {
                    let def = result.get(0).unwrap_or(&result);
                    if def["uri"] == uri
                        && let Some(r) = range(&text, &scan::line_starts(&text), &def["range"])
                    {
                        self.select_span(ctx, r, false);
                    } else if let Some(url) = def["uri"].as_str().and_then(|s| Url::parse(s).ok())
                        && url.host().is_none()
                        && let Ok(path) = url.to_file_path()
                        && self.project_dir().is_some_and(|dir| path.starts_with(dir))
                        && path.is_file()
                    {
                        self.open_from_explorer(path);
                        self.go_to_line(
                            ctx,
                            def["range"]["start"]["line"].as_u64().unwrap_or(0) as usize + 1,
                        );
                    } else {
                        self.notify(ctx, tr!("No results", "Sonuç yok"));
                    }
                }
                _ => {
                    let items = if tool == Tool::FormatCode {
                        &result
                    } else {
                        let changes = if tool == Tool::Fix {
                            &result[0]["edit"]["changes"]
                        } else {
                            &result["changes"]
                        };
                        if self.review_workspace(changes, &uri).is_none() {
                            self.notify(ctx, tr!("No safe edits", "Güvenli değişiklik yok"));
                        }
                        continue;
                    };
                    if let Some(new) = edits(&text, items) {
                        let new = crate::line_ending::normalize(&new, self.tab().doc.line_ending)
                            .into_owned();
                        self.review(self.tab().id, text.clone(), 0..text.len(), new);
                    } else {
                        self.notify(ctx, tr!("No results", "Sonuç yok"));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edit_positions_preserve_surrogate_pairs() {
        let s = "ü🌎i\r\nç";
        let lines = scan::line_starts(s);
        assert_eq!(position(s, 6), json!({"line":0,"character":3}));
        assert_eq!(offset(s, &lines, &json!({"line":0,"character":2})), None);
        let change = json!({"range":{"start":{"line":0,"character":1},"end":{"line":0,"character":3}},"newText":"!"});
        assert_eq!(edits(s, &json!([change])).as_deref(), Some("ü!i\r\nç"));
        assert!(edits(s, &json!([change, change])).is_none());
    }
    #[test]
    fn stdio_rejects_oversized_messages() {
        let mut oversized = &b"Content-Length: 999999999\r\n\r\n"[..];
        assert!(message(&mut oversized).is_none());
        let mut valid = &b"Content-Length: 7\r\n\r\n{\"x\":1}"[..];
        assert_eq!(message(&mut valid), Some(json!({"x":1})));
    }
}

#[cfg(test)]
mod integration {
    use super::*;
    #[test]
    #[ignore = "requires NOTEPAD_TEST_PYTHON set to a Python executable"]
    fn isolated_stdio_server() -> Result<(), Box<dyn std::error::Error>> {
        let python = std::env::var_os("NOTEPAD_TEST_PYTHON").ok_or("test python")?;
        let tmp = tempfile::tempdir()?;
        let file = tmp.path().join("örnek.js");
        let source = Arc::new("let a = '🌎';".to_owned());
        std::fs::write(&file, source.as_str())?;
        std::fs::write(
            tmp.path().join("fixture.py"),
            r#"
import sys,json
def send(body):
    data=json.dumps(dict(jsonrpc="2.0",**body)).encode()
    sys.stdout.buffer.write(b'Content-Length: %d\r\n\r\n'%len(data)+data)
    sys.stdout.buffer.flush()
while True:
    header=sys.stdin.buffer.readline()
    if not header:break
    n=int(header.split(b':')[1])
    sys.stdin.buffer.readline()
    msg=json.loads(sys.stdin.buffer.read(n))
    method=msg.get("method")
    if method=="initialize":
        send(dict(id=1,result={"capabilities":{"textDocumentSync":1}}))
    elif method=="textDocument/didOpen":
        doc=msg["params"]["textDocument"]
        assert doc["text"]=="let a = '🌎';"
        send(dict(method="textDocument/publishDiagnostics",params={"uri":doc["uri"],"version":1,"diagnostics":[{"message":"Test","range":{"start":{"line":0,"character":4},"end":{"line":0,"character":5}}}]}))
    elif method=="textDocument/completion":
        send(dict(id=msg["id"],result=[dict(label="alert")]))
"#,
        )?;
        let ctx = egui::Context::default();
        let mut server = Service::start(
            &file,
            Path::new(&python),
            "-I fixture.py",
            "JavaScript",
            &ctx,
        )
        .ok_or("spawn")?;
        let timeout = Duration::from_secs(8);
        let reply = server.recv.recv_timeout(timeout)?;
        server.receive(&reply);
        assert!(server.sync(&source));
        let msg = server.recv.recv_timeout(timeout)?;
        server.receive(&msg);
        assert_eq!(server.errors.len(), 1);
        assert_eq!(server.errors[0].r, 4..5);
        server
            .requests
            .insert(2, (Tool::Complete, 1, Instant::now()));
        assert!(server.emit(json!({"id":2,"method":"textDocument/completion"})));
        let reply = server.recv.recv_timeout(timeout)?;
        let (kind, data) = server.receive(&reply).ok_or("completion")?;
        assert_eq!(kind, Tool::Complete);
        assert_eq!(data[0]["label"], "alert");
        assert!(server.sync(&Arc::new("ç".into())));
        server.receive(&msg);
        assert!(server.errors.is_empty());
        Ok(())
    }
    #[test]
    fn workspace_edits_reject_dirty_or_unopened_documents() -> Result<(), Box<dyn std::error::Error>>
    {
        let tmp = tempfile::tempdir()?;
        let mut app = RustdownApp::default();
        let a = tmp.path().join("a.js");
        let b = tmp.path().join("b.js");
        std::fs::write(&a, "abc")?;
        std::fs::write(&b, "abc")?;
        app.open_path(a);
        let first =
            Url::from_file_path(app.tab().doc.path.as_ref().ok_or("path")?).map_err(|()| "url")?;
        let second = Url::from_file_path(crate::tab::canonical_path(&b)).map_err(|()| "url")?;
        let edits = json!([{"range":{"start":{"line":0,"character":0},"end":{"line":0,"character":3}},"newText":"xyz"}]);
        let changes = json!({(first.as_str()):edits,(second.as_str()):edits});
        assert!(app.review_workspace(&changes, first.as_str()).is_none());
        // Cover alternate path spellings even on hosts without 8.3 aliases.
        let subdir = tmp.path().join("nested");
        std::fs::create_dir(&subdir)?;
        app.open_path(subdir.join("..").join("b.js"));
        app.activate_tab(0);
        assert!(app.review_workspace(&changes, first.as_str()).is_some());
        assert_eq!(app.code.related.len(), 1);
        app.tabs[1].doc.dirty = true;
        assert!(app.review_workspace(&changes, first.as_str()).is_none());
        assert_eq!(app.tabs[1].doc.text.as_str(), "abc");
        Ok(())
    }
}
