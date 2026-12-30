//! Opt-in Explorer metadata only. Bytes always travel over the negotiated file channel.
use super::{Duration, Files, Instant, Job, PathBuf, egui, transfer};
use crate::ui_style::controls::Controls as _;
use base64::{Engine as _, engine::general_purpose::STANDARD};
#[derive(Default)]
pub(super) struct Bridge {
    enabled: bool,
    request: Option<(Instant, u32, Vec<PathBuf>)>,
}
impl Bridge {
    pub fn cancel_request(&mut self) {
        self.request = None;
    }
}
pub(super) fn remote_path(raw: &str) -> Option<String> {
    let path = raw.trim().replace('\\', "/");
    if path == "/" {
        return Some(path);
    }
    let path = path
        .strip_prefix('/')
        .unwrap_or(&path)
        .trim_end_matches('/');
    let mut parts = path.split('/');
    let drive = parts.next()?;
    if drive.len() != 2
        || !drive.ends_with(':')
        || !drive.as_bytes()[0].is_ascii_alphabetic()
        || path.len() > 32760
    {
        return None;
    }
    if parts.any(|part| transfer::validate(part).is_err()) {
        return None;
    }
    Some(format!("/{path}"))
}
fn decode(s: &str, copy: bool) -> Option<Vec<String>> {
    let (id, payload) = s
        .strip_prefix(if copy { "NPD1:C:" } else { "NPD1:P:" })?
        .split_once(':')?;
    if id.len() != 32 || !id.bytes().all(|c| c.is_ascii_hexdigit()) || payload.len() > 60000 {
        return None;
    }
    let bytes = STANDARD.decode(payload).ok()?;
    let paths: Vec<_> = std::str::from_utf8(&bytes)
        .ok()?
        .split('\n')
        .map(remote_path)
        .collect::<Option<_>>()?;
    if paths.is_empty() || paths.len() > 512 || paths.iter().any(|p| p == "/") {
        return None;
    }
    if copy {
        let first = paths[0].rsplit_once('/')?.0;
        if first.is_empty()
            || !paths
                .iter()
                .all(|p| p.rsplit_once('/').is_some_and(|(d, _)| d == first))
        {
            return None;
        }
    } else if paths.len() != 1 {
        return None;
    }
    Some(paths)
}
impl Files {
    pub(in crate::remote::work::viewer) fn bridge_control(&mut self, ui: &mut egui::Ui) {
        if ui
            .check(
                &mut self.bridge.enabled,
                tr!("Explorer file clipboard", "Gezgin’de dosya kopyalama"),
            )
            .on_hover_text(tr!(
                "Run NotepadDotBridge.exe on the remote PC. Enable only for this trusted session.",
                "Uzak PC’de NotepadDotBridge.exe çalıştırın. Yalnızca güvendiğiniz oturumda açın."
            ))
            .changed()
        {
            self.bridge.request = None;
        }
    }
    pub(in crate::remote::work::viewer) fn request_copy(&mut self) -> bool {
        self.request_target(&[])
    }
    pub(in crate::remote::work::viewer) fn request_target(&mut self, paths: &[PathBuf]) -> bool {
        if !self.bridge.enabled || self.visible || self.link.is_none() {
            return false;
        }
        self.bridge.request = Some((
            Instant::now(),
            crate::win_ffi::clipboard_sequence(),
            paths.to_vec(),
        ));
        true
    }
    pub(in crate::remote::work::viewer) fn receive(&mut self, s: &str) {
        let Some((start, seq, files)) = &self.bridge.request else {
            return;
        };
        if !self.bridge.enabled
            || self.active.is_some()
            || self.visible
            || start.elapsed() > Duration::from_secs(4)
            || crate::win_ffi::clipboard_sequence() != *seq
        {
            return;
        }
        let Some(paths) = decode(s, files.is_empty()) else {
            return;
        };
        let Some((_, sequence, local)) = self.bridge.request.take() else {
            return;
        };
        if local.is_empty() {
            if let Some((dir, _)) = paths[0].rsplit_once('/') {
                self.start(dir.into(), Job::Receive(paths, sequence));
            }
        } else {
            self.start(paths[0].clone(), Job::Upload(local));
        }
    }
    pub(super) fn check_bridge(&mut self, ctx: &egui::Context) {
        if let Some((start, _, _)) = &self.bridge.request {
            if start.elapsed() < Duration::from_secs(4) {
                ctx.request_repaint_after(Duration::from_millis(100));
            } else if let Some((_, _, paths)) = self.bridge.request.take()
                && !paths.is_empty()
            {
                self.notified = Some(Instant::now());
                self.notice = tr!(
                    "Bridge did not respond. Use Files to transfer.",
                    "Bridge yanıt vermedi. Aktarmak için Dosyalar’ı açın."
                )
                .into();
            }
        }
        if self
            .active
            .as_ref()
            .is_some_and(|a| a.progress.conflicts.waiting())
        {
            self.visible = true;
            self.browser.ensure();
        }
    }
    pub(in crate::remote::work::viewer) fn toast(&self, ui: &egui::Ui) {
        if self.visible {
            return;
        }
        if self.busy()
            || self
                .notified
                .is_some_and(|t| t.elapsed() < Duration::from_secs(5))
                && !self.notice.is_empty()
        {
            egui::Area::new(ui.id().with("vnc-files-status"))
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::CENTER_TOP, egui::vec2(0., 56.))
                .show(ui.ctx(), |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.set_max_width(440.);
                        if self.busy() {
                            self.status(ui, "");
                        } else {
                            ui.label(&self.notice);
                        }
                    });
                });
            ui.ctx().request_repaint_after(Duration::from_millis(180));
        }
    }
}
#[test]
fn accepts_only_the_requested_direction_and_sibling_drive_paths() {
    let response = |path: &str| {
        format!(
            "NPD1:C:0123456789abcdef0123456789abcdef:{}",
            STANDARD.encode(path)
        )
    };
    let good = response("C:\\Öğe\\a.txt\nC:\\Öğe\\b.zip");
    assert_eq!(
        decode(&good, true),
        Some(vec!["/C:/Öğe/a.txt".into(), "/C:/Öğe/b.zip".into()])
    );
    assert!(decode(&good, false).is_none());
    for path in [
        "../f",
        "C:\\a\\..\\b",
        "\\\\host\\share",
        "C:\\f\nD:\\b",
        "C:\\f:stream",
        "C:\\NUL",
        "C:\\",
    ] {
        assert!(decode(&response(path), true).is_none());
    }
}
