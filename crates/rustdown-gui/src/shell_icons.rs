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
    cache: HashMap<PathBuf, Option<egui::TextureHandle>>,
    order: VecDeque<PathBuf>,
}

impl Icons {
    pub(crate) fn prepare(&mut self, ctx: &egui::Context) {
        let size = (ctx.pixels_per_point() * 16.0).round().clamp(16.0, 64.0) as u16;
        if self.size != size {
            self.size = size;
            self.cache.clear();
            self.order.clear();
            let (send, requests) = mpsc::sync_channel::<PathBuf>(64);
            let (ready, results) = mpsc::channel();
            let repaint = ctx.clone();
            self.worker = std::thread::Builder::new()
                .name("explorer-icons".into())
                .spawn(move || {
                    crate::win_ffi::icon_worker(|| {
                        for path in requests {
                            let image = crate::win_ffi::shell_icon(&path, size);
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

    pub(crate) fn get(&mut self, path: &Path) -> Option<egui::TextureId> {
        if !self.cache.contains_key(path) {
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
        self.cache.get(path)?.as_ref().map(egui::TextureHandle::id)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn windows_returns_a_folder_icon() {
        let mut image = None;
        crate::win_ffi::icon_worker(|| {
            image = crate::win_ffi::shell_icon(&std::env::temp_dir(), 16);
        });
        assert!(
            image
                .is_some_and(|icon| icon.size == [16, 16] && icon.pixels.iter().any(|p| p.a() > 0))
        );
    }
}
