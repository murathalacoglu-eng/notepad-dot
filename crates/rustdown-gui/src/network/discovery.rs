//! Local service discovery on directly connected private interfaces.
//! Accept only the source address of a reply, never a URL or address from its payload.
use super::{
    model::{Block, Result},
    store::check_cancel,
};
use chacha20poly1305::aead::{OsRng, rand_core::RngCore as _};
use socket2::SockRef;
use std::{
    collections::{HashMap, HashSet},
    io,
    net::{Ipv4Addr, SocketAddr, UdpSocket},
    sync::atomic::AtomicBool,
    time::{Duration, Instant},
};

const GROUP: Ipv4Addr = Ipv4Addr::new(239, 255, 255, 250);
const MDNS: Ipv4Addr = Ipv4Addr::new(224, 0, 0, 251);
const SSDP: &[u8] = b"M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nMAN: \"ssdp:discover\"\r\nMX: 2\r\nST: upnp:rootdevice\r\n\r\n";
const DURATION: Duration = Duration::from_secs(5);

fn wsd(id: &str) -> String {
    format!(
        r#"<s:Envelope xmlns:s="http://www.w3.org/2003/05/soap-envelope" xmlns:a="http://schemas.xmlsoap.org/ws/2004/08/addressing" xmlns:d="http://schemas.xmlsoap.org/ws/2005/04/discovery" xmlns:p="http://schemas.xmlsoap.org/ws/2006/02/devprof"><s:Header><a:Action>http://schemas.xmlsoap.org/ws/2005/04/discovery/Probe</a:Action><a:MessageID>{id}</a:MessageID><a:To>urn:schemas-xmlsoap-org:ws:2005:04:discovery</a:To></s:Header><s:Body><d:Probe><d:Types>p:Device</d:Types></d:Probe></s:Body></s:Envelope>"#
    )
}

// DNS-SD service enumeration, using a legacy unicast reply (RFC 6762 §6.7).
fn mdns(id: [u8; 2]) -> Vec<u8> {
    let mut query = vec![id[0], id[1], 0, 0, 0, 1, 0, 0, 0, 0, 0, 0];
    query.extend_from_slice(b"\x09_services\x07_dns-sd\x04_udp\x05local\x00\x00\x0c\x00\x01");
    query
}

struct Listener {
    socket: UdpSocket,
    link: Block,
    token: String,
    dns: [u8; 2],
}

impl Listener {
    fn start(ip: Ipv4Addr, link: Block) -> io::Result<Self> {
        let socket = UdpSocket::bind((ip, 0))?;
        SockRef::from(&socket).set_multicast_if_v4(&ip)?;
        socket.set_multicast_ttl_v4(1)?;
        socket.set_multicast_loop_v4(false)?;
        socket.set_nonblocking(true)?;
        let token = format!(
            "urn:uuid:{:08x}-{:04x}-4{:03x}-8{:03x}-{:012x}",
            OsRng.next_u32(),
            OsRng.next_u32() & 0xffff,
            OsRng.next_u32() & 0xfff,
            OsRng.next_u32() & 0xfff,
            OsRng.next_u64() & 0xffff_ffff_ffff
        );
        let mut dns = [0; 2];
        OsRng.fill_bytes(&mut dns);
        let w = socket.send_to(wsd(&token).as_bytes(), (GROUP, 3702));
        let s = socket.send_to(SSDP, (GROUP, 1900));
        let m = socket.send_to(mdns(dns).as_slice(), (MDNS, 5353));
        w.or(s).or(m)?;
        Ok(Self {
            socket,
            link,
            token,
            dns,
        })
    }
}

fn response(data: &[u8], port: u16, token: &str, dns: [u8; 2]) -> Option<&'static str> {
    if port == 5353
        && data.len() >= 12
        && data[..2] == dns
        && data[2] & 0xf8 == 0x80
        && data[3].trailing_zeros() >= 4 // RCODE = NoError
        && data[6..8] != [0, 0]
    {
        return Some("mDNS");
    }
    let text = std::str::from_utf8(data).ok()?;
    if text.starts_with("HTTP/1.1 200 ")
        && text.lines().any(|line| {
            line.get(..4)
                .is_some_and(|key| key.eq_ignore_ascii_case("USN:"))
        })
    {
        return Some("SSDP");
    }
    (text.contains("ProbeMatches") && text.contains("RelatesTo") && text.contains(token))
        .then_some("WS-Discovery")
}

