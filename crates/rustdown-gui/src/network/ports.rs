//! Built-in connection diagnostics, local Windows listeners and saved reports.
pub(super) mod scan;
mod shortcut;
use super::{
    actions, local,
    model::{Device, Listeners, Result, Service, ServiceState},
    store::check_cancel,
};
use crate::ui_style::fluent::{BLUE, INK, MUTED, SELECTED};
use egui::{Color32, Label, RichText, ScrollArea, TextEdit, Ui, vec2};
use serde::Deserialize;
pub(super) use shortcut::Shortcut;
use std::{collections::BTreeMap, net::IpAddr, sync::atomic::AtomicBool};

const SOCKETS: &str = r"
$names=@{}
Get-Process -ErrorAction SilentlyContinue | ForEach-Object { $names[$_.Id]=$_.ProcessName }
$items=@(
    Get-NetTCPConnection | Where-Object {$_.State -eq 'Listen'} | ForEach-Object {
        [PSCustomObject]@{port=[int]$_.LocalPort;udp=$false;address=[string]$_.LocalAddress;pid=[int]$_.OwningProcess;name=[string]$names[[int]$_.OwningProcess]}
    }
    Get-NetUDPEndpoint | ForEach-Object {
        [PSCustomObject]@{port=[int]$_.LocalPort;udp=$true;address=[string]$_.LocalAddress;pid=[int]$_.OwningProcess;name=[string]$names[[int]$_.OwningProcess]}
    }
)
ConvertTo-Json -InputObject $items -Compress
";

#[derive(Deserialize)]
struct Endpoint {
    port: u16,
    udp: bool,
    address: String,
    pid: u32,
    name: String,
}
type Key = (u16, bool);
type Catalog = BTreeMap<Key, String>;
const SERVICES: &str = include_str!("ports/services.csv");
const MATCHES: usize = 4;
const LIST: usize = 5;
type Reference = BTreeMap<Key, (&'static str, &'static str)>;

// Display metadata only. The shipped list uses four unquoted fields.
fn reference() -> &'static Reference {
    static LISTING: std::sync::OnceLock<Reference> = std::sync::OnceLock::new();
    LISTING.get_or_init(|| {
        let mut entries = Reference::new();
        for row in SERVICES.lines().skip(1) {
            let mut fields = row.splitn(4, ',');
            if let (Some(port), Some(protocol), Some(name), Some(description)) = (
                fields.next().and_then(|n| n.parse::<u16>().ok()),
                fields.next(),
                fields.next(),
                fields.next(),
            ) {
                for proto in protocol.split('/') {
                    if matches!(proto, "TCP" | "UDP") {
                        entries.insert((port, proto == "UDP"), (name, description));
                    }
                }
            }
        }
        entries
    })
}

fn catalog(source: &str) -> Catalog {
    let mut names = Catalog::new();
    for line in source.lines() {
        let mut fields = line
            .split('#')
            .next()
            .unwrap_or_default()
            .split_whitespace();
        if let Some(name) = fields.next()
            && let Some((port, proto)) = fields.next().and_then(|s| s.split_once('/'))
            && let Ok(number) = port.parse::<u16>()
            && number > 0
            && matches!(proto, "tcp" | "udp")
        {
            names
                .entry((number, proto == "udp"))
                .or_insert_with(|| name.to_owned());
        }
    }
    for (&key, &(name, _)) in reference() {
        names.insert(key, name.to_owned());
    }
    names
}

pub(super) struct Local {
    endpoints: BTreeMap<Key, Vec<Endpoint>>,
    known: Catalog,
    pub query: String,
    pub mode: usize,
    stamp: String,
}

pub(super) fn read(query: String, stop: &AtomicBool, stamp: String) -> Result<Local> {
    let endpoints = local::read::<Endpoint>(SOCKETS, stop)?;
    check_cancel(stop)?;
    let path = actions::windows()?.join(r"System32\drivers\etc\services");
    let data = std::fs::read(path).unwrap_or_default();
    Ok(Local::new(
        endpoints,
        catalog(&String::from_utf8_lossy(&data)),
        query,
        stamp,
    ))
}

