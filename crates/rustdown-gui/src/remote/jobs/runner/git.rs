use super::{Command, Path, Result, git_valid};
use crate::remote::jobs::script;

#[derive(Clone, Copy)]
pub(super) enum Step {
    Status,
    Remote,
    Head,
    Clone,
}

pub(super) struct Project<'a> {
    pub url: String,
    pub branch: &'a str,
    pub dest: &'a Path,
    pub temp: &'a Path,
    pub flags: &'a [&'a str],
}

pub(super) fn url(repo: &str, branch: &str) -> Result<String> {
    if !git_valid(repo, branch) {
        return Err("Depoyu hesap/depo biçiminde ve geçerli bir dal ile yazın.".into());
    }
    Ok(format!("https://github.com/{repo}.git"))
}

impl Project<'_> {
    pub(super) fn command(&self, git: &Path, step: Step) -> Command {
        let mut c = Command::new(git);
        c.env("GIT_TERMINAL_PROMPT", "0")
            .env("GCM_INTERACTIVE", "never")
            .args([
                "-c",
                "core.hooksPath=NUL",
                "-c",
                "protocol.file.allow=never",
            ]);
        match step {
            Step::Status => c.current_dir(self.dest).args([
                "status",
                "--porcelain",
                "--ignored",
                "--untracked-files=normal",
            ]),
            Step::Remote => c.current_dir(self.temp).args([
                "ls-remote",
                "--exit-code",
                "--heads",
                &self.url,
                &format!("refs/heads/{}", self.branch),
            ]),
            Step::Head => c.current_dir(self.dest).args(["rev-parse", "HEAD"]),
            Step::Clone => c
                .current_dir(self.temp)
                .arg("clone")
                .args(self.flags)
                .args(["--branch", self.branch, "--", &self.url])
                .arg(self.temp.join("project")),
        };
        c
    }
}

pub(super) fn display(command: &Command) -> String {
    let args = command
        .get_args()
        .map(|s| s.to_string_lossy().into_owned())
        .collect::<Vec<_>>();
    format!("git {}", script::join_with(&args, " "))
}

pub(in crate::remote::jobs) fn preview(
    values: &[String],
    flags: &[&str],
) -> Result<Vec<(&'static str, String)>> {
    let [repo, branch, folder, ..] = values else {
        return Err("GIT  hesap/depo  dal  klasör".into());
    };
    let url = url(repo, branch)?;
    let dest = Path::new(folder);
    let parent = dest
        .parent()
        .filter(|_| dest.is_absolute())
        .ok_or("Tam klasör yolunu yazın.")?;
    let temp = parent.join(".np-sync-XXXXXX");
    let project = Project {
        url,
        branch,
        dest,
        temp: &temp,
        flags,
    };
    let status = match values.get(3).map(String::as_str) {
        None => "Mevcut depoyu kontrol et · Yerel değişiklik varsa dur",
        Some("ARŞİV") => {
            "Mevcut depoyu kontrol et · Yerel değişiklik varsa eski kopyayı saklayarak yenile"
        }
        Some(_) => return Err("Son alanı boş bırakın veya ARŞİV yazın.".into()),
    };
    Ok([
        (status, Step::Status),
        (
            "Yerel değişiklik yoksa GitHub’daki dalı sorgula",
            Step::Remote,
        ),
        (
            "Yerel sürümü karşılaştır · Dal ve sürüm aynıysa bitir",
            Step::Head,
        ),
        (
            "İlk kurulumda veya yenileme gerektiğinde geçici klasöre indir",
            Step::Clone,
        ),
        (
            "Mevcut depoyu değiştirmeden önce tekrar kontrol et",
            Step::Status,
        ),
    ]
    .into_iter()
    .map(|(title, step)| (title, display(&project.command(Path::new("git"), step))))
    .collect())
}
