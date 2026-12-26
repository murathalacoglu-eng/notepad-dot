//! Combine local discovery replies and Windows' IPv4 neighbor table on request.
use super::{
    Update, discovery,
    model::{Block, Device, Inventory, Organization, Result, State},
    scope::Interval,
    store::{self, Batch, Change, check_cancel, error},
};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    net::Ipv4Addr,
    os::windows::process::CommandExt,
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

const ADAPTERS: &str = r"
$items = @(Get-NetIPAddress -AddressFamily IPv4 -AddressState Preferred | ForEach-Object {
    [PSCustomObject]@{ip=$_.IPAddress; prefix=$_.PrefixLength; name=$_.InterfaceAlias}
})
ConvertTo-Json -InputObject $items -Compress
";

const CACHE: &str = r"
$items = @(Get-NetNeighbor -AddressFamily IPv4 | Where-Object {
    $_.State -in 'Reachable','Stale','Delay','Probe'
} | ForEach-Object {
    [PSCustomObject]@{ip=$_.IPAddress; mac=$_.LinkLayerAddress; reachable=([string]$_.State -eq 'Reachable')}
})
ConvertTo-Json -InputObject $items -Compress
";

pub(super) fn read<T: serde::de::DeserializeOwned>(
    script: &'static str,
    stop: &AtomicBool,
) -> Result<Vec<T>> {
    windows_data(script, &[], stop)
}

fn windows_data<T: serde::de::DeserializeOwned>(
    script: &'static str,
    addresses: &[Ipv4Addr],
    stop: &AtomicBool,
) -> Result<Vec<T>> {
    use std::io::{Read as _, Seek as _, Write as _};
    check_cancel(stop)?;
    let mut input = tempfile::tempfile().map_err(error)?;
    for ip in addresses {
        writeln!(input, "{ip}").map_err(error)?;
    }
    input.rewind().map_err(error)?;
    let ps = super::actions::windows()?.join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    // An anonymous temporary file avoids blocking the child on a full pipe.
    let mut output = tempfile::tempfile().map_err(error)?;
    let mut child=Command::new(ps)
        .creation_flags(0x0800_0000)
        .args(["-NoLogo","-NonInteractive","-NoProfile","-Command"])
        .arg(format!("$ErrorActionPreference='Stop'; [Console]::OutputEncoding=[Text.UTF8Encoding]::new($false); {script}"))
        .stdin(Stdio::from(input)).stderr(Stdio::null()).stdout(output.try_clone().map_err(error)?)
        .spawn().map_err(error)?;
    let start = Instant::now();
    loop {
        if stop.load(Ordering::Relaxed) || start.elapsed() > Duration::from_secs(20) {
            let _ = child.kill();
            let _ = child.wait();
            check_cancel(stop)?;
            return Err(tr!(
                "Windows timed out",
                "Windows ağ bilgilerini zamanında döndürmedi"
            )
            .into());
        }
        if let Some(status) = child.try_wait().map_err(error)? {
            if !status.success() {
                return Err(tr!(
                    "Cannot read local network data. Check the Windows NetTCPIP module.",
                    "Yerel ağ bilgileri okunamadı. Windows NetTCPIP modülünü kontrol edin."
                )
                .into());
            }
            break;
        }
        std::thread::sleep(Duration::from_millis(75));
    }
    output.rewind().map_err(error)?;
    let mut bytes = Vec::new();
    output.read_to_end(&mut bytes).map_err(error)?;
    serde_json::from_slice(&bytes).map_err(error)
}

#[derive(Deserialize)]
struct Adapter {
    ip: Ipv4Addr,
    prefix: u32,
    name: String,
}

fn subnet(adapter: &Adapter) -> Option<String> {
    let shift = 32u32.checked_sub(adapter.prefix)?;
    let mask = u32::MAX.checked_shl(shift)?;
    let network = u32::from(adapter.ip) & mask;
    let ip = Ipv4Addr::from(network);
    (ip.is_private() && Ipv4Addr::from(network | !mask).is_private())
        .then(|| format!("{ip}/{}", adapter.prefix))
}

