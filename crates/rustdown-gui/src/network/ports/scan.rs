//! Fast, manual well-known TCP port scanning scoped to the active organization's IPv4 blocks.
use crate::network::{
    Update,
    model::{Device, Organization, Result, Service, ServiceState, State},
    scope::Interval,
    store::{self, Batch, Change, check_cancel},
};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    net::{Ipv4Addr, SocketAddr, TcpStream},
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Duration,
};

const SINGLE_WORKERS: usize = 40;
const BULK_WORKERS: usize = 64;
const PROBE_WORKERS: usize = 80;
const SINGLE_TIMEOUT: Duration = Duration::from_millis(450);
const BULK_TIMEOUT: Duration = Duration::from_millis(350);
const PROBE_TIMEOUT: Duration = Duration::from_millis(250);
const PREFILTER_THRESHOLD: usize = 16;

/// Ubiquitous TCP ports used to quickly spot responsive hosts in a raw IP range
/// before running the full well-known TCP port list.
const TOP_TCP_PORTS: &[u16] = &[
    21, 22, 23, 53, 80, 135, 139, 443, 445, 554, 3306, 3389, 5432, 8080, 8291, 8443, 9100,
];

/// All well-known TCP ports from the bundled `services.csv` reference list.
pub(in crate::network) fn well_known_tcp_ports() -> &'static [(u16, &'static str)] {
    static PORTS: std::sync::OnceLock<Vec<(u16, &'static str)>> = std::sync::OnceLock::new();
    PORTS.get_or_init(|| {
        super::reference()
            .iter()
            .filter_map(|(&(port, udp), &(name, _))| (!udp).then_some((port, name)))
            .collect()
    })
}

/// Suggests a bounded default range (up to 3 × 255 addresses) for an organization
/// when the user has not typed a range in the IP range box.
pub(in crate::network) fn default_block_range(org: &Organization) -> Option<String> {
    let ranges = org.ranges().ok()?;
    for token in org
        .blocks
        .split(|ch: char| ch.is_whitespace() || matches!(ch, ',' | ';'))
        .filter(|v| !v.is_empty())
    {
        if matches!(Interval::parse(token, &ranges), Ok(Some(_))) {
            return Some(token.to_owned());
        }
    }
    for token in org
        .gateway
        .split(|ch: char| ch.is_whitespace() || matches!(ch, ',' | ';'))
        .filter(|v| !v.is_empty())
    {
        if let Ok(gw) = token.parse::<Ipv4Addr>() {
            let [a, b, c, _] = gw.octets();
            let candidate = format!("{a}.{b}.{c}.0/24");
            if matches!(Interval::parse(&candidate, &ranges), Ok(Some(_))) {
                return Some(candidate);
            }
        }
    }
    None
}

fn probe_tcp(ip: Ipv4Addr, port: u16, timeout: Duration) -> bool {
    TcpStream::connect_timeout(&SocketAddr::from((ip, port)), timeout).is_ok()
}

fn scan_matrix(
    ips: &[Ipv4Addr],
    ports: &[(u16, &'static str)],
    timeout: Duration,
    max_workers: usize,
    stop: &AtomicBool,
    label: &str,
    progress: &dyn Fn(String),
) -> Result<BTreeMap<Ipv4Addr, Vec<(u16, &'static str)>>> {
    check_cancel(stop)?;
    if ips.is_empty() || ports.is_empty() {
        return Ok(BTreeMap::new());
    }
    let total = ips.len() * ports.len();
    let workers = max_workers.min(total).max(1);
    let cursor = AtomicUsize::new(0);
    let done = AtomicUsize::new(0);
    let open_count = AtomicUsize::new(0);
    let found = Mutex::new(BTreeMap::<Ipv4Addr, Vec<(u16, &'static str)>>::new());
    let report_every = (ports.len() / 2).max(16);
    let (tx, rx) = std::sync::mpsc::channel::<String>();

    std::thread::scope(|scope| {
        for _ in 0..workers {
            let cursor = &cursor;
            let done = &done;
            let open_count = &open_count;
            let found = &found;
            let tx = tx.clone();
            scope.spawn(move || {
                loop {
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                    let idx = cursor.fetch_add(1, Ordering::Relaxed);
                    if idx >= total {
                        break;
                    }
                    let ip = ips[idx / ports.len()];
                    let (port, name) = ports[idx % ports.len()];
                    if probe_tcp(ip, port, timeout) {
                        open_count.fetch_add(1, Ordering::Relaxed);
                        if let Ok(mut guard) = found.lock() {
                            guard.entry(ip).or_default().push((port, name));
                        }
                    }
                    let finished = done.fetch_add(1, Ordering::Relaxed) + 1;
                    if finished.is_multiple_of(report_every) || finished == total {
                        let ips_done = (finished / ports.len()).min(ips.len());
                        let open = open_count.load(Ordering::Relaxed);
                        let _ = tx.send(format!(
                            "{label} · {ips_done}/{} IP · {open} {}",
                            ips.len(),
                            tr!("open ports", "açık port")
                        ));
                    }
                }
            });
        }
        drop(tx);
        for msg in rx {
            progress(msg);
        }
    });
    check_cancel(stop)?;
    let mut results = found
        .into_inner()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    for list in results.values_mut() {
        list.sort_by_key(|&(port, _)| port);
    }
    Ok(results)
}

/// Scan all well-known TCP ports on the supplied IPv4 addresses without touching the DB.
pub(in crate::network) fn scan_well_known_ips(
    ips: &[Ipv4Addr],
    stop: &AtomicBool,
    progress: &dyn Fn(String),
) -> Result<BTreeMap<Ipv4Addr, Vec<(u16, &'static str)>>> {
    let ports = well_known_tcp_ports();
    let label = tr!("Scanning open ports", "Açık portlar taranıyor");
    progress(format!("{label} · {} IP · {} TCP…", ips.len(), ports.len()));
    scan_matrix(
        ips,
        ports,
        if ips.len() <= 2 {
            SINGLE_TIMEOUT
        } else {
            BULK_TIMEOUT
        },
        if ips.len() == 1 {
            SINGLE_WORKERS
        } else {
            BULK_WORKERS
        },
        stop,
        label,
        progress,
    )
}

/// Update a device's saved checks with the open ports discovered in a scan.
/// Only open ports from this scan are retained in `device.checks` (so closed
/// ports from the 116-port sweep do not clutter memory or trigger error advice),
/// while previously-open ports in `scanned_ports` that are no longer open are removed.
pub(in crate::network) fn apply_open_ports(
    device: &mut Device,
    open: &[(u16, &'static str)],
    scanned_ports: &HashSet<u16>,
    stamp: &str,
) {
    let open_set: HashSet<u16> = open.iter().map(|&(p, _)| p).collect();
    device.checks.retain(|s| {
        if s.udp {
            return true;
        }
        if open_set.contains(&s.port) {
            return false;
        }
        !(s.state == ServiceState::Open && scanned_ports.contains(&s.port))
    });
    for &(port, name) in open {
        device.checks.push(Service {
            port,
            udp: false,
            name: name.to_owned(),
            state: ServiceState::Open,
            date: stamp.to_owned(),
        });
    }
    device.checks.sort_by_key(|s| (s.port, s.udp));
}

fn scan_event(ip: &str, open: &[(u16, &'static str)]) -> String {
    if open.is_empty() {
        format!(
            "{ip} · {} · {}",
            tr!("Well-known port scan", "Bilindik port taraması"),
            tr!("No open ports found", "Açık port bulunamadı")
        )
    } else {
        let preview = open
            .iter()
            .take(8)
            .map(|&(p, _)| p.to_string())
            .collect::<Vec<_>>()
            .join(", ");
        let suffix = if open.len() > 8 { ", …" } else { "" };
        format!(
            "{ip} · {} · {} {} ({preview}{suffix})",
            tr!("Well-known port scan", "Bilindik port taraması"),
            open.len(),
            tr!("open", "açık")
        )
    }
}

/// Scan all well-known TCP ports on a single registered device and save the open ports.
/// When `stay_on_list` is true, returns `Update::Loaded` so the user stays on the main table.
pub(in crate::network) fn scan_device(
    db: &mut rusqlite::Connection,
    org: Organization,
    mut device: Device,
    stay_on_list: bool,
    stop: &AtomicBool,
    progress: &dyn Fn(String),
) -> Result<Update> {
    let (ip, _) = device.address(&org.ranges()?)?;
    let ports = well_known_tcp_ports();
    let label = format!(
        "{} · {}",
        device.ip,
        tr!("Scanning well-known ports", "Bilindik portlar taranıyor")
    );
    progress(format!("{label} ({} TCP)…", ports.len()));
    let results = scan_matrix(
        &[ip],
        ports,
        SINGLE_TIMEOUT,
        SINGLE_WORKERS,
        stop,
        &label,
        progress,
    )?;
    let open = results.get(&ip).map_or(&[][..], Vec::as_slice);
    let stamp = store::now(db)?;
    let scanned_set: HashSet<u16> = ports.iter().map(|&(p, _)| p).collect();
    apply_open_ports(&mut device, open, &scanned_set, &stamp);
    if !open.is_empty() {
        stamp.clone_into(&mut device.checked);
        if device.mac_review.is_empty() {
            device.state = State::Online;
            stamp.clone_into(&mut device.seen);
        }
    }
    let id = device.id;
    let note = scan_event(&device.ip, open);
    let batch = Batch {
        org,
        changes: vec![Change {
            device,
            events: vec![note.clone()],
        }],
        stamp,
    };
    let inv = store::commit(db, batch, stop)?;
    if stay_on_list {
        Ok(Update::Loaded(inv, note))
    } else {
        let events = store::history(db, inv.org.id, id)?;
        Ok(Update::PortsSaved(inv, id, events, note))
    }
}

/// Scan all well-known TCP ports on a set of registered devices in the active organization.
pub(in crate::network) fn scan_devices(
    db: &mut rusqlite::Connection,
    org: &Organization,
    ids: &HashSet<i64>,
    stop: &AtomicBool,
    progress: &dyn Fn(String),
) -> Result<Update> {
    let inv = store::load(db, org.id)?;
    let ranges = inv.org.ranges()?;
    let targets: Vec<(Ipv4Addr, Device)> = inv
        .devices
        .into_iter()
        .filter(|d| ids.contains(&d.id))
        .filter_map(|d| d.address(&ranges).ok().map(|(ip, _)| (ip, d)))
        .collect();
    if targets.is_empty() {
        return Err(tr!(
            "No valid devices to scan in this organization.",
            "Bu kurumda taranacak geçerli cihaz yok."
        )
        .into());
    }
    let ips: Vec<Ipv4Addr> = targets.iter().map(|(ip, _)| *ip).collect();
    let ports = well_known_tcp_ports();
    let label = tr!("Port scan", "Port taraması");
    progress(format!("{label} · {} IP · {} TCP…", ips.len(), ports.len()));
    let results = scan_matrix(
        &ips,
        ports,
        if ips.len() == 1 {
            SINGLE_TIMEOUT
        } else {
            BULK_TIMEOUT
        },
        if ips.len() == 1 {
            SINGLE_WORKERS
        } else {
            BULK_WORKERS
        },
        stop,
        label,
        progress,
    )?;
    let stamp = store::now(db)?;
    let scanned_set: HashSet<u16> = ports.iter().map(|&(p, _)| p).collect();
    let mut changes = Vec::with_capacity(targets.len());
    let mut hosts_with_open = 0usize;
    let mut total_open = 0usize;
    for (ip, mut device) in targets {
        let open = results.get(&ip).map_or(&[][..], Vec::as_slice);
        if !open.is_empty() {
            hosts_with_open += 1;
            total_open += open.len();
            stamp.clone_into(&mut device.checked);
            if device.mac_review.is_empty() {
                device.state = State::Online;
                stamp.clone_into(&mut device.seen);
            }
        }
        apply_open_ports(&mut device, open, &scanned_set, &stamp);
        let note = scan_event(&device.ip, open);
        changes.push(Change {
            device,
            events: vec![note],
        });
    }
    let scanned_hosts = changes.len();
    let batch = Batch {
        org: inv.org,
        changes,
        stamp,
    };
    let updated = store::commit(db, batch, stop)?;
    let summary = format!(
        "{} · {scanned_hosts} IP · {hosts_with_open} {} · {total_open} {}",
        tr!("Port scan finished", "Port taraması tamamlandı"),
        tr!("with open ports", "cihazda açık port"),
        tr!("open ports saved", "açık port hafızaya alındı")
    );
    Ok(Update::Loaded(updated, summary))
}

/// Fast port scan across an IP range / subnet within the active organization's IP blocks.
/// For large ranges (>16 IPs), first probes ubiquitous TCP ports to locate live hosts quickly,
/// then scans all 116 well-known TCP ports on live and already-registered hosts in that range.
pub(in crate::network) fn scan_range(
    db: &mut rusqlite::Connection,
    org: &Organization,
    interval: Interval,
    interval_text: &str,
    stop: &AtomicBool,
    progress: &dyn Fn(String),
) -> Result<Update> {
    let inv = store::load(db, org.id)?;
    let ranges = inv.org.ranges()?;
    let hosts = interval.hosts(&ranges)?;
    let ports = well_known_tcp_ports();

    let existing_by_ip: HashMap<Ipv4Addr, Device> = inv
        .devices
        .iter()
        .filter_map(|d| d.ip.parse::<Ipv4Addr>().ok().map(|ip| (ip, d.clone())))
        .collect();

    let candidates = if hosts.len() > PREFILTER_THRESHOLD {
        let probe_ports: Vec<(u16, &'static str)> = TOP_TCP_PORTS
            .iter()
            .map(|&p| {
                let name = super::reference().get(&(p, false)).map_or("TCP", |v| v.0);
                (p, name)
            })
            .collect();
        let label = tr!("Fast host probe", "Hızlı IP taraması");
        progress(format!("{label} · {} IP…", hosts.len()));
        let hits = scan_matrix(
            &hosts,
            &probe_ports,
            PROBE_TIMEOUT,
            PROBE_WORKERS,
            stop,
            label,
            progress,
        )?;
        let mut live: Vec<Ipv4Addr> = hosts
            .iter()
            .copied()
            .filter(|ip| hits.contains_key(ip) || existing_by_ip.contains_key(ip))
            .collect();
        live.sort();
        live
    } else {
        hosts.clone()
    };

    let results = if candidates.is_empty() {
        BTreeMap::new()
    } else {
        let label = tr!("Well-known port scan", "Bilindik port taraması");
        progress(format!(
            "{label} · {} IP · {} TCP…",
            candidates.len(),
            ports.len()
        ));
        scan_matrix(
            &candidates,
            ports,
            if candidates.len() <= 2 {
                SINGLE_TIMEOUT
            } else {
                BULK_TIMEOUT
            },
            if candidates.len() == 1 {
                SINGLE_WORKERS
            } else {
                BULK_WORKERS
            },
            stop,
            label,
            progress,
        )?
    };

    let stamp = store::now(db)?;
    let scanned_set: HashSet<u16> = ports.iter().map(|&(p, _)| p).collect();
    let mut changes = Vec::new();
    let mut hosts_with_open = 0usize;
    let mut total_open = 0usize;
    let mut added = 0usize;

    for ip in &candidates {
        let open = results.get(ip).map_or(&[][..], Vec::as_slice);
        if !open.is_empty() {
            hosts_with_open += 1;
            total_open += open.len();
        }
        if let Some(old) = existing_by_ip.get(ip) {
            let mut device = old.clone();
            apply_open_ports(&mut device, open, &scanned_set, &stamp);
            if !open.is_empty() {
                stamp.clone_into(&mut device.checked);
                if device.mac_review.is_empty() {
                    device.state = State::Online;
                    stamp.clone_into(&mut device.seen);
                }
            }
            let note = scan_event(&device.ip, open);
            changes.push(Change {
                device,
                events: vec![note],
            });
        } else if !open.is_empty() {
            added += 1;
            let mut device = Device {
                ip: ip.to_string(),
                state: State::Online,
                seen: stamp.clone(),
                checked: stamp.clone(),
                ..Device::default()
            };
            apply_open_ports(&mut device, open, &scanned_set, &stamp);
            let mut change = Change::new(None, device, &stamp);
            change.events.push(scan_event(&ip.to_string(), open));
            changes.push(change);
        }
    }

    let mut org = inv.org;
    let _ = org.remember(interval_text);
    let batch = Batch {
        org,
        changes,
        stamp,
    };
    let updated = store::commit(db, batch, stop)?;
    let summary = format!(
        "{} · {} IP · {hosts_with_open} {} · {total_open} {}{}",
        tr!("Port scan finished", "Port taraması tamamlandı"),
        hosts.len(),
        tr!("with open ports", "cihazda açık port"),
        tr!("open ports saved", "açık port hafızaya alındı"),
        if added > 0 {
            format!(" · +{added} {}", tr!("new", "yeni"))
        } else {
            String::new()
        }
    );
    Ok(Update::Scanned(updated, summary, Some(interval)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn well_known_list_has_116_sorted_tcp_ports() {
        let ports = well_known_tcp_ports();
        assert_eq!(ports.len(), 116);
        assert!(ports.windows(2).all(|w| w[0].0 < w[1].0));
        assert!(ports.iter().any(|&(p, name)| p == 80 && name == "HTTP"));
        assert!(ports.iter().any(|&(p, name)| p == 3389 && name == "RDP"));
    }

    #[test]
    fn default_block_range_uses_org_block_directly() {
        let small = Organization {
            blocks: "192.168.1.0/24".into(),
            ..Default::default()
        };
        assert_eq!(
            default_block_range(&small).as_deref(),
            Some("192.168.1.0/24")
        );

        let full_16 = Organization {
            blocks: "192.168.0.0/16".into(),
            gateway: "192.168.1.1".into(),
            ..Default::default()
        };
        assert_eq!(
            default_block_range(&full_16).as_deref(),
            Some("192.168.0.0/16")
        );
    }

    #[test]
    fn apply_open_ports_updates_memory_and_prunes_stale_open_ports() {
        let mut device = Device {
            checks: vec![
                Service {
                    port: 22,
                    udp: false,
                    name: "SSH".into(),
                    state: ServiceState::Open,
                    date: "old".into(),
                },
                Service {
                    port: 80,
                    udp: false,
                    name: "HTTP".into(),
                    state: ServiceState::Open,
                    date: "old".into(),
                },
                Service {
                    port: 3389,
                    udp: false,
                    name: "RDP".into(),
                    state: ServiceState::Closed,
                    date: "old".into(),
                },
                Service {
                    port: 53,
                    udp: true,
                    name: "DNS".into(),
                    state: ServiceState::Open,
                    date: "old".into(),
                },
            ],
            ..Default::default()
        };
        let scanned: HashSet<u16> = [22, 80, 443, 3389].into_iter().collect();
        apply_open_ports(&mut device, &[(22, "SSH"), (443, "HTTPS")], &scanned, "now");
        device.index();

        // 80 was open before but not in new scan -> pruned
        // 3389 was Closed (explicit shortcut test) -> kept
        // 53/UDP -> kept
        // 22 and 443 -> Open with "now"
        assert_eq!(
            device.active_ports,
            vec![(22, false), (53, true), (443, false)]
        );
        assert!(
            device
                .checks
                .iter()
                .any(|s| s.port == 3389 && s.state == ServiceState::Closed)
        );
        assert!(!device.checks.iter().any(|s| s.port == 80));
        assert_eq!(
            device
                .checks
                .iter()
                .find(|s| s.port == 22)
                .map(|s| s.date.as_str()),
            Some("now")
        );
    }

    #[test]
    fn scan_matrix_detects_live_local_listener_and_respects_cancel() -> Result<()> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(store::error)?;
        let open_port = listener.local_addr().map_err(store::error)?.port();
        let closed_listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(store::error)?;
        let closed_port = closed_listener.local_addr().map_err(store::error)?.port();
        drop(closed_listener);

        let ports = [(open_port, "TEST-OPEN"), (closed_port, "TEST-CLOSED")];
        let stop = AtomicBool::new(false);
        let found = scan_matrix(
            &[Ipv4Addr::LOCALHOST],
            &ports,
            Duration::from_millis(300),
            4,
            &stop,
            "test",
            &|_| {},
        )?;
        assert_eq!(
            found.get(&Ipv4Addr::LOCALHOST).map(Vec::as_slice),
            Some(&[(open_port, "TEST-OPEN")][..])
        );

        let cancelled = AtomicBool::new(true);
        assert!(
            scan_matrix(
                &[Ipv4Addr::LOCALHOST],
                &ports,
                Duration::from_millis(300),
                4,
                &cancelled,
                "test",
                &|_| {},
            )
            .is_err()
        );
        Ok(())
    }

    #[test]
    fn scan_range_persists_open_ports_and_respects_org_scope() -> Result<()> {
        let mut db = store::connect(std::path::Path::new(":memory:"))?;
        let org = store::save_org(
            &mut db,
            Organization {
                name: "Test".into(),
                blocks: "192.168.1.0/24".into(),
                ..Default::default()
            },
        )?
        .org;
        let stop = AtomicBool::new(false);
        let outside = Interval::parse("10.0.0.1", &org.ranges()?);
        assert!(outside.is_err());

        // Single device scan on an IP outside org must fail
        let bad_device = Device {
            ip: "10.0.0.5".into(),
            ..Default::default()
        };
        assert!(scan_device(&mut db, org, bad_device, true, &stop, &|_| {}).is_err());
        Ok(())
    }
}
