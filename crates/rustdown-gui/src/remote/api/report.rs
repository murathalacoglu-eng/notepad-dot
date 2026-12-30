use super::{
    Page,
    measure::{Plan, Sample, Stats, Summary},
    view::{choice, tabs},
};
use crate::ui_style::{controls::Controls as _, fluent::primary};
use egui::{DragValue, ScrollArea, TextEdit, Ui};
use std::{collections::BTreeMap, fmt::Write as _};
fn status(rows: &[Sample]) -> String {
    let mut counts = BTreeMap::<String, usize>::new();
    for row in rows {
        let label = if row.code == 0 {
            row.result.clone()
        } else {
            row.code.to_string()
        };
        *counts.entry(label).or_default() += 1;
    }
    counts
        .iter()
        .map(|(k, v)| format!("{k} × {v}"))
        .collect::<Vec<_>>()
        .join("    ")
}
fn values(s: &Stats) -> String {
    format!(
        "{}   ·   {:.1} req/s   ·   Ø {:.1} ms   ·   P50 {} ms   ·   P95 {} ms   ·   ✓ {:.1}%",
        s.count,
        s.rate,
        s.avg,
        s.p50,
        s.p95,
        100. - s.error_rate()
    )
}
pub(super) fn render(rows: &[Sample], s: &Summary, html: bool) -> String {
    let mut lines = vec![vec![
        s.target.clone(),
        format!("UTC Unix {}", s.stamp),
        s.profile.clone(),
        s.conclusion(),
        status(rows),
    ]];
    for step in &s.steps {
        lines.push(vec![values(step)]);
    }
    lines.push(vec![
        tr!(
            "HTTP requests only. No browser assets or scripts.",
            "Yalnız HTTP istekleri ölçüldü. Sayfa kaynakları ve betikler çalıştırılmadı."
        )
        .into(),
    ]);
    lines.push(
        ["#", "start ms", "HTTP", "ms", "bytes", "result"]
            .map(str::to_string)
            .to_vec(),
    );
    for r in rows {
        lines.push(vec![
            r.n.to_string(),
            r.start.to_string(),
            r.code.to_string(),
            r.ms.to_string(),
            r.bytes.to_string(),
            r.result.clone(),
        ]);
    }
    let mut out = if html {
        "<!doctype html><meta charset=utf-8><title>Notepad. HTTP</title><style>body{font:14px system-ui;margin:3rem;color:#203148}td{padding:6px;border-bottom:1px solid #d1dae4}tr:hover{background:#edf7ff}</style><h1>Notepad. HTTP</h1><table>".into()
    } else {
        String::from("\u{feff}")
    };
    for row in lines {
        if html {
            out.push_str("<tr>");
        }
        for (i, item) in row.iter().enumerate() {
            if html {
                let _ = write!(
                    out,
                    "<td>{}</td>",
                    item.replace('&', "&amp;")
                        .replace('<', "&lt;")
                        .replace('>', "&gt;")
                );
            } else {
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
        }
        out.push_str(if html { "</tr>" } else { "\r\n" });
    }
    if html {
        out.push_str("</table>");
    }
    out
}
fn chart(ui: &mut Ui, rows: &[Sample]) {
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 68.), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4., ui.visuals().extreme_bg_color);
    let scale = rows.iter().map(|r| r.ms).max().unwrap_or(1).max(1) as f32;
    let time = rows
        .iter()
        .map(|r| r.start + r.ms)
        .max()
        .unwrap_or(1)
        .max(1) as f32;
    let mut prev = None;
    for row in rows {
        let pos = egui::pos2(
            rect.left() + rect.width() * (row.start + row.ms) as f32 / time,
            rect.bottom() - 3. - (rect.height() - 6.) * row.ms as f32 / scale,
        );
        let color = if row.ok() {
            ui.visuals().hyperlink_color
        } else {
            ui.visuals().error_fg_color
        };
        if let Some(last) = prev {
            painter.line_segment([last, pos], (1., color));
        }
        painter.circle_filled(pos, 2.5, color);
        prev = Some(pos);
    }
}
impl Page {
    pub(super) fn measure_ui(&mut self, ui: &mut Ui) {
        let idle = self.running.is_none();
        let mut start = false;
        // Measure the whole strip before entering a wrapped child. Its available
        // width resets at each wrap and cannot be used to size the URL field.
        let width = ui.available_width();
        let split = width < 540. && self.demo == 0;
        let url_width = (width - if split { 160. } else { 388. }).max(72.);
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
        ui.small(format!(
            "{} × {count}    ·    1–{limit}    ·    15 s / GET    ·    2 MiB",
            tr!("Concurrent GET", "Eşzamanlı GET")
        ));
        if start {
            self.start(ui.ctx());
        }
        if !self.message.is_empty() {
            ui.label(&self.message);
        }
        if let Some(job) = &self.running {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(format!("{:.1} s", job.started.elapsed().as_secs_f32()));
            });
        }
        if self.rows.is_empty() && self.summary.is_none() {
            ui.separator();
            if self.demo == 0 {
                ui.label(tr!(
                    "Try Local demo to measure without sending traffic to a website.",
                    "Gerçek bir siteye istek göndermeden denemek için Yerel demo’yu seçin."
                ));
            }
            if let Some(s) = &self.last_summary {
                ui.label(format!("{}  ·  {}", s.target, s.conclusion()));
            }
            return;
        }
        ui.separator();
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
        ui.horizontal_wrapped(|ui| {
            ui.strong(values(&last)).on_hover_text(tr!(
                "95% of responses completed within P95",
                "Yanıtların %95’i P95 süresinde veya daha kısa sürede tamamlandı"
            ));
            ui.weak(status(&self.rows));
        });
        chart(ui, &self.rows);
        if let Some(s) = &self.summary {
            ui.horizontal_wrapped(|ui| {
                ui.strong(s.conclusion());
                if ui.button(tr!("Keep summary", "Özeti sakla")).clicked() {
                    self.save_report = true;
                }
                for ext in ["HTML", "CSV"] {
                    if ui.button(ext).clicked()
                        && let Some(path) = rfd::FileDialog::new()
                            .set_file_name(format!("HTTP-{}.{}", s.stamp, ext.to_ascii_lowercase()))
                            .save_file()
                        && std::fs::write(path, render(&self.rows, s, ext == "HTML")).is_err()
                    {
                        self.message = tr!("Cannot write report", "Rapor yazılamadı").into();
                    }
                }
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
                for (x, y) in a.steps.iter().zip(&b.steps) {
                    ui.label(format!(
                        "Δ P95 {:+.0} ms    Δ {:+.2} req/s    Δ {:+.2} pp",
                        y.p95 as f64 - x.p95 as f64,
                        y.rate - x.rate,
                        y.error_rate() - x.error_rate()
                    ));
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
            ui.small("#    ·    +ms    ·    HTTP    ·    ms    ·    B    ·    Server");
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
        ScrollArea::vertical()
            .id_salt("http-log")
            .show_rows(ui, 23., order.len(), |ui, range| {
                for i in range {
                    let r = order[i];
                    let text = format!(
                        "{:4}   +{:6}   {:3}   {:5} ms   {:7} B    {}   {}",
                        r.n, r.start, r.code, r.ms, r.bytes, r.server, r.result
                    );
                    let color = if r.ok() {
                        ui.visuals().text_color()
                    } else {
                        ui.visuals().error_fg_color
                    };
                    if ui
                        .add(
                            egui::Label::new(egui::RichText::new(&text).monospace().color(color))
                                .truncate()
                                .sense(egui::Sense::click()),
                        )
                        .on_hover_text(tr!("Copy", "Kopyala"))
                        .clicked()
                    {
                        ui.ctx().copy_text(text);
                    }
                }
            });
    }
}
