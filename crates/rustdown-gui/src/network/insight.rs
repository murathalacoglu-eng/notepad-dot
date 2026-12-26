//! Offline classification of inventory evidence. Never writes a suggested type over a saved one.
use super::{
    model::{Device, Kind, Result, ServiceState, State, normalize},
    ports, store,
};
use crate::ui_style::fluent::{BLUE, INK, MUTED};
use egui::{RichText, ScrollArea, Ui};
use std::collections::HashMap;

pub(super) fn printer_ports() -> HashMap<String, String> {
    use winreg::{RegKey, enums::HKEY_LOCAL_MACHINE};
    let Ok(ports) = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"SYSTEM\CurrentControlSet\Control\Print\Monitors\Standard TCP/IP Port\Ports")
    else {
        return HashMap::new();
    };
    ports
        .enum_keys()
        .flatten()
        .filter_map(|name| {
            let key = ports.open_subkey(&name).ok()?;
            let ip = key
                .get_value::<String, _>("IPAddress")
                .ok()?
                .parse::<std::net::Ipv4Addr>()
                .ok()?;
            Some((ip.to_string(), name))
        })
        .collect()
}

fn named(label: &str) -> Option<Kind> {
    let label = normalize(label);
    let first = label.split('.').next()?;
    for token in first.split(|c: char| !c.is_alphanumeric()) {
        let word = token.trim_end_matches(|c: char| c.is_ascii_digit());
        let kind = match word {
            "nvr" | "dvr" | "xvr" => Kind::Recorder,
            "cam" | "camera" | "kamera" | "ipcam" | "ipc" => Kind::Camera,
            "printer" | "yazici" | "yazıcı" | "prn" | "laserjet" | "print" | "mfp" => {
                Kind::Printer
            }
            "server" | "srv" | "sunucu" => Kind::Server,
            "notebook" | "laptop" | "dizüstü" => Kind::Laptop,
            "desktop" | "pc" | "workstation" | "bilgisayar" => Kind::Desktop,
            "router" | "gateway" | "mikrotik" => Kind::Router,
            "switch" | "sw" => Kind::Switch,
            "firewall" | "fortigate" => Kind::Firewall,
            "phone" | "telefon" | "ipphone" => Kind::Phone,
            _ if ["npi", "brn", "brw"].iter().any(|p| {
                token
                    .strip_prefix(p)
                    .is_some_and(|s| s.len() >= 6 && s.bytes().all(|b| b.is_ascii_hexdigit()))
            }) =>
            {
                Kind::Printer
            }
            _ => continue,
        };
        return Some(kind);
    }
    None
}

pub(super) fn suggest(d: &Device) -> Option<(Kind, String)> {
    if d.kind != Kind::Other || !d.mac_review.is_empty() {
        return None;
    }
    let mut result: Option<(Kind, String)> = None;
    let mut evidence = |kind, hint: String| -> Option<()> {
        if let Some((found, why)) = &mut result {
            if *found != kind {
                return None;
            }
            why.push_str(" · ");
            why.push_str(&hint);
        } else {
            result = Some((kind, hint));
        }
        Some(())
    };
    for label in [&d.hostname, &d.name] {
        if let Some(kind) = named(label) {
            evidence(kind, label.clone())?;
        }
    }
    if !d.printer.is_empty() {
        evidence(
            Kind::Printer,
            format!(
                "{} {}",
                tr!("Windows printer port", "Windows yazıcı bağlantısı"),
                d.printer
            ),
        )?;
    }
    let os = normalize(&d.os);
    if os.contains("windows server") {
        evidence(Kind::Server, d.os.clone())?;
    }
    if !d.services.is_empty() || !d.checks.is_empty() {
        let history = ports::saved_matches(d);
        let tcp = |n| {
            history
                .get(&(n, false))
                .is_some_and(|s| s.state == ServiceState::Open)
        };
        if tcp(9100) || tcp(515) || tcp(631) {
            let port = if tcp(9100) {
                9100
            } else if tcp(515) {
                515
            } else {
                631
            };
            evidence(
                Kind::Printer,
                format!("{} {port}/TCP", tr!("Print service", "Yazdırma hizmeti")),
            )?;
        }
        if tcp(8291) && (tcp(8728) || tcp(8729)) {
            evidence(Kind::Router, "WinBox · RouterOS API".into())?;
        }
        if tcp(554)
            && (tcp(37777) || tcp(34567) || tcp(8899))
            && !matches!(
                named(&d.hostname).or_else(|| named(&d.name)),
                Some(Kind::Recorder)
            )
        {
            evidence(
                Kind::Camera,
                tr!("RTSP and video service", "RTSP ve görüntü hizmeti").into(),
            )?;
        }
        if tcp(3389) && tcp(445) && result.is_none() {
            return Some((Kind::Desktop, "RDP · SMB".into()));
        }
    }
    if result.is_none() && (os.starts_with("windows 1") || os.starts_with("windows 7")) {
        return Some((Kind::Desktop, d.os.clone()));
    }
    result
}

