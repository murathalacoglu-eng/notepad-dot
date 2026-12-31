use super::{
    Page, http,
    measure::{self, Plan, Sample, Stats},
    model::{Check, Pair, Request},
};
use std::{sync::mpsc, time::Duration};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
type Test = Result<(), Box<dyn std::error::Error>>;

#[test]
fn import_and_parameters_preserve_order_unicode_and_empty_values() -> Test {
    let mut req = Request::import(
        "curl 'https://example.invalid/x?a=1&a=&s=%C3%A7' -H 'Authorization: Bearer fake-secret' --data-raw '{\"ad\":\"İpek\"}'",
    )?;
    assert_eq!(req.method, "POST");
    assert_eq!(req.params[2].value, "ç");
    let raw = req.url.clone();
    req.sync_url();
    assert_eq!(req.url, raw);
    assert!(!req.curl().contains("fake-secret"));
    req.params[0].on = false;
    req.sync_url();
    assert_eq!(req.url, "https://example.invalid/x?a=&s=%C3%A7");
    for cmd in [
        "curl https://example.invalid -d @local",
        "curl https://example.invalid -K hidden",
        "curl https://example.invalid/$(whoami)",
        "file:///tmp/x",
        "https://user:secret@example.invalid",
    ] {
        assert!(Request::import(cmd).is_err());
    }
    req.url = "{{baseUrl}}/api".into();
    assert!(req.resolved().is_err());
    req.vars[0].push(Pair::new("baseUrl", "http://[::1]:8080"));
    assert_eq!(req.resolved()?.url, "http://[::1]:8080/api");
    Ok(())
}

#[test]
fn nearest_rank_and_masked_report() {
    let mut samples: Vec<_> = (1..=100)
        .map(|ms| Sample {
            ms,
            code: 200,
            n: 1,
            bytes: 12,
            result: "OK".into(),
            start: 0,
            server: "DemoServer".into(),
            content_type: "text/plain".into(),
            preview: "Hello <world>".into(),
        })
        .collect();
    let s = Stats::calculate(&samples, 10.);
    assert_eq!(s.p95, 95);
    assert_eq!((s.min, s.max, s.bytes), (1, 100, 1200));
    assert!((s.avg - 50.5).abs() < 0.001);
    samples[0].result = "Error".into();
    let s = Stats::calculate(&samples, 10.);
    assert_eq!((s.count, s.ok(), s.failed), (100, 99, 1));
    let report = measure::Summary {
        target: "<Ölçüm>".into(),
        reason: "=1+2".into(),
        steps: vec![s],
        ..measure::Summary::default()
    };
    let html = super::report::render(&samples, &report, true);
    assert!(html.contains("&lt;Ölçüm&gt;"));
    assert!(html.contains("Hello &lt;world&gt;"));
    assert!(html.contains("Başarılı: 99"));
    assert!(html.contains("Hatalı: 1"));
    let csv = super::report::render(&samples, &report, false);
    assert!(csv.contains("'=1+2"));
    assert!(csv.contains("OK: 99"));
    assert!(csv.contains("Failed: 1"));
}

