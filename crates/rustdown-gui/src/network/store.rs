use super::model::{Device, Inventory, Organization, Result, State, normalize};
use rusqlite::{Connection, TransactionBehavior, params};
use std::{
    collections::HashSet,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

pub(super) fn error(e: impl std::fmt::Display) -> String {
    e.to_string()
}

pub(super) fn connect(path: &Path) -> Result<Connection> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(error)?;
    }
    let db = Connection::open(path).map_err(error)?;
    db.execute_batch("PRAGMA foreign_keys=ON;
        CREATE TABLE IF NOT EXISTS org(id INTEGER PRIMARY KEY, name TEXT UNIQUE NOT NULL, data TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS device(id INTEGER PRIMARY KEY, org INTEGER NOT NULL REFERENCES org(id), data TEXT NOT NULL);
        CREATE INDEX IF NOT EXISTS devices_by_org ON device(org);
        CREATE TABLE IF NOT EXISTS history(id INTEGER PRIMARY KEY, device INTEGER NOT NULL REFERENCES device(id), stamp TEXT NOT NULL, event TEXT NOT NULL);
        CREATE INDEX IF NOT EXISTS events_by_device ON history(device,id);
        CREATE TABLE IF NOT EXISTS preference(slot INTEGER PRIMARY KEY, org INTEGER NOT NULL REFERENCES org(id));").map_err(error)?;
    Ok(db)
}

pub(super) fn now(db: &Connection) -> Result<String> {
    db.query_row("SELECT datetime('now','localtime')", [], |row| row.get(0))
        .map_err(error)
}

fn organization(db: &Connection, id: i64) -> Result<Organization> {
    let json: String = db
        .query_row("SELECT data FROM org WHERE id=?", [id], |r| r.get(0))
        .map_err(error)?;
    let mut org: Organization = serde_json::from_str(&json).map_err(error)?;
    org.id = id;
    Ok(org)
}

fn verify(db: &Connection, org: &Organization) -> Result<()> {
    if org.id == 0 || organization(db, org.id)?.revision != org.revision {
        Err(tr!(
            "Inventory changed. Reload before editing.",
            "Envanter değişti. Düzenlemeden önce yenileyin."
        )
        .into())
    } else {
        Ok(())
    }
}

pub(super) fn load(db: &Connection, id: i64) -> Result<Inventory> {
    let mut inv = Inventory::default();
    let mut q = db
        .prepare("SELECT id FROM org ORDER BY name")
        .map_err(error)?;
    for row in q.query_map([], |row| row.get(0)).map_err(error)? {
        inv.orgs.push(organization(db, row.map_err(error)?)?);
    }
    if inv.orgs.is_empty() {
        return if id == 0 {
            Ok(inv)
        } else {
            Err(tr!("Organization not found", "Kurum bulunamadı").into())
        };
    }
    let selected = if id == 0 {
        db.query_row(
            "SELECT COALESCE((SELECT org FROM preference WHERE slot=1),0)",
            [],
            |r| r.get(0),
        )
        .map_err(error)?
    } else {
        id
    };
    inv.org = if selected == 0 {
        inv.orgs[0].clone()
    } else {
        inv.orgs
            .iter()
            .find(|o| o.id == selected)
            .ok_or_else(|| tr!("Organization not found", "Kurum bulunamadı").to_owned())?
            .clone()
    };
    let now = super::epoch();
    let mut query = db
        .prepare("SELECT id,data,COALESCE(unixepoch(json_extract(data,'$.seen'),'utc') + 86400,0) FROM device WHERE org=?")
        .map_err(error)?;
    let mut rows = query.query([inv.org.id]).map_err(error)?;
    while let Some(row) = rows.next().map_err(error)? {
        let json: String = row.get(1).map_err(error)?;
        let mut d: Device = serde_json::from_str(&json).map_err(error)?;
        d.id = row.get(0).map_err(error)?;
        d.expires = row.get(2).map_err(error)?;
        d.stale = d.expires <= now || d.expires > now + 86400;
        d.index();
        inv.devices.push(d);
    }
    inv.devices
        .sort_by_key(|d| d.ip.parse::<std::net::Ipv4Addr>().ok());
    Ok(inv)
}

pub(super) fn select(db: &Connection, id: i64) -> Result<Inventory> {
    let inv = load(db, id)?;
    if id != 0 && inv.org.id == id {
        db.execute("INSERT OR REPLACE INTO preference VALUES (1,?)", [id])
            .map_err(error)?;
    }
    Ok(inv)
}

fn update(db: &Connection, org: &mut Organization) -> Result<()> {
    org.revision += 1;
    db.execute(
        "UPDATE org SET name=?,data=? WHERE id=?",
        params![
            normalize(&org.name),
            serde_json::to_string(org).map_err(error)?,
            org.id
        ],
    )
    .map_err(error)?;
    Ok(())
}

pub(super) fn save_org(db: &mut Connection, mut org: Organization) -> Result<Inventory> {
    let blocks = org.validate()?;
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(error)?;
    let key = normalize(&org.name);
    if tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM org WHERE name=? AND id!=?)",
            params![key, org.id],
            |r| r.get::<_, bool>(0),
        )
        .map_err(error)?
    {
        return Err(tr!("Name already used", "Bu kurum adı kullanılıyor").into());
    }
    if org.id == 0 {
        tx.execute("INSERT INTO org(name,data) VALUES (?, '{}')", [key])
            .map_err(error)?;
        org.id = tx.last_insert_rowid();
    } else {
        verify(&tx, &org)?;
        if organization(&tx, org.id)?.blocks != org.blocks {
            org.profile.clear();
            org.idle_minutes = 0;
            org.idle_days = 0;
            org.last_auto_epoch = 0;
            org.refreshed.clear();
            let last = org.last_range.clone();
            if org.remember(&last).is_err() {
                org.remember("")?;
            }
        }
        for d in load(&tx, org.id)?.devices {
            d.address(&blocks)?;
        }
    }
    update(&tx, &mut org)?;
    let inv = select(&tx, org.id)?;
    tx.commit().map_err(error)?;
    Ok(inv)
}

