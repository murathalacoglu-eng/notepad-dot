//! A single confirmed operation owns the worker pool. Reuse the authenticated
//! connection and let the remaining workers share the same file list.
use super::{Account, Connection, Hash, Progress, Result, Server, connect, err, safe_name};
use crate::remote::links;
use crate::remote::{
    MAX_PARALLEL, destination, join, local_name, parent_dir, sensitive, valid_path,
};
use std::{
    fs,
    io::Seek as _,
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

struct StableReader<'a> {
    file: fs::File,
    stamp: Option<fs::Metadata>,
    path: &'a Path,
}
impl std::io::Read for StableReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.file.read(buf)?;
        if n == 0
            && let Some(old) = &self.stamp
        {
            let now = fs::symlink_metadata(self.path)?;
            if linked(&now) || now.len() != old.len() || now.modified()? != old.modified()? {
                return Err(std::io::Error::other(tr!(
                    "File changed during upload",
                    "Yükleme sırasında dosya değişti"
                )));
            }
        }
        Ok(n)
    }
}
fn parallelism(account: &Account, count: usize) -> usize {
    usize::from(account.parallel.clamp(1, MAX_PARALLEL)).min(count)
}

fn transfer<T: Sync>(
    server: &mut Server,
    account: &Account,
    progress: &Progress,
    files: &[T],
    operation: impl Fn(&mut Server, &T) -> Result<()> + Sync,
) -> Result<()> {
    let next = AtomicUsize::new(0);
    let failed = AtomicBool::new(false);
    let error = Mutex::new(None);
    progress.total.store(files.len(), Ordering::Relaxed);
    progress.completed.store(0, Ordering::Relaxed);
    let run = |client: &mut Server| {
        while !failed.load(Ordering::Acquire) {
            let Some(file) = files.get(next.fetch_add(1, Ordering::Relaxed)) else {
                break;
            };
            if let Err(e) = progress.check().and_then(|()| operation(client, file)) {
                if !failed.swap(true, Ordering::AcqRel) {
                    *error
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(e);
                }
                break;
            }
            progress.completed.fetch_add(1, Ordering::Relaxed);
        }
    };
    std::thread::scope(|scope| {
        for _ in 1..parallelism(account, files.len()) {
            scope.spawn(|| {
                // A refused extra login leaves all unclaimed files available
                // to the original connection. Never bypass host verification.
                if next.load(Ordering::Relaxed) < files.len()
                    && !failed.load(Ordering::Acquire)
                    && let Ok(Connection::Ready(mut client)) = connect(account, progress)
                {
                    run(&mut client);
                }
                // The cancellation handles also keep sockets alive. Release the
                // server's login slot as soon as this worker exits.
                let id = std::thread::current().id();
                let mut sockets = progress.handles();
                sockets.data.remove(&id);
                sockets.control.remove(&id);
            });
        }
        run(server);
    });
    if let Some(e) = error
        .into_inner()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
    {
        return Err(e);
    }
    progress.check()
}

