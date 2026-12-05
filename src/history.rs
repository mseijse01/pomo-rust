use anyhow::Context;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

use crate::config;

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
}

impl SessionRecord {
    fn is_valid(&self) -> bool {
        [self.minutes, self.focus_min, self.break_min]
            .iter()
            .all(|m| m.is_finite() && *m >= 0.0)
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
}

impl History {
    /// One-line warning to print if some rows were unreadable.
    pub fn warning(&self) -> Option<String> {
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

pub fn append_to(path: &Path, record: &SessionRecord) -> anyhow::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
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
        }
    }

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
}
