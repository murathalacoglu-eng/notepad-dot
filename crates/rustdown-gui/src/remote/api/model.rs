use serde::{Deserialize, Serialize};
use url::Url;
pub(super) const METHODS: [&str; 7] = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];
pub(super) const MIME: [&str; 6] = [
    "",
    "application/json",
    "text/plain",
    "application/xml",
    "application/x-www-form-urlencoded",
    "multipart/form-data",
];
pub(super) type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub(in crate::remote) struct Pair {
    pub on: bool,
    pub name: String,
    pub value: String,
}
impl Default for Pair {
    fn default() -> Self {
        Self {
            on: true,
            name: String::new(),
            value: String::new(),
        }
    }
}
impl Pair {
    pub fn new(n: &str, v: &str) -> Self {
        Self {
            on: true,
            name: n.into(),
            value: v.into(),
        }
    }
}
#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub(in crate::remote) struct Check {
    pub kind: usize,
    pub key: String,
    pub value: String,
}
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub(in crate::remote) struct Request {
    pub id: String,
    pub name: String,
    pub group: String,
    pub url: String,
    pub method: String,
    pub params: Vec<Pair>,
    pub headers: Vec<Pair>,
    pub body: String,
    pub format: usize,
    pub auth: usize,
    pub user: String,
    pub secret: String,
    pub remember: bool,
    pub env: usize,
    pub vars: [Vec<Pair>; 3],
    pub checks: Vec<Check>,
    pub timeout: u64,
    pub plan: super::measure::Plan,
}
impl Default for Request {
    fn default() -> Self {
        Self {
            id: super::super::vault::unique(),
            name: String::new(),
            group: String::new(),
            url: String::new(),
            method: "GET".into(),
            params: vec![],
            headers: vec![],
            body: String::new(),
            format: 0,
            auth: 0,
            user: String::new(),
            secret: String::new(),
            remember: false,
            env: 0,
            vars: Default::default(),
            checks: vec![],
            timeout: 30,
            plan: super::measure::Plan::default(),
        }
    }
}
#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::remote) struct Library {
    pub entries: Vec<Request>,
    pub closed: std::collections::BTreeSet<String>,
    pub history: Vec<String>,
    pub reports: Vec<super::measure::Summary>,
}
impl Library {
    pub(in crate::remote) fn valid(&self) -> bool {
        let mut ids = std::collections::HashSet::new();
        self.history.len() <= 50
            && self.reports.len() <= 50
            && self.entries.iter().all(|r| {
                r.env < 3
                    && r.auth < 5
                    && r.format < MIME.len()
                    && r.checks.iter().all(|c| c.kind < 5)
                    && METHODS.contains(&r.method.as_str())
                    && r.id.len() == 32
                    && r.id.bytes().all(|b| b.is_ascii_hexdigit())
                    && ids.insert(&r.id)
                    && r.plan.valid()
                    && (1..=120).contains(&r.timeout)
                    && r.group.len() <= 4096
                    && r.group.matches('/').count() <= 32
            })
    }
}
pub(super) fn parse_url(input: &str) -> Result<Url> {
    Url::parse(input.trim())
        .ok()
        .filter(|u| {
            matches!(u.scheme(), "http" | "https")
                && u.has_host()
                && u.username().is_empty()
                && u.password().is_none()
        })
        .ok_or_else(|| {
            tr!(
                "Enter an HTTP(S) URL without credentials",
                "Kullanıcı bilgisi içermeyen bir HTTP(S) adresi girin"
            )
            .into()
        })
}
pub(super) fn masked(input: &str) -> String {
    parse_url(input).map_or_else(|_| "•••".into(), |u| u.origin().ascii_serialization())
}
impl Request {
    pub fn label(&self) -> String {
        if self.name.trim().is_empty() {
            if self.url.is_empty() {
                "API".into()
            } else {
                masked(&self.url)
            }
        } else {
            self.name.clone()
        }
    }
    pub fn sync_params(&mut self) {
        let q = self
            .url
            .split('#')
            .next()
            .unwrap_or_default()
            .split_once('?')
            .map_or("", |v| v.1);
        self.params = url::form_urlencoded::parse(q.as_bytes())
            .map(|(n, v)| Pair::new(&n, &v))
            .collect();
    }
    pub fn sync_url(&mut self) {
        let (base, frag) = self
            .url
            .split_once('#')
            .map_or((self.url.as_str(), String::new()), |(a, b)| {
                (a, format!("#{b}"))
            });
        let mut q = url::form_urlencoded::Serializer::new(String::new());
        for p in &self.params {
            if p.on && (!p.name.is_empty() || !p.value.is_empty()) {
                q.append_pair(&p.name, &p.value);
            }
        }
        let q = q.finish().replace("%7B%7B", "{{").replace("%7D%7D", "}}");
        self.url = format!(
            "{}{}{}{}",
            base.split('?').next().unwrap_or_default(),
            if q.is_empty() { "" } else { "?" },
            q,
            frag
        );
    }
    pub fn expand(&self, s: &str) -> Result<String> {
        let mut text = s;
        let mut out = String::new();
        while let Some((head, tail)) = text.split_once("{{") {
            let (key, end) = tail
                .split_once("}}")
                .ok_or_else(|| tr!("Unclosed variable", "Eksik değişken parantezi"))?;
            let mut values = self.vars[self.env]
                .iter()
                .filter(|p| p.on && p.name == key.trim());
            let v = values
                .next()
                .filter(|_| values.next().is_none())
                .ok_or_else(|| {
                    format!(
                        "{} {}",
                        tr!(
                            "Missing or duplicate variable",
                            "Eksik veya yinelenen değişken"
                        ),
                        key
                    )
                })?;
            out.push_str(head);
            out.push_str(&v.value);
            text = end;
            if out.len() > 4 * 1024 * 1024 {
                return Err("4 MiB".into());
            }
        }
        out.push_str(text);
        Ok(out)
    }
    pub fn resolved(&self) -> Result<Self> {
        let mut req = self.clone();
        req.url = self.expand(&self.url)?;
        parse_url(&req.url)?;
        let sends_body = self.format != 0 && !matches!(self.method.as_str(), "GET" | "HEAD");
        if sends_body {
            req.body = self.expand(&self.body)?;
        }
        if sends_body && self.format == 1 {
            serde_json::from_str::<serde_json::Value>(&req.body)
                .map_err(|e| format!("JSON · {}:{}", e.line(), e.column()))?;
        }
        if self.auth != 0 {
            req.user = self.expand(&self.user)?;
            req.secret = self.expand(&self.secret)?;
            if req.secret.is_empty() {
                return Err(tr!("Enter credentials", "Kimlik bilgilerini girin").into());
            }
        }
        for h in &mut req.headers {
            if h.on {
                h.name = self.expand(&h.name)?;
                h.value = self.expand(&h.value)?;
            }
        }
        Ok(req)
    }
    pub fn curl(&self) -> String {
        let mut s = format!("curl -X {} '{{{{baseUrl}}}}/…'", self.method);
        for h in &self.headers {
            if h.on
                && h.name
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'-')
            {
                s.push_str(" -H '");
                s.push_str(&h.name);
                s.push_str(": {{value}}'");
            }
        }
        if self.auth > 0 {
            s.push_str(" -H 'Authorization: {{token}}'");
        }
        if self.format != 0 {
            s.push_str(" --data-raw '{{body}}'");
        }
        s
    }
    pub fn import(input: &str) -> Result<Self> {
        let mut r = Self::default();
        let s = input.trim();
        let bad = tr!(
            "Unsupported cURL argument or shell expression",
            "Desteklenmeyen cURL parametresi veya kabuk ifadesi"
        );
        if s.starts_with("curl ") || s.starts_with("curl.exe ") {
            if s.contains(['\x60', '\0']) || s.contains("$(") {
                return Err(bad.into());
            }
            let words = shlex::split(&s.replace("\\\r\n", "").replace("\\\n", "")).ok_or(bad)?;
            let mut it = words.into_iter().skip(1);
            let mut explicit = false;
            while let Some(w) = it.next() {
                match w.as_str() {
                    "-X" | "--request" => {
                        r.method = it.next().ok_or(bad)?.to_ascii_uppercase();
                        explicit = true;
                    }
                    "-H" | "--header" => {
                        let v = it.next().ok_or(bad)?;
                        let (n, s) = v.split_once(':').ok_or(bad)?;
                        r.headers.push(Pair::new(n.trim(), s.trim()));
                    }
                    "-d" | "--data" | "--data-raw" | "--data-binary" => {
                        if r.format != 0 {
                            return Err(bad.into());
                        }
                        r.body = it.next().ok_or(bad)?;
                        if r.body.starts_with('@') && w != "--data-raw" {
                            return Err(bad.into());
                        }
                        r.format = if serde_json::from_str::<serde_json::Value>(&r.body).is_ok() {
                            1
                        } else {
                            4
                        };
                        if !explicit {
                            r.method = "POST".into();
                        }
                    }
                    "--url" if r.url.is_empty() => r.url = it.next().ok_or(bad)?,
                    _ if !w.starts_with('-') && r.url.is_empty() => r.url = w,
                    _ => return Err(bad.into()),
                }
            }
        } else {
            r.url = s.into();
        }
        parse_url(&r.url)?;
        if !METHODS.contains(&r.method.as_str()) {
            return Err(bad.into());
        }
        r.sync_params();
        Ok(r)
    }
}
pub(super) struct Reply {
    pub code: u16,
    pub ms: u64,
    pub bytes: usize,
    pub headers: Vec<(String, String)>,
    pub raw: String,
    pub pretty: String,
    pub json: Option<serde_json::Value>,
    pub tests: Vec<bool>,
    pub cut: bool,
}
impl Reply {
    pub fn check(&self, t: &Check) -> bool {
        match t.kind {
            0 => t.value.parse() == Ok(self.code),
            1 => t.value.parse::<u64>().is_ok_and(|n| self.ms < n),
            2 => self
                .headers
                .iter()
                .any(|(k, v)| k.eq_ignore_ascii_case(t.key.trim()) && v.contains(&t.value)),
            _ => self
                .json
                .as_ref()
                .and_then(|j| j.pointer(&t.key))
                .is_some_and(|v| {
                    t.kind == 3
                        || v.as_str().map_or_else(
                            || {
                                serde_json::from_str::<serde_json::Value>(&t.value)
                                    .is_ok_and(|x| x == *v)
                            },
                            |s| s == t.value,
                        )
                }),
        }
    }
}
