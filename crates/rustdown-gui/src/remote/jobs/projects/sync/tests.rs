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
fn first_push_from_ordinary_folder_requires_setup_and_review() -> Result<()> {
    let tmp = tempfile::tempdir().map_err(err)?;
    let root = tmp.path();
    let local = root.join("yeni proje");
    let remote = root.join("empty.git");
    let client = Client {
        git: executable()?,
        dir: &local,
        url: remote.to_string_lossy().replace('\\', "/"),
        branch: "master",
        stop: &AtomicBool::new(false),
    };
    fs::create_dir(&local).map_err(err)?;
    fs::write(local.join("örnek.txt"), "merhaba").map_err(err)?;
    assert!(matches!(preview(&client)?.setup, Some(Setup::Init)));
    assert!(!local.join(".git").exists());
    assert!(
        matches!(client.execute(0, &Op::Init)?, Report::Review(r) if r.setup == Some(Setup::Remote))
    );
    identity(&client, &local)?;
    client.run(
        root,
        &["init", "--bare", "-b", "master", "empty.git"],
        "remote",
    )?;
    fs::write(local.join(".env"), "test").map_err(err)?;
    assert!(preview(&client)?.blocked.is_some());
    fs::write(local.join(".gitignore"), ".env\n").map_err(err)?;
    let first = preview(&client)?;
    assert!(first.head.is_none() && first.remote.is_none() && first.setup.is_none());
    assert!(first.blocked.is_none() && first.summary.contains("örnek.txt"));
    assert!(client.head()?.is_none());
    assert!(client.scheduled_send(0).is_err());
    client.execute(0, &Op::Send(first))?;
    assert_eq!(
        client.run(&remote, &["show", "master:örnek.txt"], "content")?,
        "merhaba"
    );
    assert!(
        client
            .run(&remote, &["show", "master:.env"], "ignored")
            .is_err()
    );
    assert!(preview(&client)?.blocked.is_some());
    Ok(())
}

#[test]
fn first_push_mixed_index_preserves_old_versions_and_sends_disk_only_after_consent() -> Result<()> {
    let tmp = tempfile::tempdir().map_err(err)?;
    let root = tmp.path();
    let local = root.join("mixed");
    let remote = root.join("upstream.git");
    let client = Client {
        git: executable()?,
        dir: &local,
        url: remote.to_string_lossy().replace('\\', "/"),
        branch: "main",
        stop: &AtomicBool::new(false),
    };
    client.run(
        root,
        &["init", "--bare", "-b", "main", "upstream.git"],
        "remote",
    )?;
    client.run(root, &["init", "-b", "main", "mixed"], "local")?;
    identity(&client, &local)?;
    for path in ["changed", "removed", "kept"] {
        fs::write(local.join(path), "original").map_err(err)?;
    }
    client.git(&["add", "."], "stage")?;
    fs::write(local.join("changed"), "latest").map_err(err)?;
    fs::remove_file(local.join("removed")).map_err(err)?;
    fs::write(local.join("new"), "new").map_err(err)?;
    let mut review = preview(&client)?;
    assert!(review.blocked.is_none() && review.summary.contains("Gönderilecek 3 dosya"));
    assert!(client.execute(0, &Op::Send(review.clone())).is_err());
    assert!(client.head()?.is_none());
    review.use_disk = true;
    let tree = review.staged.clone().ok_or("expected staged backup")?;
    fs::write(local.join("changed"), "after preview").map_err(err)?;
    assert!(client.execute(0, &Op::Send(review)).is_err());
    let mut latest = preview(&client)?;
    latest.use_disk = true;
    client.execute(0, &Op::Send(latest))?;
    assert_eq!(
        client.run(&remote, &["show", "main:changed"], "sent")?,
        "after preview"
    );
    assert_eq!(
        client
            .run(&remote, &["ls-tree", "--name-only", "main"], "list")?
            .lines()
            .collect::<Vec<_>>(),
        ["changed", "kept", "new"]
    );
    assert_eq!(
        client.git(
            &[
                "show",
                &format!("refs/notepaddot/first-index/{tree}:removed")
            ],
            "backup"
        )?,
        "original"
    );
    assert!(client.status()?.is_empty());
    Ok(())
}

#[test]
fn existing_history_first_push_rechecks_empty_remote_and_declines_nested_init() -> Result<()> {
    let tmp = tempfile::tempdir().map_err(err)?;
    let root = tmp.path();
    let local = root.join("app");
    let remote = root.join("remote.git");
    let client = Client {
        git: executable()?,
        dir: &local,
        url: remote.to_string_lossy().replace('\\', "/"),
        branch: "main",
        stop: &AtomicBool::new(false),
    };
    client.run(
        root,
        &["init", "--bare", "-b", "main", "remote.git"],
        "remote",
    )?;
    client.run(root, &["init", "-b", "main", "app"], "local")?;
    identity(&client, &local)?;
    assert!(preview(&client)?.blocked.is_some());
    let child = local.join("nested");
    let nested = Client {
        dir: &child,
        git: client.git.clone(),
        url: client.url.clone(),
        ..client
    };
    assert!(nested.execute(0, &Op::Init).is_err());
    assert!(!child.exists());
    fs::write(local.join("one"), "a").map_err(err)?;
    let stale = preview(&client)?;
    client.git(&["add", "."], "stage")?;
    client.git(&["commit", "-m", "before"], "commit")?;
    let ready = preview(&client)?;
    assert!(ready.summary.contains("1 commit") && ready.remote.is_none());
    client.execute(0, &Op::Send(ready))?;
    let other = root.join("other");
    client.run(root, &["init", "-b", "main", "other"], "other")?;
    let different = Client {
        dir: &other,
        ..client
    };
    assert!(different.execute(0, &Op::Send(stale)).is_err());
    assert!(different.head()?.is_none());
    Ok(())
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
    fs::write(target.join("timer.txt"), "scheduled").map_err(err)?;
    client.scheduled_send(0)?;
    assert_eq!(
        client.run(&remote, &["show", "main:timer.txt"], "verify")?,
        "scheduled"
    );
    let stale = preview(&client)?;
    assert!(stale.blocked.is_some());
    fs::write(target.join(".env"), "sample").map_err(err)?;
    assert!(preview(&client)?.blocked.is_some());
    assert!(client.scheduled_send(0).is_err());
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