#[derive(Default)]
pub(super) struct Discovery {
    pub replies: HashMap<Ipv4Addr, &'static str>,
    pub active: usize,
    pub eligible: usize,
}

pub(super) fn discover(
    adapters: &[(Ipv4Addr, Block)],
    ranges: &[Block],
    stop: &AtomicBool,
    progress: &dyn Fn(String),
) -> Result<Discovery> {
    let mut result = Discovery::default();
    let mut listeners = Vec::new();
    let mut local = HashSet::new();
    for &(ip, link) in adapters {
        check_cancel(stop)?;
        if local.insert(ip) && ranges.iter().any(|b| b.includes(ip)) && link.includes(ip) {
            result.eligible += 1;
            if let Ok(listener) = Listener::start(ip, link) {
                listeners.push(listener);
            }
        }
    }
    result.active = listeners.len();
    collect(
        &listeners,
        ranges,
        &local,
        stop,
        progress,
        &mut result.replies,
        DURATION,
    )?;
    Ok(result)
}

fn collect(
    listeners: &[Listener],
    ranges: &[Block],
    local: &HashSet<Ipv4Addr>,
    stop: &AtomicBool,
    progress: &dyn Fn(String),
    replies: &mut HashMap<Ipv4Addr, &'static str>,
    duration: Duration,
) -> Result<()> {
    let started = Instant::now();
    let mut tick = None;
    let mut buf = [0u8; 16384];
    while !listeners.is_empty() && started.elapsed() < duration {
        check_cancel(stop)?;
        for listener in listeners {
            for _ in 0..128 {
                let Ok((n, SocketAddr::V4(from))) = listener.socket.recv_from(&mut buf) else {
                    break;
                };
                let ip = *from.ip();
                if !local.contains(&ip)
                    && listener.link.includes(ip)
                    && ranges.iter().any(|r| r.includes(ip))
                    && let Some(source) =
                        response(&buf[..n], from.port(), &listener.token, listener.dns)
                {
                    replies.insert(ip, source);
                }
            }
        }
        let elapsed = started.elapsed().as_secs();
        if tick != Some(elapsed) {
            tick = Some(elapsed);
            progress(format!(
                "{}  {elapsed}/{} s    ·    {} {}",
                tr!("Local discovery", "Yerel ağ keşfi"),
                duration.as_secs(),
                tr!("Responding IPs", "Yanıt veren IP"),
                replies.len()
            ));
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    type TestResult = std::result::Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn receive_only_correlated_local_discovery_messages() {
        let message = b"<RelatesTo>urn:uuid:123</RelatesTo><ProbeMatches/>";
        assert_eq!(
            response(message, 3702, "urn:uuid:123", [1, 2]),
            Some("WS-Discovery")
        );
        assert_eq!(response(message, 3702, "urn:uuid:456", [1, 2]), None);
        let dns = [1, 2, 0x84, 0, 0, 1, 0, 1, 0, 0, 0, 0, 0];
        assert_eq!(response(&dns, 5353, "token", [1, 2]), Some("mDNS"));
        assert_eq!(response(&dns, 5353, "token", [3, 4]), None);
        assert_eq!(response(&mdns([1, 2]), 5353, "token", [1, 2]), None);
        assert_eq!(response(SSDP, 1900, "token", [1, 2]), None);
        assert_eq!(
            response(
                b"HTTP/1.1 200 OK\r\nUSN: Local\r\n\r\n",
                1900,
                "token",
                [1, 2]
            ),
            Some("SSDP")
        );
    }

    #[test]
    fn mismatched_organization_never_starts_discovery() -> TestResult {
        let local = Block::parse("192.168.0.0/16").ok_or("invalid private network")?;
        let org = Block::parse("10.0.0.0/24").ok_or("invalid organization")?;
        let result = discover(
            &[("192.168.7.25".parse()?, local)],
            &[org],
            &AtomicBool::new(false),
            &|_| {},
        )?;
        assert_eq!(result.eligible, 0);
        assert_eq!(result.active, 0);
        assert!(result.replies.is_empty());
        Ok(())
    }
}
