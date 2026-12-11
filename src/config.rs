use std::path::PathBuf;

use crate::tasks::TaskRef;

#[derive(Debug, Clone, PartialEq, Eq, clap::ValueEnum)]
pub enum NotifyMode {
    Both,
    Sound,
    Desktop,
    None,
}

#[derive(Debug, Clone)]
pub struct Config {
    pub work_minutes: u32,
    pub short_break: u32,
    pub long_break: u32,
    pub long_break_every: u32,
    pub notify_mode: NotifyMode,
    pub task: Option<TaskRef>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            work_minutes: 25,
            short_break: 5,
            long_break: 15,
            long_break_every: 4,
            notify_mode: NotifyMode::Both,
            task: None,
        }
    }
}

/// Returns the data directory: `POMO_DATA_DIR` if set, otherwise
/// `%APPDATA%\pomo` on Windows or the platform data directory.
pub fn data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("POMO_DATA_DIR") {
        PathBuf::from(dir)
    } else if let Some(app_data) = std::env::var_os("APPDATA") {
        PathBuf::from(app_data).join("pomo")
    } else if let Some(proj) = directories::ProjectDirs::from("", "", "pomo") {
        proj.data_dir().to_path_buf()
    } else {
        PathBuf::from(".")
    }
}

/// Ensures the data directory exists.
pub fn ensure_data_dir() -> std::io::Result<PathBuf> {
    let dir = data_dir();
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}
