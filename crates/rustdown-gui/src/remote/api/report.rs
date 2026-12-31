use super::{
    Page,
    grid::{self, Col, Palette},
    measure::{Plan, Sample, Stats, Summary},
    view::{choice, tabs},
};
use crate::ui_style::{controls::Controls as _, fluent::primary};
use egui::{CornerRadius, DragValue, Frame, Margin, RichText, ScrollArea, Stroke, TextEdit, Ui};
use std::{collections::BTreeMap, fmt::Write as _};

fn status_counts(rows: &[Sample]) -> Vec<(String, usize, bool)> {
    let mut counts = BTreeMap::<String, (usize, bool)>::new();
    for row in rows {
        let label = if row.code == 0 {
            row.result.clone()
        } else {
            format!("HTTP {}", row.code)
        };
        let entry = counts.entry(label).or_insert_with(|| (0, row.ok()));
        entry.0 += 1;
        entry.1 &= row.ok();
    }
    counts.into_iter().map(|(k, (v, ok))| (k, v, ok)).collect()
}

fn status_line(rows: &[Sample]) -> String {
    status_counts(rows)
        .into_iter()
        .map(|(k, v, _)| format!("{k} × {v}"))
        .collect::<Vec<_>>()
        .join("   ·   ")
}

fn server_summary(rows: &[Sample]) -> (String, String, String) {
    let server = rows
        .iter()
        .find(|r| !r.server.is_empty())
        .map(|r| r.server.clone())
        .unwrap_or_default();
    let content_type = rows
        .iter()
        .find(|r| !r.content_type.is_empty())
        .map(|r| r.content_type.clone())
        .unwrap_or_default();
    let preview = rows
        .iter()
        .find(|r| !r.preview.is_empty())
        .map(|r| r.preview.clone())
        .unwrap_or_default();
    (server, content_type, preview)
}

fn esc_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

