use super::{Duration, Progress, Relaxed, Result, egui, err};
use std::sync::{
    Mutex,
    atomic::{AtomicBool, AtomicUsize},
    mpsc,
};
#[derive(Clone, Copy, PartialEq, Eq)]
enum Rule {
    Replace,
    Newer,
    Skip,
    Both,
    Cancel,
}
#[derive(Default)]
struct Decisions {
    source: (u64, u64),
    target: (u64, u64),
    response: Option<(String, mpsc::Sender<Rule>)>,
    remembered: Option<Rule>,
}
#[derive(Default)]
pub(super) struct Conflicts {
    active: AtomicBool,
    state: Mutex<Decisions>,
    skipped: AtomicUsize,
    apply: AtomicBool,
}
pub(super) enum Decision {
    Replace,
    Skip,
    New(String),
}
impl Conflicts {
    pub fn enabled(&self) -> bool {
        self.active.load(Relaxed)
    }
    pub fn interactive(&self) {
        self.active.store(true, Relaxed);
        self.apply.store(true, Relaxed);
    }
    pub fn skipped(&self) -> usize {
        self.skipped.load(Relaxed)
    }
    pub fn waiting(&self) -> bool {
        self.state.lock().is_ok_and(|s| s.response.is_some())
    }
    pub fn show(&self, ui: &mut egui::Ui) {
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        let Some((path, _)) = &state.response else {
            return;
        };
        ui.strong(tr!("File already exists", "Hedefte aynı dosya var"));
        ui.add(egui::Label::new(super::navigation::display(path)).truncate())
            .on_hover_text(path);
        egui::Grid::new("conflict-info")
            .striped(true)
            .spacing([18., 7.])
            .show(ui, |ui| {
                for (title, (modified, size)) in [
                    (tr!("Source", "Kaynak"), state.source),
                    (tr!("Destination", "Hedef"), state.target),
                ] {
                    ui.strong(title);
                    ui.label(super::panel::size(size));
                    ui.label(if modified == 0 {
                        tr!("Unknown date", "Tarih bilinmiyor").to_owned()
                    } else {
                        super::grid::stamp(modified)
                    });
                    ui.end_row();
                }
            });
        ui.separator();
        let mut all = self.apply.load(Relaxed);
        use crate::ui_style::controls::Controls as _;
        ui.check(
            &mut all,
            tr!("Apply to all conflicts", "Tüm çakışmalara uygula"),
        );
        self.apply.store(all, Relaxed);
        ui.horizontal_wrapped(|ui| {
            for (rule, label) in [
                (Rule::Skip, tr!("Skip", "Atla")),
                (Rule::Newer, tr!("Only newer", "Yalnızca daha yeniler")),
                (Rule::Both, tr!("Keep both", "İkisini de sakla")),
                (Rule::Replace, tr!("Replace", "Üzerine yaz")),
                (Rule::Cancel, tr!("Cancel", "İptal")),
            ] {
                if ui.button(label).clicked()
                    && let Some((_, tx)) = state.response.take()
                {
                    if all {
                        state.remembered = Some(rule);
                    }
                    let _ = tx.send(rule);
                }
            }
        });
    }
    fn decision(
        &self,
        path: &str,
        source: (u64, u64),
        target: (u64, u64),
        p: &Progress,
    ) -> Result<Rule> {
        if !self.active.load(Relaxed) {
            return Err(format!("{path} · {}", tr!("Already exists", "Zaten var")));
        }
        let (tx, rx) = mpsc::channel();
        {
            let mut s = self.state.lock().map_err(err)?;
            if let Some(rule) = s.remembered {
                return Ok(rule);
            }
            s.source = source;
            s.target = target;
            s.response = Some((path.into(), tx));
        }
        loop {
            p.check_cancel()?;
            match rx.recv_timeout(Duration::from_millis(100)) {
                Ok(rule) => return Ok(rule),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(e) => return Err(err(e)),
            }
        }
    }
    pub fn resolve(
        &self,
        path: &str,
        name: &str,
        source: (u64, u64),
        target: (u64, u64),
        p: &Progress,
    ) -> Result<Decision> {
        match self.decision(path, source, target, p)? {
            Rule::Cancel => Err(tr!("Cancelled", "İptal edildi").into()),
            Rule::Replace => Ok(Decision::Replace),
            Rule::Newer if target.0 != 0 && source.0 > target.0 => Ok(Decision::Replace),
            Rule::Both => {
                let (base, ext) = name
                    .rfind('.')
                    .filter(|i| *i > 0)
                    .map_or((name, ""), |i| name.split_at(i));
                Ok(Decision::New(format!(
                    "{base} ({}){ext}",
                    &crate::remote::vault::unique()[..6]
                )))
            }
            _ => {
                self.skipped.fetch_add(1, Relaxed);
                Ok(Decision::Skip)
            }
        }
    }
}

#[test]
fn remembered_choice_is_scoped_to_one_transfer() -> Result<()> {
    let p = Progress::new(None);
    let c = &p.conflicts;
    c.interactive();
    let set = |rule| -> Result<()> {
        c.state.lock().map_err(err)?.remembered = Some(rule);
        Ok(())
    };
    let decide = |a, b| c.resolve("/D:/a.txt", "a.txt", (a, 44), (b, 55), &p);
    set(Rule::Newer)?;
    assert!(matches!(decide(2, 1)?, Decision::Replace));
    assert!(matches!(decide(2, 2)?, Decision::Skip));
    assert!(matches!(decide(2, 0)?, Decision::Skip));
    set(Rule::Skip)?;
    assert!(matches!(decide(2, 1)?, Decision::Skip));
    assert_eq!(c.skipped(), 3);
    set(Rule::Replace)?;
    assert!(matches!(decide(1, 2)?, Decision::Replace));
    set(Rule::Both)?;
    assert!(
        matches!(decide(1, 2)?, Decision::New(n) if n.starts_with("a (") && n.ends_with(").txt"))
    );
    set(Rule::Cancel)?;
    assert!(decide(1, 2).is_err());
    assert!(!Progress::new(None).conflicts.enabled());
    Ok(())
}
