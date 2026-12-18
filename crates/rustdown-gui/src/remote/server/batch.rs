//! A single confirmed operation owns the worker pool. Reuse the authenticated
//! connection and let the remaining workers share the same file list.
use super::{Account, Connection, Progress, Result, Server, connect, err, safe_name};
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
fn linked(meta: &fs::Metadata) -> bool {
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
        let mut temp =
            tempfile::NamedTempFile::new_in(local.parent().ok_or_else(invalid)?).map_err(err)?;
        self.download(remote, temp.as_file_mut(), progress)?;
        progress.check()?;
        temp.persist_noclobber(local).map_err(err)?;
        Ok(())
    }
    pub(in crate::remote) fn download_tree(
        &mut self,
        account: &Account,
        root: &str,
        dest: &Path,
        progress: &Progress,
    ) -> Result<()> {
        let plan = self.walk(root, progress)?;
        let prefix = parent_dir(root).trim_end_matches('/');
        let path = |remote: &str| local_child(dest, &remote[prefix.len() + 1..]);
        let dirs = plan
            .directories
            .iter()
            .map(|s| path(s))
            .collect::<Result<Vec<_>>>()?;
        let files = plan
            .files
            .iter()
            .map(|s| path(s))
            .collect::<Result<Vec<_>>>()?;
        // Create every directory exclusively, including the root. Never follow
        // an existing junction or merge a download into an unrelated tree.
        for dir in dirs {
            progress.check()?;
            fs::create_dir(&dir).map_err(|e| format!("{} · {e}", dir.display()))?;
        }
        let pairs: Vec<_> = plan.files.into_iter().zip(files).collect();
        transfer(
            self,
            account,
            progress,
            &pairs,
            |client, (remote, local)| {
                client
                    .download_file(remote, local, progress)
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
        self.upload_items(
            account,
            vec![(remote.to_owned(), local.to_owned())],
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
        self.upload_items(account, items, progress)
    }
    fn upload_items(
        &mut self,
        account: &Account,
        mut pending: Vec<(String, PathBuf)>,
        progress: &Progress,
    ) -> Result<()> {
        let mut files = Vec::new();
        while let Some((remote, local)) = pending.pop() {
            progress.check()?;
            let meta = fs::symlink_metadata(&local).map_err(err)?;
            if linked(&meta) {
                return Err(tr!("Link skipped", "Bağlantı atlandı").into());
            }
            if meta.is_dir() {
                self.mkdir(&remote)?;
                for entry in fs::read_dir(local).map_err(err)? {
                    let child = entry.map_err(err)?.path();
                    let name = local_name(&child)?;
                    if !sensitive(name) {
                        pending.push((join(&remote, name), child));
                    }
                }
            } else if meta.is_file() {
                files.push((remote, local));
            }
        }
        transfer(
            self,
            account,
            progress,
            &files,
            |client, (remote, local)| {
                let file = fs::File::open(local).map_err(err)?;
                client
                    .publish(remote, file, None, progress)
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
