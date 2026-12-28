use super::*;

#[test]
fn split_prompt_requires_current_session_marker() {
    let mut marker = Prompt::new();
    let input = format!("\x1b[0m\x1b]{}D:\\Örnek\x1b\\", marker.prefix);
    assert_eq!(marker.observe(b"\x1b]133;A;other:C:\\Other\x07"), None);
    let mut paths = Vec::new();
    for byte in input.as_bytes() {
        paths.extend(marker.observe(&[*byte]));
    }
    assert_eq!(paths, [PathBuf::from(r"D:\Örnek")]);
}

#[test]
fn prompt_only_and_unicode() {
    let mut editor = Line::default();
    let mut press = |key: &[u8]| editor.input(key, 80);
    assert_eq!(press(b"password"), (String::new(), b"password".to_vec()));
    editor.ready(PathBuf::from(r"C:\"));
    editor.input("echo çİ🙂x".as_bytes(), 80);
    editor.input(b"\x1b[D", 80);
    editor.input(b"\x7f", 80);
    editor.input("ş".as_bytes(), 80);
    assert_eq!(editor.input(b"\r", 80).1, "echo çİşx\r".as_bytes());
    assert_eq!(editor.input(b"test", 80).1, b"test");
    assert!(editor.history.is_empty());
}

#[test]
fn git_completion_history_and_batches() -> std::io::Result<()> {
    let dir = tempfile::tempdir()?;
    std::fs::create_dir(dir.path().join("Start Menu"))?;
    let mut editor = Line::default();
    editor.ready(dir.path().to_owned());
    editor.input(b"git sta", 80);
    let (render, bytes) = editor.input(b"\0", 80);
    assert!(render.contains("[1/2]") && bytes.is_empty());
    editor.input(b"\t", 80);
    assert_eq!(editor.text, "git status");
    editor.input(b"\x1b[Z", 80);
    assert_eq!(editor.text, "git stash");
    editor.input(b"\x1b", 80);
    editor.history = vec!["git branch".into(), "git status".into()];
    editor.input(b"git b", 80);
    assert_eq!(editor.hint(), "ranch");
    editor.input(b"\x1b[C", 80);
    assert_eq!(editor.text, "git branch");
    editor.input(b"\x1b", 80);
    editor.input(b"\x1b[A", 80);
    editor.input(b"\x1b[A", 80);
    editor.input(b"\x1b[B", 80);
    assert_eq!(editor.text, "git branch");
    editor.input(b"\x1b", 80);
    assert_eq!(editor.input(b"echo a\recho b\r", 80).1, b"echo a\recho b\r");
    Ok(())
}
