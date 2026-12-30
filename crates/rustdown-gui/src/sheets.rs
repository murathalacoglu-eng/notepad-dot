//! Independent, local `SQLite` tables for the Notes panel.
mod access;
mod model;
mod protection;
use access::Prompt;
use protection::Key;
mod store;
pub(crate) use store::{snapshot, validate_snapshot};

#[cfg(test)]
pub(crate) fn backup_fixture(dir: &Path) -> Result<PathBuf> {
    let mut data = Data::blank();
    data.ensure(1, 2)?;
    Arc::make_mut(&mut data.rows[1])[2].v = "Deneme".into();
    data.cols[2].width = 175;
    store::legacy(dir, "Takip", &data)
}
#[cfg(test)]
mod tests;
mod transfer;
mod ui;
use crate::{RustdownApp, remote::Remote};
use eframe::egui;
use model::{Cell, Column, Data, Kind, Result, err, letter, number};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

mod grid;
pub(crate) fn create_at(path: &Path) -> Result<()> {
    store::create_at(path, &Data::blank(), &Key::new(None)?)
}
#[cfg(test)]
fn create() -> Result<PathBuf> {
    let dir = crate::notes::directory().map_err(err)?;
    std::fs::create_dir_all(&dir).map_err(err)?;
    store::create(&dir, "Tablo", &Data::blank())
}
#[derive(Clone, Copy)]
struct Resize {
    column: usize,
    width: u16,
}