const GREEN: Color32 = Color32::from_rgb(13, 122, 77);
const AMBER: Color32 = Color32::from_rgb(164, 81, 0);
fn cell(ui: &mut Ui, width: f32, text: &str, color: Color32) {
    ui.allocate_ui_with_layout(
        vec2(width, 24.),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_width(width);
            ui.add(Label::new(RichText::new(text).color(color)).truncate())
                .on_hover_text(text);
        },
    );
}

fn endpoint_summary(rows: &[Endpoint]) -> (String, String) {
    let mut addresses = std::collections::BTreeSet::new();
    let mut owners = std::collections::BTreeSet::new();
    for e in rows {
        let addr = match e.address.parse::<IpAddr>() {
            Ok(a) if a.is_loopback() => format!("{} · {}", e.address, tr!("Local only", "Yerel")),
            Ok(a) if a.is_unspecified() => {
                format!("{} · {}", e.address, tr!("All interfaces", "Tüm ağlar"))
            }
            _ => e.address.clone(),
        };
        addresses.insert(addr);
        owners.insert(format!("{} ({})", e.name, e.pid));
    }
    let join = |items: std::collections::BTreeSet<String>| {
        items.into_iter().collect::<Vec<_>>().join(", ")
    };
    (join(addresses), join(owners))
}

impl Local {
    fn new(endpoints: Vec<Endpoint>, known: Catalog, query: String, stamp: String) -> Self {
        let mut grouped = BTreeMap::<Key, Vec<Endpoint>>::new();
        for endpoint in endpoints {
            grouped
                .entry((endpoint.port, endpoint.udp))
                .or_default()
                .push(endpoint);
        }
        Self {
            endpoints: grouped,
            known,
            query,
            mode: MATCHES,
            stamp,
        }
    }

    fn rows(&self) -> Vec<Key> {
        let q = self.query.trim().to_lowercase();
        let number = q.parse::<u16>().ok().filter(|n| *n > 0);
        if let Some(port) = number
            && !matches!(self.mode, MATCHES | LIST)
        {
            return vec![(port, false), (port, true)];
        }

        let mut result: Vec<Key> = match self.mode {
            3 => self.known.keys().copied().collect(),
            LIST => reference().keys().copied().collect(),
            _ => self.endpoints.keys().copied().collect(),
        };
        result.retain(|k| {
            (match self.mode {
                1 => !k.1,
                2 => k.1,
                MATCHES => reference().contains_key(k),
                _ => true,
            }) && number.is_none_or(|number| number == k.0)
                && (q.is_empty()
                    || number.is_some()
                    || reference()
                        .get(k)
                        .is_some_and(|(_, description)| description.to_lowercase().contains(&q))
                    || self
                        .known
                        .get(k)
                        .is_some_and(|s| s.to_lowercase().contains(&q))
                    || self.endpoints.get(k).is_some_and(|rows| {
                        rows.iter()
                            .any(|r| r.name.to_lowercase().contains(&q) || r.address.contains(&q))
                    }))
        });
        result
    }