fn invalid() -> String {
    tr!("Invalid file name", "Geçersiz dosya adı").into()
}
pub(in crate::remote) fn windows_component(name: &str) -> bool {
    if !safe_name(name)
        || name.ends_with([' ', '.'])
        || name.contains(['*', '?', '"', '<', '>', '|'])
    {
        return false;
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    !matches!(
        stem.as_str(),
        "NUL" | "CON" | "PRN" | "AUX" | "CONIN$" | "CONOUT$"
    ) && !["COM", "LPT"].iter().any(|prefix| {
        stem.strip_prefix(prefix).is_some_and(|n| {
            matches!(
                n,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    })
}
fn local_child(parent: &Path, relative: &str) -> Result<PathBuf> {
    let mut path = parent.to_owned();
    for component in relative.split('/') {
        if !windows_component(component) {
            return Err(invalid());
        }
        path.push(component);
    }
    Ok(path)
}
pub(in crate::remote) fn linked(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt as _;
        meta.file_attributes()
            & windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT
            != 0
    }
    #[cfg(not(windows))]
    {
        meta.is_symlink()
    }
}

pub(in crate::remote) fn existing_local(path: &Path, directory: bool) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(meta)
            if !linked(&meta)
                && if directory {
                    meta.is_dir()
                } else {
                    meta.is_file()
                } =>
        {
            Ok(true)
        }
        Ok(_) => Err(format!(
            "{} · {}",
            path.display(),
            tr!("Incompatible target", "Hedef türü uyumsuz")
        )),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(format!("{} · {e}", path.display())),
    }
}

pub(in crate::remote) fn local_hash(path: &Path, progress: &Progress) -> Result<Hash> {
    progress.copy(fs::File::open(path).map_err(err)?, std::io::sink())
}

#[derive(Default)]
struct DownloadPlan {
    dirs: Vec<(String, PathBuf)>,
    files: Vec<(String, PathBuf, super::Entry)>,
}
impl DownloadPlan {
    fn expand(&mut self, client: &mut Server, index: usize, progress: &Progress) -> Result<()> {
        progress.check()?;
        let (dir, local) = self.dirs[index].clone();
        if dir.len() > 32_768
            || dir.matches('/').count() > 512
            || dir.contains(['*', '?', '[', ']'])
        {
            return Err(invalid());
        }
        for entry in client
            .entries(&dir, true)
            .map_err(|e| format!("{dir} · {e}"))?
        {
            let name = join(&dir, &entry.name);
            let path = local_child(&local, &entry.name)?;
            if entry.dir {
                self.dirs.push((name, path));
            } else {
                self.files.push((name, path, entry));
                progress.discovered.fetch_add(1, Ordering::Relaxed);
            }
        }
        Ok(())
    }

    fn prepare(&self, progress: &Progress) -> Result<()> {
        // Validate the entire forest before writing. Two selected roots with
        // the same Windows name must never race for the same destination.
        let mut seen = std::collections::HashSet::new();
        for path in self
            .dirs
            .iter()
            .map(|d| &d.1)
            .chain(self.files.iter().map(|f| &f.1))
        {
            if !seen.insert(path.to_string_lossy().to_lowercase()) {
                return Err(format!(
                    "{} · {}",
                    path.display(),
                    tr!("Duplicate destination", "Yinelenen hedef")
                ));
            }
        }
        for (_, dir) in &self.dirs {
            progress.check()?;
            if !existing_local(dir, true)? {
                fs::create_dir(dir).map_err(|e| format!("{} · {e}", dir.display()))?;
            }
        }
        let mut count = 0;
        for (_, path, _) in &self.files {
            progress.check()?;
            if existing_local(path, false)? {
                count += 1;
            }
        }
        progress.conflicts.count.store(count, Ordering::Relaxed);
        Ok(())
    }
}

pub(in crate::remote) fn folder_target(dest: &Path, remote: &str) -> PathBuf {
    let name = remote.rsplit('/').next().unwrap_or_default();
    if dest
        .file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case(std::ffi::OsStr::new(name)))
    {
        dest.to_owned()
    } else {
        dest.join(name)
    }
}

struct Tree {
    directories: Vec<String>,
    files: Vec<String>,
}
impl Server {
    fn check_new(&mut self, target: &str) -> Result<()> {
        let name = target
            .rsplit('/')
            .next()
            .filter(|n| safe_name(n))
            .ok_or_else(invalid)?;
        if !valid_path(target) {
            return Err(invalid());
        }
        if self
            .list(parent_dir(target))?
            .iter()
            .any(|e| e.name.eq_ignore_ascii_case(name))
        {
            return Err(tr!(
                "Remote file changed or exists",
                "Uzak dosya değişti veya mevcut"
            )
            .into());
        }
        Ok(())
    }

    pub(in crate::remote) fn rename_new(
        &mut self,
        source: &str,
        target: &str,
        progress: &Progress,
    ) -> Result<()> {
        self.check_new(target)?;
        progress.check()?;
        self.rename(source, target, false)
    }

