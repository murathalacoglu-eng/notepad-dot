use super::{
    http,
    model::{Result, masked, parse_url},
};
use reqwest::{Client, Url, header};
use serde::{Deserialize, Serialize};
use std::{
    sync::{Arc, mpsc::Sender},
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    sync::Barrier,
    task::JoinSet,
    time::sleep,
};

pub(super) const LIVE_LIMIT: u32 = 1000;
pub(super) const DEMO_LIMIT: u32 = 5000;
const LIMIT: usize = 2 * 1024 * 1024;
const PREVIEW_BYTES: usize = 512;
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::remote) struct Plan {
    pub count: u32,
}
impl Default for Plan {
    fn default() -> Self {
        Self { count: 3 }
    }
}
impl Plan {
    pub const fn valid(&self) -> bool {
        self.count > 0 && self.count <= DEMO_LIMIT
    }
    pub const fn limit(mode: usize) -> u32 {
        if mode == 0 { LIVE_LIMIT } else { DEMO_LIMIT }
    }
}
#[derive(Clone, Default)]
pub(super) struct Sample {
    pub n: usize,
    pub start: u64,
    pub code: u16,
    pub ms: u64,
    pub bytes: usize,
    pub server: String,
    pub content_type: String,
    pub preview: String,
    pub result: String,
}
impl Sample {
    pub fn ok(&self) -> bool {
        self.result == "OK"
    }
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::remote) struct Summary {
    pub target: String,
    pub profile: String,
    pub stamp: u64,
    pub steps: Vec<Stats>,
    pub reason: String,
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::remote) struct Stats {
    pub count: usize,
    pub failed: usize,
    pub min: u64,
    pub avg: f64,
    pub p50: u64,
    pub p95: u64,
    pub max: u64,
    pub rate: f64,
    pub elapsed: f64,
    pub bytes: usize,
    pub done: bool,
}
impl Stats {
    pub const fn ok(&self) -> usize {
        self.count.saturating_sub(self.failed)
    }
    pub fn error_rate(&self) -> f64 {
        100. * self.failed as f64 / self.count.max(1) as f64
    }
    pub fn success_rate(&self) -> f64 {
        if self.count == 0 {
            0.
        } else {
            100. - self.error_rate()
        }
    }
    pub fn performance_grade(&self) -> (&'static str, u8) {
        if self.count == 0 {
            return ("—", 0);
        }
        if self.failed == self.count || self.error_rate() >= 10. {
            (tr!("Critical / Failing", "Hatalı / Sorunlu"), 3)
        } else if self.failed > 0 || self.p95 > 1200 {
            (tr!("Slow / Degraded", "Yavaş / Kısmi Hata"), 2)
        } else if self.p95 <= 400 {
            (tr!("Fast", "Hızlı"), 1)
        } else {
            (tr!("Normal", "Normal"), 1)
        }
    }
    pub(super) fn calculate(samples: &[Sample], secs: f64) -> Self {
        let mut times = Vec::with_capacity(samples.len());
        let mut s = Self {
            elapsed: secs,
            ..Self::default()
        };
        for row in samples {
            s.count += 1;
            s.bytes += row.bytes;
            if !row.ok() {
                s.failed += 1;
            }
            times.push(row.ms);
        }
        times.sort_unstable();
        s.avg = times.iter().sum::<u64>() as f64 / times.len().max(1) as f64;
        s.rate = s.count as f64 / secs.max(0.001);
        if let (Some(&min), Some(&max)) = (times.first(), times.last()) {
            s.min = min;
            s.max = max;
            s.p50 = times[(times.len() - 1) / 2];
            s.p95 = times[(times.len() * 95).div_ceil(100) - 1];
        }
        s
    }
}
impl Summary {
    pub fn conclusion(&self) -> String {
        self.reason.clone()
    }
}
fn snippet(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let mut out = String::new();
    let mut space = false;
    for ch in text.chars() {
        if ch.is_control() || ch.is_whitespace() {
            if !out.is_empty() && !space {
                out.push(' ');
                space = true;
            }
            continue;
        }
        space = false;
        out.push(ch);
        if out.chars().count() >= 140 {
            out.push('…');
            break;
        }
    }
    out.trim().to_owned()
}
async fn demo(mode: usize) -> Result<Url> {
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .await
        .map_err(|_| "Demo")?;
    let addr = listener.local_addr().map_err(|_| "Demo")?;
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            tokio::spawn(async move {
                let mut buf = [0; 4096];
                if matches!(
                    tokio::time::timeout(Duration::from_secs(2), stream.read(&mut buf)).await,
                    Ok(Ok(1..))
                ) {
                    sleep(Duration::from_millis(if mode == 2 { 920 } else { 100 })).await;
                    let (status, body) = if mode == 3 {
                        ("503 Unavailable", "Service Unavailable")
                    } else {
                        ("200 OK", "Local measurement demo OK")
                    };
                    let _ = stream
                        .write_all(
                            format!(
                                "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\nServer: Demo\r\n\r\n{body}",
                                body.len()
                            )
                            .as_bytes(),
                        )
                        .await;
                }
            });
        }
    });
    parse_url(&format!("http://{addr}/"))
}
async fn get(client: &Client, url: Url, s: &mut Sample) -> Result<()> {
    let mut response = client
        .get(url)
        .header(header::ACCEPT_ENCODING, "identity")
        .send()
        .await
        .map_err(|e| http::error(&e))?;
    s.code = response.status().as_u16();
    s.server = response
        .headers()
        .get("server")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .chars()
        .take(80)
        .collect();
    s.content_type = response
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .chars()
        .take(60)
        .collect();
    let mut head = Vec::with_capacity(PREVIEW_BYTES);
    while let Some(part) = response.chunk().await.map_err(|e| http::error(&e))? {
        if head.len() < PREVIEW_BYTES {
            let take = (PREVIEW_BYTES - head.len()).min(part.len());
            head.extend_from_slice(&part[..take]);
        }
        s.bytes += part.len();
        if s.bytes > LIMIT {
            s.preview = snippet(&head);
            return Err("2 MiB+".into());
        }
    }
    s.preview = snippet(&head);
    if !response.status().is_success() {
        return Err(format!("HTTP {}", s.code));
    }
    Ok(())
}
pub(super) fn profile(p: &Plan, addr: &str, mode: usize) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(format!(
        "{mode}|{addr}|{}",
        serde_json::to_string(p).unwrap_or_default()
    ));
    format!("GET × {} · {digest:x}", p.count)
}
pub(super) async fn run(
    p: Plan,
    addr: String,
    mode: usize,
    tx: Sender<Sample>,
) -> Result<Summary> {
    let limit = Plan::limit(mode);
    if p.count == 0 || p.count > limit {
        return Err(format!(
            "{} 1–{limit}",
            tr!(
                "Enter a request count between",
                "Bu adres için istek sayısı aralığı:"
            )
        ));
    }
    let client = http::client(None)?;
    let root = if mode == 0 {
        parse_url(&addr)?
    } else {
        demo(mode).await?
    };
    let mut report = Summary {
        target: if mode == 0 {
            masked(&addr)
        } else {
            format!("Demo {mode}")
        },
        profile: profile(&p, &addr, mode),
        stamp: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs(),
        reason: tr!("Completed", "Tamamlandı").into(),
        ..Summary::default()
    };
    let count = p.count as usize;
    let gate = Arc::new(Barrier::new(count));
    let start = Instant::now();
    let mut tasks = JoinSet::new();
    for n in 1..=count {
        let client = client.clone();
        let url = root.clone();
        let gate = Arc::clone(&gate);
        tasks.spawn(async move {
            gate.wait().await;
            let begin = Instant::now();
            let mut row = Sample {
                n,
                start: start.elapsed().as_millis() as u64,
                ..Sample::default()
            };
            row.result = get(&client, url, &mut row)
                .await
                .map_or_else(|e| e, |()| "OK".into());
            row.ms = begin.elapsed().as_millis() as u64;
            row
        });
    }
    let mut rows = Vec::with_capacity(count);
    while let Some(result) = tasks.join_next().await {
        let r = result.map_err(|_| "HTTP")?;
        tx.send(r.clone()).map_err(|_| "Stop")?;
        rows.push(r);
    }
    let mut stats = Stats::calculate(&rows, start.elapsed().as_secs_f64());
    stats.done = true;
    report.steps.push(stats);
    Ok(report)
}
