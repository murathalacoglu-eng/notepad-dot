use super::{Op, Project, Result, Review, Setup, runner};
use crate::remote::err;
use std::{
    fmt::Write as _,
    fs,
    io::{Read as _, Seek as _},
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
};

#[cfg(test)]
mod tests;

pub(super) enum Report {
    Done(String),
    Review(Review),
}

fn setup(index: usize, step: Setup) -> Report {
    Report::Review(Review {
        index,
        setup: Some(step),
        ..Review::default()
    })
}

fn sensitive(path: &str) -> bool {
    let lower = path.to_lowercase();
    let name = lower.rsplit('/').next().unwrap_or_default();
    name == ".env"
        || name.starts_with(".env.") && name != ".env.example"
        || matches!(
            name,
            "id_rsa" | "id_ed25519" | "id_ecdsa" | ".netrc" | ".git-credentials"
        )
        || matches!(
            name.rsplit_once('.'),
            Some((_, "key" | "pem" | "pfx" | "p12"))
        )
}

fn executable() -> Result<PathBuf> {
    std::env::var_os("PATH")
        .into_iter()
        .flat_map(|v| std::env::split_paths(&v).collect::<Vec<_>>())
        .chain(std::env::var_os("ProgramFiles").map(|p| PathBuf::from(p).join("Git/cmd")))
        .chain(std::env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("Programs/Git/cmd")))
        .filter(|p| p.is_absolute())
        .map(|p| p.join("git.exe"))
        .find(|p| p.is_file())
        .ok_or_else(|| "Git for Windows bulunamadı.".into())
}

struct Changes<'a> {
    paths: Vec<&'a str>,
    fingerprints: Vec<String>,
    staged: Option<Box<str>>,
}