    // FTP cannot read and write concurrently on one control connection.
    // Spool at most one binary file per worker and verify it before publishing.
    fn copy_bytes(&mut self, source: &str, target: &str, progress: &Progress) -> Result<()> {
        let mut file = tempfile::tempfile().map_err(err)?;
        let hash = self.download(source, &mut file, progress)?;
        file.rewind().map_err(err)?;
        progress.check()?;
        if self.publish(target, file, None, progress)? != hash {
            return Err("SHA-256".to_owned());
        }
        Ok(())
    }

    pub(in crate::remote) fn relocate(
        &mut self,
        account: &Account,
        source: &str,
        target: &str,
        copy: bool,
        progress: &Progress,
    ) -> Result<()> {
        if account.readonly {
            return Err(tr!("Read only", "Salt okunur").into());
        }
        if destination(source, parent_dir(target)).as_deref() != Some(target) {
            return Err(invalid());
        }
        progress.check()?;
        let parent = parent_dir(source);
        let entry = self
            .list(parent)?
            .into_iter()
            .find(|e| join(parent, &e.name) == source)
            .ok_or_else(invalid)?;
        if !copy {
            // RNFR/RNTO on FTP, SFTP rename on SSH. Never delete and re-upload.
            return self.rename_new(source, target, progress);
        }
        self.check_new(target)?;
        if !entry.dir {
            return self.copy_bytes(source, target, progress);
        }
        let plan = self.walk(source, progress)?;
        let stage = join(
            parent_dir(target),
            &format!(".notepaddot-{}.tmp", crate::remote::vault::unique()),
        );
        let staged = |p: &str| format!("{stage}{}", &p[source.len()..]);
        progress.check()?;
        self.mkdir(&stage)?;
        let result = (|| {
            for dir in plan.directories.iter().skip(1) {
                progress.check()?;
                self.mkdir(&staged(dir))?;
            }
            transfer(self, account, progress, &plan.files, |client, file| {
                client
                    .copy_bytes(file, &staged(file), progress)
                    .map_err(|e| format!("{file} · {e}"))
            })?;
            self.rename_new(&stage, target, progress)
        })();
        if let Err(e) = result {
            // Never delete the source or final destination, even after a lost reply.
            if progress.check().is_ok() {
                for file in &plan.files {
                    let _ = self.remove(&staged(file), false);
                }
                for dir in plan.directories.iter().rev() {
                    let _ = self.remove(&staged(dir), true);
                }
            }
            return Err(format!("{e} · {stage}"));
        }
        Ok(())
    }