pub(super) fn adapters(stop: &AtomicBool) -> Result<Vec<(String, String)>> {
    let mut choices = Vec::new();
    for adapter in read::<Adapter>(ADAPTERS, stop)? {
        if let Some(block) = subnet(&adapter) {
            choices.push((adapter.name, block));
        }
    }
    if choices.is_empty() {
        return Err(tr!(
            "No private IPv4 connection found",
            "Özel IPv4 bağlantısı bulunamadı"
        )
        .into());
    }
    Ok(choices)
}

#[derive(Deserialize)]
pub(super) struct Neighbor {
    pub ip: Ipv4Addr,
    mac: Option<String>,
    pub reachable: bool,
    #[serde(skip)]
    source: Option<&'static str>,
}

fn combine(mut cache: Vec<Neighbor>, replies: HashMap<Ipv4Addr, &'static str>) -> Vec<Neighbor> {
    cache.extend(replies.into_iter().map(|(ip, source)| Neighbor {
        ip,
        source: Some(source),
        reachable: true,
        mac: None,
    }));
    cache
}

#[derive(Default)]
struct Observation {
    macs: BTreeSet<String>,
    reachable: bool,
    source: Option<&'static str>,
}

// One interface may have stale information while another has a fresh reply.
// Group by scoped IP first. MAC uniqueness is a separate identity check.
fn observations(
    entries: Vec<Neighbor>,
    ranges: &[Block],
    stop: &AtomicBool,
) -> Result<BTreeMap<String, Observation>> {
    let mut rows = BTreeMap::<String, Observation>::new();
    for n in entries {
        check_cancel(stop)?;
        let mut d = Device {
            ip: n.ip.to_string(),
            mac: n.mac.unwrap_or_default(),
            ..Device::default()
        };
        if (d.mac.is_empty() && n.source.is_none()) || d.validate(ranges).is_err() {
            continue;
        }
        let row = rows.entry(d.ip).or_default();
        if !d.mac.is_empty() {
            row.macs.insert(d.mac);
        }
        row.reachable |= n.reachable;
        row.source = row.source.or(n.source);
    }
    Ok(rows)
}

#[cfg(test)]
fn merge(
    inv: &Inventory,
    entries: Vec<Neighbor>,
    stamp: &str,
    stop: &AtomicBool,
) -> Result<(Batch, usize, usize)> {
    merge_in(inv, entries, stamp, stop, None, None)
}

