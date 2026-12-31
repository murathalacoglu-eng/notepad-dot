use super::super::Result;
use super::{
    ALL, API, Action, Context, DB, FTP, Id, KINDS, Remote, SSH, fold, join, leaf, parent, within,
};
use crate::dialog::{self, Role};

impl Remote {
    pub(super) fn focus_group(&mut self, i: usize, g: &str) {
        g.clone_into(&mut self.work.organizer.group);
        let book = &mut self.work.book;
        let keep = |p: &String| p == g || !within(g, p);
        match i {
            super::GIT => {}
            FTP => {
                g.clone_into(&mut self.ftp_panel.selected);
                book.ftp_groups.closed.retain(keep);
            }
            SSH => {
                g.clone_into(&mut self.ssh.groups.selected);
                self.ssh.selected = None;
                book.ssh_groups.closed.retain(keep);
            }
            DB => {
                g.clone_into(&mut self.db.group);
                self.db.selected.clear();
                book.databases.collapsed.retain(keep);
            }
            API => {
                g.clone_into(&mut self.api.group);
                book.api.closed.retain(keep);
            }
            ALL => book.directory.all_closed.retain(keep),
            _ => {
                g.clone_into(&mut self.work.panels[i].group);
                self.work.panels[i].selected.clear();
                book.collapsed.retain(|(k, p)| *k != KINDS[i] || keep(p));
            }
        }
    }
    fn expand_directory(&mut self, i: usize, only: Option<&str>, expand: bool) {
        let b = &mut self.work.book;
        let targets = only.map_or_else(
            || b.directory.nodes.keys().cloned().collect::<Vec<_>>(),
            |g| vec![g.into()],
        );
        for g in targets {
            let set = match i {
                FTP => &mut b.ftp_groups.closed,
                SSH => &mut b.ssh_groups.closed,
                DB => &mut b.databases.collapsed,
                API => &mut b.api.closed,
                ALL => &mut b.directory.all_closed,
                _ => {
                    if expand {
                        b.collapsed.remove(&(KINDS[i], g));
                    } else {
                        b.collapsed.insert((KINDS[i], g));
                    }
                    continue;
                }
            };
            if expand {
                set.remove(&g);
            } else {
                set.insert(g);
            }
        }
        self.work.dirty = true;
    }
    fn edit_directory(&mut self, i: usize, action: Action, value: &str) -> Result<()> {
        let organizer = &mut self.work.organizer;
        let mut next = self.work.book.directory.clone();
        let mut focus = None;
        let undo = matches!(action, Action::Undo);
        let reveal = matches!(action, Action::Send(..));
        let mut remember = true;
        let mut pasted = false;
        let value = value.trim();
        if matches!(action, Action::New(_) | Action::Rename(_))
            && (value.is_empty() || value.contains(['/', '\\']))
        {
            return Err(tr!("Enter one folder name", "Tek bir klasör adı girin").into());
        }
        match action {
            Action::New(g) => {
                let p = join(&g, value);
                next.change("", Some(&p))?;
                focus = Some(p);
            }
            Action::Rename(g) => {
                let p = join(parent(&g), value);
                next.change(&g, Some(&p))?;
                focus = Some(p);
            }
            Action::Remove(g) => {
                next.change(&g, None)?;
                focus = Some(parent(&g).into());
            }
            Action::Move(g, dest) => {
                let p = join(&dest, leaf(&g));
                next.change(&g, Some(&p))?;
                focus = Some(p);
            }
            Action::Clip(g, cut) => {
                organizer.clipboard = Some((g, cut));
                return Ok(());
            }
            Action::Paste(target) => {
                let Some((src, cut)) = &organizer.clipboard else {
                    return Ok(());
                };
                if *cut {
                    let p = join(&target, leaf(src));
                    next.change(src, Some(&p))?;
                    focus = Some(p);
                    pasted = true;
                } else {
                    let dest = next.unique_path(&target, leaf(src));
                    for (g, node) in &self.work.book.directory.nodes {
                        if within(g, src) {
                            let p = format!("{dest}{}", &g[src.len()..]);
                            next.change("", Some(&p))?;
                            if let Some(n) = next.nodes.get_mut(&p) {
                                n.color = node.color;
                            }
                        }
                    }
                    focus = Some(dest);
                }
            }
            Action::SaveProfile(id, g, copy) => {
                if let Some(mut p) = self
                    .work
                    .book
                    .find(&id)
                    .filter(|p| p.kind.index() == i)
                    .cloned()
                {
                    if copy {
                        p.id = crate::remote::vault::unique();
                    }
                    if p.group != g {
                        p.shared = false;
                        p.cookie_group.clear();
                    }
                    p.group.clone_from(&g);
                    self.work.save(p);
                    self.work.organizer.invalidate();
                    self.expand_directory(i, Some(&g), true);
                    self.focus_group(i, &g);
                }
                return Ok(());
            }
            Action::Send(keys, g) => {
                for key in keys {
                    if let Some(n) = next.nodes.get(&g) {
                        next.links.insert(key, n.id.clone());
                    } else if g.is_empty() {
                        next.links.remove(&key);
                    }
                }
                focus = Some(g);
            }
            Action::Color(g, c) => {
                if let Some(n) = next.nodes.get_mut(&g) {
                    n.color = c;
                }
            }
            Action::Star(g) => {
                if let Some(n) = next.nodes.get_mut(&g) {
                    n.favorite = !n.favorite;
                }
            }
            Action::Order(g, dir) => {
                let mut set: Vec<_> = next
                    .nodes
                    .iter_mut()
                    .filter(|(p, _)| parent(p) == parent(&g))
                    .collect();
                set.sort_by_cached_key(|(p, n)| (if dir == 0 { 0 } else { n.order }, fold(p)));
                if let Some(idx) = set.iter().position(|(p, _)| **p == g) {
                    let end = idx.saturating_add_signed(dir as isize).min(set.len() - 1);
                    set.swap(idx, end);
                    for (index, (_, n)) in set.into_iter().enumerate() {
                        n.order = if dir == 0 {
                            0
                        } else {
                            i32::try_from(index).unwrap_or(i32::MAX)
                        };
                    }
                }
            }
            Action::Undo => {
                let Some(old) = organizer.undo.last() else {
                    return Ok(());
                };
                next.clone_from(old);
                let live = &self.work.book.directory;
                next.hide_counts = live.hide_counts;
                next.hide_empty = live.hide_empty;
                next.follow = live.follow;
                next.favorites_first = live.favorites_first;
            }
            Action::Toggle(k) => {
                remember = false;
                let val = match k {
                    0 => &mut next.hide_empty[i],
                    1 => &mut next.hide_counts[i],
                    2 => &mut next.favorites_first,
                    _ => &mut next.follow,
                };
                *val = !*val;
            }
            Action::Select(g) => {
                organizer.group = g;
                return Ok(());
            }
            Action::Branch(g, open) => {
                let paths: Vec<_> = self
                    .work
                    .book
                    .directory
                    .nodes
                    .keys()
                    .filter(|p| within(p, &g))
                    .cloned()
                    .collect();
                for path in paths {
                    self.expand_directory(i, Some(&path), open);
                }
                return Ok(());
            }
            Action::Expand(open) => {
                self.expand_directory(i, None, open);
                return Ok(());
            }
            Action::Hover(g) => {
                self.expand_directory(i, Some(&g), true);
                return Ok(());
            }
        }
        if next == self.work.book.directory {
            return Ok(());
        }
        let before = self.work.book.clone();
        self.work.book.apply_directory(next);
        if !cfg!(test) && !self.save() {
            self.work.book = before;
            return Err(self.message.clone());
        }
        let organizer = &mut self.work.organizer;
        organizer.invalidate();
        if undo {
            organizer.undo.pop();
        } else if remember {
            if organizer.undo.len() >= 16 {
                organizer.undo.remove(0);
            }
            organizer.undo.push(before.directory);
        }
        if pasted
            || organizer
                .clipboard
                .as_ref()
                .is_some_and(|(p, _)| !self.work.book.directory.nodes.contains_key(p))
        {
            organizer.clipboard = None;
        }
        for session in self.work.sessions.values_mut() {
            if let Some(p) = self.work.book.find(&session.profile.id) {
                session.profile.group.clone_from(&p.group);
                session.profile.cookie_group.clone_from(&p.cookie_group);
            }
        }
        if let Some(g) = focus {
            if reveal {
                self.expand_directory(i, Some(&g), true);
            }
            self.focus_group(i, &g);
        }
        Ok(())
    }
    pub(in crate::remote) fn directory_actions(&mut self, ctx: &Context) -> bool {
        if let Some((i, action)) = ctx.data_mut(|d| {
            d.remove_temp::<Option<(usize, Action)>>(Id::new("directory-action"))
                .flatten()
        }) {
            let organizer = &mut self.work.organizer;
            organizer.error.clear();
            match action {
                Action::New(_) | Action::Remove(_) | Action::Rename(_) => {
                    let value = if let Action::Rename(g) = &action {
                        leaf(g).into()
                    } else {
                        String::new()
                    };
                    organizer.prompt = Some((i, action, value, true));
                }
                _ => {
                    if let Err(e) = self.edit_directory(i, action, "") {
                        self.work.organizer.error = e;
                    }
                }
            }
            ctx.request_repaint();
        }
        let organizer = &mut self.work.organizer;
        let Some((i, action, mut value, mut focus)) = organizer.prompt.take() else {
            return false;
        };
        let (g, title) = match &action {
            Action::New(g) => (g, tr!("New shared folder", "Yeni ortak klasör")),
            Action::Rename(g) => (
                g,
                tr!("Rename shared folder", "Ortak klasörü yeniden adlandır"),
            ),
            Action::Remove(g) => (g, tr!("Remove shared folder", "Ortak klasörü kaldır")),
            _ => return false,
        };
        let remove = matches!(action, Action::Remove(_));
        let mut enter = false;
        let button = if remove {
            tr!("Remove", "Kaldır")
        } else if matches!(action, Action::New(_)) {
            tr!("Create", "Oluştur")
        } else {
            tr!("Save", "Kaydet")
        };
        let choice = dialog::show(
            ctx,
            "shared-folder",
            title,
            |ui| {
                dialog::location(
                    ui,
                    if g.is_empty() {
                        tr!("All connections", "Tüm bağlantılar")
                    } else {
                        g
                    },
                );
                if remove {
                    ui.label(tr!("Connections and subfolders move up one level across all tabs. No accounts are deleted.","Tüm sekmelerde bağlantılar ve alt klasörler bir üst düzeye taşınır. Hesaplar silinmez."));
                } else {
                    dialog::field_label(ui, tr!("Folder name", "Klasör adı"));
                    enter =
                        crate::explorer_ui::label_input(ui, &mut value, std::mem::take(&mut focus));
                }
                if !organizer.error.is_empty() {
                    ui.colored_label(ui.visuals().error_fg_color, &organizer.error);
                }
            },
            &[
                (
                    button,
                    if remove {
                        Role::Destructive
                    } else {
                        Role::Primary
                    },
                ),
                (tr!("Cancel", "İptal"), Role::Secondary),
            ],
            Some(1),
        );
        if choice == Some(1) {
            organizer.error.clear();
            return true;
        }
        if enter || choice == Some(0) {
            match self.edit_directory(i, action.clone(), &value) {
                Ok(()) => {
                    self.work.organizer.error.clear();
                    return true;
                }
                Err(e) => self.work.organizer.error = e,
            }
        }
        self.work.organizer.prompt = Some((i, action, value, focus));
        true
    }
}
#[test]
fn folders_created_in_git_are_shared_with_ftp_and_ssh() -> Result<()> {
    let mut r = Remote::default();
    r.work.book.sync_directory();
    r.edit_directory(super::GIT, Action::New(String::new()), "Firma")?;
    r.edit_directory(super::GIT, Action::New("Firma".into()), "Web")?;
    let initial = r.git_groups(&[])?;
    assert!(r.work.book.ftp_groups.folders.contains("Firma/Web"));
    assert!(r.work.book.ssh_groups.folders.contains("Firma/Web"));
    r.edit_directory(SSH, Action::Rename("Firma".into()), "Ofis")?;
    assert_eq!(r.git_groups(&[])?["Ofis/Web"], initial["Firma/Web"]);
    r.edit_directory(super::GIT, Action::Remove("Ofis".into()), "")?;
    assert!(r.work.book.ftp_groups.folders.contains("Web"));
    assert_eq!(r.git_groups(&[])?["Web"], initial["Firma/Web"]);
    Ok(())
}
#[test]
fn folder_commands_keep_accounts_and_restore_after_undo() -> Result<()> {
    let mut r = Remote::default();
    r.work.book.sync_directory();
    r.edit_directory(FTP, Action::New(String::new()), "Site")?;
    r.edit_directory(DB, Action::New("Site".into()), "DB")?;
    r.edit_directory(
        SSH,
        Action::Send(vec![super::key(SSH, "shell")], "Site/DB".into()),
        "",
    )?;
    r.edit_directory(ALL, Action::Remove("Site/DB".into()), "")?;
    assert_eq!(r.work.book.ssh_groups.group("shell"), "Site");
    r.edit_directory(FTP, Action::Undo, "")?;
    assert_eq!(r.work.book.ssh_groups.group("shell"), "Site/DB");
    r.edit_directory(FTP, Action::Clip("Site".into(), false), "")?;
    r.edit_directory(DB, Action::Paste(String::new()), "")?;
    assert!(r.work.book.databases.groups.contains("Site (2)/DB"));
    assert_eq!(r.work.book.ssh_groups.members.len(), 1);
    Ok(())
}
