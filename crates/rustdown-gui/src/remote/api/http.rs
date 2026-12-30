use super::model::{MIME, Reply, Request, Result, parse_url};
use reqwest::{Client, header, multipart};
use std::{
    io::{Read, Write},
    path::PathBuf,
    time::{Duration, Instant},
};

#[derive(Default, Clone)]
pub(super) struct Files {
    pub upload: Option<PathBuf>,
    pub ca: Option<PathBuf>,
    pub download: Option<PathBuf>,
}
fn small_file(path: &PathBuf, max: u64) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(max + 1).read_to_end(&mut data))
        .map_err(|_| tr!("File unavailable", "Dosya okunamadı"))?;
    if data.len() as u64 > max {
        return Err(tr!("File too large", "Dosya çok büyük").into());
    }
    Ok(data)
}
pub(super) fn client(ca: Option<&PathBuf>) -> Result<Client> {
    let mut b = Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .no_proxy()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(15))
        .user_agent("NotepadDot/1");
    if let Some(path) = ca {
        let pem = small_file(path, 1024 * 1024)?;
        let cert = reqwest::Certificate::from_pem(&pem)
            .or_else(|_| reqwest::Certificate::from_der(&pem))
            .map_err(|_| "CA · PEM / DER")?;
        b = b.add_root_certificate(cert);
    }
    b.build().map_err(|e| error(&e))
}
pub(super) fn error(e: &reqwest::Error) -> String {
    let msg = e.to_string().to_lowercase();
    let mut cause = std::error::Error::source(e);
    let mut sources = msg;
    while let Some(source) = cause {
        sources.push_str(&source.to_string().to_lowercase());
        cause = source.source();
    }
    if e.is_timeout() {
        tr!("Timed out", "Zaman aşımı")
    } else if ["certificate", "tls", "ssl", "sertifika", "0x800b"]
        .iter()
        .any(|k| sources.contains(k))
    {
        "TLS"
    } else if sources.contains("dns") || sources.contains("11001") {
        "DNS"
    } else if e.is_connect() {
        tr!("Connection failed", "Bağlantı kurulamadı")
    } else if e.is_builder() {
        tr!("Invalid request", "Geçersiz istek")
    } else {
        tr!("Incomplete HTTP response", "Eksik HTTP yanıtı")
    }
    .into()
}
pub(super) async fn send(input: Request, files: Files) -> Result<Reply> {
    let r = input.resolved()?;
    let client = client(files.ca.as_ref())?;
    let mut url = parse_url(&r.url)?;
    let mut headers = header::HeaderMap::new();
    let conflict = tr!(
        "Invalid or conflicting header / API key",
        "Geçersiz veya çakışan başlık / API anahtarı"
    );
    let mut insert = |n: &str, v: &str| -> Result<()> {
        let name = header::HeaderName::from_bytes(n.as_bytes()).map_err(|_| conflict)?;
        if matches!(
            name.as_str(),
            "host" | "content-length" | "transfer-encoding"
        ) || headers.contains_key(&name)
        {
            return Err(conflict.into());
        }
        headers.insert(
            name,
            header::HeaderValue::from_str(v).map_err(|_| conflict)?,
        );
        Ok(())
    };
    for h in r
        .headers
        .iter()
        .filter(|h| h.on && (!h.name.trim().is_empty() || !h.value.is_empty()))
    {
        insert(h.name.trim(), &h.value)?;
    }
    if r.auth == 3 {
        insert(r.user.trim(), &r.secret)?;
    }
    if r.auth == 4 {
        if r.user.is_empty() || url.query_pairs().any(|(k, _)| k == r.user) {
            return Err(conflict.into());
        }
        url.query_pairs_mut().append_pair(&r.user, &r.secret);
    }
    let sends_body = r.format != 0 && !matches!(r.method.as_str(), "GET" | "HEAD");
    if matches!(r.auth, 1 | 2) && headers.contains_key(header::AUTHORIZATION)
        || sends_body && r.format == 5 && headers.contains_key(header::CONTENT_TYPE)
    {
        return Err(conflict.into());
    }
    if sends_body && r.format != 5 && !headers.contains_key(header::CONTENT_TYPE) {
        headers.insert(
            header::CONTENT_TYPE,
            header::HeaderValue::from_static(MIME[r.format]),
        );
    }
    let mut b = client
        .request(r.method.parse().map_err(|_| "HTTP")?, url)
        .headers(headers)
        .timeout(Duration::from_secs(r.timeout));
    b = match r.auth {
        1 => b.basic_auth(r.user, Some(r.secret)),
        2 => b.bearer_auth(r.secret),
        _ => b,
    };
    if sends_body && r.format == 5 {
        let path = files
            .upload
            .ok_or_else(|| tr!("Choose a file", "Dosya seçin"))?;
        let part = multipart::Part::bytes(small_file(&path, 32 * 1024 * 1024)?).file_name(
            path.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
        );
        let mut form = multipart::Form::new().part("file", part);
        for (k, v) in url::form_urlencoded::parse(r.body.as_bytes()) {
            form = form.text(k.into_owned(), v.into_owned());
        }
        b = b.multipart(form);
    } else if sends_body {
        b = b.body(r.body);
    }
    let start = Instant::now();
    let mut response = b.send().await.map_err(|e| error(&e))?;
    let mut fields = Vec::with_capacity(response.headers().len());
    for (key, value) in response.headers() {
        fields.push((key.to_string(), value.to_str().unwrap_or("…").to_string()));
    }
    let code = response.status().as_u16();
    let dir = files.download.as_ref().and_then(|p| p.parent());
    let write_error = tr!("Cannot save response", "Yanıt kaydedilemedi");
    let mut output = dir
        .map(tempfile::NamedTempFile::new_in)
        .transpose()
        .map_err(|_| write_error)?;
    let mut data = Vec::new();
    let mut bytes = 0;
    const LIMIT: usize = 1024 * 1024;
    while let Some(chunk) = response.chunk().await.map_err(|e| error(&e))? {
        bytes += chunk.len();
        if let Some(out) = &mut output {
            out.write_all(&chunk).map_err(|_| write_error)?;
        }
        data.extend_from_slice(&chunk[..chunk.len().min(LIMIT - data.len())]);
        if bytes > LIMIT && output.is_none() {
            break;
        }
    }
    let ms = start.elapsed().as_millis() as u64;
    if let (Some(file), Some(path)) = (output, files.download) {
        file.persist(path).map_err(|_| write_error)?;
    }
    let cut = bytes > LIMIT;
    let codec = fields
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("content-type"))
        .and_then(|(_, v)| {
            v.split(';').skip(1).find_map(|p| {
                let (k, v) = p.trim().split_once('=')?;
                k.eq_ignore_ascii_case("charset")
                    .then(|| encoding_rs::Encoding::for_label(v.trim_matches('"').as_bytes()))
                    .flatten()
            })
        })
        .unwrap_or(encoding_rs::UTF_8);
    let raw = codec.decode(&data).0.into_owned();
    let json: Option<serde_json::Value> = (!cut).then(|| serde_json::from_str(&raw).ok()).flatten();
    let pretty = json
        .as_ref()
        .and_then(|v| serde_json::to_string_pretty(v).ok())
        .unwrap_or_default();
    let mut reply = Reply {
        code,
        ms,
        bytes,
        headers: fields,
        raw,
        pretty,
        json,
        tests: vec![],
        cut,
    };
    reply.tests = r.checks.iter().map(|t| reply.check(t)).collect();
    Ok(reply)
}