pub(super) fn merge_in(
    inv: &Inventory,
    mut entries: Vec<Neighbor>,
    stamp: &str,
    stop: &AtomicBool,
    interval: Option<Interval>,
    profile: Option<Block>,
) -> Result<(Batch, usize, usize)> {
    if let Some(block) = profile {
        entries.retain(|n| block.includes(n.ip));
    }
    let rows = observations(entries, &inv.org.ranges()?, stop)?;
    let mut org = inv.org.clone();
    stamp.clone_into(&mut org.scanned);
    let mut batch = Batch {
        org,
        stamp: stamp.to_owned(),
        changes: Vec::with_capacity(rows.len()),
    };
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
    let mut frequency = HashMap::new();
    for m in rows.values().flat_map(|o| &o.macs) {
        *frequency.entry(m).or_insert(0usize) += 1;
    }
    let mut added = 0;
    let mut reviews = 0;
    for (ip, row) in &rows {
        check_cancel(stop)?;
        if interval.is_some_and(|r| !r.includes(ip)) {
            continue;
        }
        let at_ip = ips.get(ip.as_str()).copied();
        let candidate = row
            .macs
            .first()
            .filter(|m| row.macs.len() == 1 && frequency.get(*m) == Some(&1));
        let by_mac = candidate.and_then(|m| macs.get(m.as_str())).copied();
        // Only move an unambiguous identity when its old IP wasn't seen at all.
        let old = at_ip.or_else(|| {
            by_mac.filter(|d| {
                row.reachable
                    && d.mac_review.is_empty()
                    && !rows.contains_key(&d.ip)
                    && interval.is_none_or(|r| r.includes(&d.ip))
                    && profile.is_none_or(|b| d.ip.parse().is_ok_and(|ip| b.includes(ip)))
            })
        });
        let conflict = (!row.macs.is_empty() && candidate.is_none())
            || by_mac.is_some_and(|d| old.is_none_or(|prev| prev.id != d.id))
            || at_ip
                .is_some_and(|d| !d.mac.is_empty() && candidate.is_some_and(|mac| *mac != d.mac));
        let mut device = old.cloned().unwrap_or_default();
        ip.clone_into(&mut device.ip);
        added += usize::from(old.is_none());
        if conflict {
            reviews += 1;
            device.mac_review = row.macs.iter().cloned().collect::<Vec<_>>().join(", ");
            device.state = State::Review;
            device.latency = None;
        } else if let Some(mac) = candidate {
            mac.clone_into(&mut device.mac);
            device.mac_review.clear();
        }
        if row.source.is_some() {
            stamp.clone_into(&mut device.reply_at);
        }
        if row.reachable {
            if device.mac_review.is_empty() {
                device.state = State::Online;
                stamp.clone_into(&mut device.seen);
            }
            stamp.clone_into(&mut device.checked);
            device.latency = None;
        }
        let mut change = Change::new(old, device, stamp);
        let origin = if let Some(protocol) = row.source {
            protocol
        } else if row.reachable {
            tr!("Windows · reachable", "Windows · erişilebilir")
        } else {
            tr!("Windows · cached address", "Windows · önbellekteki adres")
        };
        change.events.push(origin.into());
        if conflict {
            change.events.push(format!(
                "{}  {ip}  ·  {}",
                tr!("Check MAC", "MAC kontrolü"),
                change.device.mac_review
            ));
        }
        batch.changes.push(change);
    }
    Ok((batch, added, reviews))
}

// Input is a batch of private IPv4 addresses passed as data over stdin.
// Sweeps up to 64 addresses concurrently per batch for fast full-organization scans.
const CHECK_LOCAL: &str = r"
$buffer=[byte[]]::new(16)
$items = @(while ($null -ne ($line=[Console]::ReadLine())) {
    $pending=@()
    for($i=0;$i -lt 64 -and $null -ne $line;$i++){
        $client=[Net.NetworkInformation.Ping]::new()
        try {
            $ip=[ipaddress]::Parse($line)
            $task=$client.SendPingAsync($ip,300,$buffer)
            $pending+=@{client=$client;task=$task;ip=$ip}
        }catch{$client.Dispose()}
        if($i -lt 63){$line=[Console]::ReadLine()}
    }
    foreach($p in $pending){
        try {
            $reply=$p.task.GetAwaiter().GetResult()
            if($reply.Status -eq 'Success' -and $reply.Address.Equals($p.ip)){$p.ip.ToString()}
        }catch{}finally{$p.client.Dispose()}
    }
})
ConvertTo-Json -InputObject $items -Compress
";

const NAMES: &str = r"
$clock=[Diagnostics.Stopwatch]::StartNew()
$items=@(while ($clock.ElapsedMilliseconds -lt 7500 -and $null -ne ($line=[Console]::ReadLine())) {
    $pending=@()
    for($i=0;$i -lt 12 -and $null -ne $line;$i++){
        try{
            $ip=[ipaddress]::Parse($line)
            $job=[Net.Dns]::GetHostEntryAsync($ip)
            $pending+=@{ip=$ip;job=$job}
        }catch{}
        if($i -lt 11){$line=[Console]::ReadLine()}
    }
    $until=$clock.ElapsedMilliseconds+1400
    foreach($p in $pending){
        try{
            $left=[Math]::Max(0,[int]($until-$clock.ElapsedMilliseconds))
            if($p.job.Wait($left)){
                $entry=$p.job.Result
                if($entry.HostName){
                    [PSCustomObject]@{ip=$p.ip.ToString();name=$entry.HostName}
                }
            }
        }catch{}
    }
})
ConvertTo-Json -InputObject $items -Compress
";

