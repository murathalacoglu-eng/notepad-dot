//! Bounded per-path cache for visible rows. No shell calls on the GUI thread.
use eframe::egui;
use std::{
    collections::{HashMap, VecDeque},
    path::{Path, PathBuf},
    sync::mpsc,
};

type ResultIcon = (PathBuf, Option<egui::ColorImage>);
struct Worker {
    send: mpsc::SyncSender<PathBuf>,
    results: mpsc::Receiver<ResultIcon>,
}
#[derive(Default)]
pub(crate) struct Icons {
    worker: Option<Worker>,
    size: u16,
    by_type: bool,
    cache: HashMap<PathBuf, Option<egui::TextureHandle>>,
    order: VecDeque<PathBuf>,
}

impl Icons {
    pub(crate) fn prepare(&mut self, ctx: &egui::Context) {
        self.prepare_size(ctx, 16.);
    }
    pub(crate) fn prepare_size(&mut self, ctx: &egui::Context, points: f32) {
        let size = (ctx.pixels_per_point() * points).round().clamp(16.0, 64.0) as u16;
        if self.size != size {
            self.size = size;
            self.cache.clear();
            self.order.clear();
            let (send, requests) = mpsc::sync_channel::<PathBuf>(64);
            let (ready, results) = mpsc::channel();
            let repaint = ctx.clone();
            let by_type = self.by_type;
            self.worker = std::thread::Builder::new()
                .name("explorer-icons".into())
                .spawn(move || {
                    crate::win_ffi::icon_worker(|| {
                        for path in requests {
                            let image = crate::win_ffi::shell_icon(
                                &path,
                                size,
                                by_type.then_some(path == Path::new("folder")),
                            );
                            if ready.send((path, image)).is_err() {
                                break;
                            }
                            repaint.request_repaint();
                        }
                    });
                })
                .ok()
                .map(|_| Worker { send, results });
        }
        if let Some(worker) = &self.worker {
            while let Ok((path, image)) = worker.results.try_recv() {
                if let Some(slot) = self.cache.get_mut(&path) {
                    *slot = image.map(|data| {
                        ctx.load_texture("shell-icon", data, egui::TextureOptions::LINEAR)
                    });
                }
            }
        }
    }

    /// Windows only receives a synthetic name and file attributes. Never
    /// resolve a remote name as a local path or fetch a file for its icon.
    pub(crate) fn types() -> Self {
        Self {
            by_type: true,
            ..Self::default()
        }
    }
    pub(crate) fn for_entry(&mut self, name: &str, folder: bool) -> Option<egui::TextureId> {
        if folder {
            return self.get(Path::new("folder"));
        }
        let mut key = PathBuf::from("file");
        if let Some(ext) = Path::new(name).extension().and_then(|e| e.to_str())
            && ext.len() <= 32
            && ext
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '+'))
        {
            key.set_extension(ext.to_lowercase());
        }
        self.get(&key)
    }

    pub(crate) fn get(&mut self, path: &Path) -> Option<egui::TextureId> {
        if let Some(hit) = self.cache.get(path) {
            return hit.as_ref().map(egui::TextureHandle::id);
        }
        {
            self.worker
                .as_ref()?
                .send
                .try_send(path.to_path_buf())
                .ok()?;
            if self.order.len() >= 512
                && let Some(first) = self.order.pop_front()
            {
                self.cache.remove(&first);
            }
            self.order.push_back(path.to_path_buf());
            self.cache.insert(path.to_path_buf(), None);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn windows_returns_a_folder_icon() {
        let mut image = None;
        crate::win_ffi::icon_worker(|| {
            image = crate::win_ffi::shell_icon(&std::env::temp_dir(), 16, None);
        });
        assert!(
            image
                .is_some_and(|icon| icon.size == [16, 16] && icon.pixels.iter().any(|p| p.a() > 0))
        );
    }
}
