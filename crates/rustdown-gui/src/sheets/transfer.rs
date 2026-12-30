use super::model::{Data, MAX_COLS, MAX_ROWS, Result, err, letter, number};
use std::io::Write as _;
use std::path::Path;

fn ext(path: &Path) -> String {
    path.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase()
}
pub(super) fn parse(raw: &[u8], separator: u8) -> Result<Vec<Vec<String>>> {
    let mut rows = Vec::new();
    let reader = csv::ReaderBuilder::new()
        .delimiter(separator)
        .has_headers(false)
        .flexible(true)
        .from_reader(raw);
    for record in reader.into_records() {
        let fields = record.map_err(err)?;
        if rows.len() > MAX_ROWS || fields.len() > MAX_COLS {
            return Err("Satır veya sütun sınırı aşıldı.".into());
        }
        rows.push(fields.iter().map(str::to_owned).collect());
    }
    Ok(rows)
}
pub(super) fn safe(v: &str) -> String {
    if v.trim_start().starts_with(['=', '+', '-', '@']) && number(v).is_none() {
        format!("'{v}")
    } else {
        v.into()
    }
}
pub(super) fn export(data: &Data, view: &[usize], path: &Path, now: i64) -> Result<()> {
    let columns: Vec<_> = data
        .cols
        .iter()
        .enumerate()
        .filter(|(_, col)| !col.kind.linked())
        .collect();
    if columns.is_empty() {
        return Err("Dışa aktarılacak veri sütunu yok.".into());
    }
    let list = |i: Option<usize>| {
        columns
            .iter()
            .map(|(c, col)| i.map_or_else(|| col.name.clone(), |r| data.plain(r, *c, now)))
            .collect::<Vec<_>>()
    };
    let header = columns.iter().any(|(i, col)| col.name != letter(*i));
    let rows = header
        .then_some(None)
        .into_iter()
        .chain(view.iter().copied().map(Some));
    let mut temp =
        tempfile::NamedTempFile::new_in(path.parent().ok_or("Klasör bulunamadı")?).map_err(err)?;
    match ext(path).as_str() {
        "xlsx" => {
            let mut book = rust_xlsxwriter::Workbook::new();
            let sheet = book.add_worksheet();
            for (y, r) in rows.enumerate() {
                for (x, v) in list(r).iter().enumerate() {
                    let col = &columns[x].1;
                    let xx = u16::try_from(x).map_err(err)?;
                    let yy = u32::try_from(y).map_err(err)?;
                    if y == 0 {
                        sheet.set_column_width(xx, 22).map_err(err)?;
                    }
                    if r.is_some()
                        && col.kind.numeric()
                        && let Some(n) = number(v)
                    {
                        sheet.write_number(yy, xx, n).map_err(err)?;
                    } else {
                        sheet.write_string(yy, xx, v).map_err(err)?;
                    }
                }
            }
            temp.write_all(&book.save_to_buffer().map_err(err)?)
                .map_err(err)?;
        }
        "csv" | "tsv" => {
            temp.write_all(&[0xef, 0xbb, 0xbf]).map_err(err)?;
            let mut writer = csv::WriterBuilder::new()
                .delimiter(if ext(path) == "tsv" { b'\t' } else { b';' })
                .from_writer(&mut temp);
            for r in rows {
                writer
                    .write_record(list(r).iter().map(|v| safe(v)))
                    .map_err(err)?;
            }
            writer.flush().map_err(err)?;
        }
        _ => return Err("XLSX, CSV veya TSV seçin.".into()),
    }
    temp.as_file().sync_all().map_err(err)?;
    temp.persist_noclobber(path).map_err(err)?;
    Ok(())
}
