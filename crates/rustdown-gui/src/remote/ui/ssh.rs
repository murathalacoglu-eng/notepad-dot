//! SSH shares account identities with SFTP, never its queue or sockets.
mod panel;
mod prompts;
#[cfg(test)]
mod tests;

use super::{
    Account, Mark, Protocol, Remote, RustdownApp, actions, cancel, card, detail, egui, field,
    identity, primary, sheet,
};
use crate::{
    remote::{Progress, parent_dir, server},
    terminal::Session,
};
use std::sync::Arc;

#[derive(Clone)]
struct Open {
    account: String,
    folder: Option<String>,
    new: bool,
}

struct Slot {
    id: u64,
    account: String,
    title: String,
    address: String,
    folder: Option<String>,
    console: Session,
    stop: Arc<Progress>,
}
impl Slot {
    fn title_for(a: &Account) -> String {
        if a.environment.is_empty() {
            a.name.clone()
        } else {
            format!("{} · {}", a.name, a.environment)
        }
    }

    fn ended(&self) -> bool {
        self.console.screen.lock().is_ok_and(|s| s.ended)
    }
    fn ready(&self) -> bool {
        self.console.screen.lock().is_ok_and(|s| s.ready)
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.stop.stop();
    }
}

enum Prompt {
    Login(Open, zeroize::Zeroizing<String>, bool),
    Trust(Open, String),
    Close(u64),
    Exit,
    Paste(u64, zeroize::Zeroizing<String>),
    Folder(u64, String),
    Message(String),
}

#[derive(Default)]
pub(crate) struct Workspace {
    tabs: Vec<Slot>,
    serial: u64,
    active: Option<u64>,
    last: Option<u64>,
    focus: bool,
    large: bool,
    search: String,
    pub(in crate::remote) groups: crate::groups::Panel,
    pub(super) draft_group: Option<(String, String)>,
    pub(in crate::remote) selected: Option<String>,
    pending: Option<Open>,
    prompt: Option<Prompt>,
}

impl Workspace {
    pub(in crate::remote) fn online_ids(&self) -> Vec<String> {
        self.tabs
            .iter()
            .filter(|s| s.ready())
            .map(|s| s.account.clone())
            .collect()
    }
    pub(super) fn update_titles(&mut self, a: &Account) {
        for slot in self.tabs.iter_mut().filter(|slot| slot.account == a.id) {
            slot.title = Slot::title_for(a);
        }
    }

    pub(crate) const fn modal(&self) -> bool {
        self.prompt.is_some() || self.groups.modal()
    }
    pub(crate) const fn visible(&self) -> bool {
        self.active.is_some()
    }
    pub(crate) const fn hide(&mut self) {
        self.active = None;
        self.focus = false;
    }
    pub(crate) fn open(&mut self, id: &str, folder: Option<String>, new: bool) {
        self.pending = Some(Open {
            account: id.to_owned(),
            folder,
            new,
        });
    }
    pub(crate) fn keep_window_open(&self) -> bool {
        self.visible() || self.pending.is_some() || self.tabs.iter().any(|s| !s.ended())
    }

    pub(crate) fn confirm_exit(&mut self) -> bool {
        if self.tabs.iter().any(|s| !s.ended()) {
            self.prompt = Some(Prompt::Exit);
            return false;
        }
        true
    }
    pub(super) fn with_running(&self, mut ids: Vec<String>) -> Vec<String> {
        ids.extend(
            self.tabs
                .iter()
                .filter(|s| !s.ended())
                .map(|s| s.account.clone()),
        );
        ids
    }
    fn current(&self) -> Option<&Slot> {
        self.active
            .and_then(|id| self.tabs.iter().find(|s| s.id == id))
    }
    fn activate(&mut self, id: u64) {
        self.active = Some(id);
        self.last = Some(id);
        self.focus = true;
        self.selected = self.current().map(|s| s.account.clone());
    }
    fn remove(&mut self, id: u64) {
        self.tabs.retain(|s| s.id != id);
        if self.active == Some(id) {
            self.hide();
            if let Some(next) = self.tabs.last() {
                self.activate(next.id);
            }
        }
    }
    fn close(&mut self, id: u64) {
        if self.tabs.iter().any(|s| s.id == id && s.ready()) {
            self.prompt = Some(Prompt::Close(id));
        } else {
            self.remove(id);
        }
    }
    pub(crate) fn keys(&mut self, ctx: &egui::Context) {
        let Some(tab) = self.tabs.iter_mut().find(|s| Some(s.id) == self.active) else {
            return;
        };
        let mut paste = None;
        if !tab.console.keys(ctx, &mut paste) {
            self.prompt = Some(Prompt::Message(
                tr!("Could not send input", "Girdi gönderilemedi").into(),
            ));
        } else if let Some(value) = paste.filter(|s| !s.is_empty()) {
            self.prompt = Some(Prompt::Paste(tab.id, zeroize::Zeroizing::new(value)));
        }
    }
}

