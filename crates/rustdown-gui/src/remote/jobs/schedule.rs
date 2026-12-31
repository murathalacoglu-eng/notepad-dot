use super::{DateTime, day, stamp};
use egui::Ui;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Repeat {
    Quarter,
    Half,
    Hour,
    Two,
    Four,
    Six,
    Twelve,
    #[default]
    Daily,
    Weekdays,
    Weekly(u32),
}
const DAYS: [&str; 7] = [
    "Pazartesi",
    "Salı",
    "Çarşamba",
    "Perşembe",
    "Cuma",
    "Cumartesi",
    "Pazar",
];
fn weekday(t: DateTime) -> u32 {
    let month = t.month.clamp(1, 12);
    let year = t.year.saturating_sub(u32::from(month < 3));
    let shift = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4][(month - 1) as usize];
    (year + year / 4 - year / 100 + year / 400 + shift + t.day + 6) % 7
}
impl Repeat {
    pub(super) const fn period(self) -> u32 {
        match self {
            Self::Quarter => 15,
            Self::Half => 30,
            Self::Hour => 60,
            Self::Two => 120,
            Self::Four => 240,
            Self::Six => 360,
            Self::Twelve => 720,
            _ => 1440,
        }
    }
    const fn label(self) -> &'static str {
        match self {
            Self::Quarter => "15 dakikada bir",
            Self::Half => "30 dakikada bir",
            Self::Hour => "Saatte bir",
            Self::Two => "2 saatte bir",
            Self::Four => "4 saatte bir",
            Self::Six => "6 saatte bir",
            Self::Twelve => "12 saatte bir",
            Self::Daily => "Her gün",
            Self::Weekdays => "Hafta içi",
            Self::Weekly(_) => "Haftada bir",
        }
    }
    pub(super) fn slot(self, now: DateTime) -> String {
        if self.period() < 1440 {
            stamp(now)
        } else {
            day(now)
        }
    }
    pub(super) fn due(self, hour: u32, minute: u32, last: &str, now: DateTime) -> bool {
        let p = self.period();
        (now.hour * 60 + now.minute) % p == (hour * 60 + minute) % p
            && match self {
                Self::Weekdays => weekday(now) < 5,
                Self::Weekly(d) => weekday(now) == d,
                _ => true,
            }
            && self.slot(now) != last
    }
    pub(super) fn summary(self, enabled: bool, h: u32, m: u32) -> String {
        if !enabled {
            return "Elle çalıştır".into();
        }
        let label = if let Self::Weekly(d) = self {
            DAYS.get(d as usize).copied().unwrap_or("Haftalık")
        } else {
            self.label()
        };
        format!("{label} · {h:02}:{m:02}")
    }
    pub(super) fn controls(
        &mut self,
        ui: &mut Ui,
        enabled: &mut bool,
        hour: &mut u32,
        minute: &mut u32,
    ) -> bool {
        let old = (*self, *enabled, *hour, *minute);
        crate::ui_style::controls::Choice::from_id_salt("frequency")
            .width(139.)
            .selected_text(if *enabled {
                self.label()
            } else {
                "Elle çalıştır"
            })
            .show_ui(ui, |ui| {
                ui.selectable_value(enabled, false, "Elle çalıştır");
                for r in [
                    Self::Quarter,
                    Self::Half,
                    Self::Hour,
                    Self::Two,
                    Self::Four,
                    Self::Six,
                    Self::Twelve,
                    Self::Daily,
                    Self::Weekdays,
                    Self::Weekly(0),
                ] {
                    if ui
                        .selectable_label(*enabled && self.label() == r.label(), r.label())
                        .clicked()
                    {
                        if self.label() != r.label() {
                            *self = r;
                        }
                        *enabled = true;
                    }
                }
            });
        if *enabled {
            if let Self::Weekly(d) = self {
                crate::ui_style::controls::Choice::from_id_salt("weekday")
                    .selected_text(DAYS.get(*d as usize).copied().unwrap_or("Gün"))
                    .show_ui(ui, |ui| {
                        for (i, s) in DAYS.iter().enumerate() {
                            ui.selectable_value(d, i as u32, *s);
                        }
                    });
            }
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.;
                for (value, max) in [(hour as &mut u32, 23), (minute as &mut u32, 59)] {
                    if max == 59 {
                        ui.strong("∶");
                    }
                    ui.add(
                        egui::DragValue::new(value)
                            .range(0..=max)
                            .custom_formatter(|v, _| format!("{v:02.0}")),
                    );
                }
            })
            .response
            .on_hover_text("Windows yerel saati. Uygulama açıkken çalışır.");
            if self.period() < 1440 {
                ui.weak("24 saat boyunca")
                    .on_hover_text("Seçtiğiniz saat referans alınarak gün boyu tekrarlanır.");
            }
        }
        old != (*self, *enabled, *hour, *minute)
    }
}

#[test]
fn intervals_skip_duplicate_minutes_and_weekends() {
    let t = DateTime {
        year: 2026,
        month: 12,
        day: 25,
        hour: 13,
        minute: 10,
    };
    assert!(Repeat::Hour.due(12, 10, "", t));
    assert!(!Repeat::Hour.due(12, 10, &stamp(t), t));
    assert!(Repeat::Half.due(10, 40, "", t));
    assert!(!Repeat::Two.due(12, 10, "", t));
    assert!(Repeat::Weekdays.due(13, 10, "", t));
    assert!(Repeat::Weekly(4).due(13, 10, "", t));
    assert!(!Repeat::Weekdays.due(13, 10, "", DateTime { day: 26, ..t }));
}
