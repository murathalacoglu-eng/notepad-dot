use super::{
    Action, Center, Page, Update, actions,
    model::{Device, Kind, State, normalize},
    report, store,
};
use crate::menu::{self, Mark};
use crate::ui_style::controls::Controls as _;
use egui::{Color32, Label, RichText, ScrollArea, TextEdit, Ui, vec2};
use std::{collections::HashSet, sync::atomic::Ordering};

use super::appearance;
use crate::ui_style::fluent::{BLUE, EDGE, HOVER, INK, MUTED, SELECTED};

pub(super) const fn state_color(state: State) -> Color32 {
    match state {
        State::Online => Color32::from_rgb(14, 126, 76),
        State::Offline => Color32::from_rgb(194, 47, 62),
        State::Review => Color32::from_rgb(185, 88, 0),
    }
}

fn primary(ui: &mut Ui, text: &str) -> bool {
    crate::ui_style::fluent::primary(ui, text, true, false)
}

const fn display(value: &str) -> &str {
    if value.is_empty() { "—" } else { value }
}

const REPLIES: usize = 12;

fn matches(d: &Device, f: usize, scan: &str) -> bool {
    match f {
        1 => d.status() == State::Online,
        2 => d.status() == State::Offline,
        3 => d.status() == State::Review,
        4 => d.new,
        5 => d.port_count() > 0,
        6 => matches!(d.category(), Kind::Desktop | Kind::Laptop),
        7 => d.category() == Kind::Server,
        8 => d.category() == Kind::Printer,
        9 => matches!(d.category(), Kind::Camera | Kind::Recorder),
        10 => matches!(
            d.category(),
            Kind::Switch | Kind::Router | Kind::Firewall | Kind::Phone
        ),
        11 => d.wol,
        REPLIES => !scan.is_empty() && d.reply_at == scan,
        13 => d.category() == Kind::Other,
        14 => d.stale,
        15 => !d.mac_review.is_empty(),
        _ => true,
    }
}

enum Command {
    Open(usize),
    Edit(usize),
    Run(Action, HashSet<i64>),
    Acknowledge,
    ConfirmKind(usize),
    Scan,
    Kit,
    Activity,
    Idle,
    LocalPorts(String, Option<usize>),
    Report(usize),
    TestConnection(usize, super::ports::Shortcut),
    ScanDevicePorts(usize, bool),
    ScanPortsBulk(HashSet<i64>),
    ScanPortsRange(String),
    Ssh(usize),
    Import,
}

fn more(ui: &mut Ui, index: usize, command: &mut Option<Command>, d: &Device) {
    if menu::plain_row(ui, tr!("Edit", "Düzenle"), Mark::Action(menu::Symbol::Edit)) {
        *command = Some(Command::Edit(index));
        ui.close();
    }
    if menu::plain_row(
        ui,
        tr!("Scan well-known ports", "Bilindik portları tara"),
        Mark::Action(menu::Symbol::Search),
    ) {
        *command = Some(Command::ScanDevicePorts(index, true));
        ui.close();
    }
    if menu::plain_row(
        ui,
        tr!("Test connection", "Bağlantı testi"),
        Mark::Action(menu::Symbol::Connect),
    ) {
        *command = Some(Command::Report(index));
        ui.close();
    }
    for a in [
        Action::Monitor,
        Action::Wake,
        Action::Folder,
        Action::Rdp,
        Action::Vnc,
    ] {
        if menu::plain_row(
            ui,
            a.label(),
            Mark::Action(match a {
                Action::Folder => menu::Symbol::Folder,
                Action::Rdp | Action::Vnc => menu::Symbol::View,
                _ => menu::Symbol::Connect,
            }),
        ) {
            *command = Some(Command::Run(a, HashSet::from([d.id])));
            ui.close();
        }
    }
    if menu::plain_row(ui, "SSH", Mark::Action(menu::Symbol::Terminal)) {
        *command = Some(Command::Ssh(index));
        ui.close();
    }
}

const ACTION_WIDTH: f32 = 258.;
const OPEN_FILL: Color32 = Color32::from_rgb(230, 245, 235);
const OPEN_STROKE: Color32 = Color32::from_rgb(40, 148, 86);
const OPEN_INK: Color32 = Color32::from_rgb(13, 122, 77);

fn has_open_tcp(device: &Device, port: u16) -> bool {
    device.active_ports.contains(&(port, false))
}

fn action_btn(ui: &mut Ui, label: &str, open: bool, tip: &str) -> bool {
    let btn = if open {
        egui::Button::new(RichText::new(label).color(OPEN_INK).strong())
            .fill(OPEN_FILL)
            .stroke(egui::Stroke::new(1., OPEN_STROKE))
            .small()
    } else {
        egui::Button::new(label).small()
    };
    ui.add(btn).on_hover_text(tip).clicked()
}

fn row_actions(ui: &mut Ui, index: usize, device: &Device, command: &mut Option<Command>) {
    ui.allocate_ui_with_layout(
        vec2(ACTION_WIDTH, 26.),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_width(ACTION_WIDTH);
            if action_btn(
                ui,
                "RDP",
                has_open_tcp(device, 3389),
                tr!(
                    "Connect via Remote Desktop (3389/TCP)",
                    "Uzak masaüstü ile bağlan (3389/TCP)"
                ),
            ) {
                *command = Some(Command::Run(Action::Rdp, HashSet::from([device.id])));
            }
            if action_btn(
                ui,
                "VNC",
                has_open_tcp(device, 5900),
                tr!("Connect via VNC (5900/TCP)", "VNC ile bağlan (5900/TCP)"),
            ) {
                *command = Some(Command::Run(Action::Vnc, HashSet::from([device.id])));
            }
            if action_btn(
                ui,
                "SSH",
                has_open_tcp(device, 22),
                tr!("Connect via SSH (22/TCP)", "SSH ile bağlan (22/TCP)"),
            ) {
                *command = Some(Command::Ssh(index));
            }
            if ui
                .small_button("Port")
                .on_hover_text(tr!(
                    "Scan well-known TCP ports on this IP",
                    "Bu IP için bilindik TCP portlarını tek tıkla tara"
                ))
                .clicked()
            {
                *command = Some(Command::ScanDevicePorts(index, true));
            }
            let ping_label = device
                .latency
                .as_deref()
                .map_or_else(|| "Ping".to_owned(), |ms| format!("Ping {ms}"));
            if action_btn(
                ui,
                &ping_label,
                device.latency.is_some(),
                tr!("Send ping to this IP", "Bu IP adresine ping gönder"),
            ) {
                *command = Some(Command::Run(Action::Ping, HashSet::from([device.id])));
            }
            let button = ui
                .small_button("•••")
                .on_hover_text(tr!("More actions", "Diğer işlemler"));
            menu::popup_menu(&button).show(|ui| more(ui, index, command, device));
        },
    );
}

fn cell(ui: &mut Ui, width: f32, text: &str, color: Color32) {
    ui.allocate_ui_with_layout(
        vec2(width, 26.),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_width(width);
            ui.add(Label::new(RichText::new(display(text)).color(color)).truncate())
                .on_hover_text(text);
        },
    );
}

impl Center {
    fn in_filter(&self, d: &Device, filter: usize) -> bool {
        self.interval.is_none_or(|r| r.includes(&d.ip))
            && matches(d, filter, &self.inventory.org.scanned)
            && (!(1..=3).contains(&filter)
                || self
                    .group_status
                    .get(d.group_mac())
                    .is_none_or(|state| *state == d.status()))
    }

    pub(super) fn recount(&mut self) {
        let mut counts = [0; 16];
        self.group_status.clear();
        for d in &self.inventory.devices {
            let mac = d.group_mac();
            if mac.is_empty() || self.interval.is_some_and(|r| !r.includes(&d.ip)) {
                continue;
            }
            self.group_status
                .entry(mac.to_owned())
                .and_modify(|state| {
                    if d.status() == State::Online || *state == State::Offline {
                        *state = d.status();
                    }
                })
                .or_insert_with(|| d.status());
        }
        let mut keys = HashSet::new();
        for d in &self.inventory.devices {
            if self.interval.is_some_and(|r| !r.includes(&d.ip)) {
                continue;
            }
            let mac = d.group_mac();
            for (i, n) in counts.iter_mut().enumerate() {
                if self.in_filter(d, i) && (i == REPLIES || mac.is_empty() || keys.insert((i, mac)))
                {
                    *n += 1;
                }
            }
        }
        self.counts = counts;
    }

