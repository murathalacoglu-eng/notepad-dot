use serde::{Deserialize, Serialize};
use std::net::Ipv4Addr;

pub(super) type Result<T> = std::result::Result<T, String>;

pub(super) fn normalize(text: &str) -> String {
    text.replace(['İ', 'ı', 'I'], "i").to_lowercase()
}

#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Organization {
    pub id: i64,
    pub name: String,
    pub description: String,
    pub blocks: String,
    pub gateway: String,
    pub dns: String,
    pub imported: String,
    pub scanned: String,
    pub checked: String,
    pub revision: i64,
    pub recent_ranges: Vec<String>,
    pub last_range: String,
    pub idle_minutes: u16,
    pub idle_days: u16,
    pub last_auto_epoch: i64,
    pub profile: String,
    pub refreshed: String,
}

fn entries(s: &str) -> impl Iterator<Item = &str> {
    s.split(|ch: char| ch.is_whitespace() || matches!(ch, ',' | ';'))
        .filter(|v| !v.is_empty())
}

#[derive(Clone, Copy)]
pub(super) struct Block {
    network: u32,
    mask: u32,
}

impl Block {
    pub(super) fn parse(s: &str) -> Option<Self> {
        let (net, bits) = s.split_once('/')?;
        let ip = net.parse::<Ipv4Addr>().ok()?;
        let n = bits.parse::<u32>().ok()?;
        if !(1..=32).contains(&n) {
            return None;
        }
        let mask = u32::MAX << (32 - n);
        let network = u32::from(ip);
        let b = Self { network, mask };
        (network & mask == network && ip.is_private() && b.broadcast().is_private()).then_some(b)
    }

    pub fn broadcast(self) -> Ipv4Addr {
        (self.network | !self.mask).into()
    }

    pub fn includes(self, ip: Ipv4Addr) -> bool {
        let addr = u32::from(ip);
        addr & self.mask == self.network
            && (self.mask >= u32::MAX - 1 || (addr != self.network && ip != self.broadcast()))
    }

    pub fn contains(self, ip: Ipv4Addr) -> bool {
        u32::from(ip) & self.mask == self.network
    }

    pub fn wol_destination(self) -> Option<Ipv4Addr> {
        (self.mask < u32::MAX - 1).then(|| self.broadcast())
    }

    pub const fn host_range(self) -> (u32, u32) {
        let start = self.network;
        let end = self.network | !self.mask;
        if self.mask >= u32::MAX - 1 {
            (start, end)
        } else {
            (start.saturating_add(1), end.saturating_sub(1))
        }
    }
}

impl Organization {
    pub fn remember(&mut self, text: &str) -> Result<()> {
        let ranges = self.ranges()?;
        let value = text.trim();
        let selected = super::scope::Interval::parse(value, &ranges)?;
        self.recent_ranges.retain(|old| {
            matches!(super::scope::Interval::parse(old,&ranges),Ok(Some(r)) if Some(r)!=selected)
        });
        value.clone_into(&mut self.last_range);
        if selected.is_some() {
            self.recent_ranges.insert(0, value.to_owned());
            self.recent_ranges.truncate(8);
        }
        Ok(())
    }
    pub fn validate(&mut self) -> Result<Vec<Block>> {
        self.name = self.name.trim().to_owned();
        if self.name.is_empty() || self.blocks.trim().is_empty() {
            return Err(tr!(
                "Enter a name and private IPv4 block",
                "Kurum adı ve özel IPv4 bloğu girin"
            )
            .into());
        }
        if entries(&self.dns)
            .chain(entries(&self.gateway))
            .any(|s| s.parse::<Ipv4Addr>().is_err())
        {
            return Err(tr!(
                "Invalid gateway or DNS address",
                "Ağ geçidi veya DNS adresi geçersiz"
            )
            .into());
        }
        self.ranges()
    }