#[derive(Deserialize)]
pub(super) struct Hostname {
    ip: Ipv4Addr,
    name: String,
}

pub(super) fn apply_names(batch: &mut Batch, items: Vec<Hostname>) -> usize {
    let mut names = HashMap::new();
    for item in items {
        let name = item.name.trim().trim_end_matches('.');
        if !name.is_empty()
            && name.len() <= 253
            && name.parse::<Ipv4Addr>().is_err()
            && name
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '.' | '-' | '_'))
        {
            names.insert(item.ip.to_string(), name.to_owned());
        }
    }
    let mut updated = 0;
    for change in &mut batch.changes {
        let d = &mut change.device;
        if d.mac_review.is_empty()
            && let Some(name) = names.remove(&d.ip)
        {
            if name != d.hostname {
                change.events.push(format!("Hostname · {name}"));
                d.hostname = name;
            }
            updated += 1;
        }
    }
    updated
}

fn ping_sweep(
    label: &str,
    hosts: &[Ipv4Addr],
    result: &mut discovery::Discovery,
    stop: &AtomicBool,
    progress: &dyn Fn(String),
) -> Result<()> {
    for (index, group) in hosts.chunks(256).enumerate() {
        check_cancel(stop)?;
        progress(format!(
            "{label} · {}/{} IP · {} {}",
            index * 256,
            hosts.len(),
            result.replies.len(),
            tr!("online", "çevrimiçi")
        ));
        for ip in windows_data::<Ipv4Addr>(CHECK_LOCAL, group, stop)? {
            if group.contains(&ip) {
                result.replies.entry(ip).or_insert("Ping");
            }
        }
    }
    Ok(())
}

