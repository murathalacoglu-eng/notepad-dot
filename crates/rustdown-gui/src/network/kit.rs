//! Small local support tools. No entered text is ever executed as a command.
use super::{actions, local, model::Result, store::error};
use crate::ui_style::fluent::{BLUE, MUTED, SELECTED};
use egui::{RichText, TextEdit, Ui};
use serde::Deserialize;
use std::{net::Ipv4Addr, process::Command, sync::atomic::AtomicBool};

const INTERFACES: &str = r"
$items=@(Get-NetIPConfiguration | Where-Object {$_.IPv4Address} | ForEach-Object {
    $cfg=$_
    foreach($ip in $cfg.IPv4Address){
        [PSCustomObject]@{
            name=[string]$cfg.InterfaceAlias
            ip=[string]$ip.IPAddress
            prefix=[int]$ip.PrefixLength
            gateway=[string]($cfg.IPv4DefaultGateway.NextHop -join ', ')
            dns=[string](($cfg.DNSServer | Where-Object {$_.AddressFamily -eq 2}).ServerAddresses -join ', ')
            mac=[string]$cfg.NetAdapter.MacAddress
            speed=[string]$cfg.NetAdapter.LinkSpeed
            dhcp=([string]$ip.PrefixOrigin -eq 'Dhcp')
        }
    }
})
ConvertTo-Json -InputObject $items -Compress
";

#[derive(Deserialize)]
struct Interface {
    name: String,
    ip: Ipv4Addr,
    prefix: u32,
    gateway: String,
    dns: String,
    mac: String,
    speed: String,
    dhcp: bool,
}

impl Interface {
    fn cidr(&self) -> String {
        format!("{}/{}", self.ip, self.prefix)
    }
    fn summary(&self) -> String {
        format!(
            "{}   ·   {}   ·   {}\nIPv4   {}      MAC   {}\n{}   {}      DNS   {}",
            self.name,
            self.speed,
            if self.dhcp {
                "DHCP"
            } else {
                tr!("Manual", "Elle")
            },
            self.cidr(),
            self.mac,
            tr!("Gateway", "Ağ geçidi"),
            self.gateway,
            self.dns
        )
    }
}

#[derive(Default)]
pub(super) struct Kit {
    adapters: Vec<Interface>,
    subnet: String,
    message: String,
    selected: usize,
    host: String,
    pub connection: Option<(super::Connection, String)>,
}

pub(super) fn load(stop: &AtomicBool) -> Kit {
    let mut kit = Kit::default();
    match local::read::<Interface>(INTERFACES, stop) {
        Ok(mut data) => {
            data.sort_by_key(|a| (!a.ip.is_private(), a.gateway.is_empty()));
            kit.subnet = data
                .first()
                .map_or_else(|| "192.168.1.0/24".into(), Interface::cidr);
            kit.adapters = data;
        }
        Err(msg) => kit.message = msg,
    }
    kit
}

fn calculate(input: &str) -> Option<String> {
    let (ip, prefix) = input.trim().split_once('/')?;
    let ip = u32::from(ip.trim().parse::<Ipv4Addr>().ok()?);
    let prefix = prefix.trim().parse::<u32>().ok()?;
    let bits = 32u32.checked_sub(prefix)?;
    let mask = u32::MAX.checked_shl(bits).unwrap_or(0);
    let base = ip & mask;
    let end = base | !mask;
    let skip = u32::from(prefix < 31);
    let hosts = (1u64 << bits) - 2 * u64::from(skip);
    Some(format!(
        "{}   {}/{}      {}   {}\n{}   {} – {}      {}   {}\n{}   {}",
        tr!("Network", "Ağ"),
        Ipv4Addr::from(base),
        prefix,
        tr!("Mask", "Maske"),
        Ipv4Addr::from(mask),
        tr!("Hosts", "Kullanılabilir"),
        Ipv4Addr::from(base + skip),
        Ipv4Addr::from(end - skip),
        tr!("Addresses", "Adres sayısı"),
        hosts,
        tr!("Broadcast", "Yayın"),
        if skip == 1 {
            Ipv4Addr::from(end).to_string()
        } else {
            "—".into()
        }
    ))
}

fn launch(exe: &str, argument: &str) -> Result<()> {
    let path = actions::windows()?.join("System32");
    let mut cmd = Command::new(path.join(exe));
    if !argument.is_empty() {
        cmd.arg(path.join(argument));
    }
    cmd.spawn().map(|_| ()).map_err(error)
}