pub(super) fn history(db: &Connection, org: i64, id: i64) -> Result<Vec<(String, String)>> {
    let mut query=db.prepare("SELECT h.stamp,h.event FROM history h JOIN device d ON d.id=h.device WHERE d.org=? AND d.id=? ORDER BY h.id DESC").map_err(error)?;
    query
        .query_map([org, id], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(error)?
        .collect::<std::result::Result<_, _>>()
        .map_err(error)
}

pub(super) struct Change {
    pub device: Device,
    pub events: Vec<String>,
}

impl Change {
    pub fn new(old: Option<&Device>, mut d: Device, stamp: &str) -> Self {
        let mut events = Vec::new();
        if let Some(prev) = old {
            if prev.ip != d.ip || (!prev.mac.is_empty() && prev.mac != d.mac) {
                d.checks.clear();
                d.printer.clear();
            }
            if prev.ip != d.ip {
                if d.reply_at == prev.reply_at {
                    d.reply_at.clear();
                }
                events.push(format!("IP   {} → {}", prev.ip, d.ip));
                d.latency = None;
                if d.checked != stamp {
                    d.checked.clear();
                }
            }
            if prev.mac != d.mac {
                events.push(format!("MAC   {} → {}", prev.mac, d.mac));
            }
            if prev.state != d.state {
                events.push(format!("{} → {}", prev.state.label(), d.state.label()));
            }
        } else {
            d.new = true;
            stamp.clone_into(&mut d.first);
            events.push(format!("{} · {}", tr!("Added", "Eklendi"), d.ip));
        }
        if d.state == State::Online && old.is_none_or(|p| p.state != State::Online) {
            stamp.clone_into(&mut d.seen);
        }
        Self { device: d, events }
    }
}

pub(super) struct Batch {
    pub org: Organization,
    pub changes: Vec<Change>,
    pub stamp: String,
}

pub(super) fn check_cancel(stop: &AtomicBool) -> Result<()> {
    if stop.load(Ordering::Relaxed) {
        Err(tr!("Cancelled", "İptal edildi").into())
    } else {
        Ok(())
    }
}

pub(super) fn commit(
    db: &mut Connection,
    mut batch: Batch,
    stop: &AtomicBool,
) -> Result<Inventory> {
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(error)?;
    verify(&tx, &batch.org)?;
    let blocks = batch.org.ranges()?;
    let org = batch.org.id;
    let mut ips = HashSet::new();
    let mut macs = HashSet::new();
    let mut ids = HashSet::new();
    for Change { mut device, events } in batch.changes {
        check_cancel(stop)?;
        device.validate(&blocks)?;
        let data = serde_json::to_string(&device).map_err(error)?;
        let id = if device.id == 0 {
            tx.execute(
                "INSERT INTO device(org,data) VALUES (?,?)",
                params![org, data],
            )
            .map_err(error)?;
            tx.last_insert_rowid()
        } else {
            if !ids.insert(device.id)
                || tx
                    .execute(
                        "UPDATE device SET data=? WHERE id=? AND org=?",
                        params![data, device.id, org],
                    )
                    .map_err(error)?
                    != 1
            {
                return Err(tr!("Conflicting device", "Çakışan cihaz kaydı").into());
            }
            device.id
        };
        for event in events {
            let stamp = if device.checked.is_empty() || !event.starts_with("Ping ·") {
                &batch.stamp
            } else {
                &device.checked
            };
            tx.execute(
                "INSERT INTO history(device,stamp,event) VALUES (?,?,?)",
                params![id, stamp, event],
            )
            .map_err(error)?;
        }
    }
    update(&tx, &mut batch.org)?;
    let inv = load(&tx, org)?;
    for d in &inv.devices {
        if !ips.insert(&d.ip) || (!d.mac.is_empty() && !macs.insert(&d.mac)) {
            return Err(format!(
                "{} · {}",
                tr!("Duplicate IP or MAC", "IP veya MAC çakışıyor"),
                d.ip
            ));
        }
    }
    check_cancel(stop)?;
    tx.commit().map_err(error)?;
    Ok(inv)
}