impl Remote {
    pub(crate) fn ssh_target<'a>(&self, tab: &'a crate::tab::Tab) -> Option<(&'a str, &'a str)> {
        let o = tab.remote.as_ref()?;
        self.get(&o.account)?
            .shell_enabled()
            .then(|| (o.account.as_str(), parent_dir(&o.path)))
    }
    pub(super) fn new_ssh(&mut self) {
        self.message.clear();
        self.manage_accounts(crate::remote::profiles_text::Scope::Ssh);
        self.draft = Some(Account {
            protocol: Protocol::Ssh,
            ..Account::new()
        });
    }
    pub(crate) fn new_network_ssh(&mut self, target: &str, org: &str) -> crate::remote::Result<()> {
        let invalid = || {
            tr!(
                "Check the SSH hostname and port",
                "SSH adresini ve portunu kontrol edin"
            )
            .to_owned()
        };
        let (host, port) = if let Ok(addr) = target.parse::<std::net::SocketAddr>() {
            (addr.ip().to_string(), addr.port())
        } else if let Ok(ip) = target.parse::<std::net::IpAddr>() {
            (ip.to_string(), 22)
        } else {
            let (host, port) = target.split_once(':').unwrap_or((target, "22"));
            if host.is_empty()
                || host.len() > 253
                || !host
                    .chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, '.' | '-' | '_'))
            {
                return Err(invalid());
            }
            (host.to_owned(), port.parse::<u16>().map_err(|_| invalid())?)
        };
        if port == 0 {
            return Err(invalid());
        }
        self.new_ssh();
        if let Some(account) = &mut self.draft {
            account.host = host;
            account.port = port;
            account.name = if org.is_empty() {
                target.to_owned()
            } else {
                format!("{org} · {target}")
            };
            account.remember = false;
        }
        Ok(())
    }

    fn ssh_edit(&mut self, id: &str) {
        self.message.clear();
        self.draft = self.get(id).cloned();
        self.manager = self.draft.is_some();
    }
    fn launch(&mut self, ctx: &egui::Context, request: Open) {
        let Some(a) = self
            .get(&request.account)
            .filter(|a| a.shell_enabled())
            .cloned()
        else {
            self.ssh.prompt = Some(Prompt::Message(
                tr!(
                    "Check connection settings",
                    "Bağlantı ayarlarını kontrol edin"
                )
                .into(),
            ));
            return;
        };
        let w = &mut self.ssh;
        if !request.new
            && let Some(s) = w
                .tabs
                .iter()
                .rev()
                .find(|s| s.account == a.id && !s.ended())
        {
            w.activate(s.id);
            return;
        }
        if a.needs_login() && !a.pinned.is_empty() {
            w.prompt = Some(Prompt::Login(
                request,
                zeroize::Zeroizing::default(),
                a.remember,
            ));
            return;
        }
        w.serial += 1;
        let id = w.serial;
        let stop = Arc::new(Progress::default());
        w.tabs.push(Slot {
            id,
            account: a.id.clone(),
            title: Slot::title_for(&a),
            address: format!("{}@{}:{}", a.user, a.host, a.port),
            folder: request.folder,
            console: server::shell::start(ctx, a, stop.clone()),
            stop,
        });
        w.activate(id);
        if let Some(profile) = self
            .accounts
            .iter_mut()
            .find(|a| a.id == request.account && !a.remember && !a.pinned.is_empty())
        {
            use zeroize::Zeroize as _;
            profile.secret.zeroize();
        }
    }
    fn poll_shells(&mut self) {
        if self.ssh.modal() {
            return;
        }
        let mut remove = None;
        for slot in &mut self.ssh.tabs {
            let Ok(mut state) = slot.console.screen.lock() else {
                continue;
            };
            if let Some(key) = state.verify.take() {
                self.ssh.prompt = Some(Prompt::Trust(
                    Open {
                        account: slot.account.clone(),
                        folder: slot.folder.take(),
                        new: true,
                    },
                    key,
                ));
                remove = Some(slot.id);
                break;
            }
            if state.ready
                && self.ssh.active == Some(slot.id)
                && let Some(folder) = slot.folder.take()
            {
                self.ssh.prompt = Some(Prompt::Folder(slot.id, folder));
                break;
            }
        }
        if let Some(id) = remove {
            self.ssh.remove(id);
        }
    }
}

impl RustdownApp {
    pub(crate) fn toggle_ssh(&mut self, ctx: &egui::Context) {
        if self.remote.ssh.visible() {
            self.remote.ssh.hide();
            self.terminal.hide(ctx);
            self.focus_editor = true;
        } else if let Some(id) = self
            .remote
            .ssh
            .tabs
            .iter()
            .find(|tab| Some(tab.id) == self.remote.ssh.last)
            .or_else(|| self.remote.ssh.tabs.last())
            .map(|tab| tab.id)
        {
            self.remote.ssh.activate(id);
            self.terminal.hide(ctx);
            self.focus_editor = false;
        } else {
            self.reveal_ssh();
        }
    }
    pub(crate) fn ssh_tick(&mut self, ctx: &egui::Context) {
        if !self.remote.dialog_open() {
            if let Some(open) = self.remote.ssh.pending.take() {
                self.remote.launch(ctx, open);
                if self.remote.ssh.visible() {
                    self.terminal.hide(ctx);
                    self.focus_editor = false;
                }
            }
            self.remote.poll_shells();
        }
    }
}
