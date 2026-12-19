//! Opt-in for this session only. No PATH discovery, shell commands, project
//! working directory, user file paths or automatic downloads.
use super::{AtomicBool, Duration, Instant, Ordering, Style, invalid};
use std::{
    io::{Read, Write},
    path::Path,
    process::{Command, Stdio},
};
pub(super) fn tool(lang: &str) -> Option<&'static str> {
    match lang {
        "Rust" => Some("rustfmt.exe"),
        "Python" => Some("ruff.exe"),
        "Go" => Some("gofmt.exe"),
        "C" | "C++" | "C#" | "Java" => Some("clang-format.exe"),
        _ => None,
    }
}
pub(super) fn valid(path: &Path, lang: &str) -> bool {
    path.is_absolute()
        && path
            .file_name()
            .and_then(|name| name.to_str())
            .zip(tool(lang))
            .is_some_and(|(name, exe)| name.eq_ignore_ascii_case(exe))
}
pub(super) fn run(
    exe: &Path,
    lang: &str,
    style: Style,
    source: &str,
    cancel: &AtomicBool,
) -> Result<String, String> {
    if !valid(exe, lang) {
        return Err(invalid());
    }
    let folder = tempfile::tempdir().map_err(|e| e.to_string())?;
    let mut cmd = Command::new(exe);
    match lang {
        "Rust" => {
            cmd.args([
                "--emit",
                "stdout",
                "--edition",
                "2024",
                "--config",
                &format!(
                    "max_width={},hard_tabs={},tab_spaces={}",
                    style.columns, style.tabs, style.width
                ),
            ]);
        }
        "Python" => {
            cmd.args([
                "format",
                "--isolated",
                "--no-cache",
                "--line-length",
                &style.columns.to_string(),
                "-",
            ]);
        }
        "Go" => {}
        _ => {
            let extension = match lang {
                "C" => "c",
                "C#" => "cs",
                "Java" => "java",
                _ => "cpp",
            };
            cmd.arg(format!("--assume-filename=input.{extension}"))
                .arg(format!(
                    "--style={{BasedOnStyle: {}, IndentWidth: {}, ColumnLimit: {}, UseTab: {}}}",
                    if lang == "C#" { "Microsoft" } else { "Google" },
                    style.width,
                    style.columns,
                    if style.tabs {
                        "ForIndentation"
                    } else {
                        "Never"
                    }
                ));
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd
        .current_dir(folder.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let starting = Instant::now();
    let result = std::thread::scope(|scope| -> std::io::Result<String> {
        let mut stdin = child
            .stdin
            .take()
            .ok_or_else(|| std::io::Error::other(invalid()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| std::io::Error::other(invalid()))?;
        let writer = scope.spawn(move || stdin.write_all(source.as_bytes()));
        let reader = scope.spawn(move || {
            let mut out = String::new();
            stdout
                .take(8 * 1024 * 1024 + 1)
                .read_to_string(&mut out)
                .map(|_| out)
        });
        let status = loop {
            if cancel.load(Ordering::Relaxed) || starting.elapsed() > Duration::from_secs(10) {
                let _ = child.kill();
                let _ = child.wait();
                return Err(std::io::Error::other(tr!("Cancelled", "İptal edildi")));
            }
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => std::thread::sleep(Duration::from_millis(8)),
                Err(e) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(e);
                }
            }
        };
        if !status.success() {
            return Err(std::io::Error::other(invalid()));
        }
        writer
            .join()
            .map_err(|_| std::io::Error::other(invalid()))??;
        reader
            .join()
            .map_err(|_| std::io::Error::other(invalid()))?
    });
    result.map_err(|e| e.to_string())
}
