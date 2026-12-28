//! Optional per-user Windows Terminal integration. No edits to settings.json,
//! Command Processor `AutoRun` or the system shell.
use std::{
    fs,
    io::{self, Write},
    path::Path,
};
const CMD_PROFILE: &str = "{0caa0dad-35be-5f56-a8ff-afceeeaa6101}";

fn fragment(exe: &Path) -> io::Result<Vec<u8>> {
    let path = exe.to_str().ok_or(io::ErrorKind::InvalidInput)?;
    if !exe.is_absolute() || path.contains(['%', '"', '\r', '\n']) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let command =
        format!(r#"%SystemRoot%\System32\cmd.exe /d /v:off /c start "" /b /wait "{path}" --cmd"#);
    Ok(serde_json::to_vec_pretty(&serde_json::json!({
        "profiles": [{"updates":CMD_PROFILE,"commandline":command}]
    }))?)
}

pub(crate) fn install(enable: bool) -> io::Result<()> {
    let folder = dirs::data_local_dir()
        .ok_or(io::ErrorKind::NotFound)?
        .join(r"Microsoft\Windows Terminal\Fragments\NotepadDot");
    let file = folder.join("cmd.json");
    let bytes = fragment(&std::env::current_exe()?)?;
    if file.exists() {
        if fs::read(&file)? != bytes {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        if !enable {
            fs::remove_file(file)?;
            let _ = fs::remove_dir(folder);
        }
    } else if enable {
        fs::create_dir_all(&folder)?;
        let mut temp = tempfile::NamedTempFile::new_in(&folder)?;
        temp.write_all(&bytes)?;
        temp.persist_noclobber(file)?;
    }
    Ok(())
}

#[test]
fn terminal_updates_only_cmd_and_quotes_install_directory() -> io::Result<()> {
    let exe = Path::new(r"C:\Test & Apps\Örnek\NotepadDot.exe");
    let value: serde_json::Value = serde_json::from_slice(&fragment(exe)?)?;
    assert_eq!(value["profiles"][0]["updates"], CMD_PROFILE);
    let command = value["profiles"][0]["commandline"]
        .as_str()
        .ok_or(io::ErrorKind::InvalidData)?;
    assert!(command.ends_with(r#""C:\Test & Apps\Örnek\NotepadDot.exe" --cmd"#));
    assert!(fragment(Path::new(r"C:\%TEMP%\app.exe")).is_err());
    Ok(())
}
