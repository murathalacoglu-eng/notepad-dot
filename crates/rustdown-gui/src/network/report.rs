//! Offline inventory and service reports. A report is staged before the user
//! confirms the organization, number of changes and completeness of the list.
use super::model::{Device, Inventory, Kind, Result, Service, ServiceState, State, normalize};
use super::store::{Batch, Change, check_cancel, error};
use std::{
    collections::{HashMap, HashSet},
    io::Read,
    sync::atomic::AtomicBool,
};

pub(super) const HEADER: &str = "ip,mac,name,vendor,os,kind,status,protocol,port,service,result";

pub(super) struct Preview {
    pub batch: Batch,
    pub added: usize,
    pub updated: usize,
    pub moved: usize,
    pub missing: Vec<Device>,
    pub services: usize,
}

impl Preview {
    pub fn finish(mut self, only_new: bool, complete: bool) -> Batch {
        if only_new {
            self.batch.changes.retain(|c| c.device.id == 0);
        } else if complete {
            for d in self.missing {
                let mut updated = d.clone();
                updated.state = State::Offline;
                updated.latency = None;
                updated.checked.clone_from(&self.batch.stamp);
                let mut change = Change::new(Some(&d), updated, &self.batch.stamp);
                change
                    .events
                    .push(tr!("Absent from full report", "Tam raporda bulunamadı").into());
                self.batch.changes.push(change);
            }
        }
        self.batch
    }
}

fn read_service<'a>(get: &impl Fn(&str) -> &'a str, date: &str) -> Result<Option<Service>> {
    if ["port", "protocol", "service", "result"]
        .iter()
        .all(|s| get(s).is_empty())
    {
        return Ok(None);
    }
    let port = get("port")
        .parse::<u16>()
        .ok()
        .filter(|n| *n > 0)
        .ok_or_else(|| tr!("Invalid port", "Geçersiz port").to_owned())?;
    let udp = match normalize(get("protocol")).as_str() {
        "tcp" => false,
        "udp" => true,
        _ => return Err("TCP / UDP".into()),
    };
    let state = match get("result").to_lowercase().as_str() {
        "open" | "açık" => ServiceState::Open,
        "closed" | "kapalı" => ServiceState::Closed,
        "" | "unknown" | "filtered" | "no reply" | "yanıtsız" | "filtrelenmiş"
        | "open|filtered" => ServiceState::Unknown,
        _ => return Err(tr!("Invalid service result", "Geçersiz servis sonucu").into()),
    };
    Ok(Some(Service {
        port,
        udp,
        state,
        name: get("service").into(),
        date: date.into(),
    }))
}

