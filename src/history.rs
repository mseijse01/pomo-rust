use anyhow::Context;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

use crate::config;

/// Columns of history.csv, in order.
const COLUMNS: [&str; 9] = [
    "date",
    "start",
    "end",
    "minutes",
    "focus_min",
    "break_min",
    "task",
    "args",
    "pomodoro",
];

/// Old rows have no `pomodoro` flag; they count if they have at least half
/// a default 25-minute pomodoro of focus.
const OLD_ROW_POMODORO_MIN: f64 = 12.5;

/// One row of history.csv: a stretch of one phase.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionRecord {
    pub date: NaiveDate,
    /// "HH:MM", kept as text so hand-edited rows still load
    pub start: String,
    pub end: String,
    pub minutes: f64,
    pub focus_min: f64,
    pub break_min: f64,
    pub task: String,
    pub args: String,
    /// Whether this was a pomodoro that counted (completed, or finished early
    /// past half). Empty in rows written before pomo 0.2.
    #[serde(default)]
    pub pomodoro: Option<bool>,
}

impl SessionRecord {
    fn is_valid(&self) -> bool {
        [self.minutes, self.focus_min, self.break_min]
            .iter()
            .all(|m| m.is_finite() && *m >= 0.0)
    }

    /// Whether this row counts as a pomodoro in stats.
    pub fn is_pomodoro(&self) -> bool {
        self.pomodoro
            .unwrap_or(self.focus_min >= OLD_ROW_POMODORO_MIN)
    }

    /// Hour the session started, if `start` is readable.
    pub fn start_hour(&self) -> Option<u32> {
        let hour: u32 = self.start.split(':').next()?.trim().parse().ok()?;
        (hour < 24).then_some(hour)
    }
}

/// Everything readable from history.csv.
#[derive(Debug, Default)]
pub struct History {
    pub records: Vec<SessionRecord>,
    /// Rows that could not be read (bad dates, numbers, column counts)
    pub skipped: usize,
    /// The header isn't pomo's, e.g. the file came from another tool
    pub foreign_header: bool,
}

impl History {
    /// One-line warning to print if some rows were unreadable.
    pub fn warning(&self) -> Option<String> {
        if self.foreign_header {
            return Some(format!(
                "warning: {} has columns pomo doesn't recognise, so stats may be incomplete. \
                 It may come from another tool; move it aside or set POMO_DATA_DIR.",
                history_path().display()
            ));
        }
        (self.skipped > 0).then(|| {
            let rows = if self.skipped == 1 { "row" } else { "rows" };
            format!(
                "warning: skipped {} unreadable {rows} in {}",
                self.skipped,
                history_path().display()
            )
        })
    }
}

pub fn history_path() -> PathBuf {
    config::data_dir().join("history.csv")
}

pub fn append_session(record: &SessionRecord) -> anyhow::Result<()> {
    append_to(&history_path(), record)
}

pub fn load_history() -> anyhow::Result<History> {
    load_from(&history_path())
}

/// Make sure history.csv can take new rows. Files from older pomo versions
/// get the `pomodoro` column (the original is kept as history.csv.bak);
/// files with unknown columns are refused rather than mixed with ours.
pub fn prepare(path: &Path) -> anyhow::Result<()> {
    if !path.exists() || std::fs::metadata(path)?.len() == 0 {
        return Ok(());
    }
    let mut rdr = csv::ReaderBuilder::new()
        .flexible(true)
        .from_path(path)
        .with_context(|| format!("could not open {}", path.display()))?;
    let header: Vec<String> = rdr
        .headers()?
        .iter()
        .map(|h| h.trim().to_string())
        .collect();
    if header == COLUMNS {
        return Ok(());
    }
    if header != COLUMNS[..COLUMNS.len() - 1] {
        anyhow::bail!(
            "{} has columns pomo doesn't recognise:\n  {}\n\
             It may come from another tool. Move it aside, or point pomo at another \
             folder with the POMO_DATA_DIR environment variable.",
            path.display(),
            header.join(",")
        );
    }

    // Older pomo file: rewrite it with the new column, keeping every row as-is
    std::fs::copy(path, path.with_extension("csv.bak"))
        .with_context(|| format!("could not back up {}", path.display()))?;
    let tmp = path.with_extension("csv.tmp");
    {
        let mut wtr = csv::WriterBuilder::new().flexible(true).from_path(&tmp)?;
        wtr.write_record(COLUMNS)?;
        for row in rdr.records() {
            let mut row = row?;
            if row.len() == COLUMNS.len() - 1 {
                row.push_field("");
            }
            wtr.write_record(&row)?;
        }
        wtr.flush()?;
    }
    // Close history.csv before replacing it: Windows may refuse to replace
    // a file that is still open
    drop(rdr);
    std::fs::rename(&tmp, path)?;
    Ok(())
}

pub fn append_to(path: &Path, record: &SessionRecord) -> anyhow::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    prepare(path)?;
    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .with_context(|| format!("could not open {}", path.display()))?;
    // Write the header into a new or empty file only
    let needs_header = file.metadata()?.len() == 0;
    let mut wtr = csv::WriterBuilder::new()
        .has_headers(needs_header)
        .from_writer(file);
    wtr.serialize(record)?;
    wtr.flush()?;
    Ok(())
}

