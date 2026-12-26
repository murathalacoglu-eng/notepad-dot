//! Opt-in refresh from local Windows observations only. No host requests.
use super::{
    Center, Page, Update, insight, local,
    model::{Block, Organization, Result},
    scope::Interval,
    store,
};
use egui::{Context, Ui};
use serde::Deserialize;
use std::{
    net::Ipv4Addr,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

const SNAPSHOT: &str = r"
$profiles=@(Get-NetConnectionProfile)
$addresses=@(Get-NetIPAddress -AddressFamily IPv4 -AddressState Preferred)
$cached=@(Get-NetNeighbor -AddressFamily IPv4 | Where-Object { $_.State -eq 'Reachable' })
$reverse=@{}
try {
    Get-DnsClientCache -Type PTR -ErrorAction Stop | ForEach-Object {
        if ($_.Entry -match '^([0-9]+)\.([0-9]+)\.([0-9]+)\.([0-9]+)\.in-addr\.arpa\.?$' -and $_.Data) {
            $reverse[($Matches[4,3,2,1] -join '.')]=[string]$_.Data
        }
    }
} catch {}
$items=@(foreach ($profile in $profiles) {
    $index=$profile.InterfaceIndex
    $id=[string]$profile.InstanceID
    if (!$id) {continue}
    $rows=@($cached | Where-Object { $_.InterfaceIndex -eq $index } | ForEach-Object {
        [PSCustomObject]@{ip=$_.IPAddress;mac=$_.LinkLayerAddress;reachable=$true}
    })
    $names=@($rows | Where-Object { $reverse.ContainsKey($_.ip) } | ForEach-Object {
        [PSCustomObject]@{ip=$_.ip;name=$reverse[$_.ip]}
    })
    foreach ($addr in $addresses) {
        if ($addr.InterfaceIndex -eq $index) {
            [PSCustomObject]@{id=$id;label=([string]$profile.InterfaceAlias);ip=$addr.IPAddress;prefix=[int]$addr.PrefixLength;rows=$rows;names=$names}
        }
    }
})
ConvertTo-Json -InputObject $items -Depth 5 -Compress
";

#[derive(Deserialize)]
struct Profile {
    id: String,
    label: String,
    ip: Ipv4Addr,
    prefix: u32,
    rows: Vec<local::Neighbor>,
    #[serde(default)]
    names: Vec<local::Hostname>,
}

impl Profile {
    fn scope(&self, org: &[Block]) -> Option<(String, Block)> {
        if self.id.is_empty() || !self.ip.is_private() || !org.iter().any(|r| r.includes(self.ip)) {
            return None;
        }
        let mask = u32::MAX.checked_shl(32u32.checked_sub(self.prefix)?)?;
        let block = format!(
            "{}/{}",
            Ipv4Addr::from(u32::from(self.ip) & mask),
            self.prefix
        );
        Some((format!("{}|{block}", self.id), Block::parse(&block)?))
    }
}

pub(super) struct Settings {
    choices: Vec<(String, String)>,
    pub profile: String,
    pub minutes: u16,
    pub days: u16,
    days_text: String,
    message: String,
}
impl Settings {
    pub fn load(org: &Organization, stop: &AtomicBool) -> Result<Self> {
        let ranges = org.ranges()?;
        let interval = Interval::parse(&org.last_range, &ranges)?;
        let mut message = String::new();
        let mut choices = Vec::new();
        match local::read::<Profile>(SNAPSHOT, stop) {
            Ok(profiles) => {
                for p in profiles {
                    if let Some((key, block)) = p.scope(&ranges)
                        && interval.is_none_or(|r| r.within(block))
                    {
                        choices.push((key, format!("{}  ·  {}/{}", p.label, p.ip, p.prefix)));
                    }
                }
            }
            Err(e) => message = e,
        }
        store::check_cancel(stop)?;
        let profile = if choices.len() == 1 && org.profile.is_empty() {
            choices[0].0.clone()
        } else {
            org.profile.clone()
        };
        let days_text = if org.idle_days > 0 {
            org.idle_days.to_string()
        } else {
            String::new()
        };
        Ok(Self {
            choices,
            profile,
            minutes: org.idle_minutes,
            days: org.idle_days,
            days_text,
            message,
        })
    }
    pub fn show(&mut self, ui: &mut Ui, org: &Organization) -> bool {
        ui.heading(tr!("Background inventory", "Arka plan taraması"));
        ui.label(tr!(
            "Automatically refreshes this organization in the background when the session is idle.",
            "Bilgisayar boştayken seçili kurumu belirlediğiniz aralıkla arka planda otomatik tarar."
        ));
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            let off = self.minutes == 0 && self.days == 0;
            if ui.selectable_label(off, tr!("Off", "Kapalı")).clicked() {
                self.minutes = 0;
                self.days = 0;
                self.days_text.clear();
            }
            for (minutes, label) in [(15, "15 dk"), (30, "30 dk"), (60, "60 dk")] {
                if ui
                    .selectable_label(self.days == 0 && self.minutes == minutes, label)
                    .clicked()
                {
                    self.minutes = minutes;
                    self.days = 0;
                    self.days_text.clear();
                }
            }
            for (days, label) in [
                (1, tr!("Every 1 day", "Günde 1")),
                (3, tr!("Every 3 days", "3 günde 1")),
                (7, tr!("Every 7 days", "7 günde 1")),
                (30, tr!("Every 30 days", "30 günde 1")),
            ] {
                if ui.selectable_label(self.days == days, label).clicked() {
                    self.days = days;
                    self.minutes = 0;
                    self.days_text = days.to_string();
                }
            }
        });
        ui.horizontal(|ui| {
            ui.label(tr!("Custom interval (days):", "Özel gün sayısı:"));
            let edit = ui.add(
                egui::TextEdit::singleline(&mut self.days_text)
                    .desired_width(64.)
                    .hint_text("7"),
            );
            ui.label(tr!("days once", "günde 1 kez"));
            if edit.changed() {
                let digits: String = self
                    .days_text
                    .chars()
                    .filter(char::is_ascii_digit)
                    .take(3)
                    .collect();
                self.days_text = digits;
                if let Ok(n) = self.days_text.parse::<u16>()
                    && n > 0
                {
                    self.days = n.min(365);
                    self.minutes = 0;
                    if n > 365 {
                        self.days_text = "365".into();
                    }
                } else if self.days_text.is_empty() {
                    self.days = 0;
                }
            }
        });
        let enabled = self.minutes != 0 || self.days != 0;
        if enabled {
            if self.days > 0 {
                ui.colored_label(
                    crate::ui_style::fluent::BLUE,
                    format!(
                        "{} {}",
                        tr!("Schedule:", "Plan:"),
                        format_args!(
                            "{} {} {}",
                            tr!("Every", "Her"),
                            self.days,
                            tr!("day(s) once", "günde 1 kez otomatik tarama")
                        )
                    ),
                );
            }
            ui.strong(tr!("Use only on this network", "Yalnızca bu ağda çalıştır"));
            if self.choices.is_empty() {
                ui.label(tr!(
                    "No matching network. Check your organization blocks and last range.",
                    "Eşleşen ağ yok. Kurumun ağ bloklarını ve son tarama aralığını kontrol edin."
                ));
            }
            for (key, label) in &self.choices {
                ui.radio_value(&mut self.profile, key.clone(), label);
            }
            let scope = if org.last_range.is_empty() {
                &org.blocks
            } else {
                &org.last_range
            };
            ui.label(format!("{}  {scope}", tr!("Scope", "Kapsam")));
            ui.weak(tr!(
                "Uses the last successful scan range. A network profile change pauses refresh.",
                "Son başarılı taramanın aralığı kullanılır. Ağ profili değişirse yenileme durur."
            ));
        }
        if !self.message.is_empty() {
            ui.weak(&self.message);
        }
        if !org.refreshed.is_empty() {
            ui.weak(format!(
                "{}  {}",
                tr!("Last refresh", "Son yenileme"),
                org.refreshed
            ));
        }
        let valid = !enabled || self.choices.iter().any(|(k, _)| k == &self.profile);
        crate::ui_style::fluent::primary(ui, tr!("Save settings", "Ayarları kaydet"), valid, false)
    }
}