    pub fn show(&mut self, ui: &mut Ui) -> bool {
        let mut refresh = false;
        ui.horizontal_wrapped(|ui| {
            ui.heading(tr!("Local ports", "Yerel portlar"));
            if ui.button(tr!("Refresh", "Yenile")).clicked() {
                refresh = true;
            }
            ui.weak(&self.stamp);
        });
        ui.label(tr!("This computer only · TCP listeners and bound UDP endpoints. Network reachability is not tested.","Bu bilgisayardaki TCP dinleyicileri ve bağlı UDP portları gösterilir. Ağdan erişim sınanmaz."));
        let tcp = self.endpoints.keys().filter(|k| !k.1).count();
        let udp = self.endpoints.len() - tcp;
        ui.horizontal_wrapped(|ui| {
            let total = reference().len();
            let matched = self
                .endpoints
                .keys()
                .filter(|k| reference().contains_key(k))
                .count();
            for (i, label) in [
                (
                    MATCHES,
                    format!("{}  {matched}", tr!("Active in list", "Listede etkin")),
                ),
                (
                    LIST,
                    format!("{}  {total}", tr!("Full list", "Listenin tamamı")),
                ),
                (
                    0,
                    format!("{}  {}", tr!("All active", "Tüm etkinler"), tcp + udp),
                ),
                (1, format!("TCP  {tcp}")),
                (2, format!("UDP  {udp}")),
                (
                    3,
                    format!(
                        "{}  {}",
                        tr!("Known ports", "Bilinen portlar"),
                        self.known.len()
                    ),
                ),
            ] {
                if ui.selectable_label(self.mode == i, label).clicked() {
                    self.mode = i;
                    self.query.clear();
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.add(
                TextEdit::singleline(&mut self.query)
                    .hint_text(tr!(
                        "Port number, service or process",
                        "Port numarası, hizmet veya işlem"
                    ))
                    .desired_width(285.),
            );
            if !self.query.is_empty() && ui.small_button("×").clicked() {
                self.query.clear();
            }
            if !matches!(self.mode, MATCHES | LIST) && self.query.trim().parse::<u16>().is_ok() {
                ui.weak(tr!("Both TCP and UDP", "TCP ve UDP birlikte gösteriliyor"));
            }
        });
        let keys = self.rows();
        if keys.is_empty() {
            ui.weak(if self.mode == MATCHES && self.query.is_empty() {
                tr!(
                    "No ports on the list are active on this computer.",
                    "Bu bilgisayarda listedeki portlardan hiçbiri etkin değil."
                )
            } else {
                tr!("No matches", "Eşleşen kayıt yok")
            });
            return refresh;
        }
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing = vec2(6., 2.);
            let w = [90., 130., 125., 185., 192.];
            ScrollArea::horizontal()
                .id_salt("local_ports_table")
                .show(ui, |ui| {
                    ui.set_min_width(760.);
                    ui.horizontal(|ui| {
                        for (width, label) in w.into_iter().zip([
                            "Port",
                            tr!("Local state", "Yerel durum"),
                            tr!("Usual service", "Bilinen hizmet"),
                            tr!("Process (PID)", "İşlem (PID)"),
                            tr!("Bound address", "Bağlı adres"),
                        ]) {
                            cell(ui, width, label, MUTED);
                        }
                    });
                    ui.separator();
                    ScrollArea::vertical()
                        .max_height(370.)
                        .id_salt(("local_ports", self.mode, &self.query))
                        .show_rows(ui, 28., keys.len(), |ui, range| {
                            for &key in &keys[range] {
                                let (port, udp) = key;
                                let active = self.endpoints.get(&key);
                                let (status, color) = match (udp, active.is_some()) {
                                    (false, true) => (tr!("Listening", "Dinliyor"), GREEN),
                                    (true, true) => (tr!("UDP bound", "UDP bağlı"), BLUE),
                                    (false, false) => (tr!("No listener", "Dinleme yok"), MUTED),
                                    (true, false) => (tr!("Not bound", "Bağlı değil"), MUTED),
                                };
                                let (addresses, owners) = active.map_or_else(
                                    || ("—".into(), "—".into()),
                                    |r| endpoint_summary(r),
                                );
                                ui.horizontal(|ui| {
                                    ui.set_height(28.);
                                    cell(
                                        ui,
                                        w[0],
                                        &format!("{port}/{}", if udp { "UDP" } else { "TCP" }),
                                        INK,
                                    );
                                    cell(ui, w[1], status, color);
                                    let service = self.known.get(&key).map_or("—", String::as_str);
                                    ui.allocate_ui_with_layout(
                                        vec2(w[2], 24.),
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| {
                                            ui.set_width(w[2]);
                                            ui.add(
                                                Label::new(RichText::new(service).color(MUTED))
                                                    .truncate(),
                                            )
                                            .on_hover_text(
                                                reference().get(&key).map_or(service, |v| v.1),
                                            );
                                        },
                                    );
                                    cell(ui, w[3], &owners, INK);
                                    cell(ui, w[4], &addresses, MUTED);
                                });
                            }
                        });
                });
        });
        ui.weak(tr!("Service names are labels from the Windows service list. Check the owning process to identify the application.","Hizmet adı, portun yaygın kullanımını gösterir. Uygulamayı doğrulamak için işlem adına ve PID’ye bakın."));
        refresh
    }
}

