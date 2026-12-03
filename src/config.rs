use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotifyMode {
    Both,
    Sound,
    Desktop,
    None,
}

impl std::str::FromStr for NotifyMode {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "both" => Ok(NotifyMode::Both),
            "sound" => Ok(NotifyMode::Sound),
            "desktop" => Ok(NotifyMode::Desktop),
            "none" => Ok(NotifyMode::None),
            other => Err(format!("unknown notify mode: {other}")),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Config {
    pub work_minutes: u32,
    pub short_break: u32,
    pub long_break: u32,
    pub long_break_every: u32,
    pub notify_mode: NotifyMode,
    pub task: Option<String>,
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

/// Returns the data directory: `%APPDATA%\pomo` on Windows.
pub fn data_dir() -> PathBuf {
    if let Some(app_data) = std::env::var_os("APPDATA") {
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