    pub fn ranges(&self) -> Result<Vec<Block>> {
        let mut result = entries(&self.blocks)
            .map(|s| {
                Block::parse(s).ok_or_else(|| {
                    format!(
                        "{} · {s}",
                        tr!("Invalid private CIDR", "Geçersiz özel ağ bloğu")
                    )
                })
            })
            .collect::<Result<Vec<_>>>()?;
        if result.is_empty() {
            return Err(tr!("Missing block", "Ağ bloğu eksik").into());
        }
        result.sort_by_key(|r| !r.mask);
        Ok(result)
    }

    pub fn all_hosts(&self) -> Result<Vec<Ipv4Addr>> {
        let blocks = self.ranges()?;
        let mut seen = std::collections::BTreeSet::new();
        for b in &blocks {
            let (start, end) = b.host_range();
            for raw in start..=end {
                let ip = Ipv4Addr::from(raw);
                if ip.octets()[3] != 0 && b.includes(ip) {
                    seen.insert(ip);
                }
            }
        }
        Ok(seen.into_iter().collect())
    }
}

pub(super) fn mac_bytes(text: &str) -> Option<[u8; 6]> {
    let hex = text.replace(['-', ':', '.'], "");
    if hex.len() != 12 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut bytes = [0u8; 6];
    for (i, v) in bytes.iter_mut().enumerate() {
        *v = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok()?;
    }
    (bytes[0] & 1 == 0 && bytes != [0; 6]).then_some(bytes)
}

#[derive(Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq, Debug)]
pub(super) enum State {
    #[default]
    Review,
    Online,
    Offline,
}

impl State {
    pub const ALL: [Self; 3] = [Self::Review, Self::Online, Self::Offline];
    pub fn label(self) -> &'static str {
        match self {
            Self::Review => tr!("Check", "Kontrol gerekli"),
            Self::Online => tr!("Online", "Çevrimiçi"),
            Self::Offline => tr!("Offline", "Çevrimdışı"),
        }
    }
}

#[derive(Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq, Debug)]
pub(super) enum Kind {
    #[default]
    Other,
    Desktop,
    Laptop,
    Server,
    Printer,
    Camera,
    Recorder,
    Switch,
    Router,
    Firewall,
    Phone,
}

impl Kind {
    pub const ALL: [Self; 11] = [
        Self::Other,
        Self::Desktop,
        Self::Laptop,
        Self::Server,
        Self::Printer,
        Self::Camera,
        Self::Recorder,
        Self::Switch,
        Self::Router,
        Self::Firewall,
        Self::Phone,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Other => tr!("Other", "Diğer"),
            Self::Desktop => tr!("Desktop", "Masaüstü"),
            Self::Laptop => tr!("Laptop", "Dizüstü"),
            Self::Server => tr!("Server", "Sunucu"),
            Self::Printer => tr!("Printer", "Yazıcı"),
            Self::Camera => tr!("IP camera", "IP kamera"),
            Self::Recorder => "NVR / DVR",
            Self::Switch => "Switch",
            Self::Router => tr!("Router", "Yönlendirici"),
            Self::Firewall => tr!("Firewall", "Güvenlik duvarı"),
            Self::Phone => tr!("Phone / IP phone", "Telefon / IP telefon"),
        }
    }
}

#[derive(Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq, Debug)]
pub(super) enum ServiceState {
    Open,
    Closed,
    #[default]
    Unknown,
}
impl ServiceState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Open => tr!("Open", "Açık"),
            Self::Closed => tr!("Closed", "Kapalı"),
            Self::Unknown => tr!("No reply / filtered", "Yanıtsız / filtrelenmiş"),
        }
    }
}

#[derive(Default, Clone, Serialize, Deserialize)]
pub(super) struct Service {
    pub port: u16,
    pub udp: bool,
    pub name: String,
    pub state: ServiceState,
    pub date: String,
}

