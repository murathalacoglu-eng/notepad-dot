//! Explicit, one-way folder comparison. There is no automatic synchronization.
use super::{
    Action, Progress, Remote, Result, err, join,
    server::{
        self,
        batch::{linked, local_hash},
        conflict::local_time,
    },
};
use eframe::egui;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, atomic::Ordering::Relaxed},
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Local,
    Remote,
    Same,
    Different,
    Unknown,
    LocalNew,
    RemoteNew,
    Blocked,
}
impl State {
    fn label(self) -> &'static str {
        match self {
            Self::Local => tr!("Local only", "Yalnızca yerelde"),
            Self::Remote => tr!("Server only", "Yalnızca sunucuda"),
            Self::Same => tr!("Identical", "Aynı"),
            Self::Different => tr!("Different", "Farklı"),
            Self::Unknown => tr!("Unverified", "Doğrulanmadı"),
            Self::LocalNew => tr!("Local newer", "Yerel daha yeni"),
            Self::RemoteNew => tr!("Remote newer", "Sunucu daha yeni"),
            Self::Blocked => tr!("Incompatible target", "Hedef türü uyumsuz"),
        }
    }
}
struct Row {
    name: String,
    local: Option<u64>,
    remote: Option<u64>,
    state: State,
    selected: bool,
    preview: Option<(String, String)>,
}
pub(super) struct Comparison {
    account: String,
    dir: String,
    local: PathBuf,
    rows: Vec<Row>,
    filter: String,
    preview: Option<(String, String)>,
}
fn preview(data: Vec<u8>) -> Option<String> {
    if data.contains(&0) || data.len() > 65536 {
        return None;
    }
    String::from_utf8(data).ok()
}
pub(super) fn scan(
    client: &mut server::Server,
    id: &str,
    dir: &str,
    local: &Path,
    verify: bool,
    p: &Progress,
) -> Result<Comparison> {
    let mut names = BTreeMap::<String, (bool, Option<server::Entry>)>::new();
    for file in fs::read_dir(local).map_err(err)? {
        p.check()?;
        let name = file
            .map_err(err)?
            .file_name()
            .into_string()
            .map_err(|_| "name")?;
        names.entry(name).or_default().0 = true;
    }
    for e in client.list(dir)? {
        let name = e.name.clone();
        names.entry(name).or_default().1 = Some(e);
    }
    let mut rows = Vec::new();
    let mut previews = 0;
    p.total.store(names.len(), Relaxed);
    for (name, (exists, entry)) in names {
        p.check()?;
        p.completed.fetch_add(1, Relaxed);
        if !server::windows_component(&name) {
            continue;
        }
        let path = local.join(&name);
        let meta = if exists {
            Some(fs::symlink_metadata(&path).map_err(err)?)
        } else {
            None
        };
        if meta.as_ref().is_some_and(fs::Metadata::is_dir) || entry.as_ref().is_some_and(|e| e.dir)
        {
            continue;
        }
        let local_size = meta.as_ref().map(fs::Metadata::len);
        let remote_size = entry.as_ref().map(|e| e.size);
        let mut text = None;
        let state = if meta.as_ref().is_some_and(linked)
            || (!exists && path.try_exists().map_err(err)?)
        {
            State::Blocked
        } else if !exists {
            State::Remote
        } else if let Some(e) = entry {
            if verify {
                let path_remote = join(dir, &name);
                let hash = local_hash(&path, p)?;
                let same =
                    if previews < 64 && e.size <= 65536 && local_size.is_some_and(|s| s <= 65536) {
                        let mut temp = tempfile::tempfile().map_err(err)?;
                        let hash2 = client.download(&path_remote, &mut temp, p)?;
                        use std::io::{Read as _, Seek as _};
                        temp.rewind().map_err(err)?;
                        let mut bytes = Vec::new();
                        temp.take(65537).read_to_end(&mut bytes).map_err(err)?;
                        if hash != hash2 {
                            let mut local_text = Vec::new();
                            fs::File::open(&path)
                                .map_err(err)?
                                .take(65537)
                                .read_to_end(&mut local_text)
                                .map_err(err)?;
                            text = preview(local_text).zip(preview(bytes));
                            previews += usize::from(text.is_some());
                        }
                        hash == hash2
                    } else if local_size == Some(e.size) {
                        hash == client.download(&path_remote, std::io::sink(), p)?
                    } else {
                        false
                    };
                if same { State::Same } else { State::Different }
            } else {
                match (local_time(&path), e.modified) {
                    (Some(a), Some(b)) if a > b => State::LocalNew,
                    (Some(a), Some(b)) if b > a => State::RemoteNew,
                    _ if local_size != remote_size => State::Different,
                    _ => State::Unknown,
                }
            }
        } else {
            State::Local
        };
        rows.push(Row {
            name,
            local: local_size,
            remote: remote_size,
            state,
            selected: false,
            preview: text,
        });
    }
    Ok(Comparison {
        account: id.to_owned(),
        dir: dir.to_owned(),
        local: local.to_owned(),
        rows,
        filter: String::new(),
        preview: None,
    })
}
#[cfg(test)]
impl Comparison {
    pub(super) fn identical(&self, name: &str) -> bool {
        self.rows
            .iter()
            .any(|r| r.name == name && r.state == State::Same)
    }
}
impl Remote {
    pub(super) fn show_comparison(&mut self, ctx: &egui::Context) {
        let Some(mut c) = self.comparison.take() else {
            return;
        };
        let Some(a) = self.get(&c.account) else {
            return;
        };
        let mut visible = true;
        let mut op = None;
        egui::Window::new(tr!("Compare folders", "Klasörleri karşılaştır"))
            .id(egui::Id::new("compare_remote"))
            .open(&mut visible)
            .default_size([680., 455.])
            .show(ctx, |ui| {
                crate::dialog::form(ui);
                comparison_ui(ui, &mut c, a, &mut op);
            });
        if let Some(action) = op {
            self.enqueue(&c.account, c.dir, action);
        } else if visible {
            self.comparison = Some(c);
        }
    }
}
fn comparison_ui(
    ui: &mut egui::Ui,
    c: &mut Comparison,
    a: &super::Account,
    op: &mut Option<Action>,
) {
    ui.strong(format!("{}  ↔  {}  {}", c.local.display(), a.name, c.dir));
    ui.weak(tr!(
        "Files in this level only. SHA-256 reads remote content. No automatic deletions.",
        "Yalnızca bu düzeydeki dosyalar. SHA-256 sunucu içeriğini okur. Otomatik silme yapılmaz."
    ));
    ui.horizontal_wrapped(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut c.filter)
                .hint_text(tr!("Search", "Ara"))
                .desired_width(144.),
        );
        if ui
            .button(tr!("Verify SHA-256", "SHA-256 doğrula"))
            .clicked()
        {
            *op = Some(Action::Compare(c.local.clone(), true));
        }
        if ui
            .button(tr!("Select differences", "Farkları seç"))
            .clicked()
        {
            for row in &mut c.rows {
                row.selected = row.name.to_lowercase().contains(&c.filter.to_lowercase())
                    && !matches!(row.state, State::Blocked | State::Same | State::Unknown);
            }
        }
        if ui.button(tr!("Clear", "Temizle")).clicked() {
            for row in &mut c.rows {
                row.selected = false;
            }
        }
    });
    ui.horizontal(|ui| {
        ui.add_sized([237., 24.], egui::Label::new(tr!("File", "Dosya")));
        ui.add_sized([90., 24.], egui::Label::new(tr!("Local", "Yerel")));
        ui.add_sized([90., 24.], egui::Label::new(tr!("Server", "Sunucu")));
        ui.label(tr!("Status", "Durum"));
    });
    let filter = c.filter.to_lowercase();

    let mut shown: Vec<_> = c
        .rows
        .iter_mut()
        .filter(|r| r.name.to_lowercase().contains(&filter))
        .collect();
    egui::ScrollArea::vertical()
        .max_height((ui.available_height() - 100.).max(90.))
        .show_rows(ui, 25., shown.len(), |ui, range| {
            for row in shown.get_mut(range).unwrap_or_default() {
                ui.horizontal(|ui| {
                    ui.add_enabled(
                        !matches!(row.state, State::Blocked | State::Same),
                        crate::ui_style::controls::Check::without_text(&mut row.selected),
                    );
                    ui.add_sized([215., 24.], egui::Label::new(&row.name).truncate())
                        .on_hover_text(&row.name);
                    for size in [row.local, row.remote] {
                        ui.add_sized(
                            [90., 24.],
                            egui::Label::new(
                                size.map_or_else(|| "—".to_string(), |n| format!("{n} B")),
                            ),
                        );
                    }
                    ui.label(row.state.label());
                    if row.preview.is_some() && ui.small_button("↔").clicked() {
                        c.preview.clone_from(&row.preview);
                    }
                });
            }
        });
    if c.preview.is_some() && ui.small_button("×").clicked() {
        c.preview = None;
    }
    if let Some((left, right)) = &c.preview {
        egui::ScrollArea::both()
            .id_salt("diff")
            .max_height(150.)
            .show(ui, |ui| {
                let mut l = left.lines();
                let mut r = right.lines();
                for i in 1..=2048 {
                    let pair = (l.next(), r.next());
                    if pair == (None, None) {
                        break;
                    }
                    if pair.0 != pair.1 {
                        ui.monospace(format!(
                            "{i}  − {}\n     + {}",
                            pair.0.unwrap_or(""),
                            pair.1.unwrap_or("")
                        ));
                    }
                }
            });
    }
    ui.horizontal_wrapped(|ui| {
        let up: Vec<_> = shown
            .iter()
            .filter(|r| r.selected && r.local.is_some())
            .map(|r| c.local.join(&r.name))
            .collect();
        let down: Vec<_> = shown
            .iter()
            .filter(|r| r.selected && r.remote.is_some())
            .map(|r| (join(&c.dir, &r.name), false))
            .collect();
        if ui
            .add_enabled(
                !a.readonly && !up.is_empty(),
                egui::Button::new(format!("↑ {} ({})", tr!("Upload", "Yükle"), up.len())),
            )
            .clicked()
        {
            *op = Some(Action::UploadMany(Arc::new(up)));
        }
        if ui
            .add_enabled(
                !down.is_empty(),
                egui::Button::new(format!("↓ {} ({})", tr!("Download", "İndir"), down.len())),
            )
            .clicked()
        {
            *op = Some(Action::DownloadMany(c.local.clone(), Arc::new(down)));
        }
    });
}
