//! Shared directory of logical connections. Protocol trees are compatibility views.
//! IDs survive a move or rename. This module never operates on remote files.
use super::{Book, Kind, Result, clean_group, vault, within};
use crate::notes::fold;
use crate::remote::Remote;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
mod panel;
pub(in crate::remote) use panel::{
    Organizer, drag_api, git_commands, git_folder, git_new, git_root_target, new_root, sort_groups,
};
pub(crate) use panel::{drag_account, folder, folder_color, scroll_drag, sort_paths, visible};
#[cfg(test)]
mod tests;
const KINDS: [Kind; 3] = [Kind::Rdp, Kind::Vnc, Kind::Browser];
const FTP: usize = 3;
const SSH: usize = 4;
const DB: usize = 5;
const ALL: usize = 6;
const API: usize = 7;
fn flags<'de, D: serde::Deserializer<'de>>(d: D) -> std::result::Result<[bool; 8], D::Error> {
    let v = Vec::<bool>::deserialize(d)?;
    if !matches!(v.len(), 7 | 8) {
        return Err(serde::de::Error::custom("directory flags"));
    }
    let mut out = [false; 8];
    out[..v.len()].copy_from_slice(&v);
    Ok(out)
}
fn parent(g: &str) -> &str {
    g.rsplit_once('/').map_or("", |x| x.0)
}
fn leaf(g: &str) -> &str {
    g.rsplit('/').next().unwrap_or_default()
}
fn join(base: &str, name: &str) -> String {
    if base.is_empty() {
        name.into()
    } else {
        format!("{base}/{name}")
    }
}
fn valid(g: &str) -> bool {
    !g.is_empty()
        && g.len() <= 4096
        && g.matches('/').count() <= 32
        && g == clean_group(g)
        && g.split('/')
            .all(|n| !matches!(n, "." | "..") && !n.chars().any(char::is_control))
}
impl Remote {
    pub(in crate::remote) fn git_groups(
        &mut self,
        paths: &[String],
    ) -> Result<BTreeMap<String, String>> {
        let old = self.work.book.directory.clone();
        let mut known = old.mapping();
        for path in paths {
            if valid(path) {
                self.work.book.directory.insert(path, &mut known);
            }
        }
        if old != self.work.book.directory && !self.save() {
            self.work.book.directory = old;
            return Err(self.message.clone());
        }
        Ok(self
            .work
            .book
            .directory
            .nodes
            .iter()
            .map(|(path, n)| (path.clone(), n.id.clone()))
            .collect())
    }
}
#[derive(Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
struct Node {
    id: String,
    color: u8,
    favorite: bool,
    order: i32,
}
#[derive(Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub(in crate::remote) struct Directory {
    version: u8,
    nodes: BTreeMap<String, Node>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    links: BTreeMap<String, String>,
    #[serde(deserialize_with = "flags")]
    hide_empty: [bool; 8],
    #[serde(deserialize_with = "flags")]
    hide_counts: [bool; 8],
    favorites_first: bool,
    follow: bool,
    all_closed: BTreeSet<String>,
}
fn key(scope: usize, id: &str) -> String {
    format!("{scope}:{id}")
}
impl Directory {
    pub(in crate::remote) const fn current(&self) -> bool {
        self.version == 1
    }
    fn insert(&mut self, g: &str, known: &mut HashMap<String, String>) -> String {
        if g.is_empty() {
            return String::new();
        }
        if self.nodes.contains_key(g) {
            return g.into();
        }
        let mut path = String::new();
        for name in g.split('/') {
            let next = join(&path, name);
            path.clone_from(known.entry(fold(&next)).or_insert_with(|| {
                self.nodes.insert(
                    next.clone(),
                    Node {
                        id: vault::unique(),
                        ..Node::default()
                    },
                );
                next
            }));
        }
        path
    }
    pub(in crate::remote) fn same_assignments(&self, other: &Self) -> bool {
        self.nodes == other.nodes && self.links == other.links
    }
    fn mapping(&self) -> HashMap<String, String> {
        self.nodes.keys().map(|g| (fold(g), g.clone())).collect()
    }
    fn unique_path(&self, base: &str, name: &str) -> String {
        let mut path = join(base, name);
        let mut n = 2;
        while self.nodes.keys().any(|p| fold(p) == fold(&path)) {
            path = join(base, &format!("{name} ({n})"));
            n += 1;
        }
        path
    }
    pub(super) fn change(&mut self, old: &str, to: Option<&str>) -> Result<()> {
        let invalid = || {
            tr!(
                "Invalid destination or duplicate folder",
                "Geçersiz hedef veya aynı adlı klasör var"
            )
            .to_string()
        };
        if let Some(path) = to {
            if !valid(path)
                || (!parent(path).is_empty() && !self.nodes.contains_key(parent(path)))
                || self.nodes.keys().any(|p| p != old && fold(p) == fold(path))
                || !old.is_empty() && within(&fold(parent(path)), &fold(old))
            {
                return Err(invalid());
            }
            if old.is_empty() {
                self.nodes.insert(
                    path.into(),
                    Node {
                        id: vault::unique(),
                        ..Node::default()
                    },
                );
                return Ok(());
            }
        }
        let Some(node) = self.nodes.remove(old) else {
            return Err(invalid());
        };
        let mut descendants = Vec::new();
        self.nodes.retain(|g, n| {
            if within(g, old) {
                descendants.push((g.clone(), n.clone()));
                false
            } else {
                true
            }
        });
        if let Some(path) = to {
            self.nodes.insert(path.into(), node);
        } else {
            let new = self.nodes.get(parent(old));
            self.links.retain(|_, v| {
                if *v != node.id {
                    return true;
                }
                if let Some(p) = new {
                    v.clone_from(&p.id);
                    true
                } else {
                    false
                }
            });
        }
        let mut renamed = HashMap::new();
        for (g, n) in descendants {
            let dest = if let Some(path) = to {
                format!("{path}{}", &g[old.len()..])
            } else if parent(&g) == old {
                self.unique_path(parent(old), leaf(&g))
            } else {
                join(renamed.get(parent(&g)).map_or("", String::as_str), leaf(&g))
            };
            if dest.matches('/').count() > 32 || dest.len() > 4096 {
                return Err(invalid());
            }
            renamed.insert(g, dest.clone());
            self.nodes.insert(dest, n);
        }
        Ok(())
    }
    pub(in crate::remote) fn portable(&self) -> Self {
        let mut copy = self.clone();
        copy.links.clear();
        copy
    }
    pub(in crate::remote) fn merge(&mut self, other: Self) -> Result<bool> {
        let mut ids: HashSet<_> = self.nodes.values().map(|n| n.id.clone()).collect();
        let mut known = self.mapping();
        let first = self.nodes.is_empty();
        let before = self.clone();
        if other.version > 1 || !other.links.is_empty() {
            return Err(super::invalid());
        }
        for (path, node) in other.nodes {
            if !valid(&path)
                || node.color > 5
                || node.id.len() != 32
                || !node.id.bytes().all(|c| c.is_ascii_hexdigit())
            {
                return Err(super::invalid());
            }
            if let Some(existing) = known.get(&fold(&path)) {
                if let Some(n) = self.nodes.get_mut(existing) {
                    n.color = node.color;
                    n.favorite = node.favorite;
                    n.order = node.order;
                }
                continue;
            }
            if !parent(&path).is_empty() && !known.contains_key(&fold(parent(&path))) {
                return Err(super::invalid());
            }
            let path = join(
                known.get(&fold(parent(&path))).map_or("", String::as_str),
                leaf(&path),
            );
            let mut node = node;
            if !ids.insert(node.id.clone()) {
                node.id = vault::unique();
            }
            known.insert(fold(&path), path.clone());
            self.nodes.insert(path, node);
        }
        if first {
            self.hide_empty = other.hide_empty;
            self.hide_counts = other.hide_counts;
            self.follow = other.follow;
            self.favorites_first = other.favorites_first;
            self.all_closed = other.all_closed;
        }
        self.version = 1;
        Ok(*self != before)
    }
}
impl Book {
    pub(in crate::remote) fn sync_directory(&mut self) {
        let mut d = std::mem::take(&mut self.directory);
        let mut known = d.mapping();
        if d.version == 0 {
            d.favorites_first = true;
            d.follow = true;
        }
        d.version = 1;
        for g in self
            .folders
            .iter()
            .map(|v| &v.1)
            .chain(&self.databases.groups)
            .chain(&self.ftp_groups.folders)
            .chain(&self.ssh_groups.folders)
        {
            d.insert(g, &mut known);
        }
        d.links.clear();
        let mut link = |kind: usize, id: &str, g: &mut String| {
            if !g.is_empty() {
                *g = d.insert(g, &mut known);
                if let Some(n) = d.nodes.get(g) {
                    d.links.insert(key(kind, id), n.id.clone());
                }
            }
        };
        for p in &mut self.items {
            if p.kind == Kind::Browser
                && p.shared
                && p.cookie_group.is_empty()
                && !p.group.is_empty()
            {
                p.cookie_group.clone_from(&p.group);
            }
            link(p.kind.index(), &p.id, &mut p.group);
        }
        for p in &mut self.databases.entries {
            link(DB, &p.id, &mut p.group);
        }
        for p in &mut self.api.entries {
            link(API, &p.id, &mut p.group);
        }
        for (scope, groups) in [(SSH, &mut self.ssh_groups), (FTP, &mut self.ftp_groups)] {
            for (id, g) in &mut groups.members {
                link(scope, id, g);
            }
        }
        self.directory = d;
        self.project_folders();
    }
    fn project_folders(&mut self) {
        let paths: BTreeSet<_> = self.directory.nodes.keys().cloned().collect();
        self.databases.groups.clone_from(&paths);
        self.ftp_groups.folders.clone_from(&paths);
        self.ssh_groups.folders.clone_from(&paths);
        self.folders = KINDS
            .into_iter()
            .flat_map(|k| paths.iter().map(move |g| (k, g.clone())))
            .collect();
    }
    pub(super) fn apply_directory(&mut self, mut next: Directory) {
        let prev = &self.directory;
        let paths: HashMap<_, _> = next.nodes.iter().map(|(g, n)| (&n.id, g)).collect();
        let remap = |g: &str| {
            prev.nodes
                .get(g)
                .and_then(|n| paths.get(&n.id))
                .map(|g| (*g).clone())
        };
        let closed = |groups: &BTreeSet<String>| groups.iter().filter_map(|g| remap(g)).collect();
        next.all_closed = closed(&prev.all_closed);
        self.api.closed = closed(&self.api.closed);
        self.databases.collapsed = closed(&self.databases.collapsed);
        self.collapsed = self
            .collapsed
            .iter()
            .filter_map(|(k, g)| remap(g).map(|v| (*k, v)))
            .collect();
        let path = |kind, id: &str| {
            next.links
                .get(&key(kind, id))
                .and_then(|id| paths.get(id))
                .map(|p| (*p).clone())
                .unwrap_or_default()
        };
        for p in &mut self.items {
            p.group = path(p.kind.index(), &p.id);
        }
        for p in &mut self.recent {
            p.group = remap(&p.group).unwrap_or_default();
        }
        for p in &mut self.databases.entries {
            p.group = path(DB, &p.id);
        }
        for p in &mut self.api.entries {
            p.group = path(API, &p.id);
        }
        for (scope, groups) in [(SSH, &mut self.ssh_groups), (FTP, &mut self.ftp_groups)] {
            groups.closed = closed(&groups.closed);
            groups.members.clear();
            for (k, id) in &next.links {
                if let Some(account) = k.strip_prefix(&format!("{scope}:"))
                    && let Some(g) = paths.get(id)
                {
                    groups.members.insert(account.into(), (*g).clone());
                }
            }
        }
        self.directory = next;
        self.project_folders();
    }
    pub(in crate::remote) fn set_folder(&mut self, id: &str, ssh: bool, g: &str) -> Result<bool> {
        if !g.is_empty() && !valid(g) {
            return Err(super::invalid());
        }
        let groups = if ssh {
            &mut self.ssh_groups
        } else {
            &mut self.ftp_groups
        };
        if groups.group(id) == g {
            return Ok(false);
        }
        if !g.is_empty() {
            groups.folders.insert(g.into());
        }
        groups.assign(id, g);
        Ok(true)
    }
}
