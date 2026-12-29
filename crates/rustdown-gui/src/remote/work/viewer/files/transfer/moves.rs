//! Moves between machines require a complete read-back before removing a source.
//! Never recursively delete a directory: a skipped or newly added child must survive.
use super::super::paste::{Paste, Source};
use super::{
    CHUNK, Decision, Entry, Link, Path, Progress, Read, Result, check_local, child, err, exists,
    file_name, fs, invalid, modified, path_msg, validate,
};
use std::os::windows::fs::OpenOptionsExt as _;

fn changed() -> String {
    tr!(
        "Verification failed or file changed. Source retained.",
        "Doğrulama başarısız veya dosya değişti. Kaynak korundu."
    )
    .into()
}
fn matching(a: &Entry, b: &Entry) -> bool {
    a.name == b.name && a.dir == b.dir && (a.dir || a.size == b.size && a.modified == b.modified)
}
fn check_target(from: &str, to: &str, item: &Entry) -> Result<()> {
    validate(&item.name)?;
    let src = child(from, &item.name).to_lowercase();
    let dest = to.to_lowercase();
    if item.dir && (dest == src || dest.starts_with(&format!("{src}/"))) {
        return Err(tr!(
            "Cannot move a folder into itself",
            "Klasör kendi içine taşınamaz"
        )
        .into());
    }
    Ok(())
}
impl Link {
    pub(super) fn paste(&mut self, p: &Paste, progress: &Progress) -> Result<()> {
        let dest = &p.target;
        if dest.is_empty() || dest == "/" {
            return Err(invalid());
        }
        match (&p.source, p.right) {
            (Source::Local(paths), false) => {
                crate::win_ffi::shell_paste(paths, Path::new(dest), p.cut).map_err(err)?;
            }
            (Source::Local(paths), true) => {
                if !p.cut {
                    return Err(invalid());
                }
                let existing = self.names(dest)?;
                let mut seen = std::collections::HashSet::new();
                for path in paths {
                    if !path.is_absolute() || !seen.insert(file_name(path)?.to_lowercase()) {
                        return Err(invalid());
                    }
                    check_local(path)?;
                }
                for path in paths {
                    self.move_up(
                        path,
                        dest,
                        existing.get(&file_name(path)?.to_lowercase()),
                        progress,
                        0,
                    )?;
                }
            }
            (Source::Remote(from, items), false) => {
                if !p.cut || !check_local(Path::new(dest))?.is_dir() {
                    return Err(invalid());
                }
                for item in items {
                    self.move_down(from, item, Path::new(dest), progress, 0)?;
                }
            }
            (Source::Remote(from, items), true) => {
                if from.to_lowercase() == dest.to_lowercase() {
                    return Ok(());
                }
                for item in items {
                    check_target(from, dest, item)?;
                }
                let existing = self.names(dest)?;
                for item in items {
                    let old = existing.get(&item.name.to_lowercase());
                    if p.cut {
                        self.move_remote(from, item, dest, old, progress, 0)?;
                    } else {
                        let temp = tempfile::tempdir().map_err(err)?;
                        self.download(from, item, temp.path(), progress, 0)?;
                        self.upload(&temp.path().join(&item.name), dest, progress, 0, old)?;
                    }
                }
            }
        }
        Ok(())
    }
    fn move_remote(
        &mut self,
        from: &str,
        item: &Entry,
        dest: &str,
        old: Option<&Entry>,
        progress: &Progress,
        depth: usize,
    ) -> Result<()> {
        progress.check(depth)?;
        let source = child(from, &item.name);
        let target = child(dest, &item.name);
        if let Some(prev) = old {
            if item.dir != prev.dir {
                return Err(exists());
            }
            if item.dir {
                let existing = self.names(&target)?;
                for e in self.list(&source)? {
                    self.move_remote(
                        &source,
                        &e,
                        &target,
                        existing.get(&e.name.to_lowercase()),
                        progress,
                        depth + 1,
                    )?;
                }
                return self.remove_empty(&source, progress);
            }
            match progress.conflicts.resolve(
                &target,
                &item.name,
                (item.modified, item.size),
                (prev.modified, prev.size),
                progress,
            )? {
                Decision::Skip => return Ok(()),
                Decision::New(n) => return self.rename(&source, &child(dest, &n)),
                Decision::Replace => {}
            }
        }
        progress.check_cancel()?;
        self.install(&source, &target, old, dest)
    }
    fn remove_empty(&mut self, dir: &str, progress: &Progress) -> Result<()> {
        if self.list(dir)?.is_empty() {
            progress.check_cancel()?;
            self.ask(path_msg(19, dir)?, 20)?;
        }
        Ok(())
    }
    fn verify(
        &mut self,
        local: &Path,
        remote: &str,
        size: u64,
        progress: &Progress,
    ) -> Result<fs::File> {
        // Keep the local copy stable while checking the remote stream.
        let mut file = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(local)
            .map_err(err)?;
        if file.metadata().map_err(err)?.len() != size {
            return Err(changed());
        }
        let mut buf = vec![0; CHUNK as usize];
        let mut equal = true;
        self.read_file(remote, size, progress, |part| {
            file.read_exact(&mut buf[..part.len()]).map_err(err)?;
            equal &= &buf[..part.len()] == part;
            Ok(())
        })?;
        if !equal {
            return Err(changed());
        }
        progress.check_cancel()?;
        Ok(file)
    }
    fn move_up(
        &mut self,
        local: &Path,
        dir: &str,
        old: Option<&Entry>,
        progress: &Progress,
        depth: usize,
    ) -> Result<()> {
        let info = check_local(local)?;
        if info.is_dir() {
            progress.check(depth)?;
            let target = child(dir, file_name(local)?);
            let existing = match old {
                Some(e) if !e.dir => return Err(exists()),
                Some(_) => self.names(&target)?,
                None => {
                    self.ask(path_msg(17, &target)?, 18)?;
                    std::collections::HashMap::new()
                }
            };
            for entry in fs::read_dir(local).map_err(err)? {
                let path = entry.map_err(err)?.path();
                self.move_up(
                    &path,
                    &target,
                    existing.get(&file_name(&path)?.to_lowercase()),
                    progress,
                    depth + 1,
                )?;
            }
            progress.check_cancel()?;
            if fs::read_dir(local).map_err(err)?.next().is_none() {
                fs::remove_dir(local).map_err(err)?;
            }
        } else if let Some(target) = self.upload(local, dir, progress, depth, old)? {
            let held = self.verify(local, &target, info.len(), progress)?;
            if modified(&held.metadata().map_err(err)?) != modified(&info) {
                return Err(changed());
            }
            drop(held);
            progress.check_cancel()?;
            fs::remove_file(local).map_err(err)?;
        }
        Ok(())
    }
    fn move_down(
        &mut self,
        dir: &str,
        item: &Entry,
        local: &Path,
        progress: &Progress,
        depth: usize,
    ) -> Result<()> {
        validate(&item.name)?;
        let remote = child(dir, &item.name);
        if item.dir {
            progress.check(depth)?;
            let dest = local.join(&item.name);
            if !dest.try_exists().map_err(err)? {
                fs::create_dir(&dest).map_err(err)?;
            }
            if !check_local(&dest)?.is_dir() {
                return Err(exists());
            }
            for entry in self.list(&remote)? {
                self.move_down(&remote, &entry, &dest, progress, depth + 1)?;
            }
            self.remove_empty(&remote, progress)?;
        } else if let Some(dest) = self.download(dir, item, local, progress, depth)? {
            let _held = self.verify(&dest, &remote, item.size, progress)?;
            if !self.list(dir)?.iter().any(|e| matching(e, item)) {
                return Err(changed());
            }
            progress.check_cancel()?;
            self.ask(path_msg(19, &remote)?, 20)?;
        }
        Ok(())
    }
}
