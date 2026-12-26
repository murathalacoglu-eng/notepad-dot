//! User-initiated operations on existing records only. No address generation.
use super::model::{Device, Result, State, mac_bytes};
use super::store::{self, Batch, Change, error};
use std::{
    net::{Ipv4Addr, UdpSocket},
    os::windows::process::CommandExt,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Action {
    Ping,
    Monitor,
    Wake,
    Folder,
    Rdp,
    Vnc,
}

impl Action {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ping => "Ping",
            Self::Monitor => tr!("Continuous ping", "Sürekli ping"),
            Self::Wake => tr!("Wake", "Uyandır"),
            Self::Folder => tr!("Shared folders", "Ağ klasörü"),
            Self::Rdp => tr!("Remote desktop", "Uzak masaüstü"),
            Self::Vnc => "VNC",
        }
    }
    pub const fn desktop(self) -> Option<crate::remote::work::Kind> {
        match self {
            Self::Rdp => Some(crate::remote::work::Kind::Rdp),
            Self::Vnc => Some(crate::remote::work::Kind::Vnc),
            _ => None,
        }
    }
}

pub(super) fn windows() -> Result<PathBuf> {
    std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or_else(|| tr!("Windows directory not found", "Windows dizini bulunamadı").into())
}

fn share_root(ip: Ipv4Addr) -> String {
    format!(r"\\{ip}")
}

fn launch_folder(ip: Ipv4Addr) -> Result<()> {
    Command::new(windows()?.join("explorer.exe"))
        .arg(share_root(ip))
        .spawn()
        .map_err(error)?;
    Ok(())
}

fn latency(output: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(output).to_ascii_lowercase();
    let reply = text.lines().find(|line| line.contains("ttl="))?;
    let prefix = reply.split_once("ms")?.0.trim_end();
    let start = prefix.rfind(['=', '<'])?;
    let value = prefix.get(start + 1..)?.trim().parse::<u32>().ok()?;
    let sign = if prefix.as_bytes()[start] == b'<' {
        "<"
    } else {
        ""
    };
    Some(format!("{sign}{value} ms"))
}

fn ping(ip: Ipv4Addr) -> Result<Option<String>> {
    let out = Command::new(windows()?.join(r"System32\ping.exe"))
        .creation_flags(0x0800_0000)
        .args(["-4", "-n", "1", "-w", "1200"])
        .arg(ip.to_string())
        .output()
        .map_err(error)?;
    Ok(latency(&out.stdout))
}

fn magic(mac: [u8; 6]) -> [u8; 102] {
    let mut packet = [255; 102];
    for chunk in packet[6..].chunks_exact_mut(6) {
        chunk.copy_from_slice(&mac);
    }
    packet
}

pub(super) fn wake_target(
    d: &Device,
    dest: Option<Ipv4Addr>,
    bulk: bool,
) -> Result<([u8; 6], Ipv4Addr)> {
    let Some((mac, ip)) = mac_bytes(&d.mac)
        .zip(dest)
        .filter(|_| (!bulk || d.wol) && d.mac_review.is_empty())
    else {
        return Err(tr!(
            "Verify the MAC and subnet. Group wake must be enabled for bulk actions.",
            "MAC adresini ve alt ağı doğrulayın. Toplu işlem için cihazın toplu uyandırma seçeneğini işaretleyin."
        )
        .into());
    };
    Ok((mac, ip))
}

fn wake(d: &Device, dest: Option<Ipv4Addr>, bulk: bool) -> Result<()> {
    let (mac, ip) = wake_target(d, dest, bulk)?;
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).map_err(error)?;
    socket.set_broadcast(true).map_err(error)?;
    socket.send_to(&magic(mac), (ip, 9)).map_err(error)?;
    Ok(())
}

