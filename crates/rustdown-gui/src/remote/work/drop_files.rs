//! RDP shares the Windows clipboard. VNC has its own per-session transport.
use super::egui;
impl crate::remote::Remote {
    pub(super) fn rdp_drop(&mut self, ctx: &egui::Context, files: &[std::path::PathBuf]) {
        if files.is_empty() {
            return;
        }
        match crate::win_ffi::set_clipboard_paths(files, false) {
            Ok(()) => self.work.paste_hint = Some(std::time::Instant::now()),
            Err(e) => self.work.error = e.to_string(),
        }
        ctx.request_repaint();
    }
}
