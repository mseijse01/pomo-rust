use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

use crate::config;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionRecord {
    pub date: String,
    pub start: String,
    pub end: String,
    pub minutes: f64,
    pub focus_min: f64,
    pub break_min: f64,
    pub task: String,
    pub args: String,
}

fn history_path() -> PathBuf {
    config::data_dir().join("history.csv")
}

pub fn append_session(record: &SessionRecord) -> anyhow::Result<()> {
    config::ensure_data_dir()?;
    let path = history_path();
    let file_exists = path.exists();
    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)?;
    let mut wtr = csv::WriterBuilder::new()
        .has_headers(!file_exists)
        .from_writer(file);
    wtr.serialize(record)?;
    wtr.flush()?;
    Ok(())
}

pub fn load_history() -> anyhow::Result<Vec<SessionRecord>> {
    let path = history_path();
    if !path.exists() {
        return Ok(Vec::new());
    }
    let mut rdr = csv::Reader::from_path(&path)?;
    let mut records = Vec::new();
    for result in rdr.deserialize() {
        if let Ok(rec) = result {
            records.push(rec);
        }
    }
    Ok(records)
}

pub fn load_history_since(since: NaiveDate) -> anyhow::Result<Vec<SessionRecord>> {
    let all = load_history()?;
    let filtered = all
        .into_iter()
        .filter(|r| {
            NaiveDate::parse_from_str(&r.date, "%Y-%m-%d")
                .map(|d| d >= since)
                .unwrap_or(false)
        })
        .collect();
    Ok(filtered)
}