fn quiet() -> bool {
    crate::win_ffi::session_idle().is_some_and(|d| d >= Duration::from_secs(120))
}

fn refresh(db: &mut rusqlite::Connection, org: &Organization, stop: &AtomicBool) -> Result<Update> {
    let before = crate::win_ffi::cpu_times();
    std::thread::sleep(Duration::from_millis(450));
    store::check_cancel(stop)?;
    if !quiet()
        || !before.zip(crate::win_ffi::cpu_times()).is_some_and(
            |((was_idle, was_total), (idle, total))| {
                total > was_total && idle.saturating_sub(was_idle) >= (total - was_total) / 2
            },
        )
    {
        return Ok(Update::Postponed);
    }
    let profiles = local::read::<Profile>(SNAPSHOT, stop)?;
    apply(db, org, stop, profiles, quiet)
}

fn apply(
    db: &mut rusqlite::Connection,
    org: &Organization,
    stop: &AtomicBool,
    profiles: Vec<Profile>,
    still_idle: impl FnOnce() -> bool,
) -> Result<Update> {
    store::check_cancel(stop)?;
    let ranges = org.ranges()?;
    let interval = Interval::parse(&org.last_range, &ranges)?;
    let (mut profile, block) = profiles
        .into_iter()
        .find_map(|p| {
            let (key, block) = p.scope(&ranges)?;
            (key == org.profile).then_some((p, block))
        })
        .ok_or_else(|| {
            tr!(
                "Background paused · saved network not connected",
                "Arka plan beklemede · kayıtlı ağ bağlı değil"
            )
            .to_owned()
        })?;
    if interval.is_some_and(|r| !r.within(block)) {
        return Err(tr!(
            "Background paused · last range is outside the selected network",
            "Arka plan beklemede · son tarama aralığı seçili ağın dışında"
        )
        .into());
    }
    profile
        .rows
        .retain(|n| n.reachable && interval.is_none_or(|r| r.contains(n.ip)));
    let inv = store::load(db, org.id)?;
    if inv.org.revision != org.revision {
        return Err(tr!("Reload inventory", "Envanteri yenileyin").into());
    }
    let now = store::now(db)?;
    let (mut batch, added, _) =
        local::merge_in(&inv, profile.rows, &now, stop, interval, Some(block))?;
    batch.org.scanned.clone_from(&org.scanned);
    batch.org.refreshed.clone_from(&now);
    batch.org.last_auto_epoch = super::epoch();
    let printers = insight::printer_ports();
    let old = inv
        .devices
        .iter()
        .map(|d| (d.id, d))
        .collect::<std::collections::HashMap<_, _>>();
    for change in &mut batch.changes {
        let d = &mut change.device;
        if d.mac_review.is_empty() {
            d.printer = printers.get(&d.ip).cloned().unwrap_or_default();
        }
        if let Some(prev) = old.get(&d.id)
            && prev.ip == d.ip
            && prev.mac == d.mac
            && prev.mac_review == d.mac_review
            && prev.state == d.state
        {
            change.events.clear();
            d.latency.clone_from(&prev.latency);
        }
    }
    local::apply_names(&mut batch, profile.names);
    if !still_idle() {
        return Err(tr!("Refresh postponed", "Yenileme ertelendi").into());
    }
    store::check_cancel(stop)?;
    let note = format!(
        "{}  {}  ·  {} {added}",
        tr!("Background refresh", "Arka planda yenilendi"),
        now,
        tr!("New", "Yeni")
    );
    Ok(Update::Loaded(store::commit(db, batch, stop)?, note))
}