impl Service {
    pub const fn protocol(&self) -> &'static str {
        if self.udp { "UDP" } else { "TCP" }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Listeners {
    pub stamp: String,
    pub ip: String,
    pub host: String,
    pub tcp: Vec<u16>,
    pub udp: Vec<u16>,
}

#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Device {
    pub id: i64,
    pub ip: String,
    pub mac: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub mac_review: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub reply_at: String,
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub hostname: String,
    pub vendor: String,
    pub os: String,
    pub kind: Kind,
    pub state: State,
    pub wol: bool,
    pub tags: String,
    pub description: String,
    pub notes: String,
    pub first: String,
    pub seen: String,
    pub checked: String,
    pub latency: Option<String>,
    pub new: bool,
    pub services: Vec<Service>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub checks: Vec<Service>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub printer: String,
    #[serde(skip)]
    pub suggestion: Option<(Kind, String)>,
    #[serde(skip)]
    pub stale: bool,
    #[serde(skip)]
    pub expires: i64,
    #[serde(skip)]
    pub active_ports: Vec<(u16, bool)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub listeners: Option<Listeners>,
    #[serde(skip)]
    pub search: String,
    #[serde(skip)]
    pub open: usize,
}

impl Device {
    /// Keep the last observation for history, but do not present an expired observation as live.
    pub fn status(&self) -> State {
        if !self.mac_review.is_empty() || (self.stale && self.state == State::Online) {
            State::Review
        } else {
            self.state
        }
    }
    pub fn category(&self) -> Kind {
        self.suggestion
            .as_ref()
            .map_or(self.kind, |(kind, _)| *kind)
    }
    pub fn current_listeners(&self) -> Option<&Listeners> {
        self.listeners.as_ref().filter(|s| s.ip == self.ip)
    }

    pub const fn port_count(&self) -> usize {
        self.active_ports.len()
    }
    pub fn label(&self) -> &str {
        if !self.hostname.is_empty() {
            &self.hostname
        } else if !self.name.is_empty() {
            &self.name
        } else {
            tr!("Unknown host", "Ad çözülemedi")
        }
    }
    pub fn group_mac(&self) -> &str {
        if self.mac.is_empty() && !self.mac_review.contains(',') {
            &self.mac_review
        } else {
            &self.mac
        }
    }
    pub fn index(&mut self) {
        self.active_ports = super::ports::active_ports(self);
        self.suggestion = super::insight::suggest(self);
        let port_terms = self
            .active_ports
            .iter()
            .map(|&(port, udp)| {
                let svc = super::ports::service_name(port, udp).unwrap_or("");
                format!("{port} {svc}")
            })
            .collect::<Vec<_>>()
            .join(" ");
        self.search = normalize(
            &[
                self.name.as_str(),
                &self.hostname,
                &self.ip,
                &self.mac,
                &self.mac.replace(':', ""),
                &self.mac_review,
                &self.mac_review.replace(':', ""),
                &self.vendor,
                &self.os,
                &self.tags,
                &self.printer,
                self.category().label(),
                &self.description,
                &port_terms,
            ]
            .join(" "),
        );
        self.open = self
            .services
            .iter()
            .filter(|s| s.state == ServiceState::Open)
            .count();
    }

    pub fn address(&self, blocks: &[Block]) -> Result<(Ipv4Addr, Block)> {
        if let Ok(ip) = self.ip.trim().parse::<Ipv4Addr>()
            && let Some(b) = blocks.iter().find(|b| b.includes(ip))
        {
            return Ok((ip, *b));
        }
        Err(format!(
            "{} · {}",
            tr!(
                "Address outside organization or reserved",
                "Kurum dışında veya ayrılmış adres"
            ),
            self.ip
        ))
    }

    pub fn validate(&mut self, blocks: &[Block]) -> Result<()> {
        self.ip = self.address(blocks)?.0.to_string();
        self.mac = self.mac.trim().to_owned();
        if !self.mac.is_empty() || self.wol {
            let bytes = mac_bytes(&self.mac).ok_or_else(|| {
                tr!("Invalid or missing MAC", "MAC adresi geçersiz veya eksik").to_owned()
            })?;
            self.mac = bytes
                .iter()
                .map(|b| format!("{b:02X}"))
                .collect::<Vec<_>>()
                .join(":");
        }
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct Inventory {
    pub orgs: Vec<Organization>,
    pub org: Organization,
    pub devices: Vec<Device>,
}