    // Build the entire plan before deleting anything. Reject malformed names,
    // links and wildcard directory arguments instead of following them.
    fn walk(&mut self, root: &str, progress: &Progress) -> Result<Tree> {
        if !valid_path(root)
            || root.ends_with('/')
            || root.contains("//")
            || root.contains(['*', '?', '[', ']'])
        {
            return Err(invalid());
        }
        progress.check()?;
        let parent = parent_dir(root);
        if !self
            .list(parent)?
            .iter()
            .any(|e| e.dir && join(parent, &e.name) == root)
        {
            return Err(invalid());
        }
        let mut plan = Tree {
            directories: vec![root.to_owned()],
            files: Vec::new(),
        };
        let mut index = 0;
        while index < plan.directories.len() {
            progress.check()?;
            let dir = plan.directories[index].clone();
            index += 1;
            if dir.len() > 32_768 || dir.matches('/').count() > 512 {
                return Err(invalid());
            }
            let entries = self
                .entries(&dir, true)
                .map_err(|e| format!("{dir} · {e}"))?;
            for entry in entries {
                let path = join(&dir, &entry.name);
                if entry.dir {
                    if entry.name.contains(['*', '?', '[', ']']) {
                        return Err(invalid());
                    }
                    plan.directories.push(path);
                } else {
                    plan.files.push(path);
                }
            }
        }
        Ok(plan)
    }
    pub(in crate::remote) fn remove_tree(
        &mut self,
        account: &Account,
        root: &str,
        progress: &Progress,
    ) -> Result<()> {
        if account.readonly {
            return Err(tr!("Read only", "Salt okunur").into());
        }
        let plan = self.walk(root, progress)?;
        transfer(self, account, progress, &plan.files, |client, path| {
            client
                .remove(path, false)
                .map_err(|e| format!("{path} · {e}"))
        })?;
        for dir in plan.directories.into_iter().rev() {
            progress.check()?;
            self.remove(&dir, true)
                .map_err(|e| format!("{dir} · {e}"))?;
        }
        Ok(())
    }
    pub(in crate::remote) fn download_file(
        &mut self,
        remote: &str,
        local: &Path,
        progress: &Progress,
    ) -> Result<()> {
        self.download_known(remote, local, progress, None)
    }
    fn download_known(
        &mut self,
        remote: &str,
        local: &Path,
        progress: &Progress,
        known: Option<&super::Entry>,
    ) -> Result<()> {
        let parent = local.parent().ok_or_else(invalid)?;
        if !existing_local(parent, true)? {
            return Err(invalid());
        }
        use super::{Decision, conflict};
        let new;
        let mut local = local;
        let mut choice = Decision::Replace;
        let base = if existing_local(local, false)? {
            let fresh;
            let entry = if let Some(entry) = known {
                Some(entry)
            } else {
                fresh = self.list(parent_dir(remote))?;
                fresh
                    .iter()
                    .find(|e| join(parent_dir(remote), &e.name) == remote)
            };
            choice = progress.decide(
                remote,
                &local.display().to_string(),
                (entry.and_then(|e| e.modified), conflict::local_time(local)),
                (
                    entry.map(|e| e.size),
                    fs::metadata(local).ok().map(|m| m.len()),
                ),
            )?;
            match choice {
                Decision::Skip => {
                    progress.transferred(remote, &local.display().to_string(), true);
                    return Ok(());
                }
                Decision::Both => {
                    let name = local_name(local)?;
                    new = (2..=10000)
                        .map(|n| parent.join(conflict::numbered(name, n)))
                        .find(|p| matches!(p.try_exists(), Ok(false)))
                        .ok_or_else(invalid)?;
                    local = &new;
                    let _ = progress.conflicts.local_copy.set(local.to_owned());
                    None
                }
                _ => Some(local_hash(local, progress)?),
            }
        } else {
            None
        };
        let mut temp = tempfile::NamedTempFile::new_in(parent).map_err(err)?;
        let hash = self.download(remote, temp.as_file_mut(), progress)?;
        temp.as_file().sync_all().map_err(err)?;
        temp.as_file_mut().rewind().map_err(err)?;
        if progress.copy(temp.as_file_mut(), std::io::sink())? != hash {
            return Err("SHA-256".into());
        }
        progress.check()?;
        if let Some(expected) = base {
            if choice == Decision::Different && hash == expected {
                progress.skip();
                progress.transferred(remote, &local.display().to_string(), true);
                return Ok(());
            }
            if choice == Decision::Backup {
                conflict::backup(
                    fs::File::open(local).map_err(err)?,
                    &local.display().to_string(),
                    progress,
                )?;
            }
            if !existing_local(local, false)? || local_hash(local, progress)? != expected {
                return Err(format!(
                    "{} · {}",
                    local.display(),
                    tr!("File changed", "Dosya değişti")
                ));
            }
            progress.check()?;
            temp.persist(local).map_err(err)?;
        } else {
            temp.persist_noclobber(local).map_err(err)?;
        }
        progress.transferred(remote, &local.display().to_string(), false);
        Ok(())
    }
    pub(in crate::remote) fn download_tree(
        &mut self,
        account: &Account,
        root: &str,
        dest: &Path,
        progress: &Progress,
    ) -> Result<()> {
        self.download_roots(account, &[(root.to_owned(), true)], dest, progress)
    }