async fn server(
    code: u16,
    body: Vec<u8>,
) -> std::io::Result<(String, tokio::task::JoinHandle<String>)> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}/", listener.local_addr()?);
    let task = tokio::spawn(async move {
        let Ok((mut sock, _)) = listener.accept().await else {
            return String::new();
        };
        let mut buf = vec![0; 8192];
        let mut used = 0;
        loop {
            let n = sock.read(&mut buf[used..]).await.unwrap_or(0);
            if n == 0 {
                break;
            }
            used += n;
            if let Some(pos) = buf[..used].windows(4).position(|w| w == b"\r\n\r\n") {
                let headers = String::from_utf8_lossy(&buf[..pos]).to_ascii_lowercase();
                let size = headers
                    .lines()
                    .find_map(|l| l.strip_prefix("content-length: ")?.parse::<usize>().ok())
                    .unwrap_or(0);
                if used >= pos + 4 + size {
                    break;
                }
            }
        }
        let _=sock.write_all(format!("HTTP/1.1 {code} Test\r\nContent-Type: application/json\r\nLocation: http://127.0.0.1:1/\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",body.len()).as_bytes()).await;
        let _ = sock.write_all(&body).await;
        String::from_utf8_lossy(&buf[..used]).into_owned()
    });
    Ok((url, task))
}
#[tokio::test]
async fn local_http_methods_headers_bodies_and_full_download() -> Test {
    let temp = tempfile::tempdir()?;
    for (format, body) in [
        (1, "{\"il\":\"İzmir\"}"),
        (2, "  Şehir \n"),
        (3, "<ad>Ürün</ad>"),
        (4, "a=1&a=2"),
        (5, "ad=örnek"),
    ] {
        let (url, read) = server(422, "{\"sonuç\":\"Örnek\"}".as_bytes().to_vec()).await?;
        let path = temp.path().join("fixture.txt");
        std::fs::write(&path, "fixture-file")?;
        let req = Request {
            url,
            method: "POST".into(),
            format,
            body: body.into(),
            auth: 2,
            secret: "fake".into(),
            checks: vec![Check {
                kind: 4,
                key: "/sonuç".into(),
                value: "Örnek".into(),
            }],
            ..Request::default()
        };
        let reply = http::send(
            req,
            http::Files {
                upload: Some(path),
                ..http::Files::default()
            },
        )
        .await?;
        let text = read.await?;
        assert!(text.starts_with("POST "));
        assert!(text.contains("Bearer fake"));
        assert_eq!(reply.code, 422);
        assert_eq!(reply.tests, [true]);
        if format == 5 {
            assert!(text.contains("fixture-file"));
        } else {
            assert!(text.ends_with(body));
        }
    }
    for code in [204, 302, 404, 500] {
        let (url, read) = server(code, vec![]).await?;
        let response = http::send(Request::import(&url)?, http::Files::default()).await?;
        assert_eq!(response.code, code);
        assert!(read.await?.starts_with("GET "));
    }
    let path = temp.path().join("large");
    let (url, read) = server(200, vec![b'a'; 2_000_000]).await?;
    let response = http::send(
        Request::import(&url)?,
        http::Files {
            download: Some(path.clone()),
            ..http::Files::default()
        },
    )
    .await?;
    read.await?;
    assert!(response.cut);
    assert_eq!(std::fs::metadata(path)?.len(), 2_000_000);
    // Blank header rows and GET requests with stale JSON format should still succeed.
    let (url, read) = server(200, b"{\"ok\":true}".to_vec()).await?;
    let mut req = Request::import(&url)?;
    req.format = 1;
    req.headers.push(Pair::default());
    let response = http::send(req, http::Files::default()).await?;
    assert_eq!(response.code, 200);
    assert!(read.await?.starts_with("GET "));
    Ok(())
}
#[tokio::test]
async fn local_demo_redirects_and_status_codes() -> Test {
    let (send, recv) = mpsc::channel();
    let summary = measure::run(Plan::default(), String::new(), 1, send).await?;
    assert_eq!(recv.try_iter().filter(Sample::ok).count(), 3);
    assert_eq!(summary.steps[0].count, 3);
    for code in [302, 429] {
        let (url, read) = server(code, vec![]).await?;
        let (send, recv) = mpsc::channel();
        let r = measure::run(Plan { count: 1 }, url, 0, send).await?;
        let row = recv.try_recv()?;
        assert_eq!(row.code, code);
        assert!(!row.ok());
        assert_eq!(r.steps[0].failed, 1);
        read.await?;
    }
    Ok(())
}
#[tokio::test]
async fn concurrent_batch_runs_simultaneously_with_limits() -> Test {
    let (send, recv) = mpsc::channel();
    let begin = std::time::Instant::now();
    let summary = measure::run(Plan { count: 25 }, String::new(), 1, send).await?;
    let elapsed = begin.elapsed();
    assert_eq!(summary.steps[0].count, 25);
    let rows: Vec<_> = recv.try_iter().collect();
    assert_eq!(rows.len(), 25);
    assert!(rows.iter().all(Sample::ok));
    assert!(
        elapsed < Duration::from_secs(2),
        "25 concurrent demo GETs should run in parallel, took {elapsed:?}"
    );
    assert!(Plan { count: 1000 }.valid());
    assert!(Plan { count: 5000 }.valid());
    assert!(!Plan { count: 0 }.valid());
    assert!(!Plan { count: 5001 }.valid());
    let (send, _recv) = mpsc::channel();
    assert!(
        measure::run(Plan { count: 1001 }, "http://127.0.0.1/".into(), 0, send)
            .await
            .is_err()
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}/", listener.local_addr()?);
    let server_task = tokio::spawn(async move {
        for _ in 0..20 {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            tokio::spawn(async move {
                let mut buf = [0; 4096];
                let _ = sock.read(&mut buf).await;
                let _ = sock
                    .write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nOK",
                    )
                    .await;
            });
        }
    });
    let (send, recv) = mpsc::channel();
    let summary = measure::run(Plan { count: 20 }, url, 0, send).await?;
    assert_eq!(summary.steps[0].count, 20);
    assert_eq!(recv.try_iter().filter(Sample::ok).count(), 20);
    server_task.await?;
    Ok(())
}

#[tokio::test]
#[ignore = "100-second loopback test"]
async fn thousand_local_gets() -> Test {
    let (send, recv) = mpsc::channel();
    let report = measure::run(Plan { count: 1000 }, String::new(), 1, send).await?;
    assert_eq!(report.steps[0].count, 1000);
    assert_eq!(recv.try_iter().filter(Sample::ok).count(), 1000);
    Ok(())
}

