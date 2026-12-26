//! Keep presentation state by column name, never by stale ordinals.
use super::*;

pub(super) struct Bookmark {
    row: usize,
    col: usize,
    key: Vec<(usize, String)>,
}

impl Browser {
    pub(super) fn reconcile(&mut self, table: Table) {
        let new: BTreeMap<_, _> = table
            .columns
            .iter()
            .enumerate()
            .map(|(i, c)| (c.name.as_str(), i))
            .collect();
        let old = &self.table.columns;
        let remap = |c: usize| new.get(old.get(c)?.name.as_str()).copied();
        let keys = self.keys();
        let same_keys = keys.iter().filter_map(|&i| remap(i)).eq(table
            .columns
            .iter()
            .enumerate()
            .filter_map(|(i, c)| c.key.then_some(i)))
            && keys.iter().all(|&i| {
                remap(i).is_some_and(|n| table.columns[n].key && old[i].ty == table.columns[n].ty)
            });
        self.bookmark = self.selected.and_then(|(row, col)| {
            let key = if same_keys {
                keys.iter()
                    .map(|&i| Some((remap(i)?, self.value(row, i)?.to_owned())))
                    .collect::<Option<Vec<_>>>()
                    .unwrap_or_default()
            } else {
                Vec::new()
            };
            Some(Bookmark {
                row,
                col: remap(col)?,
                key,
            })
        });
        self.column = self.column.and_then(remap);
        self.widths = self
            .widths
            .iter()
            .filter_map(|(&c, &w)| Some((remap(c)?, w)))
            .collect();
        self.hidden = self.hidden.iter().filter_map(|&c| remap(c)).collect();
        if self.hidden.len() == new.len() {
            self.hidden.clear();
        }
        let mut order: Vec<_> = self.order.iter().filter_map(|&c| remap(c)).collect();
        let seen: BTreeSet<_> = order.iter().copied().collect();
        order.extend((0..new.len()).filter(|i| !seen.contains(i)));
        self.order = order;
        let criteria = self.filters.len() + self.sort.len();
        self.sort = self
            .sort
            .iter()
            .filter_map(|&(c, d)| Some((remap(c)?, d)))
            .collect();
        self.filter.col = remap(self.filter.col).unwrap_or_default();
        self.filters.retain_mut(|f| {
            if let Some(c) = remap(f.col) {
                f.col = c;
                true
            } else {
                false
            }
        });
        if !same_keys || self.sort.len() + self.filters.len() != criteria {
            self.offset = 0;
            self.after.clear();
        }
        if !old
            .iter()
            .map(|c| &c.name)
            .eq(table.columns.iter().map(|c| &c.name))
        {
            // An old result must never become editable under a different schema.
            self.data = Arc::default();
            self.fit_widths.clear();
        }
        self.clear();
        self.table = table;
    }

    pub(in crate::remote::database) fn loaded(&mut self, data: Arc<Grid>) {
        self.data = data;
        self.selected_reset();
        if let Some(mark) = self.bookmark.take() {
            let row = if mark.key.is_empty() {
                (mark.row < self.data.rows.len()).then_some(mark.row)
            } else {
                self.data.rows.iter().position(|row| {
                    mark.key
                        .iter()
                        .all(|(i, value)| row.get(*i).and_then(Option::as_ref) == Some(value))
                })
            };
            self.selected = row.map(|r| (r, mark.col));
            self.reveal = self.selected.is_some();
        }
    }
}