    pub(in crate::remote) fn download_roots(
        &mut self,
        account: &Account,
        roots: &[(String, bool)],
        dest: &Path,
        progress: &Progress,
    ) -> Result<()> {
        progress.check()?;
        if roots.is_empty() || !existing_local(dest, true)? {
            return Err(invalid());
        }
        progress.preparing.store(true, Ordering::Relaxed);
        progress.discovered.store(0, Ordering::Relaxed);
        progress.conflicts.bulk.store(true, Ordering::Relaxed);
        let mut plan = DownloadPlan::default();
        let mut parents = std::collections::HashMap::new();
        for (path, folder) in roots {
            progress.check()?;
            if !valid_path(path) || path.contains("//") || path.ends_with('/') {
                return Err(invalid());
            }
            let parent = parent_dir(path);
            if let std::collections::hash_map::Entry::Vacant(v) = parents.entry(parent) {
                v.insert(
                    self.list(parent)?
                        .into_iter()
                        .map(|e| (e.name.clone(), e))
                        .collect::<std::collections::HashMap<_, _>>(),
                );
            }
            let name = path.rsplit('/').next().ok_or_else(invalid)?;
            let entry = parents
                .get_mut(parent)
                .and_then(|entries| entries.remove(name))
                .filter(|e| e.dir == *folder)
                .ok_or_else(|| format!("{path} · {}", invalid()))?;
            let mut target = local_child(dest, name)?;
            if *folder {
                if roots.len() == 1 {
                    target = folder_target(dest, path);
                }
                plan.dirs.push((path.clone(), target));
            } else {
                plan.files.push((path.clone(), target, entry));
                progress.discovered.fetch_add(1, Ordering::Relaxed);
            }
        }
        drop(parents);
        // Follow a single chain on the current connection. Split independent
        // branches once, bounded by the account's existing connection limit.
        let mut cursor = 0;
        while cursor < plan.dirs.len() {
            if parallelism(account, plan.dirs.len() - cursor) > 1 {
                let branches = plan.dirs.split_off(cursor);
                let shared = Mutex::new(&mut plan);
                transfer(self, account, progress, &branches, |client, root| {
                    let mut part = DownloadPlan {
                        dirs: vec![root.clone()],
                        ..Default::default()
                    };
                    let mut i = 0;
                    while i < part.dirs.len() {
                        part.expand(client, i, progress)?;
                        i += 1;
                    }
                    let mut plan = shared.lock().map_err(err)?;
                    plan.dirs.extend(part.dirs);
                    plan.files.extend(part.files);
                    drop(plan);
                    Ok(())
                })?;
                break;
            }
            plan.expand(self, cursor, progress)?;
            cursor += 1;
        }
        plan.prepare(progress)?;
        progress.preparing.store(false, Ordering::Relaxed);
        transfer(
            self,
            account,
            progress,
            &plan.files,
            |client, (remote, local, entry)| {
                client
                    .download_known(remote, local, progress, Some(entry))
                    .map_err(|e| format!("{remote} · {e}"))
            },
        )
    }
    pub(in crate::remote) fn upload_path(
        &mut self,
        account: &Account,
        remote: &str,
        local: &Path,
        progress: &Progress,
    ) -> Result<()> {
        if let Some(offer) = &progress.offer {
            let meta = fs::symlink_metadata(local).map_err(err)?;
            offer
                .folder
                .store(meta.is_dir() && !linked(&meta), Ordering::Relaxed);
        }
        self.upload_items(
            account,
            vec![(remote.to_owned(), local.to_owned())],
            None,
            progress,
        )
    }
    pub(in crate::remote) fn upload_many(
        &mut self,
        account: &Account,
        dir: &str,
        paths: &[PathBuf],
        progress: &Progress,
    ) -> Result<()> {
        let mut items = Vec::with_capacity(paths.len());
        for path in paths {
            items.push((join(dir, local_name(path)?), path.clone()));
        }
        self.upload_items(account, items, None, progress)
    }
    fn ensure_directory(&mut self, remote: &str) -> Result<()> {
        if let Err(reason) = self.mkdir(remote)
            && !self
                .list(parent_dir(remote))?
                .iter()
                .any(|e| e.dir && join(parent_dir(remote), &e.name) == remote)
        {
            return Err(format!("{remote} · {reason}"));
        }
        Ok(())
    }