fn pause(stop: &AtomicBool, seconds: usize) -> bool {
    for _ in 0..seconds * 10 {
        if stop.load(Ordering::Relaxed) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    !stop.load(Ordering::Relaxed)
}

fn record(d: &Device, reply: Option<String>, stamp: &str) -> Change {
    let mut updated = d.clone();
    updated.state = if reply.is_some() {
        stamp.clone_into(&mut updated.seen);
        State::Online
    } else {
        State::Review
    };
    updated.latency = reply;
    stamp.clone_into(&mut updated.checked);
    let mut change = Change::new(Some(d), updated, stamp);
    change.events.push(format!(
        "Ping · {}",
        change
            .device
            .latency
            .as_deref()
            .unwrap_or_else(|| tr!("No reply", "Yanıt yok"))
    ));
    change
}

pub(super) fn run(
    db: &mut rusqlite::Connection,
    org: &super::model::Organization,
    ids: &std::collections::HashSet<i64>,
    action: Action,
    stop: &AtomicBool,
    progress: impl Fn(String),
) -> Result<String> {
    if action.desktop().is_some() {
        return Err(tr!("Use the workspace", "Bağlantı sekmesini kullanın").into());
    }
    let inv = store::load(db, org.id)?;
    if inv.org.id != org.id || inv.org.revision != org.revision {
        return Err(tr!("Reload inventory", "Envanteri yenileyin").into());
    }
    let targets = inv
        .devices
        .iter()
        .filter(|d| ids.contains(&d.id))
        .collect::<Vec<_>>();
    if targets.is_empty()
        || targets.len() != ids.len()
        || (action == Action::Monitor && targets.len() != 1)
    {
        return Err(tr!("Check selection", "Seçimi kontrol edin").into());
    }
    let blocks = org.ranges()?;
    let mut batch = Batch {
        org: org.clone(),
        stamp: store::now(db)?,
        changes: Vec::new(),
    };
    let mut count = 0;
    let mut success = 0;
    let mut sent = 0;
    let mut errors = Vec::new();
    for d in &targets {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let (ip, block) = d.address(&blocks)?;
        let report = |count: usize, label: &str| {
            if action == Action::Monitor {
                progress(format!("Ping {count} · {ip} · {label}"));
            } else {
                progress(format!("{count}/{} · {ip} · {label}", targets.len()));
            }
        };
        report(count, action.label());
        count += 1;
        if action == Action::Folder {
            match launch_folder(ip) {
                Ok(()) => success += 1,
                Err(e) => errors.push(format!("{ip} · {e}")),
            }
            continue;
        }
        if action == Action::Wake {
            if let Err(e) = wake(d, block.wol_destination(), targets.len() > 1) {
                errors.push(format!("{ip} · {e}"));
                continue;
            }
            sent += 1;
            report(
                count,
                tr!("Sent · waiting 20 s", "Gönderildi · 20 sn bekleniyor"),
            );
            if !pause(stop, 20) {
                break;
            }
        }
        loop {
            match ping(ip) {
                Ok(reply) => {
                    let stamp = store::now(db)?;
                    if reply.is_some() {
                        success += 1;
                    }
                    report(
                        count,
                        reply
                            .as_deref()
                            .unwrap_or_else(|| tr!("No reply", "Yanıt yok")),
                    );
                    let change = record(d, reply, &stamp);
                    batch.org.checked.clone_from(&stamp);
                    if action == Action::Monitor {
                        batch.changes.clear();
                    }
                    batch.changes.push(change);
                }
                Err(e) => {
                    errors.push(format!("{ip} · {e}"));
                    break;
                }
            }
            if action != Action::Monitor || !pause(stop, 2) {
                break;
            }
            count += 1;
        }
    }
    let single_reply = if action == Action::Ping && batch.changes.len() == 1 {
        let d = &batch.changes[0].device;
        Some((d.ip.clone(), d.latency.clone()))
    } else {
        None
    };
    if !batch.changes.is_empty() {
        batch.stamp.clone_from(&batch.org.checked);
        // Stopping a diagnostic keeps the completed observations, never the untried ones.
        store::commit(db, batch, &AtomicBool::new(false))?;
    }
    let mut message = if let Some((ip, latency)) = single_reply {
        format!(
            "{ip} · Ping: {}",
            latency
                .as_deref()
                .unwrap_or_else(|| tr!("No reply", "Yanıt yok"))
        )
    } else {
        format!(
            "{} · {} {success}/{count}",
            action.label(),
            if action == Action::Folder {
                tr!("Launched", "Başlatıldı")
            } else {
                tr!("Replies", "Yanıt")
            }
        )
    };
    if action == Action::Wake {
        message = format!(
            "{} {sent} · {message}",
            tr!("Wake packets sent", "Gönderilen uyandırma paketi")
        );
    }
    if stop.load(Ordering::Relaxed) {
        message.push_str(tr!(" · Stopped", " · Durduruldu"));
    }
    if let Some(first) = errors.first() {
        use std::fmt::Write as _;
        let _ = write!(
            message,
            " · {} {} · {first}",
            errors.len(),
            tr!("errors", "hata")
        );
    }
    Ok(message)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn explorer_opens_the_machine_unc_root() {
        assert_eq!(
            share_root(Ipv4Addr::new(192, 168, 1, 52)),
            r"\\192.168.1.52"
        );
        assert!(Action::Folder.desktop().is_none());
        assert_eq!(Action::Rdp.desktop(), Some(crate::remote::work::Kind::Rdp));
        assert_eq!(Action::Vnc.desktop(), Some(crate::remote::work::Kind::Vnc));
    }
    #[test]
    fn localized_replies_and_timeouts() {
        assert_eq!(
            latency(b"Reply from 10.0.0.1: bytes=32 time<1ms TTL=128").as_deref(),
            Some("<1 ms")
        );
        assert_eq!(
            latency("Yanıt: bayt=32 süre=13ms TTL=63".as_bytes()).as_deref(),
            Some("13 ms")
        );
        assert!(latency(b"Reply from gateway: Destination host unreachable").is_none());
        let d = Device {
            state: State::Online,
            seen: "old".into(),
            ..Device::default()
        };
        let c = record(&d, None, "now");
        assert_eq!(c.device.state, State::Review);
        assert_eq!(c.device.seen, "old");
    }
    #[test]
    fn single_wake_needs_a_clear_mac_and_bulk_requires_opt_in() {
        let mut d = Device {
            mac: "02:11:22:33:44:55".into(),
            ..Default::default()
        };
        let dest = Some(Ipv4Addr::new(192, 168, 1, 255));
        assert!(wake_target(&d, dest, false).is_ok());
        assert!(wake_target(&d, dest, true).is_err());
        d.wol = true;
        assert!(wake_target(&d, dest, true).is_ok());
        d.mac_review = "02:11:22:33:44:99".into();
        assert!(wake_target(&d, dest, false).is_err());
        assert!(wake_target(&d, dest, true).is_err());
    }

    #[test]
    fn wake_packet() {
        let mac = [2, 3, 4, 5, 6, 7];
        let p = magic(mac);
        assert_eq!(&p[..6], &[255; 6]);
        assert!(p[6..].chunks_exact(6).all(|c| c == mac));
    }
}