impl Kit {
    pub fn show(&mut self, ui: &mut Ui) -> bool {
        let mut reload = false;
        ui.horizontal_wrapped(|ui| {
            ui.heading(tr!("IT toolkit", "BT Çantası"));
            if ui.button(tr!("Refresh", "Yenile")).clicked() {
                reload = true;
            }
        });
        ui.colored_label(
            MUTED,
            tr!(
                "This computer · active interfaces",
                "Bu bilgisayar · etkin bağlantılar"
            ),
        );
        ui.horizontal_wrapped(|ui| {
            for (i, a) in self.adapters.iter().enumerate() {
                if ui.selectable_label(i == self.selected, &a.name).clicked() {
                    self.selected = i;
                    self.subnet = a.cidr();
                    self.message.clear();
                }
            }
        });
        if let Some(a) = self.adapters.get(self.selected) {
            let summary = a.summary();
            egui::Frame::new()
                .inner_margin(12)
                .corner_radius(8.)
                .fill(SELECTED)
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.label(&summary);
                    if ui
                        .button(tr!(
                            "Copy connection details",
                            "Bağlantı bilgilerini kopyala"
                        ))
                        .clicked()
                    {
                        ui.ctx().copy_text(summary);
                        self.message = tr!("Copied", "Kopyalandı").into();
                    }
                });
        } else {
            ui.label(tr!(
                "No IPv4 connection found",
                "IPv4 bağlantısı bulunamadı"
            ));
        }
        ui.add_space(5.);
        ui.label(
            RichText::new(tr!("Subnet calculator", "Alt ağ hesaplayıcı"))
                .size(17.)
                .strong(),
        );
        ui.horizontal_wrapped(|ui| {
            ui.label("IPv4 / CIDR");
            ui.add(
                TextEdit::singleline(&mut self.subnet)
                    .desired_width(190.)
                    .hint_text("192.168.1.40/24"),
            );
            if let Some(result) = calculate(&self.subnet)
                && ui.button(tr!("Copy", "Kopyala")).clicked()
            {
                ui.ctx().copy_text(result);
                self.message = tr!("Copied", "Kopyalandı").into();
            }
        });
        ui.label(calculate(&self.subnet).unwrap_or_else(|| {
            tr!(
                "Enter IPv4 and prefix, e.g. 192.168.1.40/24",
                "IP ve ön ek girin. Örnek 192.168.1.40/24"
            )
            .into()
        }));
        ui.separator();
        ui.label(
            RichText::new(tr!("Windows tools", "Windows araçları"))
                .size(17.)
                .strong(),
        );
        ui.horizontal_wrapped(|ui| {
            for (title, exe, arg) in [
                (
                    tr!("Network connections", "Ağ bağlantıları"),
                    "control.exe",
                    "ncpa.cpl",
                ),
                (
                    tr!("Device Manager", "Aygıt Yöneticisi"),
                    "mmc.exe",
                    "devmgmt.msc",
                ),
                (tr!("Services", "Hizmetler"), "mmc.exe", "services.msc"),
                (
                    tr!("Event Viewer", "Olay Görüntüleyicisi"),
                    "mmc.exe",
                    "eventvwr.msc",
                ),
                (
                    tr!("Resource Monitor", "Kaynak İzleyicisi"),
                    "resmon.exe",
                    "",
                ),
                (
                    tr!("System information", "Sistem bilgileri"),
                    "msinfo32.exe",
                    "",
                ),
            ] {
                if ui.button(title).clicked() {
                    self.message = launch(exe, arg).map_or_else(
                        |e| format!("{title} · {e}"),
                        |()| format!("{title} · {}", tr!("Opened", "Açıldı")),
                    );
                }
            }
        });
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            ui.label(tr!("Connect in a tab", "Sekmede bağlan"));
            ui.add(
                TextEdit::singleline(&mut self.host)
                    .desired_width(185.)
                    .hint_text("IP / hostname"),
            );
            for (label, kind) in [
                (
                    "RDP",
                    super::Connection::Desktop(crate::remote::work::Kind::Rdp),
                ),
                (
                    "VNC",
                    super::Connection::Desktop(crate::remote::work::Kind::Vnc),
                ),
                ("SSH", super::Connection::Ssh),
            ] {
                if ui
                    .add_enabled(!self.host.trim().is_empty(), egui::Button::new(label))
                    .clicked()
                {
                    self.connection = Some((kind, self.host.trim().to_owned()));
                }
            }
        });
        if !self.message.is_empty() {
            ui.colored_label(BLUE, &self.message);
        }
        reload
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn masks_and_point_to_point_networks() {
        let report = calculate("192.168.1.5/24").unwrap_or_default();
        assert!(report.contains("192.168.1.1 – 192.168.1.254") && report.contains("255.255.255.0"));
        assert!(calculate("10.0.0.2/31").is_some_and(|r| r.contains("10.0.0.2 – 10.0.0.3")));
        assert!(calculate("255.255.255.255/32").is_some());
        assert!(calculate("0.0.0.0/0").is_some());
        assert!(calculate("10.0.0.2/33").is_none());
    }
}
