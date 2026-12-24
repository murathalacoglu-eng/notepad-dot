use super::*;
use quick_xml::{Reader, events::Event};
use std::collections::HashSet;
const MAX: usize = 4 * 1024 * 1024;
fn record(read: impl Fn(&str) -> String, group: &str) -> Option<Profile> {
    let protocol = read("protocol").to_ascii_uppercase();
    let k = match protocol.as_str() {
        "RDP" => Kind::Rdp,
        "VNC" => Kind::Vnc,
        "HTTP" | "HTTPS" | "BROWSER" => Kind::Browser,
        _ => return None,
    };
    let mut p = Profile::new(k);
    p.group = if group.is_empty() {
        read("folder")
    } else {
        group.to_owned()
    };
    p.name = read("name");
    p.user = read("username");
    p.notes = read("description");
    let domain = read("domain");
    if !p.user.is_empty() && !domain.is_empty() && !p.user.contains(['\\', '@']) {
        p.user = format!("{domain}\\{}", p.user);
    }
    p.host = read("hostname");
    if p.host.is_empty() {
        p.host = read("host");
    }
    let port = read("port");
    if !port.is_empty() {
        p.port = port.parse().ok()?;
    }
    if k == Kind::Browser && !p.host.contains("://") {
        let scheme = if protocol == "HTTP" { "http" } else { "https" };
        let mut url = url::Url::parse(&format!("{scheme}://{}", p.host)).ok()?;
        if !port.is_empty() {
            url.set_port(Some(p.port)).ok()?;
        }
        p.host = url.into();
        p.port = k.port();
    }
    p.normalize().ok()?;
    Some(p)
}
fn xml(text: &str) -> Result<Vec<Option<Profile>>> {
    let mut reader = Reader::from_str(text);
    let mut path = Vec::new();
    let mut records = Vec::new();
    loop {
        let event = reader.read_event().map_err(|_| invalid())?;
        let nested = matches!(event, Event::Start(_));
        match event {
            Event::Start(node) | Event::Empty(node) if node.local_name().as_ref() == b"Node" => {
                if path.len() > 128 {
                    return Err(invalid());
                }
                let mut values = HashMap::new();
                for attr in node.attributes() {
                    let a = attr.map_err(|_| invalid())?;
                    let key = String::from_utf8_lossy(a.key.as_ref()).to_ascii_lowercase();
                    if matches!(
                        key.as_str(),
                        "name"
                            | "type"
                            | "hostname"
                            | "port"
                            | "username"
                            | "protocol"
                            | "description"
                            | "domain"
                    ) {
                        let value = a
                            .decoded_and_normalized_value(
                                quick_xml::XmlVersion::Implicit1_0,
                                reader.decoder(),
                            )
                            .map_err(|_| invalid())?
                            .into_owned();
                        values.insert(key, value);
                    }
                }
                let read = |name: &str| values.get(name).cloned().unwrap_or_default();
                let folder = read("type").eq_ignore_ascii_case("Container");
                if !folder {
                    records.push(record(read, &path.join("/")));
                }
                if nested {
                    path.push(if folder { read("name") } else { String::new() });
                }
            }
            Event::End(node) if node.local_name().as_ref() == b"Node" => {
                path.pop();
            }
            Event::DocType(_) => return Err(invalid()),
            Event::Eof => break,
            _ => {}
        }
    }
    if records.is_empty() || !path.is_empty() {
        return Err(invalid());
    }
    Ok(records)
}
fn csv_rows(text: &str) -> Result<Vec<Option<Profile>>> {
    let header = text.lines().next().ok_or_else(invalid)?;
    let sep = if header.matches(';').count() > header.matches(',').count() {
        b';'
    } else {
        b','
    };
    let mut r = csv::ReaderBuilder::new()
        .delimiter(sep)
        .from_reader(text.as_bytes());
    let keys: Vec<_> = r
        .headers()
        .map_err(|_| invalid())?
        .iter()
        .map(|k| k.trim().to_ascii_lowercase())
        .collect();
    if !keys.iter().any(|k| k == "protocol") {
        return Err(invalid());
    }
    Ok(r.records()
        .map(|row| {
            let row = row.ok()?;
            record(
                |k| {
                    keys.iter()
                        .position(|s| s == k)
                        .and_then(|i| row.get(i))
                        .unwrap_or("")
                        .into()
                },
                "",
            )
        })
        .collect())
}
#[derive(Serialize, Deserialize)]
struct List {
    connections: Vec<Profile>,
}
fn parse(text: &str, book: &Book) -> Result<(Vec<Profile>, usize)> {
    if text.len() > MAX {
        return Err(invalid());
    }
    let text = text.trim_start_matches('\u{feff}').trim();
    let rows = if text.starts_with('<') {
        xml(text)?
    } else if text.starts_with('[') || text.starts_with("connections") || text.starts_with('#') {
        let list: List = toml::from_str(text).map_err(|_| invalid())?;
        list.connections.into_iter().map(Some).collect()
    } else {
        csv_rows(text)?
    };
    let key = |p: &Profile| {
        (
            p.kind,
            p.group.clone(),
            p.name.clone(),
            p.address(),
            p.user.clone(),
        )
    };
    let mut seen: HashSet<_> = book.items.iter().map(key).collect();
    let count = rows.len();
    let mut items = Vec::new();
    for mut p in rows.into_iter().flatten() {
        p.id = vault::unique();
        p.certificate = None;
        p.shared = false;
        if p.port == 0 {
            p.port = p.kind.port();
        }
        if p.normalize().is_ok() && seen.insert(key(&p)) {
            items.push(p);
        }
    }
    let skipped = count - items.len();
    Ok((items, skipped))
}
impl Workspace {
    fn render(&self, include: bool) -> Result<String> {
        let mut connections = self.book.items.clone();
        for c in &mut connections {
            c.certificate = None;
            c.id.clear();
            c.shared = false;
            if !include || !c.remember {
                c.password.zeroize();
            }
        }
        toml::to_string_pretty(&List { connections }).map_err(|_| invalid())
    }
    pub(super) fn edit_text(&mut self, include: bool) {
        match self.render(include) {
            Ok(t) => self.dialog = Some(Dialog::Text(t, include)),
            Err(e) => self.error = e,
        }
    }
    pub(super) fn import_text(&mut self, text: &str) {
        match parse(text, &self.book) {
            Ok((items, count)) => self.dialog = Some(Dialog::Import(items, count)),
            Err(e) => self.error = e,
        }
    }
    pub(super) fn import_file(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("mRemoteNG / Notepad.", &["xml", "csv", "toml"])
            .pick_file()
        {
            if !std::fs::metadata(&path).is_ok_and(|v| v.len() <= MAX as u64) {
                self.error = invalid();
                return;
            }
            match std::fs::read_to_string(path) {
                Ok(text) => self.import_text(&zeroize::Zeroizing::new(text)),
                Err(e) => self.error = err(e),
            }
        }
    }
    pub(super) fn export(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_file_name("connections.toml")
            .add_filter("TOML", &["toml"])
            .save_file()
            && let Err(e) = self
                .render(false)
                .and_then(|text| vault::write(&path, text.as_bytes()))
        {
            self.error = e;
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nested_groups_and_duplicates() -> Result<()> {
        let source = r#"<Connections><Node Type="Container" Name="A"><Node Type="Container" Name="B"><Node Type="Connection" Name="Demo" Hostname="demo.invalid" Port="3350" Protocol="RDP" Password="unused" /></Node></Node></Connections>"#;
        let mut book = Book::default();
        let (items, n) = parse(source, &book)?;
        assert_eq!(n, 0);
        assert_eq!(items[0].group, "A/B");
        assert!(items[0].password.is_empty());
        book.items = items;
        assert_eq!(parse(source, &book)?.1, 1);
        assert!(!book.move_group(Kind::Rdp, "A", "A/B/C"));
        assert!(book.move_group(Kind::Rdp, "A", "D"));
        assert_eq!(book.items[0].group, "D/B");
        let (items, n) = parse(
            "Name,Protocol,Hostname,Port,Folder\nDemo,HTTPS,10.0.0.1,44390,D\nunsupported,Telnet,home,23,A",
            &book,
        )?;
        assert_eq!(n, 1);
        assert_eq!(items[0].host, "https://10.0.0.1:44390/");
        Ok(())
    }
    #[test]
    fn quick_history_is_bounded_and_sanitized() -> Result<()> {
        let mut book = Book::default();
        for port in 5900..5960 {
            let p = Profile::quick(Kind::Vnc, &format!("192.168.2.114:{port}"))?;
            book.record(&p);
            book.record(&p);
        }
        assert_eq!(book.recent.len(), 50);
        let mut p = Profile::quick(Kind::Browser, "https://example.org/?token=hidden")?;
        p.password = "private".into();
        book.record(&p);
        assert_eq!(book.recent[0].host, "https://example.org/");
        assert!(book.recent[0].password.is_empty());
        for s in [
            "file:///x",
            "https://a:b@host/",
            "javascript:alert(1)",
            "--foo /bar",
        ] {
            assert!(web_url(s).is_err());
        }
        Ok(())
    }
}