pub(super) fn report_link(ui: &mut Ui, width: f32, d: &Device) -> bool {
    let (text, color, tip) = if d.port_count() > 0 {
        let sample = d
            .active_ports
            .iter()
            .take(5)
            .map(|&(port, _)| port.to_string())
            .collect::<Vec<_>>()
            .join(", ");
        let more = if d.port_count() > 5 { ", …" } else { "" };
        let details = d
            .active_ports
            .iter()
            .map(|&(port, udp)| {
                let proto = if udp { "UDP" } else { "TCP" };
                match service_name(port, udp) {
                    Some(name) => format!("{port}/{proto} ({name})"),
                    None => format!("{port}/{proto}"),
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        (
            format!("{sample}{more}"),
            GREEN,
            format!("{} {}\n{details}", d.port_count(), tr!("open", "açık")),
        )
    } else if !d.checks.is_empty() || !d.services.is_empty() {
        if latest_results(d)
            .values()
            .any(|s| s.state == ServiceState::Unknown)
        {
            (
                tr!("Uncertain", "Belirsiz").to_owned(),
                AMBER,
                tr!("Uncertain", "Belirsiz").to_owned(),
            )
        } else {
            (
                tr!("No open results", "Açık kayıt yok").to_owned(),
                MUTED,
                tr!("No open results", "Açık kayıt yok").to_owned(),
            )
        }
    } else if let Some(s) = d.current_listeners() {
        let label = format!("TCP {} · UDP {}", s.tcp.len(), s.udp.len());
        (label.clone(), BLUE, label)
    } else {
        let label = tr!("Test connection", "Bağlantı testi").to_owned();
        (label.clone(), BLUE, label)
    };
    ui.allocate_ui_with_layout(
        vec2(width, 26.),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_width(width);
            ui.add(
                Label::new(RichText::new(&text).color(color))
                    .truncate()
                    .sense(egui::Sense::click()),
            )
            .on_hover_text(format!(
                "{tip}\n{}",
                tr!(
                    "Click to view all ports or run a test",
                    "Tüm portları görmek veya bağlantı testi için tıklayın"
                )
            ))
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        },
    )
    .inner
}

fn latest_results(d: &Device) -> BTreeMap<Key, &Service> {
    let mut latest = BTreeMap::<Key, &Service>::new();
    for item in d.services.iter().chain(&d.checks) {
        let key = (item.port, item.udp);
        if latest.get(&key).is_none_or(|old| old.date <= item.date) {
            latest.insert(key, item);
        }
    }
    latest
}

pub(super) fn service_name(port: u16, udp: bool) -> Option<&'static str> {
    reference().get(&(port, udp)).map(|&(name, _)| name)
}

pub(super) fn active_ports(d: &Device) -> Vec<Key> {
    latest_results(d)
        .into_iter()
        .filter_map(|(key, s)| (s.state == ServiceState::Open).then_some(key))
        .collect()
}

pub(super) fn saved_matches(d: &Device) -> BTreeMap<Key, &Service> {
    let mut latest = latest_results(d);
    latest.retain(|key, _| reference().contains_key(key));
    latest
}

fn saved_summary(ui: &mut Ui, d: &Device) -> bool {
    let latest = saved_matches(d);
    let open = latest
        .values()
        .filter(|s| s.state == ServiceState::Open)
        .count();
    let count = latest.len();
    let total = reference().len();
    let mut scan_clicked = false;
    ui.horizontal_wrapped(|ui| {
        ui.strong(tr!(
            "Saved service list results",
            "Hizmet listesi · kayıtlı sonuçlar"
        ));
        ui.colored_label(
            BLUE,
            format!("{count}/{total} {}", tr!("recorded", "kayıtlı")),
        );
        if open > 0 {
            ui.colored_label(GREEN, format!("{open} {}", tr!("open", "açık")));
        }
        let tcp_count = scan::well_known_tcp_ports().len();
        if crate::ui_style::fluent::primary(
            ui,
            &format!(
                "{} ({tcp_count} TCP)",
                tr!("Scan well-known ports", "Bilindik portları tara")
            ),
            true,
            false,
        ) {
            scan_clicked = true;
        }
    });
    if open > 0 {
        ScrollArea::vertical()
            .id_salt(("saved_matches", d.id))
            .max_height(105.)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for (key, s) in latest {
                        if s.state == ServiceState::Open
                            && let Some(&(name, description)) = reference().get(&key)
                        {
                            ui.label(
                                RichText::new(format!("{name} · {}/{}", s.port, s.protocol()))
                                    .color(GREEN)
                                    .background_color(SELECTED),
                            )
                            .on_hover_text(format!("{description}\n{}", s.date));
                        }
                    }
                });
            });
    }
    ui.weak(tr!(
        "Saved data only. No result means unknown.",
        "Mevcut kayıtlar gösteriliyor. Sonucu olmayan portların durumu bilinmiyor."
    ));
    ui.separator();
    scan_clicked
}

