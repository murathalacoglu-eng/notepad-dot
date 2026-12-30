//! The shared text editor exchanges named profiles, never local IDs, browser
//! cookies or certificate exceptions. Groups also exist without children.
use super::{Book, Kind, Profile, Result, clean_group, invalid, vault};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap, HashSet};
use zeroize::Zeroize as _;

#[derive(Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(in crate::remote) struct Portable {
    #[serde(skip_serializing_if = "Option::is_none")]
    vnc_defaults: Option<super::vnc_options::Options>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    folders: Vec<Folder>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    connections: Vec<Profile>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Folder {
    kind: Kind,
    path: String,
    #[serde(default)]
    collapsed: bool,
}
#[derive(Default)]
pub(in crate::remote) struct Plan {
    pub rows: Vec<String>,
    pub next: Book,
}
impl Book {
    pub(in crate::remote) fn portable(&self, kind: Option<Kind>, passwords: bool) -> Portable {
        let allow = |k| kind.is_none_or(|wanted| wanted == k);
        let mut groups: BTreeSet<_> = self
            .folders
            .union(&self.collapsed)
            .filter(|(k, _)| allow(*k))
            .cloned()
            .collect();
        let connections = self
            .items
            .iter()
            .filter(|p| allow(p.kind))
            .map(|p| {
                let mut copy = p.clone();
                copy.id.clear();
                copy.cookie_group.clear();
                copy.certificate = None;
                if !passwords || !copy.remember {
                    copy.password.zeroize();
                }
                let mut group = copy.group.as_str();
                while !group.is_empty() {
                    groups.insert((p.kind, group.to_owned()));
                    group = group.rsplit_once('/').map_or("", |v| v.0);
                }
                copy
            })
            .collect();
        let folders = groups
            .into_iter()
            .map(|(kind, path)| Folder {
                kind,
                collapsed: self.collapsed.contains(&(kind, path.clone())),
                path,
            })
            .collect();
        Portable {
            vnc_defaults: self.vnc_defaults.filter(|_| allow(Kind::Vnc)),
            folders,
            connections,
        }
    }
}
impl Portable {
    pub(in crate::remote) const fn count(&self) -> usize {
        self.connections.len() + self.folders.len()
    }
    pub(in crate::remote) fn plan(self, book: &Book) -> Result<Plan> {
        let mut next = book.clone();
        let mut rows = Vec::new();
        if let Some(options) = self.vnc_defaults {
            if !options.valid() {
                return Err(invalid());
            }
            if book.vnc_defaults != Some(options) {
                next.vnc_defaults = Some(options);
                rows.push(tr!("VNC · General settings", "VNC · Genel ayarlar").into());
            }
        }
        let mut seen = HashSet::new();
        for f in self.folders {
            let path = clean_group(&f.path);
            if path.is_empty()
                || path.chars().any(char::is_control)
                || path.len() > 4096
                || path.matches('/').count() > 128
                || !seen.insert((f.kind, path.clone()))
            {
                return Err(invalid());
            }
            let key = (f.kind, path.clone());
            let added = next.folders.insert(key.clone());
            let changed = if f.collapsed {
                next.collapsed.insert(key)
            } else {
                next.collapsed.remove(&key)
            };
            if added || changed {
                rows.push(format!("{}  /  {path}", f.kind.label()));
            }
        }
        let key = |p: &Profile| (p.kind, p.group.clone(), p.name.clone());
        let mut by_name = HashMap::new();
        for (index, p) in book.items.iter().enumerate() {
            by_name.entry(key(p)).or_insert_with(Vec::new).push(index);
        }
        let mut names = HashSet::new();
        for (i, mut p) in self.connections.into_iter().enumerate() {
            if p.port == 0 {
                p.port = p.kind.port();
            }
            p.normalize().map_err(|e| format!("#{} · {e}", i + 1))?;
            if p.group.len() > 4096
                || p.group.matches('/').count() > 128
                || p.group.chars().any(char::is_control)
            {
                return Err(invalid());
            }
            p.id = vault::unique();
            p.cookie_group.clear();
            p.certificate = None;
            p.shared &= p.kind == Kind::Browser && !p.group.is_empty();
            let label = format!("{}  /  {}  ·  {}", p.kind.label(), p.group, p.name);
            let identity = key(&p);
            if !names.insert((identity.clone(), p.host.clone(), p.port, p.user.clone())) {
                return Err(format!(
                    "#{} · {}",
                    i + 1,
                    tr!("Duplicate account name", "Yinelenen hesap adı")
                ));
            }
            if let Some(indices) = by_name.get(&identity) {
                let idx = indices
                    .iter()
                    .copied()
                    .find(|&n| book.items[n].same(&p))
                    .or_else(|| (indices.len() == 1).then_some(indices[0]))
                    .ok_or_else(invalid)?;
                let old = &book.items[idx];
                if next.items[idx] != *old {
                    return Err(invalid());
                }
                p.id.clone_from(&old.id);
                if old.same(&p) {
                    p.certificate.clone_from(&old.certificate);
                    if old.shared == p.shared {
                        p.cookie_group.clone_from(&old.cookie_group);
                    }
                    if p.password.is_empty() && p.remember {
                        p.password.clone_from(&old.password);
                    }
                } else if !p.password.is_empty() && old.password == p.password {
                    return Err(tr!(
                        "Re-enter the password for the new address",
                        "Yeni adres için parolayı tekrar girin"
                    )
                    .into());
                }
                if !p.remember {
                    p.password.zeroize();
                }
                if *old == p {
                    continue;
                }
                next.recent.retain(|entry| entry.id != old.id);
                next.items[idx] = p;
            } else {
                if !p.remember {
                    p.password.zeroize();
                }
                next.items.push(p);
            }
            rows.push(label);
        }
        Ok(Plan { rows, next })
    }
}
