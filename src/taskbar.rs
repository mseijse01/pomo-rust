//! Timer progress on the terminal's taskbar icon, via the "OSC 9;4" escape
//! sequence that Windows Terminal supports.
//!
//! Some terminals read OSC 9 as "show a notification" instead, so this is
//! only on in Windows Terminal (`WT_SESSION` set). `POMO_TASKBAR=1` forces it
//! on elsewhere, `POMO_TASKBAR=0` turns it off.

use std::io::{self, Write};

use crate::timer::{TimerState, TimerStatus};

/// Taskbar states defined by the sequence.
const HIDDEN: u8 = 0;
const NORMAL: u8 = 1;
const PAUSED: u8 = 4;

pub struct TaskbarProgress {
    enabled: bool,
    /// Last (state, percent) sent, to write only on change
    last: Option<(u8, u8)>,
}

impl TaskbarProgress {
    pub fn from_env() -> Self {
        let enabled = match std::env::var("POMO_TASKBAR").as_deref() {
            Ok("1") => true,
            Ok("0") => false,
            _ => std::env::var_os("WT_SESSION").is_some(),
        };
        Self {
            enabled,
            last: None,
        }
    }

    /// Send the timer's progress if it changed since the last call.
    pub fn update(&mut self, out: &mut impl Write, state: &TimerState) -> io::Result<()> {
        if !self.enabled {
            return Ok(());
        }
        let value = progress_value(state);
        if self.last == Some(value) {
            return Ok(());
        }
        self.last = Some(value);
        write!(out, "{}", sequence(value))?;
        out.flush()
    }

    /// Remove the progress from the taskbar.
    pub fn clear(&mut self, out: &mut impl Write) -> io::Result<()> {
        if self.enabled && self.last.take().is_some() {
            write!(out, "{}", sequence((HIDDEN, 0)))?;
            out.flush()?;
        }
        Ok(())
    }
}

impl Drop for TaskbarProgress {
    /// Also clear on early exits and panics, so the icon isn't left stuck.
    fn drop(&mut self) {
        let _ = self.clear(&mut io::stdout());
    }
}

fn progress_value(state: &TimerState) -> (u8, u8) {
    let percent = (state.progress().clamp(0.0, 1.0) * 100.0).floor() as u8;
    match state.status() {
        TimerStatus::Running => (NORMAL, percent),
        TimerStatus::Paused => (PAUSED, percent),
        TimerStatus::WaitingToStart => (HIDDEN, 0),
    }
}

fn sequence((state, percent): (u8, u8)) -> String {
    format!("\x1b]9;4;{state};{percent}\x07")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use std::time::Duration;

    fn bar(enabled: bool) -> TaskbarProgress {
        TaskbarProgress {
            enabled,
            last: None,
        }
    }

    fn written(out: &mut Vec<u8>) -> String {
        String::from_utf8(std::mem::take(out)).unwrap()
    }

    #[test]
    fn reports_running_paused_and_waiting() {
        let mut state = TimerState::new(Config::default(), None);
        let (mut taskbar, mut out) = (bar(true), Vec::new());

        state.advance_by(Duration::from_secs(375)); // a quarter of 25 min
        taskbar.update(&mut out, &state).unwrap();
        assert_eq!(written(&mut out), "\x1b]9;4;1;25\x07");

        state.toggle_pause();
        taskbar.update(&mut out, &state).unwrap();
        assert_eq!(written(&mut out), "\x1b]9;4;4;25\x07");

        state.skip_to_break();
        taskbar.update(&mut out, &state).unwrap();
        assert_eq!(written(&mut out), "\x1b]9;4;0;0\x07");

        taskbar.clear(&mut out).unwrap();
        assert_eq!(written(&mut out), "\x1b]9;4;0;0\x07");
        taskbar.clear(&mut out).unwrap();
        assert_eq!(written(&mut out), "", "nothing left to clear");
    }

    #[test]
    fn writes_only_on_change() {
        let state = TimerState::new(Config::default(), None);
        let (mut taskbar, mut out) = (bar(true), Vec::new());
        taskbar.update(&mut out, &state).unwrap();
        taskbar.update(&mut out, &state).unwrap();
        assert_eq!(written(&mut out).matches("\x1b]").count(), 1);
        taskbar.enabled = false; // so dropping it writes nothing to the real stdout
    }

    #[test]
    fn disabled_writes_nothing() {
        let state = TimerState::new(Config::default(), None);
        let (mut taskbar, mut out) = (bar(false), Vec::new());
        taskbar.update(&mut out, &state).unwrap();
        taskbar.clear(&mut out).unwrap();
        assert!(out.is_empty());
    }
}