pub(super) fn render(rows: &[Sample], s: &Summary, html: bool) -> String {
    let stats = s
        .steps
        .last()
        .cloned()
        .unwrap_or_else(|| Stats::calculate(rows, 0.001));
    let (grade, _) = stats.performance_grade();
    let (server, content_type, preview) = server_summary(rows);
    let codes = status_line(rows);
    if html {
        let mut out = format!(
            "<!doctype html><html lang=tr><meta charset=utf-8><title>Notepad. Site Ölçüm Raporu</title>\
            <style>body{{font:14px 'Segoe UI',system-ui,sans-serif;margin:2rem;color:#1e2b3c;background:#f5f7fa}}\
            h1{{font-size:20px;margin:0 0 6px}}p.meta{{color:#526378;margin:0 0 16px}}\
            .cards{{display:grid;grid-template-columns:repeat(auto-fit,minmax(210px,1fr));gap:10px;margin-bottom:16px}}\
            .card{{background:#fff;border:1px solid #c2ccda;border-radius:3px;padding:10px 12px}}\
            .card h3{{margin:0 0 6px;font-size:12px;color:#526378;text-transform:uppercase}}\
            .big{{font-size:18px;font-weight:600}}.ok{{color:#107c41}}.err{{color:#b12a35}}\
            .preview{{background:#fff;border:1px solid #c2ccda;border-radius:3px;padding:10px 12px;margin-bottom:16px;font-family:Consolas,monospace;font-size:12px}}\
            table{{width:100%;border-collapse:collapse;background:#fff;border:1px solid #c2ccda}}\
            th{{background:#ebeff5;text-align:left;padding:7px 8px;border:1px solid #c2ccda;font-size:12px}}\
            td{{padding:6px 8px;border:1px solid #d6dee8;font-family:Consolas,monospace;font-size:12px}}\
            tr:nth-child(even) td{{background:#f8fafc}}tr:hover td{{background:#edf4fd}}</style>\
            <h1>Notepad. · Site Ölçüm Raporu</h1>\
            <p class=meta>{} · UTC Unix {} · {} · {}</p>\
            <div class=cards>\
            <div class=card><h3>İstek Özeti</h3><div class=big>{} istek</div>\
            <div><span class=ok>Başarılı: {}</span> · <span class=err>Hatalı: {}</span> · %{:.1}</div></div>\
            <div class=card><h3>Sunucu Performansı</h3><div class=big>{}</div>\
            <div>Ort {:.0} ms · P50 {} ms · P95 {} ms · Min {} / Maks {} ms</div></div>\
            <div class=card><h3>Verim ve Veri</h3><div class=big>{:.1} istek/sn</div>\
            <div>Süre {:.2} sn · Veri {}</div></div>\
            <div class=card><h3>Sunucu Cevabı</h3><div>{}</div>\
            <div>Sunucu: {} · Tür: {}</div></div></div>",
            esc_html(&s.target),
            s.stamp,
            esc_html(&s.profile),
            esc_html(&s.conclusion()),
            stats.count,
            stats.ok(),
            stats.failed,
            stats.success_rate(),
            esc_html(grade),
            stats.avg,
            stats.p50,
            stats.p95,
            stats.min,
            stats.max,
            stats.rate,
            stats.elapsed,
            esc_html(&grid::format_bytes(stats.bytes)),
            esc_html(&codes),
            esc_html(if server.is_empty() { "—" } else { &server }),
            esc_html(if content_type.is_empty() {
                "—"
            } else {
                &content_type
            }),
        );
        if !preview.is_empty() {
            let _ = write!(
                out,
                "<div class=preview><strong>Site yanıt önizlemesi:</strong> {}</div>",
                esc_html(&preview)
            );
        }
        out.push_str(
            "<table><tr><th>#</th><th>Başlangıç (ms)</th><th>HTTP</th><th>Süre (ms)</th><th>Bayt</th><th>Sonuç</th><th>Yanıt önizleme</th></tr>",
        );
        for r in rows {
            let cls = if r.ok() { "ok" } else { "err" };
            let _ = write!(
                out,
                "<tr><td>{}</td><td>+{}</td><td class={cls}>{}</td><td>{}</td><td>{}</td><td class={cls}>{}</td><td>{}</td></tr>",
                r.n,
                r.start,
                r.code,
                r.ms,
                r.bytes,
                esc_html(&r.result),
                esc_html(&r.preview)
            );
        }
        out.push_str("</table></html>");
        return out;
    }
    let mut lines = vec![
        vec![
            s.target.clone(),
            format!("UTC Unix {}", s.stamp),
            s.profile.clone(),
            s.conclusion(),
            codes,
        ],
        vec![
            format!("Total: {}", stats.count),
            format!("OK: {}", stats.ok()),
            format!("Failed: {}", stats.failed),
            format!("Success: {:.1}%", stats.success_rate()),
            format!("Performance: {grade}"),
            format!("Avg: {:.1} ms", stats.avg),
            format!("P50: {} ms", stats.p50),
            format!("P95: {} ms", stats.p95),
            format!("Min/Max: {}/{} ms", stats.min, stats.max),
            format!("Rate: {:.1} req/s", stats.rate),
        ],
        vec![
            "#",
            "start ms",
            "HTTP",
            "ms",
            "bytes",
            "content-type",
            "result",
            "preview",
        ]
        .into_iter()
        .map(str::to_string)
        .collect(),
    ];
    for r in rows {
        lines.push(vec![
            r.n.to_string(),
            r.start.to_string(),
            r.code.to_string(),
            r.ms.to_string(),
            r.bytes.to_string(),
            r.content_type.clone(),
            r.result.clone(),
            r.preview.clone(),
        ]);
    }
    let mut out = String::from("\u{feff}");
    for row in lines {
        for (i, item) in row.iter().enumerate() {
            if i != 0 {
                out.push(',');
            }
            let safe = if item.trim_start().starts_with(['=', '+', '-', '@']) {
                "'"
            } else {
                ""
            };
            let _ = write!(out, "\"{safe}{}\"", item.replace('"', "\"\""));
        }
        out.push_str("\r\n");
    }
    out
}

