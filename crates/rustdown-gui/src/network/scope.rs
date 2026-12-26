//! Optional, explicit private IPv4 range for an inventory refresh or port scan.
use super::model::{Block, Result};
use std::net::Ipv4Addr;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Interval {
    first: Ipv4Addr,
    last: Ipv4Addr,
}

impl Interval {
    pub fn parse(value: &str, org: &[Block]) -> Result<Option<Self>> {
        let value = value.trim();
        if value.is_empty() {
            return Ok(None);
        }
        let invalid = || {
            tr!(
                "Enter a private IP range, e.g. 192.168.1.0-192.168.1.255",
                "Özel IP aralığı girin. Örnek 192.168.1.0-192.168.1.255"
            )
            .to_owned()
        };
        let (a, b) = if value.contains('/') {
            let block = Block::parse(value).ok_or_else(invalid)?;
            (
                value
                    .split_once('/')
                    .ok_or_else(invalid)?
                    .0
                    .parse()
                    .map_err(|_| invalid())?,
                block.broadcast(),
            )
        } else {
            let (a, b) = value.split_once(['-', '–', '—']).unwrap_or((value, value));
            (
                a.trim().parse::<Ipv4Addr>().map_err(|_| invalid())?,
                b.trim().parse::<Ipv4Addr>().map_err(|_| invalid())?,
            )
        };
        if !a.is_private() || !b.is_private() || a > b {
            return Err(invalid());
        }
        let in_org = |ip: Ipv4Addr| org.iter().any(|block| block.contains(ip));
        if !in_org(a) || !in_org(b) {
            return Err(tr!(
                "Range is outside this organization.",
                "Aralık seçili kurumun ağ bloğu dışında."
            )
            .into());
        }
        // Check endpoints and /24 boundaries so even /16 or /8 ranges validate instantly.
        let mut cursor = u32::from(a);
        let end = u32::from(b);
        while cursor <= end {
            if !in_org(Ipv4Addr::from(cursor)) {
                return Err(tr!(
                    "Range is outside this organization.",
                    "Aralık seçili kurumun ağ bloğu dışında."
                )
                .into());
            }
            let next = (cursor | 0xFF).saturating_add(1);
            if next <= cursor {
                break;
            }
            cursor = next;
        }
        Ok(Some(Self { first: a, last: b }))
    }

    pub fn within(self, block: Block) -> bool {
        block.contains(self.first) && block.contains(self.last)
    }

    pub fn contains(self, ip: Ipv4Addr) -> bool {
        ip >= self.first && ip <= self.last && ip.octets()[3] != 0
    }
    pub fn includes(self, ip: &str) -> bool {
        ip.parse().is_ok_and(|ip| self.contains(ip))
    }
    pub fn hosts(self, org: &[Block]) -> Result<Vec<Ipv4Addr>> {
        let hosts = (u32::from(self.first)..=u32::from(self.last))
            .map(Ipv4Addr::from)
            .filter(|ip| self.contains(*ip) && org.iter().any(|b| b.includes(*ip)))
            .collect::<Vec<_>>();
        if hosts.is_empty() {
            return Err(tr!(
                "No host addresses in range.",
                "Aralıkta kullanılabilir cihaz adresi yok."
            )
            .into());
        }
        Ok(hosts)
    }
    #[cfg(test)]
    pub fn local_hosts(self, links: &[(Ipv4Addr, Block)], org: &[Block]) -> Result<Vec<Ipv4Addr>> {
        let link = links
            .iter()
            .map(|(_, link)| *link)
            .find(|link| self.within(*link))
            .ok_or_else(|| {
                tr!(
                    "Choose a directly connected local network.",
                    "Aralık doğrudan bağlı bir yerel ağda olmalı. Ağımı bul ile kontrol edin."
                )
                .to_owned()
            })?;
        let hosts = (u32::from(self.first)..=u32::from(self.last))
            .map(Ipv4Addr::from)
            .filter(|ip| {
                self.contains(*ip) && link.includes(*ip) && org.iter().any(|b| b.includes(*ip))
            })
            .collect::<Vec<_>>();
        if hosts.is_empty() {
            return Err(tr!(
                "No host addresses in range.",
                "Aralıkta kullanılabilir cihaz adresi yok."
            )
            .into());
        }
        Ok(hosts)
    }
}

impl std::fmt::Display for Interval {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} – {}", self.first, self.last)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_range_respects_real_prefix_and_organization() -> Result<()> {
        let org = [Block::parse("192.168.0.0/16").ok_or("org")?];
        let ip = Ipv4Addr::new(192, 168, 1, 52);
        let r = Interval::parse("192.168.1.0 - 192.168.1.255", &org)?.ok_or("range")?;
        assert_eq!(Some(r), Interval::parse("192.168.1.0/24", &org)?);
        assert_eq!(r.local_hosts(&[(ip, org[0])], &org)?.len(), 255);
        let link = Block::parse("192.168.1.0/24").ok_or("link")?;
        let hosts = r.local_hosts(&[(ip, link)], &org)?;
        assert_eq!(hosts.len(), 254);
        assert!(hosts.contains(&ip));
        assert!(!r.includes("192.168.2.7"));
        assert!(r.local_hosts(&[], &org).is_err());
        for invalid in [
            "10.0.0.1",
            "192.168.1.20-192.168.1.1",
            "8.8.8.8",
            "192.168.1.6;xx",
        ] {
            assert!(Interval::parse(invalid, &org).is_err(), "{invalid}");
        }
        Ok(())
    }

    #[test]
    fn unlimited_ranges_and_full_cidr_blocks_are_supported() -> Result<()> {
        let org = [Block::parse("192.168.0.0/16").ok_or("org")?];
        let multi = Interval::parse("192.168.1.0-192.168.5.255", &org)?.ok_or("multi")?;
        let hosts = multi.hosts(&org)?;
        assert_eq!(hosts.len(), 5 * 255);
        assert!(!hosts.contains(&Ipv4Addr::new(192, 168, 1, 0)));
        assert!(hosts.contains(&Ipv4Addr::new(192, 168, 5, 255)));

        let full = Interval::parse("192.168.0.0/16", &org)?.ok_or("full")?;
        assert!(full.includes("192.168.120.42"));
        assert!(full.includes("192.168.255.254"));
        Ok(())
    }
}