pub(super) enum PortAction {
    Shortcut(Shortcut),
    ScanWellKnown,
}

pub(super) fn report(ui: &mut Ui, d: &Device) -> Option<PortAction> {
    let mut request = saved_summary(ui, d).then_some(PortAction::ScanWellKnown);
    ui.strong(tr!("TCP connection test", "TCP bağlantı testi"));
    ui.weak(tr!(
        "Test one connection without signing in. The latest result is saved on this device record.",
        "Oturum açmadan tek bağlantı dener. Sonuç otomatik olarak cihaz kaydına yazılır."
    ));
    for service in [
        Shortcut::RemoteDesktop,
        Shortcut::Ssh,
        Shortcut::Vnc,
        Shortcut::Folder,
    ] {
        let port = service.port();
        let result = d.checks.iter().find(|v| v.port == port);
        ui.push_id(port, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_sized(
                        vec2(176., 30.),
                        egui::Button::new(format!("{}  ·  {port}", service.label())),
                    )
                    .on_hover_text(tr!("Test this connection", "Bu bağlantıyı dene"))
                    .clicked()
                {
                    request = Some(PortAction::Shortcut(service));
                }
                if let Some(check) = result {
                    let color = match check.state {
                        ServiceState::Open => GREEN,
                        ServiceState::Closed => Color32::DARK_RED,
                        ServiceState::Unknown => AMBER,
                    };
                    cell(ui, 105., shortcut::status(check.state), color);
                    ui.weak(&check.date);
                } else {
                    ui.weak(tr!("Not tested", "Denenmedi"));
                }
            });
        });
    }
    ui.weak(tr!(
        "An open port accepted a TCP connection. The service itself was not verified.",
        "Açık, TCP bağlantısının kabul edildiğini gösterir. Hizmetin kimliği doğrulanmaz."
    ));
    if let Some(s) = &d.listeners {
        ui.separator();
        ui.label(format!(
            "{} · {} · {} · {}",
            tr!("Previous Windows record", "Önceki Windows kaydı"),
            s.host,
            s.ip,
            s.stamp
        ));
        show_snapshot(ui, s);
    }
    if !d.services.is_empty() {
        ui.separator();
        imported(ui, d);
    }
    request
}