#[test]
fn opening_is_passive_and_cancelling_releases_job() -> Test {
    let h = crate::test_harness::Harness::new();
    let mut app = crate::RustdownApp::default();
    super::from_text(&h.ctx, "https://example.invalid/".into(), false);
    for size in [egui::vec2(1120., 700.), egui::vec2(540., 460.)] {
        let _ = h.ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                ..egui::RawInput::default()
            },
            |c| app.api_frame(c),
        );
    }
    assert_eq!(app.remote.api.tabs.len(), 1);
    let id = app.tab().id;
    assert!(app.remote.api.tabs[&id].running.is_none());
    let mut p = Page::new(Request::default());
    p.site = true;
    p.demo = 2;
    p.start(&h.ctx);
    assert!(p.running.is_some());
    let mut second = Page::new(Request::default());
    second.site = true;
    second.demo = 1;
    second.start(&h.ctx);
    assert!(second.running.is_none());
    p.cancel();
    for _ in 0..50 {
        if super::slots(true).load(super::Ordering::Acquire) == 0 {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Err("job not stopped".into())
}

#[test]
fn keyboard_submit_and_layout() -> Test {
    let h = crate::test_harness::Harness::new();
    let mut app = crate::RustdownApp::default();
    app.api_open(Page::new(Request::default()), false);
    let id = app.tab().id;
    for (width, scale) in [(1060., 1.), (650., 1.25), (540., 1.5)] {
        h.ctx.set_pixels_per_point(scale);
        // egui applies zoom on the next pass using the previous viewport size.
        let _ = h.ctx.run(egui::RawInput::default(), |_| {});
        h.ctx.set_visuals(if width < 700. {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        });
        for (site, demo) in [(false, 0), (true, 0), (true, 1)] {
            let p = app.remote.api.tabs.get_mut(&id).ok_or("missing")?;
            p.site = site;
            p.demo = demo;
            let mut anchor = None;
            for count in [3, 1000] {
                app.remote
                    .api
                    .tabs
                    .get_mut(&id)
                    .ok_or("missing")?
                    .req
                    .plan
                    .count = count;
                let out = h.ctx.run(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(width, 550.),
                        )),
                        ..egui::RawInput::default()
                    },
                    |ctx| app.api_frame(ctx),
                );
                assert!((h.ctx.content_rect().width() - width).abs() < 1.);
                let name = if site {
                    tr!("Start", "Başlat")
                } else {
                    tr!("Send", "Gönder")
                };
                let rect = crate::test_harness::find_text(&out, name)
                    .ok_or_else(|| format!("missing {name}, {width}"))?;
                assert!(rect.right() <= width, "{name} {rect:?} > {width}");
                if site {
                    let first = anchor.get_or_insert_with(|| rect.center());
                    assert!(
                        first.distance(rect.center()) < 1.,
                        "button moved at {width}"
                    );
                }
                assert!(
                    rect.height() < 26.,
                    "wrapped button {name} {rect:?} at {width}"
                );
            }
        }
    }
    for (site, repeat, expected) in [
        (true, false, false),
        (false, true, false),
        (false, false, true),
    ] {
        app.remote.api.tabs.get_mut(&id).ok_or("request")?.site = site;
        let _ = h.ctx.run(
            egui::RawInput {
                modifiers: egui::Modifiers::CTRL,
                events: vec![egui::Event::Key {
                    key: egui::Key::Enter,
                    physical_key: None,
                    pressed: true,
                    repeat,
                    modifiers: egui::Modifiers::CTRL,
                }],
                ..egui::RawInput::default()
            },
            |ctx| {
                app.api_keys(ctx);
            },
        );
        assert_eq!(app.remote.api.tabs[&id].send, expected);
        if site {
            continue;
        }
        let _ = h.ctx.run(
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key: egui::Key::Enter,
                    physical_key: None,
                    pressed: false,
                    repeat: false,
                    modifiers: egui::Modifiers::CTRL,
                }],
                ..egui::RawInput::default()
            },
            |_| {},
        );
    }
    Ok(())
}
#[tokio::test]
async fn incomplete_responses_do_not_pass() -> Test {
    let (url, handle) = server(200, vec![b'x'; 2 * 1024 * 1024 + 1]).await?;
    let (tx, rx) = mpsc::channel();
    let s = measure::run(Plan { count: 1 }, url, 0, tx).await?;
    assert_eq!(s.steps[0].failed, 1);
    assert_eq!(rx.try_recv()?.result, "2 MiB+");
    handle.await?;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let mut req = Request::import(&format!("http://{}/", listener.local_addr()?))?;
    req.timeout = 1;
    assert!(http::send(req, http::Files::default()).await.is_err());
    Ok(())
}
