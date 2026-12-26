//! Connection troubleshooting for one built-in shortcut explicitly selected by the user.
use crate::network::{
    Update,
    model::{Device, Organization, Result, Service, ServiceState},
    store::{self, Batch, Change},
};
use std::{
    io::ErrorKind,
    net::{SocketAddr, TcpStream},
    sync::atomic::AtomicBool,
    time::Duration,
};

#[derive(Clone, Copy)]
pub(in crate::network) enum Shortcut {
    RemoteDesktop,
    Ssh,
    Vnc,
    Folder,
}

impl Shortcut {
    pub(in crate::network) fn label(self) -> &'static str {
        match self {
            Self::RemoteDesktop => tr!("Remote desktop", "Uzak masaüstü"),
            Self::Ssh => "SSH",
            Self::Vnc => "VNC",
            Self::Folder => tr!("Shared folder", "Ağ klasörü"),
        }
    }

    pub(super) const fn port(self) -> u16 {
        match self {
            Self::RemoteDesktop => 3389,
            Self::Ssh => 22,
            Self::Vnc => 5900,
            Self::Folder => 445,
        }
    }

    pub(in crate::network) fn check(
        self,
        db: &mut rusqlite::Connection,
        org: Organization,
        device: Device,
        stop: &AtomicBool,
    ) -> Result<Update> {
        let (ip, _) = device.address(&org.ranges()?)?;
        store::check_cancel(stop)?;
        let address = SocketAddr::from((ip, self.port()));
        let state =
            outcome(TcpStream::connect_timeout(&address, Duration::from_secs(3)).map(drop))?;
        self.record(db, org, device, state, stop)
    }

    fn record(
        self,
        db: &mut rusqlite::Connection,
        org: Organization,
        mut device: Device,
        state: ServiceState,
        stop: &AtomicBool,
    ) -> Result<Update> {
        store::check_cancel(stop)?;
        let stamp = store::now(db)?;
        let id = device.id;
        let port = self.port();
        let note = format!(
            "{} · {} · {port}/TCP · {}",
            device.ip,
            self.label(),
            status(state)
        );
        device.checks.retain(|s| s.port != port);
        device.checks.push(Service {
            port,
            udp: false,
            name: self.label().into(),
            state,
            date: stamp.clone(),
        });
        let batch = Batch {
            org,
            changes: vec![Change {
                device,
                events: vec![note.clone()],
            }],
            stamp,
        };
        let inv = store::commit(db, batch, stop)?;
        let events = store::history(db, inv.org.id, id)?;
        Ok(Update::PortsSaved(inv, id, events, note))
    }
}

pub(super) fn status(state: ServiceState) -> &'static str {
    match state {
        ServiceState::Open => tr!("Open", "Açık"),
        ServiceState::Closed => tr!("Refused", "Reddedildi"),
        ServiceState::Unknown => tr!("Timed out", "Yanıt yok"),
    }
}

fn outcome(result: std::io::Result<()>) -> Result<ServiceState> {
    match result {
        Ok(()) => Ok(ServiceState::Open),
        Err(e) if e.kind() == ErrorKind::ConnectionRefused => Ok(ServiceState::Closed),
        Err(e) if e.kind() == ErrorKind::TimedOut => Ok(ServiceState::Unknown),
        Err(e) => Err(format!(
            "{} · {e}",
            tr!("Connection failed", "Bağlantı kurulamadı")
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refusal_timeout_and_local_errors_are_distinct() -> Result<()> {
        assert_eq!(outcome(Ok(()))?, ServiceState::Open);
        assert_eq!(
            outcome(Err(ErrorKind::ConnectionRefused.into()))?,
            ServiceState::Closed
        );
        assert_eq!(
            outcome(Err(ErrorKind::TimedOut.into()))?,
            ServiceState::Unknown
        );
        assert!(outcome(Err(ErrorKind::PermissionDenied.into())).is_err());
        Ok(())
    }

    #[test]
    fn one_service_per_click_preserves_history_and_scope() -> Result<()> {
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
        let device = Device {
            ip: "192.168.1.7".into(),
            ..Default::default()
        };
        let stop = AtomicBool::new(false);
        let mut inv = store::commit(
            &mut db,
            Batch {
                org,
                changes: vec![Change::new(None, device, "first")],
                stamp: "first".into(),
            },
            &stop,
        )?;
        let org_id = inv.org.id;
        for (shortcut, state) in [
            (Shortcut::Ssh, ServiceState::Open),
            (Shortcut::Folder, ServiceState::Open),
            (Shortcut::Folder, ServiceState::Unknown),
        ] {
            let _ = shortcut.record(&mut db, inv.org, inv.devices[0].clone(), state, &stop)?;
            inv = store::load(&db, org_id)?;
        }
        let saved = &inv.devices[0];
        assert_eq!(saved.checks.len(), 2);
        assert_eq!(saved.port_count(), 1);
        assert_eq!(saved.checks[0].port, 22);
        assert!(
            Shortcut::Vnc
                .record(
                    &mut db,
                    inv.org.clone(),
                    saved.clone(),
                    ServiceState::Open,
                    &AtomicBool::new(true)
                )
                .is_err()
        );
        assert_eq!(store::history(&db, org_id, saved.id)?.len(), 4);
        let mut moved = saved.clone();
        moved.ip = "192.168.1.8".into();
        assert!(
            Change::new(Some(saved), moved, "later")
                .device
                .checks
                .is_empty()
        );
        Ok(())
    }
}