    // Follow only exact, listed names. A local directory removal never
    // authorizes a recursive remote delete or a wildcard operation.
    fn linked_file_exists(&mut self, remote: &str, progress: &Progress) -> Result<bool> {
        let mut parent = "/".to_owned();
        let mut parts = remote.trim_start_matches('/').split('/').peekable();
        while let Some(name) = parts.next() {
            progress.check()?;
            let directory = parts.peek().is_some();
            let next = join(&parent, name);
            let found = match self {
                Self::Ssh(s) => match s.lstat(Path::new(&next)) {
                    Ok(stat) => {
                        if directory {
                            stat.is_dir()
                        } else {
                            stat.is_file()
                        }
                    }
                    Err(e) if e.code() == ssh2::ErrorCode::SFTP(2) => false,
                    Err(e) => return Err(err(e)),
                },
                Self::Ftp(_) => self
                    .entries(&parent, true)?
                    .iter()
                    .any(|e| e.name == name && e.dir == directory),
            };
            if !found {
                return Ok(false);
            }
            parent = next;
        }
        Ok(true)
    }

    fn delete_linked(&mut self, batch: &links::Delivery, progress: &Progress) -> Result<()> {
        let link = &batch.link;
        if !batch.deleting() || link.paused {
            return Err(invalid());
        }
        progress.total.store(batch.paths.len(), Ordering::Relaxed);
        for path in &batch.paths {
            progress.check()?;
            let target = link.destination(path).ok_or_else(invalid)?;
            if target == link.target || !links::valid_target(&target) {
                return Err(invalid());
            }
            let missing = || -> Result<bool> {
                let parent = path.parent().ok_or_else(invalid)?;
                links::watch::validate(link, parent)?;
                if !existing_local(parent, true)? {
                    return Ok(false);
                }
                match fs::symlink_metadata(path) {
                    Ok(_) => Ok(false),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(true),
                    Err(e) => Err(err(e)),
                }
            };
            // Recheck after the network round trip and any pause. A file may
            // have been restored while the job was waiting in the queue.
            let exists = missing()? && self.linked_file_exists(&target, progress)?;
            progress.check()?;
            let delete = exists && missing()?;
            if delete {
                self.remove(&target, false)
                    .map_err(|e| format!("{target} · {e}"))?;
            } else {
                progress.skip();
            }
            progress.transferred(&path.display().to_string(), &target, !delete);
            progress.completed.fetch_add(1, Ordering::Relaxed);
        }
        Ok(())
    }

    pub(in crate::remote) fn sync_linked(
        &mut self,
        account: &Account,
        batch: &links::Delivery,
        progress: &Progress,
    ) -> Result<()> {
        let link = &batch.link;
        if !link.allowed(account) {
            return Err(invalid());
        }
        if batch.mode == links::Mode::Delete {
            return self.delete_linked(batch, progress);
        }
        let mut items = Vec::new();
        let mut parents = std::collections::BTreeSet::new();
        for path in &batch.paths {
            progress.check()?;
            if !path.try_exists().map_err(err)? {
                continue;
            }
            links::watch::validate(link, path)?;
            let remote = link.destination(path).ok_or_else(invalid)?;
            let mut dir = parent_dir(&remote);
            while dir != link.target && remote != link.target {
                if dir == "/" {
                    return Err(invalid());
                }
                parents.insert(dir.to_owned());
                dir = parent_dir(dir);
            }
            items.push((remote, path.clone()));
        }
        if items.is_empty() {
            return Ok(());
        }
        // Never recreate a missing remote project or follow a directory link.
        if !self
            .list(parent_dir(&link.target))?
            .iter()
            .any(|e| e.dir && join(parent_dir(&link.target), &e.name) == link.target)
        {
            return Err(format!("{} · {}", link.target, invalid()));
        }
        for dir in parents {
            progress.check()?;
            self.ensure_directory(&dir)?;
        }
        self.upload_items(account, items, Some(link), progress)
    }

