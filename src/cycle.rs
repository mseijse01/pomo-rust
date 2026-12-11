//! Carry the long-break cycle across restarts: if `pomo` starts again soon
//! after the last activity, it picks up at e.g. pomodoro 3/4.

use chrono::{DateTime, TimeDelta, Utc};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

use crate::config;

/// Restarting within this long of the last activity resumes the cycle.
pub const RESUME_WITHIN: TimeDelta = TimeDelta::minutes(30);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CycleState {
    /// Pomodoros that counted so far in this run of sessions
    pub pomodoros: u32,
    pub updated: DateTime<Utc>,
}

pub fn cycle_path() -> PathBuf {
    config::data_dir().join("cycle.json")
}

/// The pomodoro count to start from: the saved one if it is recent enough,
/// otherwise 0.
pub fn resume_count(saved: Option<&CycleState>, now: DateTime<Utc>) -> u32 {
    match saved {
        Some(s) if (TimeDelta::zero()..=RESUME_WITHIN).contains(&(now - s.updated)) => s.pomodoros,
        _ => 0,
    }
}

/// A missing or unreadable file just means there is nothing to resume.
pub fn load(path: &Path) -> Option<CycleState> {
    let data = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&data).ok()
}

pub fn save(path: &Path, pomodoros: u32, now: DateTime<Utc>) -> anyhow::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let state = CycleState {
        pomodoros,
        updated: now,
    };
    std::fs::write(path, serde_json::to_string(&state)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(minutes_ago: i64, now: DateTime<Utc>) -> CycleState {
        CycleState {
            pomodoros: 3,
            updated: now - TimeDelta::minutes(minutes_ago),
        }
    }

    #[test]
    fn resumes_only_recent_cycles() {
        let now = Utc::now();
        assert_eq!(resume_count(None, now), 0);
        assert_eq!(resume_count(Some(&at(5, now)), now), 3);
        assert_eq!(resume_count(Some(&at(30, now)), now), 3);
        assert_eq!(resume_count(Some(&at(31, now)), now), 0);
        assert_eq!(resume_count(Some(&at(-10, now)), now), 0, "clock went back");
    }

    #[test]
    fn saves_and_loads() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cycle.json");
        assert_eq!(load(&path), None);
        let now = Utc::now();
        save(&path, 2, now).unwrap();
        assert_eq!(
            load(&path),
            Some(CycleState {
                pomodoros: 2,
                updated: now
            })
        );
        std::fs::write(&path, "garbage").unwrap();
        assert_eq!(load(&path), None);
    }
}