struct Editor {
    r: usize,
    c: usize,
    text: String,
    focus: bool,
}
enum Dialog {
    Column(usize, Column),
    Link(usize, usize, String),
}
#[derive(Default)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "Independent editor, grid focus and persistence flags"
)]
pub(crate) struct Sheet {
    data: Data,
    rev: i64,
    key: Option<Key>,
    locked: bool,
    pending: bool,
    prompt: Option<Prompt>,
    save_copy: bool,
    view: Vec<usize>,
    search: String,
    filter: Option<usize>,
    sort: Option<(usize, bool)>,
    selected: (usize, usize),
    anchor: (usize, usize),
    editor: Option<Editor>,
    dialog: Option<Dialog>,
    undo: Vec<Data>,
    redo: Vec<Data>,
    error: String,
    notice: String,
    day: i64,
    grid_focus: bool,
    find: bool,
    reveal: bool,
    resize: Option<Resize>,
}
impl Sheet {
    pub fn open(path: &Path) -> std::io::Result<Box<Self>> {
        Self::read(path, None)
            .map(Box::new)
            .map_err(std::io::Error::other)
    }
    fn read(path: &Path, password: Option<&str>) -> Result<Self> {
        let store::Opened::Ready(rev, data, key) = store::open(path, password)? else {
            return Ok(Self {
                locked: true,
                prompt: Some(Prompt::unlock()),
                ..Self::default()
            });
        };
        let mut s = Self {
            rev,
            data,
            key,
            day: model::today(),
            grid_focus: true,
            ..Self::default()
        };
        s.rebuild();
        Ok(s)
    }
    pub const fn has_dialog(&self) -> bool {
        self.dialog.is_some() || self.prompt.is_some()
    }
    pub const fn dirty(&self) -> bool {
        self.pending || self.editor.is_some()
    }
    fn row(&self, y: usize) -> usize {
        self.view
            .get(y)
            .copied()
            .unwrap_or_else(|| self.data.rows.len() + y.saturating_sub(self.view.len()))
    }
    const fn select_all(&mut self) {
        self.anchor = (0, 0);
        self.selected = (self.view.len().saturating_sub(1), self.data.cols.len() - 1);
        self.grid_focus = true;
    }
    fn rebuild(&mut self) {
        let q = crate::notes::fold(self.search.trim());
        let data = &self.data;
        self.view = (0..data.rows.len())
            .filter(|&r| {
                q.is_empty()
                    || (0..data.cols.len()).any(|c| {
                        self.filter.is_none_or(|f| f == c)
                            && crate::notes::fold(&data.display(r, c, self.day)).contains(&q)
                    })
            })
            .collect();
        if let Some((c, desc)) = self.sort {
            let kind = data.cols[c].kind;
            if kind.numeric()
                || kind == Kind::Date
                || (kind == Kind::Text
                    && self.view.iter().all(|r| {
                        self.data.raw(*r, c).is_empty()
                            || number(&self.data.display(*r, c, self.day)).is_some()
                    }))
            {
                let keys: Vec<_> = data
                    .rows
                    .iter()
                    .enumerate()
                    .map(|(r, row)| {
                        match kind {
                            Kind::Date => model::date(&row[c].v).map(|n| n as f64),
                            _ => number(&data.plain(r, c, self.day)),
                        }
                        .unwrap_or(f64::NEG_INFINITY)
                    })
                    .collect();
                self.view.sort_by(|a, b| keys[*a].total_cmp(&keys[*b]));
            } else {
                self.view
                    .sort_by_cached_key(|r| crate::notes::fold(&data.rows[*r][c].v));
            }
            if desc {
                self.view.reverse();
            }
            self.view
                .sort_by_key(|&r| data.raw(r, c).is_empty() && !kind.calculated());
        }
        if !q.is_empty() {
            self.selected.0 = self.selected.0.min(self.view.len().saturating_sub(1));
        }
        self.selected.1 = self.selected.1.min(self.data.cols.len() - 1);
        self.anchor = self.selected;
    }
    fn replace(&mut self, path: &Path, next: Data) -> Result<Data> {
        if self.locked {
            return Err("Tablo kilitli.".into());
        }
        if let Some(key) = &self.key {
            self.rev = store::write(path, self.rev, &self.data, &next, key, key)?;
        } else {
            next.validate()?;
            self.pending = true;
        }
        let prior = std::mem::replace(&mut self.data, next);
        if self.data.cols.len() != prior.cols.len()
            || self
                .data
                .cols
                .iter()
                .zip(&prior.cols)
                .any(|(a, b)| a.kind != b.kind || a.name != b.name)
        {
            self.filter = None;
            self.sort = None;
        }
        self.rebuild();
        self.error.clear();
        self.notice.clear();
        Ok(prior)
    }
    fn commit(&mut self, path: &Path, next: Data) -> Result<()> {
        let prior = self.replace(path, next)?;
        let keep = (300_000 / prior.rows.len().max(1)).clamp(2, 40);
        self.undo.push(prior);
        if self.undo.len() > keep {
            self.undo.drain(..self.undo.len() - keep);
        }
        self.redo.clear();
        Ok(())
    }
    fn history(&mut self, path: &Path, redo: bool) -> Result<()> {
        let stack = if redo { &self.redo } else { &self.undo };
        if let Some(next) = stack.last().cloned() {
            let old = self.replace(path, next)?;
            if redo {
                self.redo.pop();
                self.undo.push(old);
            } else {
                self.undo.pop();
                self.redo.push(old);
            }
        }
        Ok(())
    }
    pub fn finish(&mut self, path: &Path) -> bool {
        let Some(e) = self.editor.take() else {
            return true;
        };
        if self.data.raw(e.r, e.c) == e.text {
            return true;
        }
        let mut next = self.data.clone();
        if let Err(msg) = next.ensure(e.r, e.c) {
            self.error = msg;
            self.editor = Some(e);
            return false;
        }
        Arc::make_mut(&mut next.rows[e.r])[e.c]
            .v
            .clone_from(&e.text);
        if let Err(error) = self.commit(path, next) {
            self.error = error;
            self.editor = Some(Editor { focus: true, ..e });
            return false;
        }
        if let Some(i) = self.view.iter().position(|r| *r == e.r) {
            self.selected = (i, e.c);
            self.anchor = self.selected;
        }
        true
    }
    const fn select(&mut self, cell: (usize, usize), extend: bool) {
        self.selected = cell;
        if !extend {
            self.anchor = cell;
        }
        self.grid_focus = true;
    }
    fn range(
        &self,
    ) -> (
        std::ops::RangeInclusive<usize>,
        std::ops::RangeInclusive<usize>,
    ) {
        let (y, x) = self.selected;
        let (v, u) = self.anchor;
        (y.min(v)..=y.max(v), x.min(u)..=x.max(u))
    }
    fn apply_range(
        &mut self,
        path: &Path,
        clear: bool,
        mut update: impl FnMut(&mut Cell),
    ) -> Result<()> {
        let (ys, xs) = self.range();
        let mut next = self.data.clone();
        if !clear {
            next.ensure(self.row(*ys.end()), *xs.end())?;
        }
        for y in ys {
            let Some(row) = next.rows.get_mut(self.row(y)) else {
                continue;
            };
            for c in xs.clone() {
                if c < row.len() {
                    update(&mut Arc::make_mut(row)[c]);
                }
            }
        }
        let anchor = self.anchor;
        self.commit(path, next)?;
        self.anchor = anchor;
        Ok(())
    }
    fn paint_range(&mut self, path: &Path, color: Option<u8>) -> Result<()> {
        self.apply_range(path, color.is_none(), |cell| {
            if let Some(v) = color {
                cell.color = v;
            } else {
                cell.v.clear();
            }
        })
    }
    fn structure(&mut self, path: &Path, row: bool, at: usize, insert: bool) -> Result<()> {
        if !self.finish(path) {
            return Ok(());
        }
        let mut next = self.data.clone();
        if row {
            next.change_row(self.row(at), insert)?;
        } else {
            next.change_column(at, insert)?;
        }
        self.commit(path, next)?;
        self.select(
            if row {
                (at, self.selected.1)
            } else {
                (self.selected.0, at.min(self.data.cols.len() - 1))
            },
            false,
        );
        Ok(())
    }
    fn configure(&mut self, path: &Path, c: usize, col: Column) -> Result<()> {
        let mut next = self.data.clone();
        next.extend_cols(c)?;
        if next.cols[c].kind.linked() != col.kind.linked()
            && next.rows.iter().any(|r| !r[c].v.is_empty())
        {
            return Err("Kasa veya bağlantı türünü değiştirmeden önce sütunu temizleyin.".into());
        }
        next.cols[c] = col;
        self.commit(path, next)
    }
    fn size_column(&mut self, path: &Path, c: usize, width: u16) -> Result<()> {
        let mut col = self.data.column(c);
        col.width = width.clamp(24, 900);
        self.configure(path, c, col)
    }
    fn sorted(&mut self, c: usize, desc: bool) {
        if c < self.data.cols.len() && !self.data.kind(c).linked() {
            self.sort = Some((c, desc));
            self.rebuild();
        }
    }
    fn copy(&self) -> Result<String> {
        let (ys, xs) = self.range();
        let mut w = csv::WriterBuilder::new()
            .delimiter(b'\t')
            .from_writer(Vec::new());
        for y in ys {
            let r = self.row(y);
            w.write_record(
                xs.clone()
                    .map(|c| transfer::safe(&self.data.plain(r, c, self.day))),
            )
            .map_err(err)?;
        }
        String::from_utf8(w.into_inner().map_err(err)?).map_err(err)
    }
    fn paste(&mut self, path: &Path, text: &str) -> Result<()> {
        let values = transfer::parse(text.as_bytes(), b'\t')?;
        let mut next = self.data.clone();
        let (ys, xs) = self.range();
        next.paste(&self.view, (*ys.start(), *xs.start()), &values)?;
        self.commit(path, next)
    }
    fn export(&mut self, all: bool) -> Result<()> {
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Şifresiz kopya · Görünen satırlar · Kasa ve bağlantılar hariç")
            .add_filter("Excel", &["xlsx"])
            .add_filter("CSV", &["csv"])
            .add_filter("TSV", &["tsv"])
            .set_file_name("Tablo.xlsx")
            .save_file()
        {
            let rows: Vec<_>;
            let view = if all {
                rows = (0..self.data.rows.len()).collect();
                &rows
            } else {
                &self.view
            };
            transfer::export(&self.data, view, &path, self.day)?;
            self.notice = format!("{} satır aktarıldı", view.len());
        }
        Ok(())
    }
    pub(crate) fn command(&mut self, cmd: &crate::AppCommand, path: &Path, ctx: &egui::Context) {
        use crate::AppCommand as C;
        if self.locked || self.has_dialog() {
            return;
        }
        let result = match cmd {
            C::Find => {
                self.find = true;
                return;
            }
            C::Undo | C::Redo if self.editor.is_none() => self.history(path, *cmd == C::Redo),
            C::SelectAll if self.editor.is_none() => {
                self.select_all();
                return;
            }
            C::Delete if self.editor.is_none() => self.paint_range(path, None),
            C::Copy | C::Cut if self.editor.is_none() => self.copy().and_then(|text| {
                ctx.copy_text(text);
                if *cmd == C::Cut {
                    self.paint_range(path, None)
                } else {
                    Ok(())
                }
            }),
            C::Paste => {
                ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                return;
            }
            _ => return,
        };
        if let Err(e) = result {
            self.error = e;
        }
    }
}
impl RustdownApp {
    pub(crate) fn new_table_tab(&mut self) {
        let tab = crate::tab::Tab {
            sheet: Some(Box::new(Sheet {
                data: Data::blank(),
                day: model::today(),
                grid_focus: true,
                ..Sheet::default()
            })),
            ..crate::tab::Tab::default()
        };
        self.add_tab(tab);
    }
    pub(crate) fn save_table(&mut self, copy: bool) {
        let old = self.tab().doc.path.clone();
        if self.tab_mut().save_doc(copy) && old != self.tab().doc.path {
            if let Some(path) = self.tab().doc.path.clone()
                && crate::notes::contains(&path)
            {
                if let Some(src) = old.filter(|p| crate::notes::contains(p))
                    && let Some(from) = src.file_name().and_then(|n| n.to_str())
                    && let Some(to) = path.file_name().and_then(|n| n.to_str())
                {
                    let group = self.explorer.note_groups.group(from).to_owned();
                    self.explorer.note_groups.assign(to, &group);
                    self.save_preferences();
                }
                self.explorer.notes.refresh();
            }
            self.note_saved_file();
        }
    }
    pub(crate) fn sheet_panel(&mut self, ctx: &egui::Context) -> bool {
        let tab = &mut self.tabs[self.active];
        let path = tab.doc.path.as_deref().unwrap_or_else(|| Path::new(""));
        let Some(sheet) = &mut tab.sheet else {
            return false;
        };
        let mut open = None;
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.push_id(tab.id, |ui| {
                if let Err(error) = sheet.show(ui, path, &self.remote, &mut open) {
                    sheet.error = error;
                }
            });
        });
        tab.doc.dirty = sheet.dirty();
        if std::mem::take(&mut sheet.save_copy) {
            self.save_table(true);
        }
        if let Some(link) = open
            && let Err(e) = self.open_sheet_link(&link)
        {
            self.notify(ctx, &e);
        }
        true
    }
}