fn chart(ui: &mut Ui, rows: &[Sample]) {
    let p = Palette::from_ui(ui);
    Frame::new()
        .fill(p.surface)
        .stroke(Stroke::new(1., p.border))
        .corner_radius(CornerRadius::same(3))
        .inner_margin(Margin::symmetric(8, 6))
        .show(ui, |ui| {
            let max_ms = rows.iter().map(|r| r.ms).max().unwrap_or(1).max(1);
            ui.horizontal(|ui| {
                ui.small(RichText::new(tr!("Response times", "Yanıt süreleri")).strong());
                ui.weak(format!("0 – {max_ms} ms"));
            });
            let (rect, _) = ui.allocate_exact_size(
                egui::vec2(ui.available_width().max(120.), 68.),
                egui::Sense::hover(),
            );
            let painter = ui.painter_at(rect);
            painter.rect_filled(rect, 2., p.panel);
            painter.rect_stroke(rect, 2., Stroke::new(1., p.grid), egui::StrokeKind::Inside);
            // Subtle horizontal reference gridlines at 50%.
            painter.hline(rect.x_range(), rect.center().y, Stroke::new(1., p.grid));
            let scale = max_ms as f32;
            let time = rows
                .iter()
                .map(|r| r.start + r.ms)
                .max()
                .unwrap_or(1)
                .max(1) as f32;
            let mut prev = None;
            for row in rows {
                let pos = egui::pos2(
                    rect.left() + 4. + (rect.width() - 8.) * (row.start + row.ms) as f32 / time,
                    rect.bottom() - 4. - (rect.height() - 8.) * row.ms as f32 / scale,
                );
                let color = if row.ok() { p.ok } else { p.err };
                if let Some(last) = prev {
                    painter.line_segment([last, pos], (1., color.gamma_multiply(0.55)));
                }
                painter.circle_filled(pos, 2.5, color);
                prev = Some(pos);
            }
        });
}

fn performance_cards(ui: &mut Ui, last: &Stats, rows: &[Sample]) {
    let p = Palette::from_ui(ui);
    let (grade, level) = last.performance_grade();
    let grade_color = match level {
        1 => p.ok,
        2 => p.warn,
        3 => p.err,
        _ => p.muted,
    };
    let (server, content_type, preview) = server_summary(rows);
    let card_w = ((ui.available_width() - 24.) / 4.).clamp(180., 280.);
    ui.horizontal_wrapped(|ui| {
        grid::card(ui, card_w, |ui| {
            ui.small(RichText::new(tr!("REQUEST STATUS", "İSTEK DURUMU")).color(p.muted));
            ui.horizontal(|ui| {
                ui.strong(format!("{} {}", last.count, tr!("requests", "istek")));
                grid::badge(
                    ui,
                    &format!("{:.1}%", last.success_rate()),
                    if last.failed == 0 { p.ok } else { p.warn },
                );
            });
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("✓ {}: {}", tr!("OK", "Başarılı"), last.ok()))
                        .small()
                        .strong()
                        .color(p.ok),
                );
                ui.label(
                    RichText::new(format!("× {}: {}", tr!("Failed", "Hatalı"), last.failed))
                        .small()
                        .strong()
                        .color(if last.failed > 0 { p.err } else { p.muted }),
                );
            });
        });
        grid::card(ui, card_w, |ui| {
            ui.small(RichText::new(tr!("SERVER PERFORMANCE", "SUNUCU PERFORMANSI")).color(p.muted));
            ui.horizontal(|ui| {
                grid::badge(ui, grade, grade_color);
                ui.strong(format!("P95 {} ms", last.p95));
            });
            ui.small(format!(
                "{} {:.0} ms  ·  P50 {} ms  ·  {}/{} ms",
                tr!("Avg", "Ort."),
                last.avg,
                last.p50,
                last.min,
                last.max
            ));
        });
        grid::card(ui, card_w, |ui| {
            ui.small(RichText::new(tr!("THROUGHPUT & DATA", "VERİM VE VERİ")).color(p.muted));
            ui.strong(format!("{:.1} {}", last.rate, tr!("req/s", "istek/sn")));
            ui.small(format!(
                "{} {:.2} s  ·  {}",
                tr!("Elapsed", "Süre"),
                last.elapsed,
                grid::format_bytes(last.bytes)
            ));
        });
        grid::card(ui, card_w, |ui| {
            ui.small(RichText::new(tr!("SITE RESPONSE", "SİTENİN CEVABI")).color(p.muted));
            ui.horizontal_wrapped(|ui| {
                for (code, count, ok) in status_counts(rows).into_iter().take(4) {
                    grid::badge(
                        ui,
                        &format!("{code} × {count}"),
                        if ok { p.ok } else { p.err },
                    );
                }
            });
            let meta = match (server.is_empty(), content_type.is_empty()) {
                (false, false) => format!("{server}  ·  {content_type}"),
                (false, true) => server,
                (true, false) => content_type,
                (true, true) => "—".into(),
            };
            ui.add(egui::Label::new(RichText::new(meta).small().color(p.muted)).truncate());
        });
    });
    if !preview.is_empty() {
        grid::strip(ui, |ui| {
            ui.horizontal(|ui| {
                ui.small(
                    RichText::new(tr!("Response preview:", "Site cevabı:"))
                        .strong()
                        .color(p.muted),
                );
                if ui
                    .add(
                        egui::Label::new(RichText::new(&preview).small().monospace())
                            .truncate()
                            .sense(egui::Sense::click()),
                    )
                    .on_hover_text(tr!(
                        "Click to copy response preview",
                        "Yanıt önizlemesini kopyala"
                    ))
                    .clicked()
                {
                    ui.ctx().copy_text(preview);
                }
            });
        });
    }
}

