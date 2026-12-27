mod git;
use super::Event;
use super::{Item, Kind, Result, err, vault};
use crate::remote::database::Book;
use git::Step;
pub(super) use git::preview as git_preview;
use sha2::{Digest as _, Sha256};
use std::{
    fs,
    os::windows::{fs::MetadataExt as _, process::CommandExt as _},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

fn slug(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with(['.', '-'])
        && !s.contains("..")
        && s.len() < 128
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}
pub(super) fn git_valid(repo: &str, branch: &str) -> bool {
    repo.split_once('/')
        .is_some_and(|(a, b)| slug(a) && slug(b))
        && branch.split('/').all(slug)
}
pub(super) fn safe_dir(p: &Path) -> Result<()> {
    if !p.is_absolute()
        || p.parent().is_none()
        || p.components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
        || p.to_string_lossy().starts_with(r"\\")
    {
        return Err("Yerel bir alt klasör seçin.".into());
    }
    for dir in p.ancestors() {
        if dir.try_exists().map_err(err)? {
            let meta = dir.symlink_metadata().map_err(err)?;
            if !meta.is_dir() || meta.file_attributes() & 0x400 != 0 {
                return Err("Bağlantılı klasör kullanılamaz.".into());
            }
        }
    }
    Ok(())
}
pub(super) fn fingerprint(p: &Path) -> Result<String> {
    let mut f = fs::File::open(p).map_err(err)?;
    if !p.is_absolute() || !f.metadata().map_err(err)?.is_file() {
        return Err("Yerel dosya seçin.".into());
    }
    let mut digest = Sha256::new();
    std::io::copy(&mut f, &mut digest).map_err(err)?;
    Ok(format!("{:x}", digest.finalize()))
}
fn run(cmd: &mut Command, stop: &AtomicBool) -> Result<()> {
    run_output(cmd, stop, Stdio::null())
}
pub(super) fn run_output(cmd: &mut Command, stop: &AtomicBool, output: Stdio) -> Result<()> {
    if stop.load(Ordering::Acquire) {
        return Err("Durduruldu".into());
    }
    let mut child = cmd
        .creation_flags(0x0800_0000)
        .stdin(Stdio::null())
        .stdout(output)
        .stderr(Stdio::null())
        .spawn()
        .map_err(err)?;
    let start = Instant::now();
    loop {
        if let Some(code) = child.try_wait().map_err(err)? {
            return if code.success() {
                Ok(())
            } else {
                Err(format!("İşlem başarısız · {code}"))
            };
        }
        if stop.load(Ordering::Acquire) || start.elapsed() > Duration::from_secs(3600) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("İşlem durduruldu veya zaman aşımı.".into());
        }
        std::thread::sleep(Duration::from_millis(120));
    }
}
fn custom(job: &Item, stop: &AtomicBool) -> Result<String> {
    let p = Path::new(&job.path);
    let dir = p.parent().ok_or("Klasör yok")?;
    safe_dir(dir)?;
    if job.hash.is_empty() || fingerprint(p)? != job.hash {
        return Err("Dosya değişti. İçeriği inceleyip görevi tekrar kaydedin.".into());
    }
    let system = PathBuf::from(std::env::var_os("SystemRoot").ok_or("Windows")?).join("System32");
    let mut cmd =
        match p
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str()
        {
            "exe" => Command::new(p),
            "ps1" => {
                let mut c = Command::new(system.join(r"WindowsPowerShell\v1.0\powershell.exe"));
                c.args(["-NoProfile", "-NonInteractive", "-File"]).arg(p);
                c
            }
            "cmd" | "bat"
                if !job
                    .path
                    .contains(['%', '!', '^', '&', '|', '(', ')', '<', '>', '"', '\r', '\n']) =>
            {
                let mut c = Command::new(system.join("cmd.exe"));
                c.args(["/d", "/s", "/c"])
                    .raw_arg(format!("\"\"{}\"\"", job.path));
                c
            }
            _ => return Err(
                "BAT, CMD, PS1 veya EXE seçin. Komut dosyası yolunda özel karakter kullanmayın."
                    .into(),
            ),
        };
    run(cmd.current_dir(dir), stop)?;
    Ok("Tamamlandı · çıkış kodu 0".into())
}
fn synchronize(
    job: &Item,
    stop: &AtomicBool,
    flags: &[&str],
    report: &dyn Fn(Event),
) -> Result<String> {
    let url = git::url(&job.repo, &job.branch)?;
    let dest = Path::new(&job.path);
    safe_dir(dest)?;
    let parent = dest.parent().ok_or("Hedef klasörü seçin.")?;
    fs::create_dir_all(parent).map_err(err)?;
    let exists = dest.try_exists().map_err(err)?;
    if exists {
        let git = dest.join(".git");
        if !git.is_dir() {
            return Err("Hedef ayrı bir Git deposu değil. Yeni bir klasör seçin.".into());
        }
        safe_dir(&git)?;
        let config = fs::read_to_string(git.join("config")).map_err(err)?;
        if !config.lines().any(|line| {
            line.trim().strip_prefix("url = ").is_some_and(|v| {
                v.trim_end_matches(".git")
                    .eq_ignore_ascii_case(url.trim_end_matches(".git"))
            })
        }) {
            return Err("Hedef depo adresi doğrulanamadı. Yeni bir klasör seçin.".into());
        }
    }
    let git = std::env::var_os("PATH")
        .and_then(|v| {
            std::env::split_paths(&v)
                .filter(|d| d.is_absolute())
                .map(|p| p.join("git.exe"))
                .find(|p| p.is_file())
        })
        .ok_or("Git bulunamadı.")?;
    let temp = tempfile::Builder::new()
        .prefix(".np-sync-")
        .tempdir_in(parent)
        .map_err(err)?;
    let new = temp.path().join("project");
    let project = git::Project {
        url,
        branch: &job.branch,
        dest,
        temp: temp.path(),
        flags,
    };
    let command = |step| {
        let cmd = project.command(&git, step);
        report(Event::Output(format!(
            "[{}] {}\n",
            job.repo,
            git::display(&cmd)
        )));
        cmd
    };
    let status = || -> Result<bool> {
        let output = command(Step::Status)
            .creation_flags(0x0800_0000)
            .stdin(Stdio::null())
            .output()
            .map_err(err)?;
        if !output.status.success() {
            return Err("Yerel değişiklikler denetlenemedi.".into());
        }
        if !output.stdout.is_empty() && !job.archive {
            return Err(
                "Yerel dosyalar var. Kopya korundu. Arşivli eşitlemeyi seçebilirsiniz.".into(),
            );
        }
        Ok(output.stdout.is_empty())
    };
    if exists && status()? {
        let remote = temp.path().join("ref");
        run_output(
            &mut command(Step::Remote),
            stop,
            fs::File::create(&remote).map_err(err)?.into(),
        )
        .map_err(|e| format!("GitHub erişimi ve dal adını kontrol edin · {e}"))?;
        let current = command(Step::Head)
            .creation_flags(0x0800_0000)
            .output()
            .map_err(err)?;
        let reference = fs::read_to_string(remote).map_err(err)?;
        let branch = fs::read_to_string(dest.join(".git/HEAD")).map_err(err)?;
        if current.status.success()
            && branch.trim() == format!("ref: refs/heads/{}", job.branch)
            && reference.split_whitespace().next()
                == Some(String::from_utf8_lossy(&current.stdout).trim())
        {
            return Ok("Zaten güncel.".into());
        }
    }
    run(&mut command(Step::Clone), stop).map_err(|e| {
        format!("GitHub erişimini, dalı ve Git kimlik yöneticisini kontrol edin · {e}")
    })?;
    if !new.join(".git").is_dir() || stop.load(Ordering::Relaxed) {
        return Err("Kopya hazır değil.".into());
    }
    if !exists {
        fs::rename(&new, dest).map_err(err)?;
        return Ok("Depo indirildi.".into());
    }
    status()?;
    if stop.load(Ordering::Relaxed) {
        return Err("Durduruldu".into());
    }
    let old = parent.join(format!(
        ".np-{}-{}",
        dest.file_name().unwrap_or_default().to_string_lossy(),
        vault::unique()
    ));
    swap(dest, &new, &old)?;
    Ok(format!("Güncel · Önceki kopya {}", old.display()))
}
fn swap(dest: &Path, new: &Path, old: &Path) -> Result<()> {
    fs::rename(dest, old).map_err(err)?;
    if let Err(e) = fs::rename(new, dest) {
        fs::rename(old, dest).map_err(|_| format!("Eski kopya korundu · {}", old.display()))?;
        return Err(err(e));
    }
    Ok(())
}
pub(super) fn execute(
    job: &Item,
    book: &Book,
    stamp: &str,
    stop: &AtomicBool,
    flags: &[&str],
    report: &dyn Fn(Event),
) -> Result<String> {
    match job.kind {
        Kind::Database => {
            let folder = Path::new(&job.path);
            safe_dir(folder)?;
            fs::create_dir_all(folder).map_err(err)?;
            let name = job
                .name
                .chars()
                .filter(|c| c.is_alphanumeric() || *c == '-')
                .take(48)
                .collect::<String>();
            let path = folder.join(format!("np-{name}-{stamp}-{}.sql", vault::unique()));
            book.scheduled_dump(&job.source, &job.database, &job.target, &path, stop, flags)
        }
        Kind::Git => synchronize(job, stop, flags, report),
        Kind::Command => custom(job, stop),
        Kind::Custom => Err("Hazır işlem bulunamadı.".into()),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_command_checks_content_before_launch() -> Result<()> {
        let dir = tempfile::tempdir().map_err(err)?;
        let file = dir.path().join("local task.cmd");
        fs::write(&file, "@echo success>result.txt\r\n").map_err(err)?;
        let job = Item {
            path: file.display().to_string(),
            hash: fingerprint(&file)?,
            kind: Kind::Command,
            ..Item::default()
        };
        let stop = AtomicBool::new(false);
        custom(&job, &stop)?;
        fs::write(&file, "@echo changed>result.txt\r\n").map_err(err)?;
        assert!(custom(&job, &stop).is_err());
        assert_eq!(
            fs::read_to_string(dir.path().join("result.txt"))
                .map_err(err)?
                .trim(),
            "success"
        );
        Ok(())
    }
    #[test]
    fn failed_swap_keeps_the_original() -> Result<()> {
        let tmp = tempfile::tempdir().map_err(err)?;
        let old = tmp.path().join("old");
        let dst = tmp.path().join("dst");
        fs::create_dir(&dst).map_err(err)?;
        assert!(swap(&dst, &tmp.path().join("missing"), &old).is_err());
        assert!(dst.is_dir() && !old.exists());
        Ok(())
    }
    #[test]
    fn only_repository_and_branch_names_are_allowed() {
        assert!(git_valid("owner/site", "release/v1"));
        assert!(!git_valid("owner/site", "--bad"));
        assert!(!git_valid("owner/../site", "main"));
    }
}
