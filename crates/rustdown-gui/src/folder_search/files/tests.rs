use super::*;
type TestResult = Result<(), Box<dyn std::error::Error>>;

fn replacement(text: &str, replace: &str) -> Query {
    Query {
        text: text.to_owned(),
        replace: replace.to_owned(),
        mode: Mode::Replace,
        ..Query::default()
    }
}

fn changes(report: Report) -> Vec<Edit> {
    report
        .groups
        .into_iter()
        .filter(|g| g.selected)
        .filter_map(|g| g.edit)
        .collect()
}

#[test]
fn relative_names_masks_unicode_and_precise_lines() -> TestResult {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    fs::create_dir(root.join("src"))?;
    fs::create_dir(root.join(".git"))?;
    let text = "başlık\r\n  ürün ürünler ÜRÜN\r\n";
    fs::write(root.join("src/a.PHP"), text)?;
    fs::write(root.join(".git/skip.php"), text)?;
    fs::write(root.join("other.txt"), text)?;
    let stop = AtomicBool::default();
    let mut query = Query {
        text: "ürün".into(),
        mask: "*.php, *.js".into(),
        word: true,
        ..Query::default()
    };
    let report = scan(root, &query, &stop)?;
    assert_eq!(report.count, 2);
    assert_eq!(report.groups.len(), 1);
    let g = &report.groups[0];
    assert_eq!(g.label, "src/a.PHP");
    assert_eq!(g.hits[1].line, 2);
    assert_eq!(&text[g.hits[1].span.clone()], "ÜRÜN");
    assert!(g.edit.is_none());
    query.exact = true;
    assert_eq!(scan(root, &query, &stop)?.count, 1);
    query.mode = Mode::Name;
    query.text = "a.PHP".into();
    assert_eq!(scan(root, &query, &stop)?.count, 1);
    query.regex = true;
    query.text = "[".into();
    assert!(scan(root, &query, &stop).is_err());
    Ok(())
}

#[test]
fn preview_and_undo_are_byte_exact_and_only_selected_files_change() -> TestResult {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let stop = AtomicBool::default();
    let mut query = replacement(r"ürün(\d)", "kalem$1");
    query.regex = true;
    let mut originals = Vec::new();
    for (i, codec) in [
        Encoding::Utf8Bom,
        Encoding::Little,
        Encoding::Big,
        Encoding::Utf8,
    ]
    .into_iter()
    .enumerate()
    {
        let path = root.join(format!("{i}.txt"));
        let mut bytes = codec.bom().to_vec();
        bytes.extend_from_slice(&codec.checked("ç\r\nürün7\r\n")?);
        fs::write(&path, &bytes)?;
        originals.push((path, bytes, codec));
    }
    let mut report = scan(root, &query, &stop)?;
    assert_eq!(report.count, 4);
    report.groups[3].selected = false;
    for (path, bytes, _) in &originals {
        assert_eq!(&fs::read(path)?, bytes);
    }
    let output = apply(changes(report), &[], false, &stop);
    assert_eq!(output.written, 3);
    assert!(output.failed.is_empty());
    for (path, _, codec) in &originals[..3] {
        let mut expected = codec.bom().to_vec();
        expected.extend_from_slice(&codec.checked("ç\r\nkalem7\r\n")?);
        assert_eq!(fs::read(path)?, expected);
    }
    assert_eq!(fs::read(&originals[3].0)?, originals[3].1);
    let restored = apply(output.undo, &[], true, &stop);
    assert_eq!(restored.written, 3);
    for (path, bytes, _) in originals {
        assert_eq!(fs::read(path)?, bytes);
    }
    Ok(())
}

#[test]
fn external_writes_and_dirty_tabs_are_protected_even_on_undo() -> TestResult {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let stop = AtomicBool::default();
    let first = root.join("a.txt");
    let dirty = root.join("dirty.txt");
    let stale = root.join("stale.txt");
    for path in [&first, &dirty, &stale] {
        fs::write(path, "one two")?;
    }
    let report = scan(root, &replacement("two", ""), &stop)?;
    fs::write(&stale, "one six")?;
    let output = apply(changes(report), &[dirty.canonicalize()?], false, &stop);
    assert_eq!(output.written, 1);
    assert_eq!(output.failed.len(), 2);
    assert_eq!(fs::read_to_string(&dirty)?, "one two");
    assert_eq!(fs::read_to_string(&stale)?, "one six");
    assert_eq!(fs::read_to_string(&first)?, "one ");
    fs::write(&first, "other edit")?;
    let undo = apply(output.undo, &[], true, &stop);
    assert_eq!(undo.written, 0);
    assert_eq!(undo.undo.len(), 1);
    assert_eq!(fs::read_to_string(&first)?, "other edit");
    Ok(())
}

#[test]
fn never_partially_replace_a_file_or_write_after_cancellation() -> TestResult {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let path = root.join("limit.txt");
    let stop = AtomicBool::default();
    let query = replacement("a", "$1");
    fs::write(&path, "a".repeat(LIMIT + 1))?;
    let report = scan(root, &query, &stop)?;
    assert!(report.limited);
    assert!(changes(report).is_empty());
    fs::write(&path, "a")?;
    fs::write(root.join("data.bin"), b"a\0b")?;
    fs::File::create(root.join("large.log"))?.set_len(THRESHOLD)?;
    let report = scan(root, &query, &stop)?;
    assert_eq!(report.count, 1);
    assert_eq!(report.skipped, 2);
    assert_eq!(report.groups[0].hits[0].after.as_deref(), Some("$1"));
    stop.store(true, Ordering::Relaxed);
    let output = apply(changes(report), &[], false, &stop);
    assert_eq!(output.written, 0);
    assert_eq!(fs::read_to_string(path)?, "a");
    assert_eq!(scan(root, &query, &stop)?.count, 0);
    Ok(())
}