impl Page {
    pub(super) fn measure_ui(&mut self, ui: &mut Ui) {
        let idle = self.running.is_none();
        let mut start = false;
        let p = Palette::from_ui(ui);
        // Measure the whole strip before entering a wrapped child. Its available
        // width resets at each wrap and cannot be used to size the URL field.
        let width = (ui.available_width() - 18.).max(120.);
        let split = width < 540. && self.demo == 0;
        let url_width = (width - if split { 160. } else { 388. }).max(72.);
        grid::strip(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.add_enabled_ui(idle, |ui| {
                    choice(
                        ui,
                        "demo",
                        &mut self.demo,
                        &[
                            tr!("My site", "Sitem"),
                            tr!("Local demo", "Yerel demo"),
                            tr!("Slow demo", "Yavaş demo"),
                            "Demo 503",
                        ],
                        132.,
                    );
                    if self.demo == 0
                        && ui
                            .add(
                                TextEdit::singleline(&mut self.req.url)
                                    .desired_width(url_width)
                                    .hint_text("https://…"),
                            )
                            .changed()
                    {
                        self.req.sync_params();
                    }
                });
                if split {
                    ui.end_row();
                }
                ui.add_enabled_ui(idle, |ui| {
                    let limit = Plan::limit(self.demo);
                    self.req.plan.count = self.req.plan.count.clamp(1, limit);
                    ui.add_sized(
                        [114., 26.],
                        DragValue::new(&mut self.req.plan.count)
                            .range(1..=limit)
                            .suffix(" GET"),
                    )
                    .on_hover_text(tr!("Concurrent requests", "Eşzamanlı istek"));
                });
                let action = if idle {
                    tr!("Start", "Başlat")
                } else {
                    tr!("Stop", "Durdur")
                };
                if ui
                    .allocate_ui_with_layout(
                        egui::vec2(96., 26.),
                        egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                        |ui| primary(ui, action, true, !idle),
                    )
                    .inner
                {
                    if idle {
                        start = true;
                    } else {
                        self.cancel();
                    }
                }
            });
            let count = if idle {
                self.req.plan.count.to_string()
            } else {
                format!("{} / {}", self.rows.len(), self.req.plan.count)
            };
            let limit = Plan::limit(self.demo);
            ui.small(
                RichText::new(format!(
                    "{} × {count}    ·    1–{limit}    ·    15 s / GET    ·    2 MiB",
                    tr!("Concurrent GET", "Eşzamanlı GET")
                ))
                .color(p.muted),
            );
        });
        if start {
            self.start(ui.ctx());
        }
        if !self.message.is_empty() {
            Frame::new()
                .fill(p.err.gamma_multiply(0.10))
                .stroke(Stroke::new(1., p.err.gamma_multiply(0.45)))
                .corner_radius(CornerRadius::same(3))
                .inner_margin(Margin::symmetric(8, 5))
                .show(ui, |ui| {
                    ui.colored_label(p.err, &self.message);
                });
        }
        if let Some(job) = &self.running {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(format!(
                    "{} / {}  ·  {:.1} s",
                    self.rows.len(),
                    self.req.plan.count,
                    job.started.elapsed().as_secs_f32()
                ));
            });
        }
        if self.rows.is_empty() && self.summary.is_none() {
            ui.add_space(4.);
            grid::card(ui, 260., |ui| {
                if self.demo == 0 {
                    ui.label(tr!(
                        "Enter a URL and concurrent request count, or try Local demo.",
                        "Bir adres ve eşzamanlı istek sayısı girin ya da Yerel demo ile deneyin."
                    ));
                } else {
                    ui.label(tr!(
                        "Click Start to measure the local demo server.",
                        "Yerel demo sunucusunu ölçmek için Başlat’a tıklayın."
                    ));
                }
                if let Some(s) = &self.last_summary {
                    ui.small(format!(
                        "{}: {}  ·  {}",
                        tr!("Last saved summary", "Son kayıtlı özet"),
                        s.target,
                        s.conclusion()
                    ));
                }
            });
            return;
        }
        let last = self
            .summary
            .as_ref()
            .and_then(|s| s.steps.last())
            .cloned()
            .unwrap_or_else(|| {
                let secs = self.running.as_ref().map_or_else(
                    || {
                        self.rows
                            .last()
                            .map_or(0., |v| (v.start + v.ms) as f64 / 1000.)
                    },
                    |j| j.started.elapsed().as_secs_f64(),
                );
                Stats::calculate(&self.rows, secs.max(0.001))
            });
        performance_cards(ui, &last, &self.rows);
        chart(ui, &self.rows);
        if let Some(s) = &self.summary {
            grid::strip(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    grid::badge(
                        ui,
                        &s.conclusion(),
                        if last.failed == 0 { p.ok } else { p.warn },
                    );
                    if ui.button(tr!("Keep summary", "Özeti sakla")).clicked() {
                        self.save_report = true;
                    }
                    for (label, is_html, ext) in [
                        (tr!("HTML Report", "HTML Rapor"), true, "html"),
                        (tr!("CSV Report", "CSV Rapor"), false, "csv"),
                    ] {
                        if ui.button(label).clicked()
                            && let Some(path) = rfd::FileDialog::new()
                                .set_file_name(format!("HTTP-{}.{ext}", s.stamp))
                                .save_file()
                            && std::fs::write(path, render(&self.rows, s, is_html)).is_err()
                        {
                            self.message = tr!("Cannot write report", "Rapor yazılamadı").into();
                        }
                    }
                });
            });
        }
        if self.report_tab > 1 {
            self.report_tab = 0;
        }
        tabs(
            ui,
            &mut self.report_tab,
            &[tr!("Requests", "İstekler"), tr!("Compare", "Karşılaştır")],
        );
        if self.report_tab == 1 {
            if let (Some(a), Some(b)) = (&self.last_summary, &self.summary) {
                if a.profile != b.profile || a.target != b.target {
                    ui.label(tr!(
                        "Different target or settings",
                        "Hedef veya ayarlar farklı"
                    ));
                    return;
                }
                if let (Some(x), Some(y)) = (a.steps.last(), b.steps.last()) {
                    let cols = [
                        Col {
                            title: tr!("Metric", "Metrik"),
                            width: 160.,
                            right: false,
                        },
                        Col {
                            title: tr!("Previous", "Önceki"),
                            width: 110.,
                            right: true,
                        },
                        Col {
                            title: tr!("Current", "Güncel"),
                            width: 110.,
                            right: true,
                        },
                        Col {
                            title: tr!("Delta", "Fark"),
                            width: 120.,
                            right: true,
                        },
                    ];
                    let ranges = grid::header_row(ui, &cols);
                    let rows_cmp = [
                        (
                            tr!("Successful", "Başarılı"),
                            x.ok().to_string(),
                            y.ok().to_string(),
                            format!("{:+}", y.ok().cast_signed() - x.ok().cast_signed()),
                            y.ok() >= x.ok(),
                        ),
                        (
                            tr!("Failed", "Hatalı"),
                            x.failed.to_string(),
                            y.failed.to_string(),
                            format!("{:+}", y.failed.cast_signed() - x.failed.cast_signed()),
                            y.failed <= x.failed,
                        ),
                        (
                            tr!("Avg (ms)", "Ortalama (ms)"),
                            format!("{:.0}", x.avg),
                            format!("{:.0}", y.avg),
                            format!("{:+.0} ms", y.avg - x.avg),
                            y.avg <= x.avg,
                        ),
                        (
                            "P95 (ms)",
                            x.p95.to_string(),
                            y.p95.to_string(),
                            format!("{:+.0} ms", y.p95 as f64 - x.p95 as f64),
                            y.p95 <= x.p95,
                        ),
                        (
                            tr!("Throughput (req/s)", "Hız (istek/sn)"),
                            format!("{:.1}", x.rate),
                            format!("{:.1}", y.rate),
                            format!("{:+.1}", y.rate - x.rate),
                            y.rate >= x.rate,
                        ),
                    ];
                    for (i, (metric, prev, curr, delta, better)) in rows_cmp.iter().enumerate() {
                        let _ = grid::data_row(
                            ui,
                            &ranges,
                            i % 2 == 1,
                            24.,
                            &[
                                (metric, None, false, false),
                                (prev, Some(p.muted), true, true),
                                (curr, None, true, true),
                                (delta, Some(if *better { p.ok } else { p.err }), true, true),
                            ],
                        );
                    }
                }
            } else {
                ui.label(tr!(
                    "Run the same scenario twice",
                    "Aynı senaryoyu iki kez çalıştırın"
                ));
            }
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.check(&mut self.only_errors, tr!("Errors only", "Yalnız hatalar"));
            choice(ui, "sort", &mut self.sort, &["#", "HTTP", "ms", "B"], 86.);
            ui.toggle_value(&mut self.desc, "↓");
            ui.small(
                RichText::new(format!(
                    "{} {}",
                    self.rows
                        .iter()
                        .filter(|r| !self.only_errors || !r.ok())
                        .count(),
                    tr!("rows", "satır")
                ))
                .color(p.muted),
            );
        });
        let mut order: Vec<_> = self
            .rows
            .iter()
            .filter(|r| !self.only_errors || !r.ok())
            .collect();
        order.sort_by_key(|r| match self.sort {
            1 => u64::from(r.code),
            2 => r.ms,
            3 => r.bytes as u64,
            _ => r.n as u64,
        });
        if self.desc {
            order.reverse();
        }
        let cols = [
            Col {
                title: "#",
                width: 44.,
                right: true,
            },
            Col {
                title: "+ms",
                width: 64.,
                right: true,
            },
            Col {
                title: "HTTP",
                width: 54.,
                right: true,
            },
            Col {
                title: tr!("Time", "Süre"),
                width: 74.,
                right: true,
            },
            Col {
                title: tr!("Size", "Boyut"),
                width: 78.,
                right: true,
            },
            Col {
                title: tr!("Server", "Sunucu"),
                width: 96.,
                right: false,
            },
            Col {
                title: tr!("Result", "Sonuç"),
                width: 96.,
                right: false,
            },
            Col {
                title: tr!("Response", "Yanıt"),
                width: 140.,
                right: false,
            },
        ];
        let ranges = grid::header_row(ui, &cols);
        ScrollArea::vertical()
            .id_salt("http-log")
            .show_rows(ui, 24., order.len(), |ui, range| {
                for i in range {
                    let r = order[i];
                    let n = r.n.to_string();
                    let start = format!("+{}", r.start);
                    let code = if r.code == 0 {
                        "—".into()
                    } else {
                        r.code.to_string()
                    };
                    let ms = format!("{} ms", r.ms);
                    let size = grid::format_bytes(r.bytes);
                    let color = if r.ok() { p.ok } else { p.err };
                    let resp = grid::data_row(
                        ui,
                        &ranges,
                        i % 2 == 1,
                        24.,
                        &[
                            (&n, Some(p.muted), true, true),
                            (&start, Some(p.muted), true, true),
                            (&code, Some(color), true, true),
                            (&ms, None, true, true),
                            (&size, Some(p.muted), true, true),
                            (&r.server, None, false, false),
                            (&r.result, Some(color), false, false),
                            (&r.preview, Some(p.muted), false, true),
                        ],
                    );
                    if resp
                        .on_hover_text(tr!("Click to copy row", "Satırı kopyalamak için tıklayın"))
                        .clicked()
                    {
                        ui.ctx().copy_text(format!(
                            "#{n}\t{start}\tHTTP {code}\t{ms}\t{size}\t{}\t{}\t{}",
                            r.server, r.result, r.preview
                        ));
                    }
                }
            });
    }
}