pub(super) fn scan(
    db: &mut rusqlite::Connection,
    org: &Organization,
    interval: Option<Interval>,
    range_text: &str,
    scan_ports: bool,
    stop: &AtomicBool,
    progress: &dyn Fn(String),
) -> Result<Update> {
    progress(format!(
        "{} · {}",
        org.name,
        tr!(
            "Checking network interfaces…",
            "Ağ bağlantıları kontrol ediliyor…"
        )
    ));
    let ranges = org.ranges()?;
    let links = read::<Adapter>(ADAPTERS, stop)?
        .iter()
        .filter_map(|a| Some((a.ip, Block::parse(&subnet(a)?)?)))
        .collect::<Vec<_>>();
    let found = if let Some(r) = interval {
        let hosts = r.hosts(&ranges)?;
        let mut result = discovery::Discovery {
            active: 1,
            eligible: 1,
            ..Default::default()
        };
        ping_sweep(&r.to_string(), &hosts, &mut result, stop, progress)?;
        result
    } else {
        let mut result = discovery::discover(&links, &ranges, stop, progress)?;
        let hosts = org.all_hosts()?;
        if !hosts.is_empty() {
            result.active = result.active.max(1);
            result.eligible = result.eligible.max(1);
            ping_sweep(&org.name, &hosts, &mut result, stop, progress)?;
        }
        result
    };
    check_cancel(stop)?;
    progress(tr!("Matching MAC addresses…", "MAC adresleri eşleştiriliyor…").into());
    let cache = read::<Neighbor>(CACHE, stop);
    let unavailable = cache.is_err();
    let count = found.replies.len();
    let entries = combine(
        if count == 0 {
            cache?
        } else {
            cache.unwrap_or_default()
        },
        found.replies,
    );
    check_cancel(stop)?;
    let inv = store::load(db, org.id)?;
    if inv.org.revision != org.revision {
        return Err(tr!("Reload inventory", "Envanteri yenileyin").into());
    }
    let stamp = store::now(db)?;
    let (mut batch, added, reviews) = merge_in(&inv, entries, &stamp, stop, interval, None)?;
    batch.org.remember(range_text)?;
    let printers = super::insight::printer_ports();
    for change in &mut batch.changes {
        if change.device.mac_review.is_empty() {
            change.device.printer = printers.get(&change.device.ip).cloned().unwrap_or_default();
        }
    }
    let total = batch.changes.len();
    let targets = batch
        .changes
        .iter()
        .filter_map(|c| c.device.ip.parse::<Ipv4Addr>().ok())
        .collect::<Vec<_>>();
    let mut resolved = 0;
    for (i, part) in targets.chunks(48).enumerate() {
        check_cancel(stop)?;
        progress(format!(
            "{} · {}/{}",
            tr!("Looking up hostnames", "Bilgisayar adları çözümleniyor"),
            i * 48,
            targets.len()
        ));
        if let Ok(items) = windows_data::<Hostname>(NAMES, part, stop) {
            resolved += apply_names(&mut batch, items);
        }
        check_cancel(stop)?;
    }
    let mut open_ports_total = 0usize;
    if scan_ports {
        let online_ips: Vec<Ipv4Addr> = batch
            .changes
            .iter()
            .filter(|c| c.device.state == State::Online)
            .filter_map(|c| c.device.ip.parse::<Ipv4Addr>().ok())
            .collect();
        if !online_ips.is_empty() {
            let port_results =
                super::ports::scan::scan_well_known_ips(&online_ips, stop, progress)?;
            let scanned_set: std::collections::HashSet<u16> =
                super::ports::scan::well_known_tcp_ports()
                    .iter()
                    .map(|&(p, _)| p)
                    .collect();
            for change in &mut batch.changes {
                if change.device.state == State::Online
                    && let Ok(ip) = change.device.ip.parse::<Ipv4Addr>()
                {
                    let open = port_results.get(&ip).map_or(&[][..], Vec::as_slice);
                    open_ports_total += open.len();
                    super::ports::scan::apply_open_ports(
                        &mut change.device,
                        open,
                        &scanned_set,
                        &stamp,
                    );
                }
            }
        }
    }
    let mut msg = format!(
        "{} {count}    ·    {} {total}    ·    Hostname {resolved}    ·    {} {added}{}",
        tr!("Replies", "Yanıt veren IP"),
        tr!("IPs this scan", "Bu taramadaki IP"),
        tr!("New", "Yeni"),
        if scan_ports {
            format!(
                "    ·    {open_ports_total} {}",
                tr!("open ports", "açık port")
            )
        } else if reviews > 0 {
            format!("    ·    {} {reviews}", tr!("Check MAC", "MAC kontrolü"))
        } else {
            String::new()
        }
    );
    let note = if found.eligible == 0 {
        tr!(
            "No interface in this block. Check Find my network.",
            "Bu blokta yerel bağlantı yok. Ağımı bul ile kontrol edin."
        )
    } else if found.active == 0 {
        tr!(
            "Local discovery unavailable. Showing Windows records.",
            "Keşif başlatılamadı. Windows kayıtları gösteriliyor."
        )
    } else if unavailable {
        tr!(
            "Windows cache unavailable.",
            "Windows ağ kayıtları okunamadı."
        )
    } else if count == 0 {
        tr!(
            "No discovery replies. Only Windows records found.",
            "Keşfe yanıt gelmedi. Yalnız Windows kayıtları alındı."
        )
    } else {
        ""
    };
    if !note.is_empty() {
        msg.push_str("    ·    ");
        msg.push_str(note);
    }
    progress(msg.clone());
    Ok(Update::Scanned(
        store::commit(db, batch, stop)?,
        msg,
        interval,
    ))
}

#[cfg(test)]
mod tests {
    use super::super::model::State;
    use super::*;