pub(super) fn advice(d: &Device) -> &'static str {
    if !d.mac_review.is_empty() {
        tr!(
            "Check the observed MAC and DHCP lease before connecting. A gateway can answer for multiple IPs.",
            "Bağlanmadan önce görülen MAC’i DHCP kaydıyla karşılaştırın. Ağ geçidi birden çok IP adına yanıt verebilir."
        )
    } else if d.state == State::Offline || d.state == State::Review || d.stale {
        tr!(
            "Check the network and power, then use Ping. No response alone does not prove an outage.",
            "Güç ve ağ bağlantısını kontrol edip Ping ile doğrulayın. Tek başına yanıtsız ping kesinti kanıtı değildir."
        )
    } else if d.checks.iter().any(|s| s.state != ServiceState::Open) {
        tr!(
            "See Ports. Check the service and its configured port for a refusal. For timeouts verify the route and policy.",
            "Portlar sekmesini açın. Ret durumunda hizmeti ve port ayarını, zaman aşımında ağ yolunu ve erişim kurallarını kontrol edin."
        )
    } else {
        match d.category() {
            Kind::Printer => tr!(
                "Check the print queue and compare its address with this IP.",
                "Yazdırma kuyruğunu ve yazıcının bağlantı noktası ayarlarındaki IP’yi kontrol edin."
            ),
            Kind::Camera | Kind::Recorder => tr!(
                "Compare the recorder channel address with this IP. Check the time and latest recording.",
                "Kayıt cihazındaki kanal IP’sini karşılaştırın. Saat ve son kayıt zamanını kontrol edin."
            ),
            Kind::Other => tr!(
                "Verify the name and MAC, then use Edit to assign a type.",
                "Cihaz adını ve MAC’i doğrulayıp Düzenle ile türünü seçin."
            ),
            _ if d.new => tr!(
                "Verify ownership and add a location tag in Edit.",
                "Cihazın sorumlusunu doğrulayın. Düzenle üzerinden konum etiketi ekleyin."
            ),
            _ => tr!(
                "See History for address or status changes. Test the required connection under Ports.",
                "Geçmiş’te IP ve durum değişikliklerine bakın. Gereken bağlantıyı Portlar’dan kontrol edin."
            ),
        }
    }
}

pub(super) fn details(ui: &mut Ui, d: &Device) -> bool {
    let mut confirm = false;
    ui.horizontal_wrapped(|ui| {
        super::appearance::device_icon(ui, d.category());
        ui.strong(d.category().label());
        if let Some((_, reason)) = &d.suggestion {
            ui.colored_label(BLUE, format!("{} · {reason}", tr!("Suggested", "Tahmin")));
            confirm = ui
                .small_button(tr!("Confirm type", "Türü onayla"))
                .clicked();
        }
        if d.stale {
            ui.colored_label(
                egui::Color32::from_rgb(158, 80, 8),
                if d.seen.is_empty() {
                    tr!("Never verified", "Henüz doğrulanmadı")
                } else {
                    tr!("Not seen in 24h", "24 saattir doğrulanmadı")
                },
            );
        }
    });
    ui.label(advice(d));
    ui.separator();
    confirm
}

pub(super) struct Event {
    index: usize,
    stamp: String,
    text: String,
}
pub(super) fn activity(
    db: &rusqlite::Connection,
    org: i64,
    ids: &HashMap<i64, usize>,
) -> Result<Vec<Event>> {
    let mut q=db.prepare("SELECT h.device,h.stamp,h.event FROM history h JOIN device d ON h.device=d.id WHERE d.org=? ORDER BY h.id DESC LIMIT 100").map_err(store::error)?;
    q.query_map([org], |row| {
        Ok(Event {
            index: ids
                .get(&row.get::<_, i64>(0)?)
                .copied()
                .unwrap_or(usize::MAX),
            stamp: row.get(1)?,
            text: row.get(2)?,
        })
    })
    .map_err(store::error)?
    .collect::<std::result::Result<_, _>>()
    .map_err(store::error)
}

pub(super) fn timeline(ui: &mut Ui, events: &[Event], devices: &[Device]) -> Option<usize> {
    ui.heading(tr!("Organization activity", "Kurum hareketleri"));
    ui.weak(tr!(
        "Last 100 events · Select a device for details",
        "Son 100 olay · Ayrıntılar için cihaz adına tıklayın"
    ));
    if events.is_empty() {
        ui.label(tr!("No events yet", "Henüz olay kaydı yok"));
    }
    let mut picked = None;
    ScrollArea::vertical()
        .id_salt("org_events")
        .max_height(480.)
        .show(ui, |ui| {
            for event in events {
                let index = event.index;
                if index < devices.len() {
                    let d = &devices[index];
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(MUTED, &event.stamp);
                        if ui.link(format!("{} · {}", d.label(), d.ip)).clicked() {
                            picked = Some(index);
                        }
                        ui.label(RichText::new(&event.text).color(INK));
                    });
                    ui.separator();
                }
            }
        });
    picked
}
