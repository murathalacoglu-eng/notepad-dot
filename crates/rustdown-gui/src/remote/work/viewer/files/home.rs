//! `TightVNC` exposes drive paths, not the interactive user's known folders.
//! Never pick the first account when there are multiple plausible profiles.
use super::{Entry, Link, Result, bridge, transfer::child};
#[derive(Clone, Default)]
pub(super) struct Home {
    pub user: String,
    pub pinned: String,
    pub last: Option<String>,
}
fn profile<'a>(dirs: &'a [Entry], user: &str) -> Option<&'a str> {
    let requested = user
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or_default()
        .split('@')
        .next()
        .unwrap_or_default();
    let mut eligible = dirs
        .iter()
        .filter(|e| {
            e.dir
                && !e.name.starts_with('.')
                && !matches!(
                    e.name.to_ascii_lowercase().as_str(),
                    "admin$"
                        | "all users"
                        | "public"
                        | "default"
                        | "default user"
                        | "defaultuser0"
                        | "wdagutilityaccount"
                )
        })
        .map(|e| e.name.as_str());
    if !requested.is_empty() {
        return eligible.find(|s| s.eq_ignore_ascii_case(requested));
    }
    let first = eligible.next()?;
    eligible.next().is_none().then_some(first)
}
fn desktop_in_history(path: &str) -> Option<String> {
    let mut current = String::new();
    for part in path.split('/').filter(|s| !s.is_empty()) {
        current = child(&current, part);
        if part.eq_ignore_ascii_case("Desktop") || part.eq_ignore_ascii_case("Masaüstü") {
            return bridge::remote_path(&current);
        }
    }
    None
}
impl Link {
    pub(super) fn home(&mut self, spec: &Home) -> Result<(String, Vec<Entry>)> {
        if let Some(path) = bridge::remote_path(&spec.pinned).filter(|s| s != "/")
            && let Ok(rows) = self.list(&path)
        {
            return Ok((path, rows));
        }
        if let Some(path) = spec.last.as_deref().and_then(desktop_in_history)
            && let Ok(rows) = self.list(&path)
        {
            return Ok((path, rows));
        }
        let root = "/C:/Users";
        let users = self.list(root).ok();
        if let Some(user) = users.as_deref().and_then(|dirs| profile(dirs, &spec.user)) {
            let base = child(root, user);
            let path = child(&base, "Desktop");
            if let Ok(rows) = self.list(&path) {
                return Ok((path, rows));
            }
            if let Ok(dirs) = self.list(&base) {
                let mut clouds = dirs.iter().filter(|d| {
                    d.dir
                        && (d.name.eq_ignore_ascii_case("OneDrive")
                            || d.name.to_lowercase().starts_with("onedrive - "))
                });
                if let Some(cloud) = clouds.next()
                    && clouds.next().is_none()
                {
                    let path = child(&child(&base, &cloud.name), "Desktop");
                    if let Ok(rows) = self.list(&path) {
                        return Ok((path, rows));
                    }
                }
            }
        }
        if let Some(last) = &spec.last
            && last != "/"
            && let Ok(rows) = self.list(last)
        {
            return Ok((last.clone(), rows));
        }
        if let Some(rows) = users {
            return Ok((root.into(), rows));
        }
        self.list("/").map(|rows| ("/".into(), rows))
    }
}
#[test]
fn choose_profile_without_guessing() {
    let mut rows = Vec::new();
    for name in ["Public", "Default", "şule"] {
        rows.push(Entry {
            name: name.into(),
            dir: true,
            hidden: false,
            modified: 0,
            size: 0,
        });
    }
    assert_eq!(profile(&rows, ""), Some("şule"));
    rows.push(Entry {
        name: "guest".into(),
        dir: true,
        hidden: false,
        modified: 0,
        size: 0,
    });
    assert!(profile(&rows, "").is_none());
    assert_eq!(profile(&rows, r"LAB\guest"), Some("guest"));
    assert_eq!(
        desktop_in_history("/D:/Users/me/OneDrive/Desktop/Sub").as_deref(),
        Some("/D:/Users/me/OneDrive/Desktop")
    );
}
