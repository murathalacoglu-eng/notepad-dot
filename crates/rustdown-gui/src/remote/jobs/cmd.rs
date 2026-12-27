use super::{Event, Result, Run, Sheet, err};
use std::{
    io::{self, BufRead as _, BufReader, Read as _, Write as _},
    os::windows::process::CommandExt as _,
    path::PathBuf,
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

const LIMIT: u64 = 64 * 1024;
fn active(line: &str) -> bool {
    let s = line.trim_start();
    !s.is_empty() && !s.starts_with('#')
}
impl Sheet {
    pub(super) fn console(name: String) -> Self {
        Self {
            cmd: true,
            name,
            ..Self::default()
        }
    }
    pub(super) fn has_commands(&self) -> bool {
        self.text.lines().any(active)
    }
    pub(super) fn check_folder(&self) -> Result<PathBuf> {
        let path = if self.folder.is_empty() {
            dirs::document_dir()
                .filter(|p| p.is_dir())
                .or_else(dirs::home_dir)
                .ok_or("Çalışma klasörü seçin.")?
        } else {
            PathBuf::from(&self.folder)
        };
        if !path.is_absolute() || !path.is_dir() || path.to_string_lossy().starts_with(r"\\") {
            return Err("Bu bilgisayarda var olan bir çalışma klasörü seçin.".into());
        }
        Ok(path)
    }
    fn batch(&self, mode: Run) -> Result<String> {
        let mut body = String::from("@echo off\r\n@chcp 65001 >nul\r\n");
        let mut found = false;
        for (n, line) in self.text.lines().enumerate() {
            if matches!(mode,Run::One(row) if n!=row) || !active(line) {
                continue;
            }
            if line.contains(['\0', '\r', '\x1a']) || line.len() > 8191 {
                return Err(format!("{}. satır geçersiz veya çok uzun.", n + 1));
            }
            found = true;
            body.push_str(line);
            body.push_str("\r\n");
        }
        if !found {
            return Err("Çalıştırılacak bir komut seçin.".into());
        }
        Ok(body)
    }
}

// Drain both streams even after the visible output limit, so verbose commands
// cannot block on a full pipe. Never store command text or output in history.
fn read_console(mut reader: io::PipeReader, tx: &mpsc::SyncSender<String>) {
    let mut input = BufReader::new((&mut reader).take(LIMIT));
    let mut line = Vec::new();
    while let Ok(n) = input.read_until(b'\n', &mut line) {
        if n == 0 {
            break;
        }
        if tx
            .send(String::from_utf8_lossy(&line).replace("\r\n", "\n"))
            .is_err()
        {
            return;
        }
        line.clear();
    }
    if input.get_ref().limit() == 0 {
        let _ = tx.send("\n… Çıktının ilk 64 KB’ı gösteriliyor.\n".into());
        let _ = io::copy(&mut reader, &mut io::sink());
    }
}

pub(super) fn execute(
    sheet: &Sheet,
    mode: Run,
    stop: &AtomicBool,
    report: &dyn Fn(Event),
) -> Result<String> {
    if stop.load(Ordering::Acquire) {
        return Err("Durduruldu.".into());
    }
    let folder = sheet.check_folder()?;
    let body = sheet.batch(mode)?;
    let mut file = tempfile::Builder::new()
        .prefix("np-")
        .suffix(".cmd")
        .tempfile()
        .map_err(err)?;
    file.write_all(body.as_bytes()).map_err(err)?;
    let script = file.into_temp_path();
    let system = PathBuf::from(std::env::var_os("SystemRoot").ok_or("Windows")?).join("System32");
    let (reader, writer) = io::pipe().map_err(err)?;
    let (tx, rx) = mpsc::sync_channel(1024);
    std::thread::Builder::new()
        .name("task-output".into())
        .spawn(move || read_console(reader, &tx))
        .map_err(err)?;
    let mut child = Command::new(system.join("cmd.exe"))
        .current_dir(folder)
        .creation_flags(0x0800_0000)
        .env("NOTEPAD_TASK_FILE", script.as_os_str())
        .args(["/d", "/v:off", "/s", "/c"])
        .raw_arg("\"\"%NOTEPAD_TASK_FILE%\"\"")
        .stdin(Stdio::null())
        .stdout(writer.try_clone().map_err(err)?)
        .stderr(writer)
        .spawn()
        .map_err(err)?;
    let start = Instant::now();
    let mut done = None;
    loop {
        let mut output = String::new();
        let mut closed = false;
        for _ in 0..512 {
            match rx.try_recv() {
                Ok(line) => output.push_str(&line),
                Err(mpsc::TryRecvError::Disconnected) => {
                    closed = true;
                    break;
                }
                Err(mpsc::TryRecvError::Empty) => break,
            }
        }
        let idle = output.is_empty();
        if !idle {
            report(Event::Output(output));
        }
        if let Some(code) = child.try_wait().map_err(err)? {
            // A separately started program may still have a copy of the pipe.
            if closed || done.get_or_insert_with(Instant::now).elapsed() > Duration::from_secs(2) {
                return if code.success() {
                    Ok("Çıkış kodu 0".into())
                } else {
                    Err(format!("CMD · {code}"))
                };
            }
        } else if stop.load(Ordering::Acquire) || start.elapsed() > Duration::from_secs(3600) {
            let _ = Command::new(system.join("taskkill.exe"))
                .args(["/PID", &child.id().to_string(), "/T", "/F"])
                .creation_flags(0x0800_0000)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            let _ = child.kill();
            let _ = child.wait();
            return Err("Durduruldu veya süre doldu.".into());
        }
        if idle {
            std::thread::sleep(Duration::from_millis(25));
        }
    }
}