    fn sample(ip: &str, mac: &str, reachable: bool) -> Result<Neighbor> {
        Ok(Neighbor {
            ip: ip.parse().map_err(error)?,
            mac: Some(mac.into()),
            reachable,
            source: None,
        })
    }

    #[test]
    fn cache_refresh_is_scoped_and_never_deletes_or_claims_stale_entries_are_live() -> Result<()> {
        let mut db = store::connect(std::path::Path::new(":memory:"))?;
        let inv = store::save_org(
            &mut db,
            Organization {
                name: "Test".into(),
                blocks: "10.1.2.0/24".into(),
                ..Organization::default()
            },
        )?;
        let stop = AtomicBool::new(false);
        let entries = vec![
            sample("10.1.2.3", "02-00-00-00-00-01", true)?,
            sample("10.1.2.7", "02-00-00-00-00-02", false)?,
            sample("10.1.9.3", "02-00-00-00-00-03", true)?,
            sample("10.1.2.1", "00-00-00-00-00-00", true)?,
        ];
        let (mut batch, new, skipped) = merge(&inv, entries, "first", &stop)?;
        assert_eq!((new, skipped), (2, 0));
        batch.changes[0].device.notes = "Sakla".into();
        let inv = store::commit(&mut db, batch, &stop)?;
        assert_eq!(inv.devices[0].state, State::Online);
        assert_eq!(inv.devices[1].state, State::Review);
        assert!(inv.devices[1].seen.is_empty());
        let (batch, new, skipped) = merge(
            &inv,
            vec![sample("10.1.2.5", "02-00-00-00-00-01", true)?],
            "second",
            &stop,
        )?;
        assert_eq!((new, skipped), (0, 0));
        let inv = store::commit(&mut db, batch, &stop)?;
        assert_eq!(inv.devices.len(), 2);
        assert_eq!(inv.devices[0].ip, "10.1.2.5");
        assert_eq!(inv.devices[0].notes, "Sakla");
        let (batch, new, skipped) = merge(
            &inv,
            vec![sample("10.1.2.5", "02-00-00-00-00-07", true)?],
            "third",
            &stop,
        )?;
        assert_eq!((new, skipped), (0, 1));
        assert_eq!(batch.changes[0].device.mac, "02:00:00:00:00:01");
        assert_eq!(batch.changes[0].device.mac_review, "02:00:00:00:00:07");
        assert_eq!(batch.changes[0].device.state, State::Review);
        assert_eq!(batch.changes[0].device.notes, "Sakla");
        assert_eq!(inv.org.scanned, "second");
        Ok(())
    }

    #[test]
    fn discovery_matches_across_a_whole_private_network_and_preserves_identity() -> Result<()> {
        let mut db = store::connect(std::path::Path::new(":memory:"))?;
        let inv = store::save_org(
            &mut db,
            Organization {
                name: "Test".into(),
                blocks: "192.168.0.0/16".into(),
                ..Organization::default()
            },
        )?;
        let stop = AtomicBool::new(false);
        let cache = vec![
            sample("192.168.1.7", "02-00-00-00-00-01", false)?,
            sample("192.168.1.8", "02-00-00-00-00-02", false)?,
        ];
        let entries = combine(
            cache,
            HashMap::from([
                (Ipv4Addr::new(192, 168, 1, 7), "WS-Discovery"),
                (Ipv4Addr::new(192, 168, 45, 10), "SSDP"),
                (Ipv4Addr::new(192, 168, 245, 10), "mDNS"),
                (Ipv4Addr::new(10, 0, 0, 1), "SSDP"),
            ]),
        );
        let (mut batch, new, skipped) = merge(&inv, entries, "first", &stop)?;
        assert_eq!((new, skipped), (4, 0));
        batch.changes[0].device.notes = "Keep".into();
        let inv = store::commit(&mut db, batch, &stop)?;
        assert_eq!(
            inv.devices
                .iter()
                .filter(|d| d.state == State::Online)
                .count(),
            3
        );
        let repeated = combine(
            vec![],
            HashMap::from([(Ipv4Addr::new(192, 168, 1, 7), "mDNS")]),
        );
        let (batch, new, skipped) = merge(&inv, repeated, "second", &stop)?;
        assert_eq!((new, skipped), (0, 0));
        assert_eq!(batch.changes[0].device.mac, "02:00:00:00:00:01");
        assert_eq!(batch.changes[0].device.notes, "Keep");
        assert_eq!(batch.changes[0].device.seen, "second");
        assert!(store::commit(&mut db, batch, &AtomicBool::new(true)).is_err());
        assert_eq!(store::load(&db, inv.org.id)?.org.scanned, "first");
        Ok(())
    }