struct Client<'a> {
    git: PathBuf,
    dir: &'a Path,
    url: String,
    branch: &'a str,
    stop: &'a AtomicBool,
}
impl Client<'_> {
    fn run(&self, dir: &Path, args: &[&str], error: &str) -> Result<String> {
        let mut c = Command::new(&self.git);
        c.current_dir(dir)
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GCM_INTERACTIVE", "never")
            .env("GIT_LITERAL_PATHSPECS", "1")
            .args([
                "-c",
                "core.quotepath=false",
                "-c",
                "protocol.ext.allow=never",
            ]);
        if cfg!(test) || !matches!(args.first(), Some(&"commit" | &"push")) {
            c.args(["-c", "core.hooksPath=NUL"]);
        }
        if !cfg!(test) {
            c.args(["-c", "protocol.file.allow=never"]);
        }
        for var in [
            "GIT_DIR",
            "GIT_WORK_TREE",
            "GIT_INDEX_FILE",
            "GIT_COMMON_DIR",
            "GIT_OBJECT_DIRECTORY",
            "GIT_ALTERNATE_OBJECT_DIRECTORIES",
        ] {
            c.env_remove(var);
        }
        let mut out = tempfile::tempfile().map_err(err)?;
        runner::run_output(
            c.args(args),
            self.stop,
            out.try_clone().map_err(err)?.into(),
        )
        .map_err(|e| {
            if self.stop.load(Ordering::Acquire) {
                e
            } else {
                error.to_owned()
            }
        })?;
        out.rewind().map_err(err)?;
        let mut bytes = vec![];
        out.take(4_000_001).read_to_end(&mut bytes).map_err(err)?;
        if bytes.len() > 4_000_000 {
            return Err("Çok fazla değişiklik var. Önce proje klasörünü kontrol edin.".into());
        }
        String::from_utf8(bytes).map_err(|_| "Dosya adları UTF-8 olarak okunamadı.".into())
    }
    fn git(&self, args: &[&str], error: &str) -> Result<String> {
        self.run(self.dir, args, error)
    }
    fn check(&self) -> Result<()> {
        let meta = self.dir.join(".git");
        if !meta.is_dir() {
            return Err("Bu klasör bir Git deposu değil. Boş bir klasör seçin.".into());
        }
        runner::safe_dir(&meta)?;
        if [
            "index.lock",
            "HEAD.lock",
            "config.lock",
            "MERGE_HEAD",
            "rebase-merge",
            "rebase-apply",
            "CHERRY_PICK_HEAD",
            "REVERT_HEAD",
        ]
        .iter()
        .any(|n| meta.join(n).exists())
        {
            return Err("Depoda başka bir Git işlemi var. Kilitler ve dosyalar korundu.".into());
        }
        let branch = self.git(&["symbolic-ref", "--short", "HEAD"], "Etkin bir dal yok.")?;
        if branch.trim() != self.branch {
            return Err(format!(
                "Yerel dal {} · Beklenen dal {}. Dal değiştirilmedi.",
                branch.trim(),
                self.branch
            ));
        }
        let remotes = self.git(&["remote"], "Git bağlantısı okunamadı.")?;
        if remotes.lines().any(|s| s == "origin") {
            let origin = self.git(&["remote", "get-url", "origin"], "origin okunamadı.")?;
            if !super::repository(origin.trim(), "")
                .eq_ignore_ascii_case(&super::repository(&self.url, ""))
            {
                return Err("Klasör başka bir Git deposuna bağlı. Hedefi kontrol edin.".into());
            }
        }
        Ok(())
    }
    fn status(&self) -> Result<String> {
        self.git(
            &[
                "status",
                "--porcelain=v1",
                "-z",
                "--no-renames",
                "--untracked-files=all",
            ],
            "Yerel değişiklikler okunamadı.",
        )
    }
    fn rev(&self, r: &str) -> Result<String> {
        self.git(&["rev-parse", "--verify", r], "Git sürümü bulunamadı.")
            .map(|s| s.trim().to_owned())
    }
    fn head(&self) -> Result<Option<String>> {
        match self.rev("HEAD") {
            Ok(tip) => Ok(Some(tip)),
            Err(e) => {
                // A symbolic HEAD without its branch ref is normal before commit #1.
                let branch = format!("refs/heads/{}", self.branch);
                if self
                    .git(&["symbolic-ref", "HEAD"], "Dal okunamadı.")?
                    .trim()
                    == branch
                    && self
                        .git(
                            &["for-each-ref", "--format=%(refname)", &branch],
                            "Dal denetlenemedi.",
                        )?
                        .is_empty()
                {
                    Ok(None)
                } else {
                    Err(e)
                }
            }
        }
    }

    fn init(&self, confirm: bool) -> Result<()> {
        for parent in self.dir.ancestors().skip(1) {
            if parent.join(".git").try_exists().map_err(err)? {
                return Err(
                    "Bu klasör başka bir Git deposunun içinde. Projenin kök klasörünü seçin."
                        .into(),
                );
            }
        }
        if self.dir.join("HEAD").exists() && self.dir.join("objects").exists() {
            return Err("Çalışma klasörü olmayan bir Git deposu seçildi.".into());
        }
        if confirm {
            fs::create_dir_all(self.dir).map_err(err)?;
            runner::safe_dir(self.dir)?;
            if self.dir.join(".git").symlink_metadata().is_ok() {
                return Err("Klasör değişti. Yeniden kontrol edin.".into());
            }
            self.git(
                &["init", "-b", self.branch],
                "Yerel Git deposu oluşturulamadı.",
            )?;
            self.git(
                &["remote", "add", "origin", &self.url],
                "GitHub adresi eklenemedi.",
            )?;
        }
        Ok(())
    }

    fn fetch(&self) -> Result<String> {
        let reference = format!("refs/remotes/notepaddot/{}", self.branch);
        self.git(
            &[
                "fetch",
                "--no-tags",
                "--no-recurse-submodules",
                "--",
                &self.url,
                &format!("refs/heads/{}:{reference}", self.branch),
            ],
            "GitHub’a erişilemedi. Bağlantıyı, hesabı ve dalı kontrol edin.",
        )?;
        self.rev(&reference)
    }
    fn clone_new(&self) -> Result<Report> {
        let parent = self.dir.parent().ok_or("Proje klasörü gerekli.")?;
        fs::create_dir_all(parent).map_err(err)?;
        let temp = tempfile::Builder::new()
            .prefix(".np-git-")
            .tempdir_in(parent)
            .map_err(err)?;
        self.run(
            temp.path(),
            &[
                "clone",
                "--single-branch",
                "--branch",
                self.branch,
                "--",
                &self.url,
                "project",
            ],
            "İndirme başarısız. GitHub hesabını, depo adresini ve dalı kontrol edin.",
        )?;
        if self.stop.load(Ordering::Acquire) {
            return Err("Durduruldu.".into());
        }
        let fresh = temp.path().join("project");
        // A pre-existing empty directory must still be empty after the download.
        if self.dir.exists() {
            if fs::read_dir(self.dir).map_err(err)?.next().is_some() {
                return Err("Klasör artık boş değil.".into());
            }
            fs::remove_dir(self.dir).map_err(err)?;
        }
        if let Err(e) = fs::rename(fresh, self.dir) {
            let _ = fs::create_dir(self.dir);
            return Err(err(e));
        }
        Ok(Report::Done("Proje indirildi.".into()))
    }
    fn describe_history(
        &self,
        head: Option<&str>,
        remote: Option<&str>,
        status: &str,
    ) -> Result<(String, Option<String>)> {
        let mut blocked = None;
        let mut summary = String::new();
        if let (Some(local), Some(upstream)) = (head, remote) {
            if local != upstream {
                let reason = "GitHub’da yeni değişiklikler var. Önce yerel çalışmalarınızı koruyup eşitleyin.";
                if self
                    .git(&["merge-base", "--is-ancestor", upstream, local], reason)
                    .is_err()
                {
                    blocked = Some(reason.into());
                } else {
                    summary.push_str("Bekleyen commit’ler\n");
                    summary.push_str(&self.git(
                        &["log", "-12", "--oneline", &format!("{upstream}..HEAD")],
                        "Commit listesi okunamadı.",
                    )?);
                    summary.push_str(&self.git(
                        &["diff", "--stat", "--no-ext-diff", upstream, "HEAD"],
                        "Commit farkı okunamadı.",
                    )?);
                }
            } else if status.is_empty() {
                blocked = Some("Gönderilecek değişiklik yok.".into());
            }
        } else if head.is_some() {
            let count = self.git(&["rev-list", "--count", "HEAD"], "Geçmiş okunamadı.")?;
            let _ = writeln!(
                summary,
                "Yerel geçmişin tamamı gönderilecek · {} commit",
                count.trim()
            );
            summary.push_str(&self.git(&["log", "-12", "--oneline", "HEAD"], "Geçmiş okunamadı.")?);
            let history = self.git(
                &[
                    "log",
                    "--name-only",
                    "-z",
                    "--format=",
                    "--no-renames",
                    "HEAD",
                ],
                "Dosya geçmişi okunamadı.",
            )?;
            if let Some(path) = history.split('\0').find(|p| sensitive(p)) {
                blocked = Some(format!(
                    "Geçmişte hassas dosya olabilir · {path}. Gönderim durduruldu."
                ));
            }
            summary.push_str("Commit’teki dosyalar\n");
            summary.push_str(&self.git(
                &["ls-tree", "-r", "--name-only", "HEAD"],
                "Dosya listesi okunamadı.",
            )?);
        }
        Ok((summary, blocked))
    }
    fn inspect_files<'a>(
        &self,
        status: &'a str,
        first: bool,
        summary: &mut String,
        blocked: &mut Option<String>,
    ) -> Result<Changes<'a>> {
        let mut mixed = false;
        let mut present = 0;
        let mut omitted = 0;
        let mut disk = String::new();
        let mut paths = Vec::new();
        let mut fingerprints = Vec::new();
        for entry in status.split_terminator('\0') {
            let path = entry.get(3..).ok_or("Git dosya adı okunamadı.")?;
            let file = self.dir.join(path);
            if self.stop.load(Ordering::Acquire) {
                return Err("Durduruldu.".into());
            }
            let code = entry.get(..2).ok_or("Git durumu okunamadı.")?;
            let removed = code == "AD" && first;
            if !removed && sensitive(path) {
                *blocked = Some(format!(
                    "Hassas dosya olabilir · {path}. Gönderim durduruldu."
                ));
            }
            if path.contains(['\r', '\n']) || !file.starts_with(self.dir) {
                return Err("Geçersiz dosya yolu.".into());
            }
            if first && matches!(code, "AM" | "AD") {
                mixed = true;
            } else if !matches!(code, "??" | "A " | " D" | "D " | "M " | " M" | "T " | " T") {
                *blocked =
                    Some("Kısmen hazırlanmış veya çakışan dosyaları önce Git’te çözün.".into());
            }
            let label = match code {
                "??" | "A " => "Yeni          ",
                "AM" => "Son hâli      ",
                "AD" => "Gönderilmiyor ",
                "D " | " D" => "Silindi       ",
                _ => "Değişti       ",
            };
            disk.push_str(label);
            disk.push_str(path);
            disk.push('\n');
            if removed {
                omitted += 1;
            } else {
                present += 1;
            }
            if file.try_exists().map_err(err)? {
                if !file.symlink_metadata().map_err(err)?.is_file() {
                    return Err(format!("Alt depo veya bağlantı · {path}"));
                }
                fingerprints.push(runner::fingerprint(&file)?);
            }
            paths.push(path);
        }
        if !disk.is_empty() {
            if first {
                let _ = writeln!(
                    summary,
                    "Gönderilecek {present} dosya · Diskten silinmiş {omitted} dosya hariç"
                );
            } else {
                summary.push_str("Yerel dosyalar\n");
            }
            summary.push_str(&disk);
        }
        if first && present == 0 && blocked.is_none() {
            *blocked = Some("İlk commit için klasöre en az bir dosya ekleyin.".into());
        }
        let staged = if mixed {
            // Preserve the exact staged tree, including staged files since deleted on disk.
            Some(
                self.git(&["write-tree"], "Hazırlanmış dosyalar doğrulanamadı.")?
                    .trim()
                    .into(),
            )
        } else {
            None
        };
        Ok(Changes {
            paths,
            fingerprints,
            staged,
        })
    }

    fn scheduled_send(&self, index: usize) -> Result<Report> {
        if !self.dir.join(".git").is_dir() {
            return Err("İlk gönderim için projeden Gönder’i açın.".into());
        }
        let Report::Review(mut review) = self.execute(index, &Op::Inspect)? else {
            return Err("Gönderim önizlemesi alınamadı.".into());
        };
        if review.setup.is_some() {
            return Err("GitHub adresini ve erişiminizi kontrol edin.".into());
        }
        let (Some(head), Some(remote)) = (&review.head, &review.remote) else {
            return Err("İlk gönderimi elle onaylayın.".into());
        };
        if head == remote && review.status.is_empty() {
            return Ok(Report::Done("Gönderilecek değişiklik yok.".into()));
        }
        if let Some(reason) = review.blocked {
            return Err(reason);
        }
        if head != remote {
            let files = self.git(
                &[
                    "log",
                    "--name-only",
                    "-z",
                    "--format=",
                    "--no-renames",
                    &format!("{remote}..{head}"),
                ],
                "Commit geçmişi doğrulanamadı.",
            )?;
            if files.split('\0').any(sensitive) {
                return Err("Bekleyen commit’lerde hassas dosya olabilir. Gönderilmedi.".into());
            }
        }
        review.message = "Zamanlanmış güncelleme".into();
        self.execute(index, &Op::Send(review))
    }
    fn execute(&self, index: usize, op: &Op) -> Result<Report> {
        runner::safe_dir(self.dir)?;
        if matches!(op, Op::Download)
            && (!self.dir.exists() || fs::read_dir(self.dir).map_err(err)?.next().is_none())
        {
            return self.clone_new();
        }
        let inspect = matches!(op, Op::Inspect | Op::Init);
        if inspect && !self.dir.join(".git").try_exists().map_err(err)? {
            self.init(matches!(op, Op::Init))?;
            if matches!(op, Op::Inspect) {
                return Ok(setup(index, Setup::Init));
            }
        }
        self.check()?;
        let head = self.head()?;
        if matches!(op, Op::Download) {
            let Some(local) = head else {
                return Err("Yerel dalda ilk commit yok. Gönder ile dosyaları inceleyin veya boş bir klasöre indirin.".into());
            };
            let dirty = "Yerel değişiklikler korundu. Önce Gönder ile inceleyin.";
            if !self.status()?.is_empty() {
                return Err(dirty.into());
            }
            let remote = self.fetch()?;
            self.check()?;
            if self.rev("HEAD")? != local || !self.status()?.is_empty() {
                return Err(dirty.into());
            }
            if remote == local {
                return Ok(Report::Done("Zaten güncel.".into()));
            }
            self.git(
                &["merge-base", "--is-ancestor", &local, &remote],
                "Yerel commit’ler korundu. Gönder ile farkları inceleyin.",
            )?;
            self.git(
                &[
                    "merge",
                    "--ff-only",
                    "--no-overwrite-ignore",
                    "--no-edit",
                    &remote,
                ],
                "Güncelleme yapılamadı. Dosyalarınızı ve Git durumunu kontrol edin.",
            )?;
            return Ok(Report::Done("Güncellendi.".into()));
        }

        // A missing branch, inaccessible repository and empty remote are different states.
        let fetch = head.as_ref().map(|_| self.fetch());
        let remote = if let Some(Ok(tip)) = fetch {
            Some(tip)
        } else {
            if self.stop.load(Ordering::Acquire) {
                return Err("Durduruldu.".into());
            }
            match self.git(&["ls-remote", "--refs", "--", &self.url], "GitHub deposuna erişilemedi.") {
                    Ok(refs) if refs.is_empty() => None,
                    Ok(_) if head.is_none() => return Err("GitHub deposu dolu, yerel dalda ilk commit yok. Önce boş bir klasöre indirin. Yerel dosyalar korundu.".into()),
                    Ok(refs) => {
                        let wanted = format!("refs/heads/{}", self.branch);
                        if refs.lines().any(|s| s.split_once('\t').is_some_and(|(_, r)| r == wanted)) {
                            return Err("Uzak dal indirilemedi. Bağlantıyı ve Git izinlerini kontrol edin.".into());
                        }
                        return Err(format!("GitHub deposu dolu ancak {} dalı bulunamadı. Projeyi düzenleyip dalı kontrol edin.", self.branch));
                    }
                    Err(_) if inspect && !self.stop.load(Ordering::Acquire) => return Ok(setup(index, Setup::Remote)),
                    Err(e) => return Err(e),
                }
        };
        self.check()?;
        if self.head()? != head {
            return Err("Yerel sürüm değişti. Tekrar deneyin.".into());
        }
        let status = self.status()?;
        let (mut summary, mut blocked) =
            self.describe_history(head.as_deref(), remote.as_deref(), &status)?;
        let Changes {
            paths,
            fingerprints,
            staged,
        } = self.inspect_files(&status, head.is_none(), &mut summary, &mut blocked)?;
        let Op::Send(review) = op else {
            return Ok(Report::Review(Review {
                index,
                message: if head.is_none() {
                    "İlk kayıt"
                } else {
                    "guncelle"
                }
                .into(),
                head,
                remote,
                status,
                summary,
                blocked,
                fingerprints,
                staged,
                ..Review::default()
            }));
        };
        if let Some(reason) = blocked {
            return Err(reason);
        }
        if review.index != index
            || review.setup.is_some()
            || review.blocked.is_some()
            || review.message.trim().is_empty()
            || review.head != head
            || review.remote != remote
            || status != review.status
            || fingerprints != review.fingerprints
            || staged != review.staged
            || staged.is_some() && !review.use_disk
        {
            return Err(
                "Önizlemeden sonra değişiklik oldu veya onay eksik. Tekrar inceleyin.".into(),
            );
        }
        if let Some(tree) = staged {
            self.git(
                &[
                    "update-ref",
                    &format!("refs/notepaddot/first-index/{tree}"),
                    &tree,
                ],
                "Hazırlanmış dosyalar yedeklenemedi. Gönderim durduruldu.",
            )?;
        }
        if !paths.is_empty() {
            let mut file = tempfile::NamedTempFile::new().map_err(err)?;
            use std::io::Write as _;
            file.write_all(paths.join("\0").as_bytes()).map_err(err)?;
            self.git(
                &[
                    "add",
                    "-A",
                    "--pathspec-file-nul",
                    &format!("--pathspec-from-file={}", file.path().display()),
                ],
                "Dosyalar hazırlanamadı.",
            )?;
            self.git(
                &["commit", "-m", review.message.trim()],
                "Commit oluşturulamadı. Git kullanıcı adını ve e-postayı kontrol edin.",
            )?;
        }
        let tip = self.rev("HEAD")?;
        self.check()?;
        let unchanged = if paths.is_empty() {
            head.as_ref() == Some(&tip)
        } else if let Some(old) = &head {
            self.rev("HEAD^")? == *old
        } else {
            self.git(
                &["rev-list", "--parents", "-n", "1", &tip],
                "İlk commit doğrulanamadı.",
            )?
            .trim()
                == tip
        };
        if !unchanged {
            return Err("Gönderim sırasında dal değişti. Tekrar inceleyin.".into());
        }
        self.git(&["push","--",&self.url,&format!("{tip}:refs/heads/{}",self.branch)],"Push başarısız. Yerel commit korundu. Yetkiyi ve uzak dalı kontrol edip tekrar deneyin.")?;
        Ok(Report::Done("GitHub’a gönderildi.".into()))
    }
}
pub(super) fn scheduled_send(p: &Project, index: usize, stop: &AtomicBool) -> Result<Report> {
    p.validate()?;
    Client {
        git: executable()?,
        dir: Path::new(&p.folder),
        url: p.url(),
        branch: &p.branch,
        stop,
    }
    .scheduled_send(index)
}
pub(super) fn execute(p: &Project, index: usize, op: &Op, stop: &AtomicBool) -> Result<Report> {
    p.validate()?;
    Client {
        git: match executable() {
            Ok(path) => path,
            Err(_) if matches!(op, Op::Inspect) => return Ok(setup(index, Setup::InstallGit)),
            Err(e) => return Err(e),
        },
        dir: Path::new(&p.folder),
        url: p.url(),
        branch: &p.branch,
        stop,
    }
    .execute(index, op)
}