impl Center {
    pub(super) fn tick_idle(&mut self, ctx: &Context) {
        let minutes = self.inventory.org.idle_minutes;
        let days = self.inventory.org.idle_days;
        let active =
            (days > 0 || matches!(minutes, 15 | 30 | 60)) && !self.inventory.org.profile.is_empty();
        if !self.ready || self.tab.is_none() || !active {
            self.next_idle = None;
            return;
        }
        if self.task.is_some() || !matches!(self.page, Page::List) || !self.selected.is_empty() {
            return;
        }
        let now = Instant::now();
        if days > 0 {
            let period_secs = i64::from(days) * 86_400;
            let elapsed = super::epoch().saturating_sub(self.inventory.org.last_auto_epoch);
            if self.inventory.org.last_auto_epoch > 0 && elapsed < period_secs {
                let remaining = (period_secs - elapsed).min(3600) as u64;
                ctx.request_repaint_after(Duration::from_secs(remaining.max(60)));
                return;
            }
            if let Some(due) = self.next_idle
                && now < due
            {
                ctx.request_repaint_after(due - now);
                return;
            }
            if !quiet() {
                self.next_idle = Some(now + Duration::from_secs(60));
                ctx.request_repaint_after(Duration::from_secs(60));
                return;
            }
            self.next_idle = Some(now + Duration::from_secs(300));
            let org = self.inventory.org.clone();
            let scan_ports = self.port_scan == super::PortScanMode::IncludePorts;
            self.start(ctx, move |db, stop, progress| {
                let profiles = local::read::<Profile>(SNAPSHOT, stop)?;
                let ranges = org.ranges()?;
                if !profiles
                    .iter()
                    .any(|p| p.scope(&ranges).is_some_and(|(key, _)| key == org.profile))
                {
                    return Err(tr!(
                        "Background paused · saved network not connected",
                        "Arka plan beklemede · kayıtlı ağ bağlı değil"
                    )
                    .into());
                }
                let interval = Interval::parse(&org.last_range, &ranges)?;
                let mut update = local::scan(
                    db,
                    &org,
                    interval,
                    &org.last_range,
                    scan_ports,
                    stop,
                    progress,
                )?;
                if let Update::Scanned(ref mut inv, _, _) = update {
                    let mut updated_org = inv.org.clone();
                    updated_org.last_auto_epoch = super::epoch();
                    updated_org.refreshed = store::now(db)?;
                    *inv = store::save_org(db, updated_org)?;
                }
                Ok(update)
            });
            let Some(job) = &mut self.task else {
                return;
            };
            job.background = true;
            self.notice = format!(
                "{} ({} {})…",
                tr!("Scheduled background scan", "Planlı arka plan taraması"),
                days,
                tr!("days", "gün")
            );
            return;
        }
        let period = Duration::from_secs(u64::from(minutes) * 60);
        let due = *self.next_idle.get_or_insert(now + period);
        if now < due {
            ctx.request_repaint_after(due - now);
            return;
        }
        if !quiet() {
            self.next_idle = Some(now + Duration::from_secs(60));
            ctx.request_repaint_after(Duration::from_secs(60));
            return;
        }
        self.next_idle = Some(now + period);
        let org = self.inventory.org.clone();
        self.start(ctx, move |db, stop, _| refresh(db, &org, stop));
        let Some(job) = &mut self.task else {
            return;
        };
        job.background = true;
        self.notice = tr!(
            "Refreshing Windows observations…",
            "Windows ağ kayıtları yenileniyor…"
        )
        .into();
    }
    pub(super) fn cancel_active_refresh(&self) {
        if let Some(task) = &self.task
            && task.background
            && !quiet()
        {
            task.stop.store(true, Ordering::Relaxed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample(id: &str) -> Result<Profile> {
        serde_json::from_value(serde_json::json!({
            "id":id,"label":"Test","ip":"192.168.1.15","prefix":24,
            "rows":[
                {"ip":"192.168.1.77","mac":"02-00-00-00-00-77","reachable":true},
                {"ip":"192.168.1.30","mac":"02-00-00-00-00-30","reachable":false},
                {"ip":"192.168.1.92","mac":"02-00-00-00-00-92","reachable":true},
                {"ip":"192.168.2.60","mac":"02-00-00-00-00-60","reachable":true}
            ]
        }))
        .map_err(store::error)
    }
    #[test]
    fn mismatched_last_range_does_not_record_success() -> Result<()> {
        let mut db = store::connect(std::path::Path::new(":memory:"))?;
        let mut org = Organization {
            name: "Test".into(),
            blocks: "192.168.0.0/16".into(),
            idle_minutes: 15,
            profile: "office|192.168.1.0/24".into(),
            ..Default::default()
        };
        org.remember("192.168.2.0/24")?;
        let org = store::save_org(&mut db, org)?.org;
        assert!(
            apply(
                &mut db,
                &org,
                &AtomicBool::new(false),
                vec![sample("office")?],
                || true
            )
            .is_err()
        );
        let inv = store::load(&db, org.id)?;
        assert!(inv.devices.is_empty());
        assert!(inv.org.refreshed.is_empty());
        assert_eq!(inv.org.revision, org.revision);
        Ok(())
    }

    #[test]
    fn refresh_respects_profile_range_and_idle_and_avoids_duplicate_events() -> Result<()> {
        let mut db = store::connect(std::path::Path::new(":memory:"))?;
        let mut org = Organization {
            name: "Test".into(),
            blocks: "192.168.0.0/16".into(),
            scanned: "manual".into(),
            idle_minutes: 30,
            profile: "office|192.168.1.0/24".into(),
            ..Default::default()
        };
        org.remember("192.168.1.1-192.168.1.80")?;
        let org = store::save_org(&mut db, org)?.org;
        let stop = AtomicBool::new(false);
        assert!(apply(&mut db, &org, &stop, vec![sample("home")?], || true).is_err());
        assert!(apply(&mut db, &org, &stop, vec![sample("office")?], || false).is_err());
        assert!(store::load(&db, 0)?.devices.is_empty());
        let _ = apply(&mut db, &org, &stop, vec![sample("office")?], || true)?;
        let first = store::load(&db, 0)?;
        assert_eq!(first.devices.len(), 1);
        assert_eq!(first.devices[0].ip, "192.168.1.77");
        assert_eq!(first.org.scanned, "manual");
        assert!(!first.org.refreshed.is_empty());
        let events = store::history(&db, first.org.id, first.devices[0].id)?;
        let _ = apply(&mut db, &first.org, &stop, vec![sample("office")?], || true)?;
        assert_eq!(
            store::history(&db, first.org.id, first.devices[0].id)?,
            events
        );
        Ok(())
    }

    #[test]
    fn day_schedule_persists_and_resets_when_blocks_change() -> Result<()> {
        let mut db = store::connect(std::path::Path::new(":memory:"))?;
        let mut org = Organization {
            name: "Plan".into(),
            blocks: "192.168.1.0/24".into(),
            idle_days: 7,
            last_auto_epoch: 1_700_000_000,
            profile: "office|192.168.1.0/24".into(),
            ..Default::default()
        };
        org = store::save_org(&mut db, org)?.org;
        assert_eq!(org.idle_days, 7);
        assert_eq!(org.last_auto_epoch, 1_700_000_000);
        org.blocks = "192.168.2.0/24".into();
        let updated = store::save_org(&mut db, org)?.org;
        assert_eq!(updated.idle_days, 0);
        assert_eq!(updated.last_auto_epoch, 0);
        Ok(())
    }

    #[test]
    #[ignore = "read only local Windows network data"]
    fn read_windows_profiles() -> Result<()> {
        let profiles = local::read::<Profile>(SNAPSHOT, &AtomicBool::new(false))?;
        assert!(profiles.iter().all(|p| !p.id.is_empty() && p.prefix <= 32));
        Ok(())
    }
}