    pub(super) fn refresh(&mut self) {
        let devices = &self.inventory.devices;
        let q = normalize(self.query.trim());
        let q = if q.contains([':', '-'])
            && q.chars()
                .all(|c| c.is_ascii_hexdigit() || matches!(c, ':' | '-'))
        {
            q.replace([':', '-'], "")
        } else {
            q
        };
        let mut rows = devices
            .iter()
            .enumerate()
            .filter(|(_, d)| self.in_filter(d, self.filter) && d.search.contains(&q))
            .map(|(i, _)| i)
            .collect::<Vec<_>>();
        rows.sort_by(|a, b| {
            let (x, y) = (&devices[*a], &devices[*b]);
            match self.sort.column {
                0 => (x.name.is_empty() && x.hostname.is_empty())
                    .cmp(&(y.name.is_empty() && y.hostname.is_empty()))
                    .then_with(|| x.label().to_lowercase().cmp(&y.label().to_lowercase())),
                1 => x.group_mac().cmp(y.group_mac()),
                3 => (x.status() as u8).cmp(&(y.status() as u8)),
                4 => x.port_count().cmp(&y.port_count()),
                5 => x.seen.cmp(&y.seen),
                _ => a.cmp(b),
            }
            .then_with(|| x.group_mac().cmp(y.group_mac()))
            .then_with(|| a.cmp(b))
        });
        if self.sort.reverse {
            rows.reverse();
        }
        self.groups.clear();
        self.children.clear();
        self.visible.clear();
        let mut siblings = std::collections::HashMap::<&str, Vec<usize>>::new();
        for &i in &rows {
            let mac = devices[i].group_mac();
            if !mac.is_empty() {
                siblings.entry(mac).or_default().push(i);
            }
        }
        // Choose the row behind the status count, keeping the sort order of visible parents.
        for (mac, group) in &mut siblings {
            if group.len() > 1
                && self.filter != REPLIES
                && let Some(status) = self.group_status.get(*mac)
                && let Some(pos) = group.iter().position(|&i| devices[i].status() == *status)
            {
                group[..=pos].rotate_right(1);
            }
        }
        for i in rows {
            let mac = devices[i].group_mac();
            if mac.is_empty() {
                self.visible.push(i);
                continue;
            }
            if let Some(group) = siblings.get(mac)
                && group[0] == i
            {
                self.visible.push(i);
                if group.len() > 1 {
                    self.groups.insert(i, group.len());
                    if self.filter == REPLIES || self.expanded.contains(mac) {
                        self.children.extend(&group[1..]);
                        self.visible.extend_from_slice(&group[1..]);
                    }
                }
            }
        }
        if !self.selected.is_empty() {
            let shown = self
                .visible
                .iter()
                .map(|i| devices[*i].id)
                .collect::<HashSet<_>>();
            self.selected.retain(|id| shown.contains(id));
        }
    }

