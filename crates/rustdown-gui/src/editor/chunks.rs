//! Cache groups of whole logical lines, retaining egui's native text editing,
//! cursor geometry, IME and wrapped-row semantics. A newline insertion must not
//! invalidate all the groups below it.
use super::{Arc, egui, raw_sections};
use crate::code::scan::Token;
use egui::text::LayoutJob;
use std::ops::Range;

#[derive(Default)]
pub(crate) struct Chunks {
    key: Option<(u32, u32, egui::FontId, egui::Color32, bool)>,
    blocks: Vec<Block>,
}
struct Block {
    layout: Arc<egui::Galley>,
    colors: Vec<Token>,
}

fn segments(text: &str, from: usize, to: usize) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    let mut start = from;
    let mut lines = 0;
    for i in memchr::memchr_iter(b'\n', &text.as_bytes()[from..to]).map(|i| i + from) {
        lines += 1;
        if lines >= 128 || i - start >= 12_288 {
            ranges.push(start..i);
            start = i + 1;
            lines = 0;
        }
    }
    ranges.push(start..to);
    ranges
}

impl Chunks {
    pub(crate) const fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }
    fn ranges(&self, text: &str) -> Vec<(Range<usize>, Option<usize>)> {
        let mut head = vec![];
        let mut tail = vec![];
        let mut from = 0;
        let mut to = text.len();
        for (i, block) in self.blocks.iter().enumerate() {
            let part = block.layout.text();
            let end = from + part.len();
            if !text[from..].starts_with(part) {
                break;
            }
            if end == to && i + 1 == self.blocks.len() {
                head.push((from..end, Some(i)));
                return head;
            }
            if text.as_bytes().get(end) != Some(&b'\n') {
                break;
            }
            head.push((from..end, Some(i)));
            from = end + 1;
        }
        for (i, block) in self.blocks.iter().enumerate().skip(head.len()).rev() {
            let part = block.layout.text();
            if to - from <= part.len() || !text[from..to].ends_with(part) {
                break;
            }
            let start = to - part.len();
            if text.as_bytes()[start - 1] != b'\n' {
                break;
            }
            tail.push((start..to, Some(i)));
            to = start - 1;
        }
        head.extend(segments(text, from, to).into_iter().map(|r| (r, None)));
        head.extend(tail.into_iter().rev());
        head
    }
    pub(super) fn layout(
        &mut self,
        ui: &egui::Ui,
        job: LayoutJob,
        tokens: &[Token],
    ) -> Arc<egui::Galley> {
        #[cfg(test)]
        let start = std::time::Instant::now();
        let scale = ui.ctx().pixels_per_point();
        let dark = ui.visuals().dark_mode;
        let key = (
            job.wrap.max_width.to_bits(),
            scale.to_bits(),
            egui::TextStyle::Monospace.resolve(ui.style()),
            ui.visuals().text_color(),
            dark,
        );
        if self.key.as_ref() != Some(&key) {
            self.key = Some(key);
            self.blocks.clear();
        }
        let ranges = self.ranges(&job.text);
        let mut old: Vec<_> = std::mem::take(&mut self.blocks)
            .into_iter()
            .map(Some)
            .collect();
        let mut blocks = Vec::with_capacity(ranges.len());
        let mut parts = Vec::with_capacity(ranges.len());
        let mut index = 0;
        for (range, reuse) in ranges {
            let source = &job.text[range.clone()];
            while index < tokens.len() && tokens[index].r.end <= range.start {
                index += 1;
            }
            let items = || {
                tokens[index..]
                    .iter()
                    .take_while(|t| t.r.start < range.end)
                    .filter_map(|t| {
                        let start = t.r.start.saturating_sub(range.start);
                        let end = t.r.end.min(range.end) - range.start;
                        (start < end).then_some(Token {
                            r: start..end,
                            kind: t.kind,
                        })
                    })
            };
            let block = if let Some(i) = reuse
                && let Some(part) = old[i].take()
                && part.colors.iter().cloned().eq(items())
            {
                part
            } else {
                let colors = items().collect::<Vec<_>>();
                let mut sections = raw_sections(ui.style(), source);
                crate::code::colorize(&mut sections, &colors, dark);
                let segment = LayoutJob {
                    text: source.into(),
                    sections,
                    wrap: job.wrap.clone(),
                    ..Default::default()
                };
                Block {
                    layout: ui.fonts_mut(|f| f.layout_job(segment)),
                    colors,
                }
            };
            parts.push(block.layout.clone());
            blocks.push(block);
        }
        self.blocks = blocks;
        let layout = Arc::new(egui::Galley::concat(Arc::new(job), &parts, scale));
        #[cfg(test)]
        // Sample the hundredth keystroke in each latency_suite fixture.
        if matches!(layout.text().len(), 102_500 | 1_048_676)
            && std::env::var_os("NOTEPAD_BENCH_STAGES").is_some()
        {
            eprintln!("STAGE layout {} {:?}", layout.text().len(), start.elapsed());
        }
        layout
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn partial_layout_retains_unicode_rows_across_edits() {
        let ctx = egui::Context::default();
        let mut cache = Chunks::default();
        let base = "let fiyat = 'İçerik 🌍';\r\n".repeat(850);
        let mut s = base.clone();
        let _ = ctx.run(crate::diagnostics::diagnostics_raw_input(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                for pass in 0..7 {
                    match pass {
                        1 => s.insert_str(0, "// ş\n"),
                        2 => s.insert_str(s.floor_char_boundary(s.len() / 2), " \n \n "),
                        3 => s.truncate(s.floor_char_boundary(20000)),
                        4 | 6 => s.push_str(&base),
                        5 => s.clear(),
                        _ => {}
                    }
                    let job = LayoutJob {
                        text: s.clone(),
                        sections: raw_sections(ui.style(), &s),
                        wrap: egui::text::TextWrapping {
                            max_width: if pass == 6 { 80. } else { f32::INFINITY },
                            ..Default::default()
                        },
                        ..Default::default()
                    };
                    let galley = cache.layout(ui, job, &[]);
                    let mut back = String::new();
                    for r in &galley.rows {
                        back.extend(r.glyphs.iter().map(|g| g.chr));
                        if r.ends_with_newline {
                            back.push('\n');
                        }
                    }
                    assert!(
                        s == back,
                        "pass {pass}: expected {} bytes, got {}",
                        s.len(),
                        back.len()
                    );
                }
            });
        });
    }
}