pub(super) fn parse(
    reader: impl Read,
    inv: &Inventory,
    stamp: &str,
    stop: &AtomicBool,
) -> Result<Preview> {
    let blocks = inv.org.ranges()?;
    let mut csv = csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .from_reader(reader);
    let headers = csv
        .headers()
        .map_err(error)?
        .iter()
        .map(normalize)
        .collect::<Vec<_>>();
    if !headers.iter().any(|h| h == "ip")
        || headers.iter().collect::<HashSet<_>>().len() != headers.len()
        || headers
            .iter()
            .any(|h| !HEADER.split(',').any(|key| key == h))
    {
        return Err(format!(
            "{} · {HEADER}",
            tr!("Check CSV headers", "CSV başlıklarını kontrol edin")
        ));
    }
    let ips = inv
        .devices
        .iter()
        .map(|d| (d.ip.as_str(), d))
        .collect::<HashMap<_, _>>();
    let macs = inv
        .devices
        .iter()
        .filter(|d| !d.mac.is_empty())
        .map(|d| (d.mac.as_str(), d))
        .collect::<HashMap<_, _>>();
    let mut rows = HashMap::<String, usize>::new();
    let mut seen = HashSet::new();
    let mut used_macs = HashSet::new();
    let mut endpoints = HashSet::new();
    let mut positions = HashMap::new();
    let mut preview = Preview {
        batch: Batch {
            org: inv.org.clone(),
            changes: Vec::new(),
            stamp: stamp.to_owned(),
        },
        added: 0,
        updated: 0,
        moved: 0,
        missing: Vec::new(),
        services: 0,
    };
    stamp.clone_into(&mut preview.batch.org.imported);
    for (i, row) in csv.records().enumerate() {
        check_cancel(stop)?;
        let row = row.map_err(error)?;
        let get = |key: &str| {
            headers
                .iter()
                .position(|h| h == key)
                .and_then(|p| row.get(p))
                .unwrap_or_default()
        };
        let line = |s: &str| format!("{} {} · {s}", tr!("Row", "Satır"), i + 2);
        let mut input = Device {
            ip: get("ip").into(),
            mac: get("mac").into(),
            ..Device::default()
        };
        input.validate(&blocks).map_err(|msg| line(&msg))?;
        let service = read_service(&get, stamp).map_err(|msg| line(&msg))?;
        let index = if let Some(idx) = rows.get(&input.ip) {
            let d = &preview.batch.changes[*idx].device;
            if service.is_none() || (!input.mac.is_empty() && input.mac != d.mac) {
                return Err(line(tr!(
                    "Duplicate or conflicting device",
                    "Yinelenen veya çakışan cihaz"
                )));
            }
            *idx
        } else {
            if !input.mac.is_empty() && !used_macs.insert(input.mac.clone()) {
                return Err(line(tr!(
                    "MAC appears at multiple addresses",
                    "Birden çok adreste aynı MAC"
                )));
            }
            let prev = macs
                .get(input.mac.as_str())
                .or_else(|| ips.get(input.ip.as_str()))
                .copied();
            if let Some(d) = prev
                && ((!input.mac.is_empty() && !d.mac.is_empty() && d.mac != input.mac)
                    || !seen.insert(d.id))
            {
                return Err(line(tr!(
                    "Identity conflict. Verify MAC and IP.",
                    "Kimlik çakışması. MAC ve IP adresini doğrulayın."
                )));
            }
            let mut d = prev.cloned().unwrap_or_default();
            if prev.is_none() {
                preview.added += 1;
            } else {
                preview.updated += 1;
                if d.ip != input.ip {
                    preview.moved += 1;
                    d.state = State::Review;
                }
            }
            d.ip = input.ip;
            if !input.mac.is_empty() {
                d.mac = input.mac;
            }
            for (key, field) in [
                ("name", &mut d.name),
                ("os", &mut d.os),
                ("vendor", &mut d.vendor),
            ] {
                if !get(key).is_empty() {
                    get(key).clone_into(field);
                }
            }
            if !get("kind").is_empty() && d.kind == Kind::Other {
                d.kind = Kind::ALL
                    .into_iter()
                    .find(|k| {
                        normalize(&format!("{k:?}")) == normalize(get("kind"))
                            || normalize(k.label()) == normalize(get("kind"))
                    })
                    .ok_or_else(|| line(tr!("Unknown kind", "Tür bilinmiyor")))?;
            }
            match get("status").to_lowercase().as_str() {
                "" => {}
                value => {
                    d.state = match value {
                        "online" | "çevrimiçi" => State::Online,
                        "offline" | "çevrimdışı" => State::Offline,
                        "review" | "kontrol" => State::Review,
                        _ => return Err(line(tr!("Invalid status", "Geçersiz durum"))),
                    };
                    if d.state == State::Online {
                        stamp.clone_into(&mut d.seen);
                    }
                    d.latency = None;
                    stamp.clone_into(&mut d.checked);
                }
            }
            let idx = preview.batch.changes.len();
            for (pos, service) in d.services.iter().enumerate() {
                positions.insert((idx, service.udp, service.port), pos);
            }
            rows.insert(d.ip.clone(), idx);
            let mut change = Change::new(prev, d, stamp);
            change.events.push(format!(
                "CSV · {} · {}",
                change.device.ip,
                change.device.state.label()
            ));
            preview.batch.changes.push(change);
            idx
        };
        if let Some(mut s) = service {
            if !endpoints.insert((index, s.udp, s.port)) {
                return Err(line(tr!("Duplicate service", "Yinelenen servis")));
            }
            let change = &mut preview.batch.changes[index];
            let services = &mut change.device.services;
            let old = positions.get(&(index, s.udp, s.port)).copied();
            let mut message = format!("{}/{}", s.port, s.protocol());
            if let Some(pos) = old {
                let prev = &services[pos];
                if s.name.is_empty() {
                    s.name.clone_from(&prev.name);
                }
                if prev.state != s.state {
                    use std::fmt::Write as _;
                    let _ = write!(message, " · {} →", prev.state.label());
                }
            }
            change
                .events
                .push(format!("{message} {} · {}", s.state.label(), s.name));
            if let Some(pos) = old {
                services[pos] = s;
            } else {
                services.push(s);
            }
            preview.services += 1;
        }
    }
    if rows.is_empty() {
        return Err(tr!("No devices", "Cihaz bulunamadı").into());
    }
    preview.missing = inv
        .devices
        .iter()
        .filter(|d| !seen.contains(&d.id) && d.state != State::Offline)
        .cloned()
        .collect();
    Ok(preview)
}