    #[test]
    fn multiple_interfaces_keep_all_responding_ips_in_the_table() -> Result<()> {
        let mut db = store::connect(std::path::Path::new(":memory:"))?;
        let inv = store::save_org(
            &mut db,
            Organization {
                name: "Test".into(),
                blocks: "192.168.0.0/16".into(),
                ..Organization::default()
            },
        )?;
        let stop = AtomicBool::new(false);
        let mut cache = Vec::new();
        let mut replies = HashMap::new();
        for i in 1u8..=23 {
            let ip = Ipv4Addr::new(192, 168, i, 7);
            let mac = format!("02-00-00-00-00-{:02x}", i.min(21));
            cache.push(sample(&ip.to_string(), &mac, false)?);
            if i <= 20 {
                cache.push(sample(&ip.to_string(), &mac.replace('-', ":"), true)?);
            }
            if i >= 9 {
                replies.insert(ip, "WS-Discovery");
            }
        }
        assert_eq!((cache.len(), replies.len()), (43, 15));
        let (batch, added, reviews) = merge(&inv, combine(cache, replies.clone()), "first", &stop)?;
        assert_eq!((batch.changes.len(), added, reviews), (23, 23, 3));
        let mut center = super::super::Center {
            ready: true,
            notice: "Test".into(),
            inventory: store::commit(&mut db, batch, &stop)?,
            ..Default::default()
        };
        center.recount();
        center.refresh();
        assert_eq!(center.visible.len(), 21);
        assert_eq!(center.counts[0], center.counts[1..4].iter().sum::<usize>());
        assert_eq!(center.inventory.devices.len(), 23);
        let h = crate::test_harness::Harness::new();
        let mut render = |events| {
            h.ctx.run(
                egui::RawInput {
                    events,
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1440., 1100.),
                    )),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| center.draw(ui));
                },
            )
        };
        let _ = render(Vec::new());
        let pos = crate::test_harness::find_text(&render(Vec::new()), "Yanıt verenler (15)")
            .ok_or("missing reply filter")?
            .center();
        for pressed in [true, false] {
            let _ = render(vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ]);
        }
        let out = render(Vec::new());
        assert_eq!(center.visible.len(), 15);
        for ip in replies.keys() {
            assert!(
                crate::test_harness::find_text(&out, &ip.to_string()).is_some(),
                "{ip}"
            );
        }
        let repeated = combine(
            Vec::new(),
            HashMap::from([(Ipv4Addr::new(192, 168, 11, 7), "SSDP")]),
        );
        let (batch, added, _) = merge(&center.inventory, repeated, "second", &stop)?;
        assert_eq!(added, 0);
        center.inventory = store::commit(&mut db, batch, &stop)?;
        center.recount();
        center.refresh();
        assert_eq!(center.visible.len(), 1);
        assert_eq!(center.inventory.devices.len(), 23);
        Ok(())
    }

    #[test]
    fn hostname_refresh_keeps_the_same_device_and_manual_label() -> Result<()> {
        let mut inv = Inventory::default();
        inv.org.blocks = "192.168.0.0/16".into();
        inv.devices.push(Device {
            id: 42,
            name: "Ofis".into(),
            hostname: "old".into(),
            ip: "192.168.2.10".into(),
            mac: "02:00:00:00:00:01".into(),
            notes: "Not".into(),
            ..Default::default()
        });
        let cache = || sample("192.168.1.10", "02-00-00-00-00-01", true);
        let stop = AtomicBool::new(false);
        let r = Interval::parse("192.168.1.0/24", &inv.org.ranges()?)?;
        let (limited, _, reviews) = merge_in(&inv, vec![cache()?], "t", &stop, r, None)?;
        assert_eq!((limited.changes[0].device.id, reviews), (0, 1));
        let block = Block::parse("192.168.1.0/24");
        let (mut scoped, _, reviews) = merge_in(
            &inv,
            vec![cache()?, sample("192.168.2.11", "02-00-00-00-00-02", true)?],
            "t",
            &stop,
            None,
            block,
        )?;
        assert_eq!(scoped.changes.len(), 1);
        assert_eq!((scoped.changes[0].device.id, reviews), (0, 1));
        assert_eq!(
            apply_names(
                &mut scoped,
                vec![Hostname {
                    ip: Ipv4Addr::new(192, 168, 1, 10),
                    name: "Other-PC".into()
                }]
            ),
            0
        );
        let (mut conflict, _, _) = merge(
            &inv,
            vec![sample("192.168.2.10", "02-00-00-00-00-02", true)?],
            "t",
            &stop,
        )?;
        assert_eq!(
            apply_names(
                &mut conflict,
                vec![Hostname {
                    ip: Ipv4Addr::new(192, 168, 2, 10),
                    name: "Other-PC".into()
                }]
            ),
            0
        );
        let original = &conflict.changes[0].device;
        assert_eq!(original.group_mac(), inv.devices[0].mac);
        assert_eq!(original.hostname, "old");
        let (mut batch, new, _) = merge(&inv, vec![cache()?], "now", &stop)?;
        assert_eq!(new, 0);
        assert_eq!(
            apply_names(
                &mut batch,
                vec![Hostname {
                    ip: Ipv4Addr::new(192, 168, 1, 10),
                    name: "New-PC.example.".into()
                }]
            ),
            1
        );
        let d = &batch.changes[0].device;
        assert_eq!(d.id, 42);
        assert_eq!(d.label(), "New-PC.example");
        assert_eq!(d.name, "Ofis");
        assert_eq!(d.notes, "Not");
        Ok(())
    }

    #[test]
    fn multiple_or_invalid_macs_never_hide_a_reply() -> Result<()> {
        let mut inv = Inventory::default();
        inv.org.blocks = "10.1.2.0/24".into();
        let entries = combine(
            vec![
                sample("10.1.2.1", "02-00-00-00-00-01", true)?,
                sample("10.1.2.1", "02-00-00-00-00-02", false)?,
                sample("10.1.2.2", "00-00-00-00-00-00", false)?,
            ],
            HashMap::from([
                (Ipv4Addr::new(10, 1, 2, 1), "SSDP"),
                (Ipv4Addr::new(10, 1, 2, 2), "mDNS"),
            ]),
        );
        let (batch, added, reviews) = merge(&inv, entries, "first", &AtomicBool::new(false))?;
        assert_eq!((added, reviews), (2, 1));
        assert_eq!(batch.changes[0].device.state, State::Review);
        assert_eq!(batch.changes[1].device.state, State::Online);
        assert!(
            batch
                .changes
                .iter()
                .all(|c| c.device.reply_at == "first" && c.device.mac.is_empty())
        );
        Ok(())
    }

    #[test]
    fn local_adapter_mask_rejects_public_networks() -> Result<()> {
        let mut adapter = Adapter {
            ip: "192.168.54.21".parse().map_err(error)?,
            prefix: 23,
            name: "Wi-Fi".into(),
        };
        assert_eq!(subnet(&adapter).as_deref(), Some("192.168.54.0/23"));
        adapter.prefix = 0;
        assert!(subnet(&adapter).is_none());
        adapter.prefix = 8;
        assert!(subnet(&adapter).is_none());
        Ok(())
    }
}