fn show_snapshot(ui: &mut Ui, s: &Listeners) {
    static KNOWN: std::sync::OnceLock<Catalog> = std::sync::OnceLock::new();
    let known = KNOWN.get_or_init(|| {
        let data = actions::windows()
            .ok()
            .and_then(|root| std::fs::read(root.join(r"System32\drivers\etc\services")).ok())
            .unwrap_or_default();
        catalog(&String::from_utf8_lossy(&data))
    });
    ui.horizontal_wrapped(|ui| {
        ui.colored_label(
            GREEN,
            format!("{}  {}", tr!("TCP listening", "TCP dinliyor"), s.tcp.len()),
        );
        ui.colored_label(
            BLUE,
            format!("{}  {}", tr!("UDP bound", "UDP bağlı"), s.udp.len()),
        );
    });
    ui.weak(tr!("Bindings on this IPv4 address and all IPv4 interfaces. Network reachability was not tested.", "Seçili IPv4 adresine veya tüm IPv4 arayüzlerine bağlı portlar gösterilir. Ağdan erişim sınanmadı."));
    ui.separator();
    ScrollArea::vertical()
        .id_salt(("listeners", &s.ip, &s.stamp))
        .max_height(360.)
        .show_rows(ui, 26., s.tcp.len() + s.udp.len(), |ui, range| {
            for i in range {
                let (port, udp) = if i < s.tcp.len() {
                    (s.tcp[i], false)
                } else {
                    (s.udp[i - s.tcp.len()], true)
                };
                ui.horizontal(|ui| {
                    ui.set_height(26.);
                    cell(
                        ui,
                        96.,
                        &format!("{port}/{}", if udp { "UDP" } else { "TCP" }),
                        INK,
                    );
                    cell(
                        ui,
                        110.,
                        if udp {
                            tr!("Bound", "Bağlı")
                        } else {
                            tr!("Listening", "Dinliyor")
                        },
                        if udp { BLUE } else { GREEN },
                    );
                    cell(
                        ui,
                        145.,
                        known.get(&(port, udp)).map_or("—", String::as_str),
                        MUTED,
                    );
                });
            }
        });
}

