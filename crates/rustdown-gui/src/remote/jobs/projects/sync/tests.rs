use super::*;

fn identity(client: &Client<'_>, dir: &Path) -> Result<()> {
    for (key, value) in [
        ("user.name", "Local Fixture"),
        ("user.email", "local@example.invalid"),
        ("commit.gpgsign", "false"),
    ] {
        client.run(dir, &["config", "--local", key, value], "config")?;
    }
    Ok(())
}

fn preview(client: &Client<'_>) -> Result<Review> {
    match client.execute(0, &Op::Inspect)? {
        Report::Review(r) => Ok(r),
        Report::Done(_) => Err("Missing preview".into()),
    }
}

#[test]
fn isolated_clone_fast_forward_and_confirmed_push() -> Result<()> {
    let tmp = tempfile::tempdir().map_err(err)?;
    let root = tmp.path();
    let target = root.join("site klasörü");
    let source = root.join("source");
    let remote = root.join("remote.git");
    let client = Client {
        git: executable()?,
        dir: &target,
        url: remote.to_string_lossy().replace('\\', "/"),
        branch: "main",
        stop: &AtomicBool::new(false),
    };
    client.run(
        root,
        &["init", "--bare", "-b", "main", "remote.git"],
        "init remote",
    )?;
    client.run(root, &["init", "-b", "main", "source"], "init source")?;
    identity(&client, &source)?;
    for content in ["v1", "v2"] {
        fs::write(source.join("index.php"), content).map_err(err)?;
        client.run(&source, &["add", "index.php"], "add")?;
        client.run(&source, &["commit", "-m", content], "commit")?;
        client.run(&source, &["push", "--", &client.url, "main"], "seed")?;
        client.execute(0, &Op::Download)?;
        assert_eq!(
            fs::read_to_string(target.join("index.php")).map_err(err)?,
            content
        );
    }
    assert!(matches!(client.execute(0,&Op::Download)?,Report::Done(s) if s.contains("güncel")));
    identity(&client, &target)?;
    client.git(
        &[
            "remote",
            "set-url",
            "origin",
            "https://github.com/example/other.git",
        ],
        "origin",
    )?;
    assert!(client.check().is_err());
    // The user's original BAT workflow used git init + fetch with no saved origin.
    client.git(&["remote", "remove", "origin"], "remove origin")?;
    client.check()?;
    let lock = target.join(".git/index.lock");
    fs::write(&lock, "held").map_err(err)?;
    assert!(client.execute(0, &Op::Download).is_err() && lock.exists());
    fs::remove_file(lock).map_err(err)?;
    let local = target.join("bir değişiklik.txt");
    fs::write(&local, "a").map_err(err)?;
    assert!(client.execute(0, &Op::Download).is_err());
    let stale = preview(&client)?;
    assert!(stale.blocked.is_none() && stale.summary.contains("bir değişiklik.txt"));
    fs::write(&local, "b").map_err(err)?;
    assert!(client.execute(0, &Op::Send(stale)).is_err());
    let ready = preview(&client)?;
    client.execute(0, &Op::Send(ready))?;
    assert!(client.status()?.is_empty());
    assert_eq!(
        client.run(&remote, &["show", "main:bir değişiklik.txt"], "verify")?,
        "b"
    );
    let stale = preview(&client)?;
    assert!(stale.blocked.is_some());
    fs::write(target.join(".env"), "sample").map_err(err)?;
    assert!(preview(&client)?.blocked.is_some());
    fs::remove_file(target.join(".env")).map_err(err)?;
    fs::write(&local, "local").map_err(err)?;
    let outdated = preview(&client)?;
    client.run(
        &source,
        &["pull", "--ff-only", &client.url, "main"],
        "sync fixture",
    )?;
    fs::write(source.join("index.php"), "server").map_err(err)?;
    client.run(&source, &["commit", "-am", "server"], "remote change")?;
    client.run(
        &source,
        &["push", "--", &client.url, "main"],
        "advance upstream",
    )?;
    assert!(client.execute(0, &Op::Send(outdated)).is_err());
    assert_eq!(fs::read_to_string(&local).map_err(err)?, "local");
    assert_eq!(
        client.run(&remote, &["show", "main:index.php"], "verify server")?,
        "server"
    );
    Ok(())
}