pub fn load_from(path: &Path) -> anyhow::Result<History> {
    if !path.exists() {
        return Ok(History::default());
    }
    let mut rdr = csv::Reader::from_path(path)
        .with_context(|| format!("could not open {}", path.display()))?;
    let mut history = History::default();
    let header: Vec<String> = rdr
        .headers()?
        .iter()
        .map(|h| h.trim().to_string())
        .collect();
    history.foreign_header =
        !header.is_empty() && header != COLUMNS && header != COLUMNS[..COLUMNS.len() - 1];
    for row in rdr.deserialize::<SessionRecord>() {
        match row {
            Ok(rec) if rec.is_valid() => history.records.push(rec),
            _ => history.skipped += 1,
        }
    }
    Ok(history)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(date: &str, start: &str, focus: f64) -> SessionRecord {
        SessionRecord {
            date: date.parse().unwrap(),
            start: start.to_string(),
            end: start.to_string(),
            minutes: focus,
            focus_min: focus,
            break_min: 0.0,
            task: "Email".to_string(),
            args: String::new(),
            pomodoro: Some(focus >= 25.0),
        }
    }

    const OLD_FILE: &str = "date,start,end,minutes,focus_min,break_min,task,args\n\
                            2026-12-01,09:00,09:25,25.0,25.0,0.0,Email,\n\
                            2026-12-01,10:00,10:05,5.0,5.0,0.0,Email,\n\
                            broken row\n";

    #[test]
    fn appended_records_read_back_with_one_header() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.csv");
        let a = record("2026-12-01", "09:00", 25.0);
        let b = record("2026-12-02", "10:30", 12.5);
        append_to(&path, &a).unwrap();
        append_to(&path, &b).unwrap();

        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text.matches("date,start").count(), 1);
        let history = load_from(&path).unwrap();
        assert_eq!(history.records, vec![a, b]);
        assert_eq!(history.skipped, 0);
    }

    #[test]
    fn empty_existing_file_gets_a_header() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.csv");
        std::fs::write(&path, "").unwrap();
        append_to(&path, &record("2026-12-01", "09:00", 25.0)).unwrap();
        assert_eq!(load_from(&path).unwrap().records.len(), 1);
    }

    #[test]
    fn missing_file_is_empty_history() {
        let dir = tempfile::tempdir().unwrap();
        let history = load_from(&dir.path().join("history.csv")).unwrap();
        assert!(history.records.is_empty());
        assert!(history.warning().is_none());
    }

    #[test]
    fn unreadable_rows_are_counted_not_fatal() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.csv");
        std::fs::write(
            &path,
            "date,start,end,minutes,focus_min,break_min,task,args\n\
             2026-12-01,09:00,09:25,25.0,25.0,0.0,Email,\n\
             yesterday,09:00,09:25,25.0,25.0,0.0,Email,\n\
             2026-12-01,09:00,09:25,NaN,NaN,0.0,Email,\n\
             2026-12-01,09:00,09:25,-5,-5,0.0,Email,\n\
             2026-12-01,09:00\n\
             2026-12-01,,,5.0,5.0,0.0,Email,\n",
        )
        .unwrap();
        let history = load_from(&path).unwrap();
        assert_eq!(history.records.len(), 2);
        assert_eq!(history.skipped, 4);
        assert!(
            history
                .warning()
                .unwrap()
                .contains("skipped 4 unreadable rows")
        );
    }

    #[test]
    fn start_hour_tolerates_odd_values() {
        assert_eq!(record("2026-12-01", "09:05", 1.0).start_hour(), Some(9));
        assert_eq!(record("2026-12-01", "9:05", 1.0).start_hour(), Some(9));
        assert_eq!(record("2026-12-01", "", 1.0).start_hour(), None);
        assert_eq!(record("2026-12-01", "xx", 1.0).start_hour(), None);
        assert_eq!(record("2026-12-01", "25:00", 1.0).start_hour(), None);
        assert_eq!(record("2026-12-01", "é", 1.0).start_hour(), None);
    }

    #[test]
    fn older_files_gain_the_pomodoro_column_with_a_backup() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.csv");
        std::fs::write(&path, OLD_FILE).unwrap();

        // Readable before migrating: old rows have no flag
        let before = load_from(&path).unwrap();
        assert_eq!(before.records[0].pomodoro, None);
        assert!(before.records[0].is_pomodoro(), "25 min of focus");
        assert!(!before.records[1].is_pomodoro(), "5 min of focus");

        append_to(&path, &record("2026-12-02", "09:00", 25.0)).unwrap();
        assert_eq!(
            std::fs::read_to_string(path.with_extension("csv.bak")).unwrap(),
            OLD_FILE
        );
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            text.starts_with("date,start,end,minutes,focus_min,break_min,task,args,pomodoro\n")
        );
        assert!(
            text.contains("broken row"),
            "unreadable rows are kept as they were"
        );

        let after = load_from(&path).unwrap();
        assert_eq!(after.records.len(), 3);
        assert_eq!(after.records[0].pomodoro, None);
        assert_eq!(after.records[2].pomodoro, Some(true));
        assert_eq!(after.skipped, 1);
        assert!(!after.foreign_header);
    }

    #[test]
    fn files_from_other_tools_are_refused_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.csv");
        let foreign = "Date,Minutes,Note\n12/01/2026,25,email\n";
        std::fs::write(&path, foreign).unwrap();

        let err = append_to(&path, &record("2026-12-02", "09:00", 25.0))
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("Date,Minutes,Note") && err.contains("POMO_DATA_DIR"),
            "{err}"
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), foreign);

        let history = load_from(&path).unwrap();
        assert!(history.foreign_header);
        assert!(history.warning().unwrap().contains("doesn't recognise"));
    }

    #[test]
    fn explicit_flags_win_over_the_minutes_rule() {
        let mut r = record("2026-12-01", "09:00", 30.0);
        r.pomodoro = Some(false);
        assert!(!r.is_pomodoro(), "an interrupted 30-minute stretch");
        r.focus_min = 13.0;
        r.pomodoro = Some(true);
        assert!(r.is_pomodoro(), "finished early past half");
    }
}
