//! Per-window history. Keep paths, not live file watchers, remote temp
//! directories, background workers or the contents of large files.
use crate::{
    Mode, RustdownApp,
    tab::{Tab, TabId, canonical_path},
};
use std::{path::PathBuf, sync::Arc};

const MAX_TABS: usize = 20;
const MAX_BYTES: usize = 16 * 1024 * 1024;

enum Source {
    #[cfg(windows)]
    Browser(String),
    Local(PathBuf),
    Remote {
        account: String,
        path: String,
    },
    Untitled {
        text: Arc<String>,
        dirty: bool,
        encoding: crate::encoding::Encoding,
        ending: crate::line_ending::EndOfLine,
    },
}
struct Entry {
    language: Option<&'static str>,
    index: usize,
    mode: Mode,
    source: Source,
}
impl Entry {
    fn bytes(&self) -> usize {
        match &self.source {
            Source::Untitled { text, .. } => text.capacity(),
            _ => 0,
        }
    }
}
#[derive(Default)]
pub(crate) struct ClosedTabs {
    entries: Vec<Entry>,
    placeholder: Option<TabId>,
}
impl ClosedTabs {
    pub(crate) const fn available(&self) -> bool {
        !self.entries.is_empty()
    }
    pub(crate) fn remember(&mut self, tab: &Tab, index: usize) {
        let source = if tab.connection.is_some() {
            #[cfg(windows)]
            {
                let Some(id) = &tab.browser_id else {
                    return;
                };
                Source::Browser(id.clone())
            }
            #[cfg(not(windows))]
            {
                return;
            }
        } else if let Some(o) = &tab.remote {
            Source::Remote {
                account: o.account.clone(),
                path: o.path.clone(),
            }
        } else if let Some(path) = &tab.doc.path {
            Source::Local(path.clone())
        } else {
            if tab.doc.text.capacity() > MAX_BYTES {
                return;
            }
            Source::Untitled {
                text: tab.doc.text.clone(),
                dirty: tab.doc.dirty,
                encoding: tab.encoding,
                ending: tab.doc.line_ending,
            }
        };
        self.entries.push(Entry {
            language: tab.code.lang,
            index,
            mode: tab.mode,
            source,
        });
        while self.entries.len() > MAX_TABS
            || self.entries.iter().map(Entry::bytes).sum::<usize>() > MAX_BYTES
        {
            self.entries.remove(0);
        }
    }
    pub(crate) const fn mark_placeholder(&mut self, id: TabId) {
        self.placeholder = Some(id);
    }
}
impl RustdownApp {
    pub(crate) fn reopen_closed_tab(&mut self) {
        if self.dialog_open() || self.window_close_pending {
            return;
        }
        while let Some(entry) = self.closed_tabs.entries.pop() {
            let mut tab = match entry.source {
                #[cfg(windows)]
                Source::Browser(id) => {
                    if self.remote.work.reopen(&id) {
                        return;
                    }
                    continue;
                }
                Source::Remote { account, path } => {
                    self.open_remote(&account, path);
                    return;
                }
                Source::Local(path) => {
                    let canonical = canonical_path(&path);
                    if let Some(i) = self.tabs.iter().position(|t| t.has_path(&canonical)) {
                        self.tabs[i].temporary = false;
                        self.activate_tab(i);
                        self.focus_editor = true;
                        return;
                    }
                    if !path.is_file() {
                        continue;
                    }
                    match Tab::from_path(path) {
                        Ok(t) => {
                            self.note_recent_file(&canonical);
                            t
                        }
                        Err(err) => {
                            self.tab_mut().error = Some(tr_format!(
                                [err],
                                "Open failed: {err}",
                                "Dosya açılamadı: {err}"
                            ));
                            return;
                        }
                    }
                }
                Source::Untitled {
                    text,
                    dirty,
                    encoding,
                    ending,
                } => {
                    let mut t = Tab::default();
                    t.doc.line_ending = ending;
                    t.init_document(None, Arc::unwrap_or_clone(text), None);
                    t.encoding = encoding;
                    if dirty {
                        t.doc.base_text = Arc::default();
                        t.note_text_changed(false);
                    }
                    t
                }
            };
            tab.code.lang = entry.language;
            tab.mode = entry.mode;
            if self.tabs.len() == 1
                && self.closed_tabs.placeholder == Some(self.tab().id)
                && self.tab().is_untouched()
            {
                self.tabs[0] = tab;
                self.on_active_tab_changed();
            } else {
                let index = entry.index.min(self.tabs.len());
                self.tabs.insert(index, tab);
                self.active += usize::from(index <= self.active);
                self.activate_tab(index);
            }
            self.closed_tabs.placeholder = None;
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reopen_from_disk_in_reverse_order_and_skip_deleted_files() -> std::io::Result<()> {
        let dir = tempfile::tempdir()?;
        let mut app = RustdownApp::default();
        let files = ["a.md", "b.md", "c.md", "d.md"].map(|n| dir.path().join(n));
        for p in &files {
            std::fs::write(p, "first")?;
            app.open_path(p.clone());
        }
        app.activate_tab(1);
        app.mode = Mode::Preview;
        app.request_close_tab(app.tab().id);
        app.request_close_tab(app.tabs[1].id);
        app.request_close_tab(app.tabs[1].id);
        std::fs::remove_file(&files[3])?;
        std::fs::write(&files[1], "updated")?;
        app.reopen_closed_tab();
        assert_eq!(app.tab().doc.path.as_ref(), Some(&files[2]));
        app.reopen_closed_tab();
        assert_eq!(app.active, 1);
        assert_eq!(app.mode, Mode::Preview);
        assert_eq!(app.tab().doc.text.as_str(), "updated");
        assert_eq!(app.tabs.len(), 3);
        app.request_close_tab(app.tab().id);
        app.open_path(files[1].clone());
        app.activate_tab(0);
        app.reopen_closed_tab();
        assert_eq!(app.tabs.len(), 3);
        assert_eq!(app.tab().doc.path.as_ref(), Some(&files[1]));
        Ok(())
    }
    #[test]
    fn cancelled_close_preserves_history_and_untitled_recovers_in_memory() {
        let mut app = RustdownApp::default();
        let id = app.tab().id;
        app.tab_mut().code.lang = Some("HTML");
        app.tab_mut().doc.text = Arc::new("Deneme 📝".into());
        app.tab_mut().note_text_changed(false);
        app.request_close_tab(id);
        app.resolve_close_prompt(crate::CloseChoice::Cancel);
        assert!(!app.closed_tabs.available());
        app.request_close_tab(id);
        app.resolve_close_prompt(crate::CloseChoice::DontSave);
        assert!(app.tab().is_untouched());
        app.reopen_closed_tab();
        assert_eq!(app.tabs.len(), 1);
        assert_eq!(app.tab().doc.text.as_str(), "Deneme 📝");
        assert_eq!(app.language(), "HTML");
        assert!(app.tab().doc.dirty);
        assert!(!app.closed_tabs.available());
    }
}