fn imported(ui: &mut Ui, d: &Device) {
    ui.weak(tr!(
        "Imported results · import time",
        "İçe aktarılan sonuçlar · aktarım zamanı"
    ));
    let closed = d
        .services
        .iter()
        .filter(|s| s.state == ServiceState::Closed)
        .count();
    ui.horizontal_wrapped(|ui| {
        for (n, label, color) in [
            (d.open, tr!("Open", "Açık"), BLUE),
            (closed, tr!("Closed", "Kapalı"), MUTED),
            (
                d.services.len() - closed - d.open,
                tr!("Uncertain", "Belirsiz"),
                AMBER,
            ),
        ] {
            egui::Frame::new()
                .inner_margin(7)
                .corner_radius(5.)
                .fill(SELECTED)
                .show(ui, |ui| {
                    ui.colored_label(color, format!("{label}  {n}"));
                });
        }
    });
    ScrollArea::vertical()
        .id_salt(("port_report", d.id))
        .max_height(400.)
        .show_rows(ui, 28., d.services.len(), |ui, range| {
            for s in &d.services[range] {
                ui.horizontal_wrapped(|ui| {
                    let color = match s.state {
                        ServiceState::Open => BLUE,
                        ServiceState::Closed => MUTED,
                        ServiceState::Unknown => AMBER,
                    };
                    cell(ui, 95., &format!("{}/{}", s.port, s.protocol()), INK);
                    cell(ui, 165., s.state.label(), color);
                    cell(ui, 165., &s.name, INK);
                    cell(ui, 160., &s.date, MUTED);
                });
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn supplied_list_is_complete_and_matches_protocols_separately() {
        let data = reference();
        assert_eq!(SERVICES.lines().skip(1).count(), 137);
        assert_eq!(data.len(), 154);
        assert_eq!(data.keys().filter(|k| k.1).count(), 38);
        assert_eq!(
            data.keys()
                .map(|k| k.0)
                .collect::<std::collections::BTreeSet<_>>()
                .len(),
            137
        );
        assert_eq!(data[&(50070, false)], ("HADOOP", "Hadoop NameNode Legacy"));
        let endpoint = |port, udp| Endpoint {
            port,
            udp,
            address: "127.0.0.1".into(),
            pid: 5,
            name: "example".into(),
        };
        let mut snapshot = Local::new(
            vec![
                endpoint(3389, true),
                endpoint(3389, true),
                endpoint(8291, true),
                endpoint(50070, false),
                endpoint(55000, false),
            ],
            catalog(""),
            String::new(),
            String::new(),
        );
        assert_eq!(snapshot.rows(), [(3389, true), (50070, false)]);
        snapshot.query = "3389".into();
        assert_eq!(snapshot.rows(), [(3389, true)]);
        snapshot.mode = LIST;
        assert_eq!(snapshot.rows(), [(3389, false), (3389, true)]);
        snapshot.query = "mikrotik".into();
        assert_eq!(
            snapshot.rows(),
            [(8291, false), (8728, false), (8729, false)]
        );
        snapshot.query.clear();
        assert_eq!(snapshot.rows().len(), 154);
    }

    #[test]
    fn saved_results_ignore_unlisted_protocols_and_superseded_records() {
        let record = |udp, state, date: &str| Service {
            port: 22,
            udp,
            state,
            date: date.into(),
            ..Default::default()
        };
        let d = Device {
            services: vec![
                record(false, ServiceState::Open, "2026-10-02"),
                record(true, ServiceState::Open, "2026-10-02"),
            ],
            checks: vec![record(false, ServiceState::Unknown, "2026-10-03")],
            ..Default::default()
        };
        let results = saved_matches(&d);
        assert_eq!(results.len(), 1);
        assert_eq!(results[&(22, false)].state, ServiceState::Unknown);
    }

    #[test]
    #[ignore = "Windows: only reads local sockets"]
    fn local_windows_list_matches_live_endpoints() -> Result<()> {
        let socket = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .map_err(super::super::store::error)?;
        let port = socket
            .local_addr()
            .map_err(super::super::store::error)?
            .port();
        let snapshot = read(String::new(), &AtomicBool::new(false), String::new())?;
        assert!(snapshot.endpoints.contains_key(&(port, false)));
        let matched = snapshot.rows();
        assert_eq!(
            matched.len(),
            reference()
                .keys()
                .filter(|k| snapshot.endpoints.contains_key(k))
                .count()
        );
        assert!(
            matched
                .iter()
                .all(|key| reference().contains_key(key) && snapshot.endpoints.contains_key(key))
        );
        Ok(())
    }

    #[test]
    fn known_ports_are_not_misreported_as_listeners() {
        let mut data = Local::new(
            vec![Endpoint {
                port: 443,
                udp: false,
                address: "127.0.0.1".into(),
                pid: 10,
                name: "TestSvc".into(),
            }],
            catalog("web 443/tcp\nignored 80/invalid\nsample 2156/udp"),
            String::new(),
            String::new(),
        );
        assert_eq!(data.rows(), vec![(443, false)]);
        data.mode = 3;
        assert!(data.rows().contains(&(2156, true)));
        data.query = "2156".into();
        assert_eq!(data.rows(), vec![(2156, false), (2156, true)]);
        assert!(!data.endpoints.contains_key(&(2156, true)));
        data.mode = 0;
        data.query = "testsvc".into();
        assert_eq!(data.rows(), vec![(443, false)]);
    }
}