    fn upload_items(
        &mut self,
        account: &Account,
        mut pending: Vec<(String, PathBuf)>,
        link: Option<&links::Link>,
        progress: &Progress,
    ) -> Result<()> {
        let mut files = Vec::new();
        while let Some((remote, local)) = pending.pop() {
            progress.check()?;
            let meta = fs::symlink_metadata(&local).map_err(err)?;
            if linked(&meta) {
                if link.is_some() {
                    continue;
                }
                return Err(tr!("Link skipped", "Bağlantı atlandı").into());
            }
            if meta.is_dir() {
                progress.conflicts.bulk.store(true, Ordering::Relaxed);
                self.ensure_directory(&remote)?;
                for entry in fs::read_dir(local).map_err(err)? {
                    let child = entry.map_err(err)?.path();
                    let name = local_name(&child)?;
                    if !sensitive(name) && (link.is_none() || !links::excluded(name)) {
                        pending.push((join(&remote, name), child));
                    }
                }
            } else if meta.is_file() {
                files.push((remote, local));
            }
        }
        // Scan each destination directory once. publish still rechecks the
        // target immediately before committing a replacement or new name.
        let mut listings = std::collections::HashMap::new();
        let mut conflicts = 0;
        let mut seen = std::collections::HashSet::new();
        for (remote, _) in &files {
            progress.check()?;
            if !seen.insert(remote) {
                return Err(format!("{remote} · {}", invalid()));
            }
            let dir = parent_dir(remote);
            if !listings.contains_key(dir) {
                listings.insert(dir, self.list(dir)?);
            }
            if listings.get(dir).is_some_and(|entries| {
                entries
                    .iter()
                    .any(|e| remote.rsplit('/').next() == Some(e.name.as_str()))
            }) {
                conflicts += 1;
            }
        }
        progress.conflicts.count.store(conflicts, Ordering::Relaxed);
        if let Some(offer) = progress
            .offer
            .as_ref()
            .filter(|o| o.folder.load(Ordering::Relaxed))
            && (conflicts == 0 || progress.conflicts.policy.lock().map_err(err)?.is_some())
        {
            progress.ask(
                &offer.link.local.display().to_string(),
                &offer.link.target,
                (None, None),
                (None, None),
                true,
            )?;
        }
        transfer(
            self,
            account,
            progress,
            &files,
            |client, (remote, local)| {
                // Verify again after waiting in the transfer queue.
                if let Some(link) = link {
                    links::watch::validate(link, local)?;
                }
                let file = fs::File::open(local).map_err(err)?;
                let stamp = if link.is_some() {
                    Some(file.metadata().map_err(err)?)
                } else {
                    None
                };
                let mut reader = StableReader {
                    file,
                    stamp,
                    path: local,
                };
                client
                    .publish_known(
                        remote,
                        &mut reader,
                        &local.display().to_string(),
                        progress,
                        listings.get(parent_dir(remote)).ok_or_else(invalid)?,
                    )
                    .map(|_| ())
                    .map_err(|e| format!("{remote} · {e}"))
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_paths_and_connection_limits() {
        for name in [
            "../bad",
            "a\\b",
            "NUL",
            "a/COM1.txt",
            "C:/bad",
            "a/..",
            "foo.",
            "a:stream",
        ] {
            assert!(local_child(Path::new("target"), name).is_err(), "{name}");
        }
        assert!(local_child(Path::new("target"), "görsel/.hidden").is_ok());
        let mut account = Account::new();
        assert_eq!(parallelism(&account, 100), 3);
        account.parallel = u8::MAX;
        assert_eq!(parallelism(&account, 100), 8);
        assert_eq!(parallelism(&account, 2), 2);
        account.parallel = 0;
        assert_eq!(parallelism(&account, 100), 1);
    }
}