    pub(super) fn draw(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing = vec2(8., 8.);
        ui.spacing_mut().interact_size.y = 28.;
        ui.spacing_mut().button_padding = vec2(8., 4.);
        let busy = self.task.is_some();
        if busy || !self.notice.is_empty() {
            ui.horizontal_wrapped(|ui| {
                if let Some(job) = &self.task {
                    ui.spinner();
                    if ui.button(tr!("Stop", "Durdur")).clicked() {
                        job.stop.store(true, Ordering::Relaxed);
                    }
                } else if ui.small_button("×").clicked() {
                    self.notice.clear();
                }
                ui.colored_label(
                    if self.failed { Color32::DARK_RED } else { BLUE },
                    &self.notice,
                );
                if !busy
                    && !self.failed
                    && self.counts[REPLIES] > 0
                    && matches!(self.page, Page::List)
                    && ui
                        .selectable_label(
                            self.filter == REPLIES,
                            format!(
                                "{} ({})",
                                tr!("Discovery replies", "Yanıt verenler"),
                                self.counts[REPLIES]
                            ),
                        )
                        .clicked()
                {
                    self.filter = if self.filter == REPLIES { 0 } else { REPLIES };
                    self.query.clear();
                    self.refresh();
                }
            });
        }
        ui.add_enabled_ui(!busy, |ui| {
            if !self.ready {
                if !busy && ui.button(tr!("Retry", "Yeniden dene")).clicked() {
                    self.reload(ui.ctx(), 0);
                }
                return;
            }
            if matches!(self.page, Page::List) {
                self.list(ui);
                self.draw_popup(ui);
            } else {
                let mut back = false;
                ui.horizontal_wrapped(|ui| {
                    back = ui.button(tr!("← Inventory", "← Envanter")).clicked();
                    ui.strong(&self.inventory.org.name);
                });
                ui.separator();
                if back {
                    self.page = Page::List;
                    self.notice.clear();
                    return;
                }
                let page = std::mem::take(&mut self.page);
                self.page = ScrollArea::vertical()
                    .id_salt("inventory_form")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_max_width(ui.available_width().min(850.));
                        egui::Frame::new()
                            .fill(Color32::WHITE)
                            .inner_margin(16)
                            .corner_radius(10.)
                            .stroke(egui::Stroke::new(1., EDGE))
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                self.form(ui, page)
                            })
                            .inner
                    })
                    .inner;
            }
        });
    }

    fn list(&mut self, ui: &mut Ui) {
        let mut switch = self.inventory.org.id;
        let mut command = None;
        ui.horizontal_wrapped(|ui| {
            appearance::heading(ui);
            if switch != 0 {
                ui.add_space(6.);
                crate::ui_style::controls::Choice::from_id_salt("org")
                    .width(190.)
                    .selected_text(&self.inventory.org.name)
                    .show_ui(ui, |ui| {
                        for o in &self.inventory.orgs {
                            ui.selectable_value(&mut switch, o.id, &o.name);
                        }
                    });
                let input = ui
                    .add(
                        TextEdit::singleline(&mut self.interval_text)
                            .desired_width(220.)
                            .margin(egui::Margin::symmetric(8, 5))
                            .hint_text(tr!(
                                "Full org or IP / range",
                                "Tüm kurum veya IP / aralık"
                            )),
                    )
                    .on_hover_text(tr!(
                        "Leave empty to scan the entire organization, or enter any IP / range (e.g. 192.168.1.0/24 or 192.168.1.1-192.168.10.255)",
                        "Boş bırakırsanız kurumun tamamı taranır. İstediğiniz IP veya aralığı yazabilirsiniz (ör. 192.168.1.0/24, 192.168.1.1-192.168.10.255)"
                    ));
                if !self.inventory.org.recent_ranges.is_empty() {
                    let ranges = ui.button(tr!("Ranges ▾", "Aralıklar ▾"));
                    menu::popup_menu(&ranges).show(|ui| {
                        for value in &self.inventory.org.recent_ranges {
                            if menu::plain_row(ui, value, Mark::Action(menu::Symbol::Copy)) {
                                self.interval_text.clone_from(value);
                                ui.close();
                            }
                        }
                    });
                }
                if (!self.interval_text.is_empty() || self.interval.is_some())
                    && ui
                        .button("×")
                        .on_hover_text(tr!("Show all addresses", "Tüm adresleri göster"))
                        .clicked()
                {
                    self.interval_text.clear();
                    self.interval = None;
                    self.filter = 0;
                    self.query.clear();
                    self.notice.clear();
                    self.recount();
                    self.refresh();
                }
                let mut with_ports = self.port_scan == super::PortScanMode::IncludePorts;
                if ui
                    .check(&mut with_ports, tr!("Scan ports", "Portları tara"))
                    .on_hover_text(tr!(
                        "Also scan well-known TCP ports on online devices during Scan",
                        "Tarama sırasında çevrimiçi cihazların bilindik TCP portlarını da tara"
                    ))
                    .changed()
                {
                    self.port_scan = if with_ports {
                        super::PortScanMode::IncludePorts
                    } else {
                        super::PortScanMode::HostsOnly
                    };
                }
                if primary(ui, tr!("Scan", "Tara"))
                    || (input.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                {
                    command = Some(Command::Scan);
                }
                if ui
                    .button(tr!("Port scan", "Port tara"))
                    .on_hover_text(tr!(
                        "One-click well-known TCP port scan for online devices or entered IP range",
                        "Çevrimiçi cihazlarda veya girilen IP aralığında bilindik TCP portlarını tek tıkla tara"
                    ))
                    .clicked()
                {
                    let online: HashSet<i64> = self
                        .inventory
                        .devices
                        .iter()
                        .filter(|d| self.in_filter(d, 1))
                        .map(|d| d.id)
                        .collect();
                    if !self.interval_text.trim().is_empty() && online.is_empty() {
                        command = Some(Command::ScanPortsRange(self.interval_text.trim().to_owned()));
                    } else if !online.is_empty() {
                        command = Some(Command::ScanPortsBulk(online));
                    } else {
                        let all: HashSet<i64> = self
                            .inventory
                            .devices
                            .iter()
                            .filter(|d| self.in_filter(d, 0))
                            .map(|d| d.id)
                            .collect();
                        if !all.is_empty() {
                            command = Some(Command::ScanPortsBulk(all));
                        } else if let Some(range) =
                            super::ports::scan::default_block_range(&self.inventory.org)
                        {
                            command = Some(Command::ScanPortsRange(range));
                        } else {
                            command = Some(Command::ScanPortsBulk(all));
                        }
                    }
                }
                let button = ui.button(tr!("Manage ▾", "Yönet ▾"));
                menu::popup_menu(&button).show(|ui| {
                    if menu::plain_row(ui, tr!("Edit organization", "Kurumu düzenle"), Mark::Action(menu::Symbol::Edit))
                    {
                        self.adapters.clear();
                        self.page = Page::Organization(Box::new(self.inventory.org.clone()));
                        ui.close();
                    }
                    if menu::plain_row(ui, tr!("New organization", "Yeni kurum"), Mark::Action(menu::Symbol::Add)) {
                        self.adapters.clear();
                        self.page = Page::Organization(Box::default());
                        ui.close();
                    }
                    if menu::plain_row(ui, tr!("Reload inventory", "Envanteri yenile"), Mark::Action(menu::Symbol::Refresh))
                    {
                        self.reload(ui.ctx(), switch);
                        ui.close();
                    }
                    ui.separator();
                    let bg_label = if self.inventory.org.idle_days > 0 {
                        format!(
                            "{} · {} {}",
                            tr!("Background", "Arka plan"),
                            self.inventory.org.idle_days,
                            tr!("days", "günde 1")
                        )
                    } else if self.inventory.org.idle_minutes == 0 {
                        tr!("Background · Off", "Arka plan · Kapalı").to_owned()
                    } else {
                        format!(
                            "{} · {} dk",
                            tr!("Background", "Arka plan"),
                            self.inventory.org.idle_minutes
                        )
                    };
                    if menu::plain_row(ui, &bg_label, Mark::Action(menu::Symbol::Settings)) {
                        command = Some(Command::Idle);
                        ui.close();
                    }
                    if menu::plain_row(ui, tr!("Activity", "Son hareketler"), Mark::Action(menu::Symbol::Clock)) {
                        command = Some(Command::Activity);
                        ui.close();
                    }
                    if menu::plain_row(ui, tr!("IT toolkit", "BT Çantası"), Mark::Action(menu::Symbol::Settings)) {
                        command = Some(Command::Kit);
                        ui.close();
                    }
                    if menu::plain_row(
                        ui,
                        tr!("Check local ports", "Yerel portları kontrol et"),
                        Mark::Action(menu::Symbol::Search),
                    ) {
                        command = Some(Command::LocalPorts(String::new(), None));
                        ui.close();
                    }
                    ui.separator();
                    if menu::plain_row(ui, tr!("Import report", "CSV raporu al"), Mark::Action(menu::Symbol::Download)) {
                        command = Some(Command::Import);
                        ui.close();
                    }
                    if menu::plain_row(
                        ui,
                        tr!("Copy CSV template", "CSV şablonunu kopyala"),
                        Mark::Action(menu::Symbol::Copy),
                    ) {
                        ui.ctx().copy_text(report::HEADER.to_owned());
                        self.failed = false;
                        self.notice = tr!("CSV header copied", "CSV başlıkları kopyalandı").into();
                        ui.close();
                    }
                });
            } else {
                if ui.button(tr!("IT toolkit", "BT Çantası")).clicked() {
                    command = Some(Command::Kit);
                }
                if ui
                    .button(tr!("Check local ports", "Yerel portları kontrol et"))
                    .clicked()
                {
                    command = Some(Command::LocalPorts(String::new(), None));
                }
            }
        });
        if let Some(c @ (Command::LocalPorts(..) | Command::Kit)) = command {
            self.command(ui, c);
            return;
        }
        if switch != self.inventory.org.id {
            self.reload(ui.ctx(), switch);
            return;
        }
        if switch == 0 {
            ui.add_space((ui.available_height() * 0.18).min(96.));
            ui.vertical_centered(|ui| {
                ui.heading(tr!(
                    "Which network do you manage?",
                    "Hangi ağı yöneteceksin?"
                ));
                ui.label(tr!(
                    "Add an organization, then choose your network.",
                    "Kurum adını gir ve Ağımı bul ile bağlı olduğun ağı seç."
                ));
                ui.weak(tr!(
                    "Scan finds devices on your local network.",
                    "Tara ile yerel ağda bulunan cihazlar otomatik kaydedilir."
                ));
                ui.add_space(5.);
                if primary(ui, tr!("Add organization", "Kurum ekle")) {
                    self.adapters.clear();
                    self.page = Page::Organization(Box::default());
                }
            });
            return;
        }
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            let search = ui.add(
                TextEdit::singleline(&mut self.query)
                    .margin(egui::Margin {
                        left: 30,
                        right: 8,
                        top: 5,
                        bottom: 5,
                    })
                    .desired_width((ui.available_width() * 0.30).clamp(170., 310.))
                    .hint_text(tr!("Name, IP, MAC, port…", "Ad, IP, MAC, port…")),
            );
            let center = search.rect.left_center() + vec2(13., -1.);
            let stroke = egui::Stroke::new(1.45, MUTED);
            ui.painter().circle_stroke(center, 5., stroke);
            ui.painter()
                .line_segment([center + vec2(3.6, 3.6), center + vec2(7., 7.)], stroke);
            if self.focus {
                search.request_focus();
                self.focus = false;
            }
            changed |= search.changed();
            if !self.query.is_empty() && ui.small_button("×").clicked() {
                self.query.clear();
                changed = true;
            }
            for (idx, label) in [
                (0, tr!("All", "Tümü")),
                (1, tr!("Online", "Çevrimiçi")),
                (5, tr!("Open ports", "Açık portlu")),
                (2, tr!("Offline", "Çevrimdışı")),
            ] {
                let active = self.filter == idx;
                let text = format!("{label}  {}", self.counts[idx]);
                if ui.selectable_label(active, text).clicked() {
                    self.filter = if active && idx != 0 { 0 } else { idx };
                    changed = true;
                }
            }
            if self.filter == 4
                && self.counts[4] > 0
                && ui
                    .button(tr!("Mark visible as read", "Okundu işaretle"))
                    .clicked()
            {
                command = Some(Command::Acknowledge);
            }
            let org = &self.inventory.org;
            ui.add(
                Label::new(
                    RichText::new(format!(
                        "{} · {}",
                        self.interval
                            .map_or_else(|| org.blocks.clone(), |r| r.to_string()),
                        display(&org.scanned)
                    ))
                    .size(12.)
                    .color(MUTED),
                )
                .truncate(),
            )
            .on_hover_text(format!(
                "{}\n{}  {}",
                org.description,
                tr!("Last scan", "Son tarama"),
                display(&org.scanned)
            ));
        });
        if changed {
            self.refresh();
        }
        if !self.selected.is_empty() || !self.query.is_empty() || self.filter != 0 {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(
                    MUTED,
                    format!(
                        "{} / {}  {}",
                        self.visible.len(),
                        self.counts[0].max(self.visible.len()),
                        tr!("devices", "cihaz")
                    ),
                );
                if !self.selected.is_empty() {
                    ui.colored_label(
                        BLUE,
                        format!("{} {}", self.selected.len(), tr!("selected", "seçili")),
                    );
                    if ui
                        .button(tr!("Ping selection", "Seçililere ping"))
                        .clicked()
                    {
                        command = Some(Command::Run(Action::Ping, self.selected.clone()));
                    }
                    if ui
                        .button(tr!("Scan ports", "Port tara"))
                        .on_hover_text(tr!(
                            "Scan well-known TCP ports on selected devices",
                            "Seçili cihazlarda bilindik TCP portlarını tara"
                        ))
                        .clicked()
                    {
                        command = Some(Command::ScanPortsBulk(self.selected.clone()));
                    }
                    let button = ui.button(tr!("Actions ▾", "İşlemler ▾"));
                    menu::popup_menu(&button).show(|ui| {
                        for a in [Action::Wake, Action::Folder, Action::Rdp, Action::Vnc] {
                            if menu::plain_row(
                                ui,
                                a.label(),
                                Mark::Action(match a {
                                    Action::Folder => menu::Symbol::Folder,
                                    Action::Rdp | Action::Vnc => menu::Symbol::View,
                                    _ => menu::Symbol::Connect,
                                }),
                            ) {
                                command = Some(Command::Run(a, self.selected.clone()));
                                ui.close();
                            }
                        }
                        if menu::plain_row(
                            ui,
                            tr!("Tag, note or type", "Etiket, not veya tür"),
                            Mark::Action(menu::Symbol::Edit),
                        ) {
                            self.page = Page::Annotate(String::new(), String::new(), None);
                            ui.close();
                        }
                    });
                    if ui
                        .small_button(tr!("Clear selection", "Seçimi kaldır"))
                        .clicked()
                    {
                        self.selected.clear();
                    }
                }
            });
        }
        if self.visible.is_empty() {
            ui.add_space(20.);
            ui.label(if self.inventory.devices.is_empty() {
                tr!(
                    "Use Scan to find local devices and match them with Windows records.",
                    "Yerel cihazları bulup Windows kayıtlarıyla eşleştirmek için Tara’ya basın."
                )
            } else {
                tr!("No matches", "Eşleşen kayıt yok")
            });
        } else {
            self.table(ui, &mut command);
        }
        if let Some(cmd) = command {
            self.command(ui, cmd);
        }
    }

    fn table(&mut self, ui: &mut Ui, command: &mut Option<Command>) {
        let headings = [
            "Hostname",
            "MAC",
            "IP",
            "●",
            tr!("Ports", "Portlar"),
            tr!("Last seen", "Son görülme"),
        ];
        let extra = (ui.available_width() - 880.).max(0.);
        let widths = [
            extra.mul_add(0.34, 145.),
            extra.mul_add(0.13, 133.),
            extra.mul_add(0.13, 149.),
            32.,
            extra.mul_add(0.28, 112.),
            extra.mul_add(0.12, 135.),
        ];
        let mut sort = None;
        let mut toggle = None;
        let devices = &self.inventory.devices;
        ui.spacing_mut().item_spacing = vec2(4., 0.);
        ui.spacing_mut().interact_size.y = 24.;
        ScrollArea::horizontal()
            .id_salt("network_columns")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let width = widths.iter().sum::<f32>() + ACTION_WIDTH + 70.;
                ui.set_min_width(width);
                ui.painter().rect_filled(
                    egui::Rect::from_min_size(ui.cursor().min, vec2(width, 30.)),
                    5.,
                    egui::Color32::from_rgb(231, 237, 244),
                );
                ui.horizontal(|ui| {
                    ui.add_space(7.);
                    let mut all = self.selected.len() == self.visible.len();
                    if ui.check(&mut all, "").changed() {
                        self.selected.clear();
                        if all {
                            self.selected
                                .extend(self.visible.iter().map(|i| devices[*i].id));
                        }
                    }
                    for (i, head) in headings.iter().enumerate() {
                        let arrow = if self.sort.column != i {
                            ""
                        } else if self.sort.reverse {
                            " ↓"
                        } else {
                            " ↑"
                        };
                        let (r, hit) =
                            ui.allocate_exact_size(vec2(widths[i], 30.), egui::Sense::click());
                        let color = if self.sort.column == i || hit.hovered() {
                            BLUE
                        } else {
                            INK
                        };
                        if hit.hovered() {
                            ui.painter().rect_filled(r, 5., SELECTED);
                        }
                        ui.painter().with_clip_rect(r).text(
                            if i==3 {r.center()}else{r.left_center()},
                            if i==3 {egui::Align2::CENTER_CENTER}else{egui::Align2::LEFT_CENTER},
                            format!("{head}{arrow}"),
                            egui::FontId::proportional(13.),
                            color,
                        );
                        let hit=if i==3{hit.on_hover_text(tr!("Status · Sort","Duruma göre sırala"))}else{hit};
                        if hit
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            sort = Some(i);
                        }
                        if i == 3 {
                            cell(ui, ACTION_WIDTH, tr!("Actions", "İşlemler"), MUTED);
                        }
                    }
                });
                ScrollArea::vertical()
                    .id_salt(("network_rows", self.inventory.org.id))
                    .auto_shrink([false, false])
                    .show_rows(ui, 36., self.visible.len(), |ui, range| {
                        for n in range {
                            let index = self.visible[n];
                            let d = &devices[index];
                            let mut checked = self.selected.contains(&d.id);
                            let rect = egui::Rect::from_min_size(ui.cursor().min, vec2(width, 36.));
                            let hover = ui.rect_contains_pointer(rect);
                            let color = if checked {
                                SELECTED
                            } else if hover {
                                HOVER
                            } else {
                                Color32::WHITE
                            };
                            ui.painter().rect_filled(rect, 0., color);
                            ui.painter().hline(
                                rect.x_range(),
                                rect.bottom() - 0.5,
                                egui::Stroke::new(1., EDGE),
                            );
                            if checked {
                                ui.painter().vline(
                                    rect.left() + 1.5,
                                    rect.y_range(),
                                    egui::Stroke::new(3., BLUE),
                                );
                            }
                            ui.push_id(d.id, |ui| {
                                ui.allocate_ui_with_layout(
                                    vec2(width, 36.),
                                    egui::Layout::left_to_right(egui::Align::Center),
                                    |ui| {
                                        ui.add_space(7.);
                                        if ui.check(&mut checked, "").changed() {
                                            if checked {
                                                self.selected.insert(d.id);
                                            } else {
                                                self.selected.remove(&d.id);
                                            }
                                        }
                                        let name=d.label();
                                        let text = if d.new {format!("• {name}")} else {name.to_owned()};
                                        let link = ui.allocate_ui_with_layout(vec2(widths[0],26.),egui::Layout::left_to_right(egui::Align::Center),|ui|{
                                            ui.set_width(widths[0]);
                                            appearance::device_icon(ui,d.category());
                                            ui.add(Label::new(RichText::new(text).color(BLUE)).truncate().sense(egui::Sense::click()))
                                        }).inner.on_hover_text(format!("{name}\n{}\n{}\n{}",d.name,d.description,d.tags)).on_hover_cursor(egui::CursorIcon::PointingHand);
                                        if link.clicked(){*command=Some(Command::Open(index));}
                                        menu::context_menu(&link, |ui| more(ui, index, command, d));
                                        if self.children.contains(&index) {
                                            cell(ui,widths[1],"↳",MUTED);
                                        }else if d.mac_review.is_empty(){
                                            cell(ui,widths[1],&d.mac,MUTED);
                                        }else{
                                            cell(ui,widths[1],&d.mac_review,state_color(State::Review));
                                        }
                                        if let Some(n)=self.groups.get(&index).filter(|_|self.filter!=REPLIES) {
                                            ui.allocate_ui_with_layout(vec2(widths[2],26.),egui::Layout::left_to_right(egui::Align::Center),|ui|{
                                                ui.set_width(widths[2]);
                                                ui.label(&d.ip);
                                                let expanded=self.expanded.contains(d.group_mac());
                                                if ui.small_button(if expanded{"−".into()}else{format!("+{}",n-1)})
                                                    .on_hover_text(tr!("Toggle other IPs for this MAC","Bu MAC’e bağlı diğer IP’leri göster veya gizle")).clicked(){
                                                    toggle=Some(d.group_mac().to_owned());
                                                }
                                            });
                                        }else{cell(ui,widths[2],&d.ip,INK);}
                                        appearance::status(ui,widths[3],d);
                                        row_actions(ui,index,d,command);
                                        if super::ports::report_link(ui,widths[4],d){
                                            *command=Some(Command::Report(index));
                                        }
                                        cell(ui,widths[5],&d.seen,MUTED);
                                    },
                                );
                            });
                        }
                    });
            });
        if let Some(mac) = toggle {
            if !self.expanded.remove(&mac) {
                self.expanded.insert(mac);
            }
            self.refresh();
        }
        if let Some(col) = sort {
            self.sort.reverse = self.sort.column == col && !self.sort.reverse;
            self.sort.column = col;
            self.refresh();
        }
    }

    fn command(&mut self, ui: &Ui, cmd: Command) {
        let org = self.inventory.org.clone();
        self.notice.clear();
        self.failed = false;
        match cmd {
            Command::Activity => {
                let ids = self
                    .inventory
                    .devices
                    .iter()
                    .enumerate()
                    .map(|(i, d)| (d.id, i))
                    .collect();
                self.start(ui.ctx(), move |db, _, _| {
                    Ok(Update::Show(Page::Activity(super::insight::activity(
                        db, org.id, &ids,
                    )?)))
                });
            }
            Command::Idle => {
                self.start(ui.ctx(), move |_, stop, _| {
                    Ok(Update::Show(Page::Idle(super::idle::Settings::load(
                        &org, stop,
                    )?)))
                });
            }
            Command::LocalPorts(query, mode) => {
                self.start(ui.ctx(), move |db, stop, progress| {
                    progress(tr!("Reading local ports…", "Yerel portlar okunuyor…").into());
                    let mut data = super::ports::read(query, stop, store::now(db)?)?;
                    if let Some(mode) = mode {
                        data.mode = mode;
                    }
                    Ok(Update::Show(Page::Ports(Box::new(data))))
                });
            }
            Command::Ssh(i) => {
                match org
                    .ranges()
                    .and_then(|ranges| self.inventory.devices[i].address(&ranges))
                {
                    Ok((ip, _)) => {
                        self.connections
                            .push_back((super::Connection::Ssh, ip.to_string()));
                        ui.ctx().request_repaint();
                    }
                    Err(message) => {
                        self.failed = true;
                        self.notice = message;
                    }
                }
            }
            Command::TestConnection(i, service) => {
                let device = self.inventory.devices[i].clone();
                self.start(ui.ctx(), move |db, stop, progress| {
                    progress(format!(
                        "{} · {} · {}",
                        device.ip,
                        service.label(),
                        tr!("Testing connection…", "Bağlantı deneniyor…")
                    ));
                    service.check(db, org, device, stop)
                });
            }
            Command::ScanDevicePorts(i, stay_on_list) => {
                let device = self.inventory.devices[i].clone();
                self.start(ui.ctx(), move |db, stop, progress| {
                    super::ports::scan::scan_device(db, org, device, stay_on_list, stop, progress)
                });
            }
            Command::ScanPortsBulk(ids) => {
                if ids.is_empty() {
                    self.notice = tr!("No devices to scan", "Taranacak cihaz yok").into();
                } else {
                    self.start(ui.ctx(), move |db, stop, progress| {
                        super::ports::scan::scan_devices(db, &org, &ids, stop, progress)
                    });
                }
            }
            Command::ScanPortsRange(text) => {
                let interval = match org
                    .ranges()
                    .and_then(|ranges| super::scope::Interval::parse(&text, &ranges))
                {
                    Ok(Some(value)) => value,
                    Ok(None) => {
                        self.failed = true;
                        self.notice = tr!(
                            "Enter an IP or range inside this organization's block.",
                            "Kurumun ağ bloğu içinde bir IP veya aralık girin."
                        )
                        .into();
                        return;
                    }
                    Err(e) => {
                        self.failed = true;
                        self.notice = e;
                        return;
                    }
                };
                self.interval_text.clone_from(&text);
                self.start(ui.ctx(), move |db, stop, progress| {
                    super::ports::scan::scan_range(db, &org, interval, &text, stop, progress)
                });
            }
            Command::Open(i) | Command::Report(i) => {
                let id = self.inventory.devices[i].id;
                self.start(ui.ctx(), move |db, _, _| {
                    Ok(Update::Popup(i, store::history(db, org.id, id)?))
                });
            }
            Command::Edit(i) => self.page = Page::Edit(Box::new(self.inventory.devices[i].clone())),
            Command::Run(a, ids) => {
                if ids.is_empty() {
                    self.notice = tr!("No devices selected", "Cihaz seçilmedi").into();
                } else if ids.len() == 1 && a != Action::Wake {
                    self.run(ui, a, ids);
                } else {
                    self.page = Page::Confirm(a, ids);
                }
            }
            Command::Kit => {
                self.start(ui.ctx(), |_, stop, _| {
                    let kit = super::kit::load(stop);
                    store::check_cancel(stop)?;
                    Ok(Update::Show(Page::Kit(Box::new(kit))))
                });
            }
            Command::Scan => {
                let interval = match org
                    .ranges()
                    .and_then(|ranges| super::scope::Interval::parse(&self.interval_text, &ranges))
                {
                    Ok(value) => value,
                    Err(e) => {
                        self.failed = true;
                        self.notice = e;
                        return;
                    }
                };
                self.query.clear();
                self.filter = 0;
                self.selected.clear();
                self.refresh();
                let text = self.interval_text.clone();
                let scan_ports = self.port_scan == super::PortScanMode::IncludePorts;
                self.start(ui.ctx(), move |db, stop, progress| {
                    super::local::scan(db, &org, interval, &text, scan_ports, stop, progress)
                });
            }
            Command::ConfirmKind(index) => {
                let mut device = self.inventory.devices[index].clone();
                if let Some((kind, reason)) = device.suggestion.take() {
                    device.kind = kind;
                    self.start(ui.ctx(), move |db, stop, _| {
                        let stamp = store::now(db)?;
                        let note = format!(
                            "{} · {} · {}",
                            device.ip,
                            tr!("Type confirmed", "Tür onaylandı"),
                            kind.label()
                        );
                        let batch = store::Batch {
                            org,
                            stamp,
                            changes: vec![store::Change {
                                device,
                                events: vec![format!("{note} · {reason}")],
                            }],
                        };
                        Ok(Update::Loaded(store::commit(db, batch, stop)?, note))
                    });
                }
            }
            Command::Acknowledge => {
                let ids = self
                    .visible
                    .iter()
                    .map(|i| self.inventory.devices[*i].id)
                    .collect::<HashSet<_>>();
                self.start(ui.ctx(), move |db, stop, _| {
                    let changes = store::load(db, org.id)?
                        .devices
                        .into_iter()
                        .filter(|d| ids.contains(&d.id) && d.new)
                        .map(|mut device| {
                            device.new = false;
                            store::Change {
                                device,
                                events: Vec::new(),
                            }
                        })
                        .collect();
                    let batch = store::Batch {
                        org,
                        changes,
                        stamp: store::now(db)?,
                    };
                    Ok(Update::Loaded(
                        store::commit(db, batch, stop)?,
                        tr!("Marked as read", "Okundu işaretlendi").into(),
                    ))
                });
            }
            Command::Import => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("CSV", &["csv"])
                    .pick_file()
                {
                    self.start(ui.ctx(), move |db, stop, progress| {
                        progress(format!("CSV · {}", org.name));
                        let inv = store::load(db, org.id)?;
                        if inv.org.id != org.id || inv.org.revision != org.revision {
                            return Err(tr!("Reload inventory", "Envanteri yenileyin").into());
                        }
                        let file = std::fs::File::open(path).map_err(store::error)?;
                        let preview = report::parse(file, &inv, &store::now(db)?, stop)?;
                        Ok(Update::Show(Page::Import(Box::new(preview), false, false)))
                    });
                }
            }
        }
    }

    fn run(&mut self, ui: &Ui, action: Action, ids: HashSet<i64>) {
        let org = self.inventory.org.clone();
        if let Some(kind) = action.desktop() {
            let destinations = org.ranges().and_then(|ranges| {
                self.inventory
                    .devices
                    .iter()
                    .filter(|d| ids.contains(&d.id))
                    .map(|d| {
                        d.address(&ranges)
                            .map(|(ip, _)| (super::Connection::Desktop(kind), ip.to_string()))
                    })
                    .collect::<super::Result<Vec<_>>>()
            });
            match destinations {
                Ok(targets) if targets.len() == ids.len() => {
                    self.connections.extend(targets);
                    ui.ctx().request_repaint();
                }
                _ => {
                    self.failed = true;
                    self.notice =
                        tr!("Check device addresses", "Cihaz adreslerini kontrol edin").into();
                }
            }
            return;
        }
        self.start(ui.ctx(), move |db, stop, progress| {
            let msg = actions::run(db, &org, &ids, action, stop, progress)?;
            Ok(Update::Loaded(store::load(db, org.id)?, msg))
        });
    }

    fn form(&mut self, ui: &mut Ui, page: Page) -> Page {
        ui.set_max_width(ui.available_width().min(820.));
        match page {
            Page::Idle(mut settings) => {
                if settings.show(ui, &self.inventory.org) {
                    let mut org = self.inventory.org.clone();
                    org.idle_minutes = settings.minutes;
                    org.idle_days = settings.days;
                    if settings.minutes == 0 && settings.days == 0 {
                        org.profile.clear();
                    } else {
                        org.profile.clone_from(&settings.profile);
                    }
                    self.next_idle = None;
                    self.start(ui.ctx(), move |db, _, _| {
                        Ok(Update::Loaded(
                            store::save_org(db, org)?,
                            tr!("Background settings saved", "Arka plan ayarları kaydedildi")
                                .into(),
                        ))
                    });
                }
                Page::Idle(settings)
            }
            Page::Activity(events) => {
                if let Some(index) = super::insight::timeline(ui, &events, &self.inventory.devices)
                {
                    self.command(ui, Command::Open(index));
                }
                Page::Activity(events)
            }
            Page::Kit(mut tools) => {
                if tools.show(ui) {
                    self.command(ui, Command::Kit);
                }
                if let Some(request) = tools.connection.take() {
                    self.connections.push_back(request);
                    ui.ctx().request_repaint();
                }
                Page::Kit(tools)
            }
            Page::List => Page::List,
            Page::Ports(mut ports) => {
                if ports.show(ui) {
                    self.command(
                        ui,
                        Command::LocalPorts(ports.query.clone(), Some(ports.mode)),
                    );
                }
                Page::Ports(ports)
            }
            Page::Organization(mut o) => {
                ui.heading(tr!("Organization", "Kurum bilgileri"));
                field(ui, tr!("Name", "Kurum adı"), &mut o.name, "");
                field(ui, tr!("Description", "Açıklama"), &mut o.description, "");
                ui.horizontal_wrapped(|ui| {
                    if ui.button(tr!("Find my network", "Ağımı bul")).clicked() {
                        self.start(ui.ctx(), |_, stop, _| {
                            super::local::adapters(stop).map(Update::Adapters)
                        });
                    }
                    if self.adapters.is_empty() {
                        ui.weak(tr!(
                            "Choose an adapter or type the block below.",
                            "Bağlı ağı seçin veya aşağıya ağ bloğu girin."
                        ));
                    }
                    for (name, block) in &self.adapters {
                        if ui.button(format!("{name}  ·  {block}")).clicked()
                            && !o.blocks.split([',', ';', ' ']).any(|v| v == block)
                        {
                            if !o.blocks.trim().is_empty() {
                                o.blocks.push_str(", ");
                            }
                            o.blocks.push_str(block);
                        }
                    }
                });
                field(
                    ui,
                    tr!("Private IPv4 blocks", "Özel IPv4 blokları"),
                    &mut o.blocks,
                    "192.168.1.0/24, 10.1.0.0/16",
                );
                field(
                    ui,
                    tr!("Gateway", "Ağ geçidi"),
                    &mut o.gateway,
                    "192.168.1.1",
                );
                field(ui, "DNS", &mut o.dns, "192.168.1.1, 192.168.1.2");
                ui.label(tr!(
                    "Use commas between addresses. Include only networks you administer.",
                    "Adresleri virgülle ayırın. Yalnızca yönettiğiniz ağları ekleyin."
                ));
                if primary(ui, tr!("Save organization", "Kurumu kaydet")) {
                    let org = (*o).clone();
                    self.start(ui.ctx(), move |db, _, _| {
                        Ok(Update::Loaded(
                            store::save_org(db, org)?,
                            tr!("Saved", "Kaydedildi").into(),
                        ))
                    });
                }
                Page::Organization(o)
            }
            Page::Edit(mut d) => {
                ui.heading(tr!("Device information", "Cihaz bilgileri"));
                if !d.hostname.is_empty() {
                    ui.label(format!("Hostname   {}", d.hostname));
                }
                field(ui, tr!("Display name", "Kayıt adı"), &mut d.name, "");
                field(ui, "IPv4", &mut d.ip, "192.168.1.20");
                field(ui, "MAC", &mut d.mac, "02:00:00:00:00:01");
                field(ui, tr!("Vendor", "Üretici"), &mut d.vendor, "");
                field(
                    ui,
                    tr!("Operating system", "İşletim sistemi"),
                    &mut d.os,
                    "",
                );
                if !d.mac_review.is_empty() {
                    ui.colored_label(
                        state_color(State::Review),
                        format!(
                            "{}  {}",
                            tr!(
                                "Verify the observed MAC before changing the saved address.",
                                "Kayıtlı adresi değiştirmeden önce gözlemlenen MAC’i doğrulayın."
                            ),
                            d.mac_review
                        ),
                    );
                }
                ui.horizontal_wrapped(|ui| {
                    kind(ui, &mut d.kind);
                    crate::ui_style::controls::Choice::from_id_salt("status")
                        .selected_text(d.state.label())
                        .show_ui(ui, |ui| {
                            for s in State::ALL {
                                ui.selectable_value(&mut d.state, s, s.label());
                            }
                        });
                    ui.check(
                        &mut d.wol,
                        tr!("Include in group wake", "Toplu uyandırmaya dahil et"),
                    );
                });
                field(
                    ui,
                    tr!("Tags", "Etiketler"),
                    &mut d.tags,
                    tr!("Office, accounting", "Ofis, muhasebe"),
                );
                field(ui, tr!("Description", "Açıklama"), &mut d.description, "");
                ui.label(tr!("Notes", "Notlar"));
                // Leave room for the save action and the card's bottom padding.
                let room = ui.clip_rect().bottom() - ui.next_widget_position().y;
                let note_rows = if room < 122. {
                    2
                } else if room < 142. {
                    3
                } else {
                    4
                };
                ui.add(
                    TextEdit::multiline(&mut d.notes)
                        .desired_width(f32::INFINITY)
                        .desired_rows(note_rows),
                );
                if primary(ui, tr!("Save device", "Cihazı kaydet")) {
                    let org = self.inventory.org.clone();
                    let mut device = (*d).clone();
                    self.start(ui.ctx(), move |db, stop, _| {
                        let inv = store::load(db, org.id)?;
                        let old = inv.devices.iter().find(|p| p.id == device.id);
                        device.validate(&org.ranges()?)?;
                        if old.is_some_and(|p| p.ip != device.ip || p.mac != device.mac) {
                            device.mac_review.clear();
                        }
                        if old.is_some_and(|p| p.state != device.state) {
                            device.latency = None;
                        }
                        if old.is_some_and(|p| p.ip != device.ip && p.state == device.state) {
                            device.state = State::Review;
                        }
                        let stamp = store::now(db)?;
                        let mut change = store::Change::new(old, device, &stamp);
                        if change.events.is_empty() {
                            change.events.push(tr!("Edited", "Düzenlendi").into());
                        }
                        let batch = store::Batch {
                            org,
                            changes: vec![change],
                            stamp,
                        };
                        Ok(Update::Loaded(
                            store::commit(db, batch, stop)?,
                            tr!("Saved", "Kaydedildi").into(),
                        ))
                    });
                }
                Page::Edit(d)
            }
            Page::Confirm(a, ids) => {
                ui.heading(format!(
                    "{} · {} {}",
                    a.label(),
                    ids.len(),
                    tr!("devices", "cihaz")
                ));
                ui.label(tr!(
                    "Verify the active network and organization before continuing.",
                    "Devam etmeden önce bağlı olduğunuz ağı ve kurumu doğrulayın."
                ));
                if a == Action::Wake {
                    ui.label(tr!("Wake-on-LAN must be enabled on the computer. A ping check follows after 20 seconds.","Bilgisayarda Wake-on-LAN açık olmalı. Uyandırma paketi gönderildikten 20 saniye sonra ping ile kontrol edilir."));
                }
                if a == Action::Folder {
                    ui.label(tr!(
                        "Windows opens a window for each address.",
                        "Windows her adres için bir pencere açar."
                    ));
                }
                if a.desktop().is_some() {
                    ui.label(tr!(
                        "Connections open in application tabs.",
                        "Bağlantılar uygulama içinde ayrı sekmelerde açılır."
                    ));
                }
                let targets = self
                    .inventory
                    .devices
                    .iter()
                    .filter(|d| ids.contains(&d.id))
                    .collect::<Vec<_>>();
                ScrollArea::vertical().max_height(240.).show_rows(
                    ui,
                    22.,
                    targets.len(),
                    |ui, range| {
                        for d in &targets[range] {
                            ui.label(format!("{}   {}   {}", d.ip, d.label(), d.mac));
                        }
                    },
                );
                let mut eligible = targets.len();
                if a == Action::Wake {
                    let ranges = self.inventory.org.ranges().unwrap_or_default();
                    eligible = targets
                        .iter()
                        .filter(|d| {
                            d.address(&ranges).is_ok_and(|(_, b)| {
                                actions::wake_target(d, b.wol_destination(), targets.len() > 1)
                                    .is_ok()
                            })
                        })
                        .count();
                    if eligible < targets.len() {
                        ui.colored_label(state_color(State::Review),tr!("Verify MAC addresses. For bulk wake, enable group wake on the device.","MAC adreslerini doğrulayın. Birden fazla cihaz için toplu uyandırmayı etkinleştirin."));
                        if targets.len() == 1
                            && ui.button(tr!("Edit device", "Cihazı düzenle")).clicked()
                        {
                            return Page::Edit(Box::new(targets[0].clone()));
                        }
                    }
                }
                if crate::ui_style::fluent::primary(
                    ui,
                    if a == Action::Wake {
                        a.label()
                    } else {
                        tr!("Start", "Başlat")
                    },
                    eligible > 0,
                    false,
                ) {
                    self.run(ui, a, ids.clone());
                    if a.desktop().is_some() {
                        return Page::List;
                    }
                }
                Page::Confirm(a, ids)
            }
            Page::Annotate(mut tags, mut note, mut category) => {
                ui.heading(format!(
                    "{} · {}",
                    tr!("Edit selection", "Seçimi düzenle"),
                    self.selected.len()
                ));
                field(ui, tr!("Append tags", "Etiket ekle"), &mut tags, "");
                ui.label(tr!("Append note", "Not ekle"));
                ui.text_edit_multiline(&mut note);
                let mut enabled = category.is_some();
                ui.check(&mut enabled, tr!("Change type", "Türü değiştir"));
                if enabled {
                    kind(ui, category.get_or_insert(Kind::Other));
                } else {
                    category = None;
                }
                if (!tags.trim().is_empty() || !note.trim().is_empty() || enabled)
                    && primary(ui, tr!("Apply", "Uygula"))
                {
                    let org = self.inventory.org.clone();
                    let ids = self.selected.clone();
                    let (tags, note) = (tags.clone(), note.clone());
                    self.start(ui.ctx(), move |db, stop, _| {
                        let mut changes = Vec::new();
                        for mut d in store::load(db, org.id)?
                            .devices
                            .into_iter()
                            .filter(|d| ids.contains(&d.id))
                        {
                            for (field, add, sep) in
                                [(&mut d.tags, &tags, ", "), (&mut d.notes, &note, "\n")]
                            {
                                if !add.trim().is_empty() {
                                    if !field.is_empty() {
                                        field.push_str(sep);
                                    }
                                    field.push_str(add.trim());
                                }
                            }
                            if let Some(k) = category {
                                d.kind = k;
                            }
                            changes.push(store::Change {
                                device: d,
                                events: vec![tr!("Batch edit", "Toplu düzenleme").into()],
                            });
                        }
                        let batch = store::Batch {
                            org,
                            changes,
                            stamp: store::now(db)?,
                        };
                        Ok(Update::Loaded(
                            store::commit(db, batch, stop)?,
                            tr!("Saved", "Kaydedildi").into(),
                        ))
                    });
                }
                Page::Annotate(tags, note, category)
            }
            Page::Import(preview, mut only_new, mut full) => {
                ui.heading(tr!("Review CSV", "CSV önizlemesi"));
                ui.label(format!(
                    "{}  {}   ·   {}  {}   ·   {}  {}   ·   {}  {}",
                    tr!("New", "Yeni"),
                    preview.added,
                    tr!("Existing", "Mevcut"),
                    preview.updated,
                    tr!("IP changes", "IP değişikliği"),
                    preview.moved,
                    tr!("Service results", "Servis sonucu"),
                    preview.services
                ));
                ui.check(
                    &mut only_new,
                    tr!("Only add new devices", "Yalnızca yeni cihazları ekle"),
                );
                if only_new {
                    full = false;
                } else {
                    ui.check(
                        &mut full,
                        format!(
                            "{} ({})",
                            tr!(
                                "Complete list · mark absent devices offline",
                                "Tam kurum listesi · eksikleri çevrimdışı işaretle"
                            ),
                            preview.missing.len()
                        ),
                    );
                }
                let rows = &preview.batch.changes;
                ScrollArea::vertical().max_height(260.).show_rows(
                    ui,
                    22.,
                    rows.len(),
                    |ui, range| {
                        for c in &rows[range] {
                            let d = &c.device;
                            let action = if d.id == 0 {
                                tr!("New", "Yeni")
                            } else if only_new {
                                tr!("Skip", "Atla")
                            } else {
                                tr!("Update", "Güncelle")
                            };
                            ui.add(
                                Label::new(format!(
                                    "{action}     {}     {}     {}     {}",
                                    d.ip,
                                    d.name,
                                    d.mac,
                                    d.state.label()
                                ))
                                .truncate(),
                            );
                        }
                    },
                );
                if primary(ui, tr!("Import into this organization", "Bu kuruma aktar")) {
                    let batch = preview.finish(only_new, full);
                    self.start(ui.ctx(), move |db, stop, _| {
                        Ok(Update::Loaded(
                            store::commit(db, batch, stop)?,
                            tr!("Report imported", "Rapor aktarıldı").into(),
                        ))
                    });
                    return Page::List;
                }
                Page::Import(preview, only_new, full)
            }
            Page::Details(index, events, mut tab) => {
                let d = &self.inventory.devices[index];
                let o = &self.inventory.org;
                let mut cmd = None;
                ui.horizontal_wrapped(|ui| {
                    ui.heading(format!("{}  ·  {}", d.label(), d.ip));
                    ui.colored_label(state_color(d.status()), d.status().label());
                    if ui.button(tr!("Edit", "Düzenle")).clicked() {
                        cmd = Some(Command::Edit(index));
                    }
                    for a in [
                        Action::Ping,
                        Action::Monitor,
                        Action::Wake,
                        Action::Folder,
                        Action::Rdp,
                        Action::Vnc,
                    ] {
                        if ui.button(a.label()).clicked() {
                            cmd = Some(Command::Run(a, HashSet::from([d.id])));
                        }
                    }
                    if ui.button("SSH").clicked() {
                        cmd = Some(Command::Ssh(index));
                    }
                });
                if !d.mac_review.is_empty() {
                    ui.colored_label(
                        state_color(State::Review),
                        format!(
                            "{}  {}",
                            tr!("Verify MAC · Observed", "MAC kontrolü · Gözlemlenen"),
                            d.mac_review
                        ),
                    );
                }
                ui.horizontal_wrapped(|ui| {
                    for (i, label) in [
                        tr!("Overview", "Genel"),
                        tr!("Network", "Ağ"),
                        tr!("Ports", "Portlar"),
                        tr!("History", "Geçmiş"),
                        tr!("Notes", "Notlar"),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        ui.selectable_value(&mut tab, i, label);
                    }
                });
                ui.separator();
                match tab {
                    0 => {
                        if super::insight::details(ui, d) {
                            cmd = Some(Command::ConfirmKind(index));
                        }
                        facts(
                            ui,
                            &[
                                ("Hostname", &d.hostname),
                                (tr!("Display name", "Kayıt adı"), &d.name),
                                ("MAC", &d.mac),
                                (tr!("Vendor", "Üretici"), &d.vendor),
                                (tr!("OS", "İşletim sistemi"), &d.os),
                                (tr!("First recorded", "İlk kayıt"), &d.first),
                                (tr!("Last seen", "Son görülme"), &d.seen),
                                (tr!("Last check", "Son kontrol"), &d.checked),
                                ("Ping", d.latency.as_deref().unwrap_or_default()),
                                (
                                    "Wake-on-LAN",
                                    if d.wol {
                                        tr!("Yes", "Evet")
                                    } else {
                                        tr!("No", "Hayır")
                                    },
                                ),
                            ],
                        );
                    }
                    1 => {
                        facts(
                            ui,
                            &[
                                ("IP", &d.ip),
                                ("MAC", &d.mac),
                                (tr!("Blocks", "Ağ blokları"), &o.blocks),
                                (tr!("Gateway", "Ağ geçidi"), &o.gateway),
                                ("DNS", &o.dns),
                            ],
                        );
                        ui.strong(tr!("IP history", "IP geçmişi"));
                        for (date, e) in &events {
                            if e.starts_with("IP ") {
                                ui.label(format!("{date}  ·  {e}"));
                            }
                        }
                    }
                    2 => {
                        if let Some(action) = super::ports::report(ui, d) {
                            cmd = Some(match action {
                                super::ports::PortAction::Shortcut(service) => {
                                    Command::TestConnection(index, service)
                                }
                                super::ports::PortAction::ScanWellKnown => {
                                    Command::ScanDevicePorts(index, false)
                                }
                            });
                        }
                    }
                    3 => {
                        ScrollArea::vertical().max_height(420.).show_rows(
                            ui,
                            24.,
                            events.len(),
                            |ui, range| {
                                for (date, e) in &events[range] {
                                    ui.add(Label::new(format!("{date}  ·  {e}")).truncate())
                                        .on_hover_text(e);
                                }
                            },
                        );
                    }
                    _ => facts(
                        ui,
                        &[
                            (tr!("Description", "Açıklama"), &d.description),
                            (tr!("Tags", "Etiketler"), &d.tags),
                            (tr!("Notes", "Notlar"), &d.notes),
                        ],
                    ),
                }
                if let Some(c) = cmd {
                    self.command(ui, c);
                    if !matches!(self.page, Page::List) {
                        return std::mem::take(&mut self.page);
                    }
                }
                Page::Details(index, events, tab)
            }
        }
    }

    fn draw_popup(&mut self, ui: &Ui) {
        let Some((index, ref events)) = self.popup else {
            return;
        };
        if index >= self.inventory.devices.len() {
            self.popup = None;
            return;
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.popup = None;
            return;
        }
        let d = self.inventory.devices[index].clone();
        let events = events.clone();
        let mut close = false;
        let mut cmd = None;
        egui::Window::new("device_popup")
            .id(egui::Id::new(("network_device_popup", d.id)))
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, vec2(0., 0.))
            .fixed_size(vec2(520., 0.))
            .frame(
                egui::Frame::window(ui.style())
                    .fill(Color32::WHITE)
                    .inner_margin(16)
                    .corner_radius(10.)
                    .stroke(egui::Stroke::new(1., EDGE)),
            )
            .show(ui.ctx(), |ui| {
                crate::dialog::form(ui);
                ui.spacing_mut().item_spacing = vec2(8., 8.);
                ui.horizontal(|ui| {
                    appearance::device_icon(ui, d.category());
                    ui.heading(format!("{} · {}", d.label(), d.ip));
                    ui.colored_label(state_color(d.status()), d.status().label());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("×").clicked() {
                            close = true;
                        }
                        if ui.small_button(tr!("Edit", "Düzenle")).clicked() {
                            cmd = Some(Command::Edit(index));
                            close = true;
                        }
                    });
                });
                ui.horizontal_wrapped(|ui| {
                    if action_btn(
                        ui,
                        "RDP",
                        has_open_tcp(&d, 3389),
                        tr!("Remote desktop (3389/TCP)", "Uzak masaüstü (3389/TCP)"),
                    ) {
                        cmd = Some(Command::Run(Action::Rdp, HashSet::from([d.id])));
                    }
                    if action_btn(
                        ui,
                        "VNC",
                        has_open_tcp(&d, 5900),
                        tr!("VNC (5900/TCP)", "VNC (5900/TCP)"),
                    ) {
                        cmd = Some(Command::Run(Action::Vnc, HashSet::from([d.id])));
                    }
                    if action_btn(
                        ui,
                        "SSH",
                        has_open_tcp(&d, 22),
                        tr!("SSH (22/TCP)", "SSH (22/TCP)"),
                    ) {
                        cmd = Some(Command::Ssh(index));
                    }
                    if action_btn(
                        ui,
                        tr!("Folder", "Ağ klasörü"),
                        has_open_tcp(&d, 445),
                        tr!("Shared folder (445/TCP)", "Ağ klasörü (445/TCP)"),
                    ) {
                        cmd = Some(Command::Run(Action::Folder, HashSet::from([d.id])));
                    }
                    if ui.small_button("Ping").clicked() {
                        cmd = Some(Command::Run(Action::Ping, HashSet::from([d.id])));
                    }
                    if ui.small_button(tr!("Wake", "Uyandır")).clicked() {
                        cmd = Some(Command::Run(Action::Wake, HashSet::from([d.id])));
                        close = true;
                    }
                });
                ui.separator();
                let mut info = Vec::new();
                if !d.mac.is_empty() {
                    info.push(("MAC", d.mac.as_str()));
                }
                if !d.seen.is_empty() {
                    info.push((tr!("Last seen", "Son görülme"), d.seen.as_str()));
                }
                if let Some(ms) = d.latency.as_deref() {
                    info.push(("Ping", ms));
                } else if !d.checked.is_empty() && d.status() != State::Online {
                    info.push(("Ping", tr!("No reply", "Yanıt yok")));
                }
                if !d.description.is_empty() {
                    info.push((tr!("Description", "Açıklama"), d.description.as_str()));
                }
                if !d.tags.is_empty() {
                    info.push((tr!("Tags", "Etiketler"), d.tags.as_str()));
                }
                if !d.notes.is_empty() {
                    info.push((tr!("Notes", "Notlar"), d.notes.as_str()));
                }
                if !info.is_empty() {
                    facts(ui, &info);
                    ui.separator();
                }
                ui.horizontal(|ui| {
                    ui.strong(format!(
                        "{} ({})",
                        tr!("Open ports", "Açık portlar"),
                        d.port_count()
                    ));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if primary(ui, tr!("Scan ports", "Portları tara")) {
                            cmd = Some(Command::ScanDevicePorts(index, false));
                        }
                    });
                });
                if d.active_ports.is_empty() {
                    ui.weak(tr!(
                        "No open ports recorded yet.",
                        "Henüz kayıtlı açık port yok."
                    ));
                } else {
                    ScrollArea::vertical()
                        .id_salt(("popup_ports", d.id))
                        .max_height(150.)
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing = vec2(6., 6.);
                            ui.horizontal_wrapped(|ui| {
                                for &(port, udp) in &d.active_ports {
                                    let proto = if udp { "UDP" } else { "TCP" };
                                    let label = match super::ports::service_name(port, udp) {
                                        Some(name) => format!("{port}/{proto} · {name}"),
                                        None => format!("{port}/{proto}"),
                                    };
                                    let galley = ui.painter().layout_no_wrap(
                                        label.clone(),
                                        egui::FontId::proportional(13.),
                                        OPEN_INK,
                                    );
                                    let (rect, resp) = ui.allocate_exact_size(
                                        galley.size() + vec2(16., 8.),
                                        egui::Sense::hover(),
                                    );
                                    ui.painter().rect(
                                        rect,
                                        5.,
                                        OPEN_FILL,
                                        egui::Stroke::new(1., OPEN_STROKE),
                                        egui::StrokeKind::Inside,
                                    );
                                    ui.painter()
                                        .galley(rect.min + vec2(8., 4.), galley, OPEN_INK);
                                    resp.on_hover_text(label);
                                }
                            });
                        });
                }
                if !events.is_empty() {
                    ui.separator();
                    egui::CollapsingHeader::new(format!(
                        "{} ({})",
                        tr!("History", "Geçmiş"),
                        events.len()
                    ))
                    .default_open(false)
                    .show(ui, |ui| {
                        ScrollArea::vertical()
                            .id_salt(("popup_history", d.id))
                            .max_height(120.)
                            .show_rows(ui, 20., events.len(), |ui, range| {
                                for (date, ev) in &events[range] {
                                    ui.add(
                                        Label::new(
                                            RichText::new(format!("{date} · {ev}"))
                                                .size(12.)
                                                .color(MUTED),
                                        )
                                        .truncate(),
                                    )
                                    .on_hover_text(ev);
                                }
                            });
                    });
                }
            });
        if close {
            self.popup = None;
        }
        if let Some(c) = cmd {
            self.command(ui, c);
        }
    }
}

fn facts(ui: &mut Ui, values: &[(&str, &str)]) {
    for (name, value) in values {
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                vec2(148., 22.),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_width(148.);
                    ui.colored_label(MUTED, *name);
                },
            );
            ui.label(display(value));
        });
    }
}
fn field(ui: &mut Ui, name: &str, value: &mut String, hint: &str) {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            vec2(138., 28.),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_width(138.);
                ui.colored_label(MUTED, name);
            },
        );
        ui.add(
            TextEdit::singleline(value)
                .margin(egui::Margin::symmetric(9, 5))
                .hint_text(hint)
                .desired_width(f32::INFINITY),
        );
    });
}
fn kind(ui: &mut Ui, value: &mut Kind) {
    crate::ui_style::controls::Choice::from_id_salt("kind")
        .selected_text(value.label())
        .show_ui(ui, |ui| {
            for k in Kind::ALL {
                ui.selectable_value(value, k, k.label());
            }
        });
}
