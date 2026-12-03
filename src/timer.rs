use std::time::{Duration, Instant};

use crate::config::Config;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Work,
    ShortBreak,
    LongBreak,
}

impl Phase {
    pub fn label(self) -> &'static str {
        match self {
            Phase::Work => "WORK",
            Phase::ShortBreak => "SHORT BREAK",
            Phase::LongBreak => "LONG BREAK",
        }
    }

    pub fn is_break(self) -> bool {
        matches!(self, Phase::ShortBreak | Phase::LongBreak)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimerStatus {
    Running,
    Paused,
    WaitingToStart, // break is queued, waiting for user to press space
    Finished,       // entire pomodoro run ended (quit)
}

/// Record of a completed session segment (for in-run history display).
#[derive(Debug, Clone)]
pub struct CompletedSegment {
    pub phase: Phase,
    pub duration_secs: u64,
    pub task: Option<String>,
}

pub struct TimerState {
    pub phase: Phase,
    pub status: TimerStatus,
    pub remaining: Duration,
    pub total: Duration,
    pub session_count: u32, // completed work sessions
    pub config: Config,
    pub muted: bool,
    pub view_mode: ViewMode,
    pub completed: Vec<CompletedSegment>,

    /// Wall-clock instant when the phase started (for history logging).
    pub phase_started_at: Option<chrono::DateTime<chrono::Local>>,

    // Internal tracking for accurate ticks
    last_tick: Instant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    Digits,
    ProgressBar,
}

impl TimerState {
    pub fn new(config: Config) -> Self {
        let work_dur = Duration::from_secs(config.work_minutes as u64 * 60);
        Self {
            phase: Phase::Work,
            status: TimerStatus::Running,
            remaining: work_dur,
            total: work_dur,
            session_count: 0,
            config,
            muted: false,
            view_mode: ViewMode::Digits,
            completed: Vec::new(),
            phase_started_at: Some(chrono::Local::now()),
            last_tick: Instant::now(),
        }
    }

    /// Call on every tick (~100ms). Returns true if the timer just hit zero.
    pub fn tick(&mut self) -> bool {
        if self.status != TimerStatus::Running {
            self.last_tick = Instant::now();
            return false;
        }

        let now = Instant::now();
        let elapsed = now.duration_since(self.last_tick);
        self.last_tick = now;

        if elapsed >= self.remaining {
            self.remaining = Duration::ZERO;
            return true; // timer expired
        }

        self.remaining = self.remaining.saturating_sub(elapsed);
        false
    }

    /// Progress from 0.0 (just started) to 1.0 (complete).
    pub fn progress(&self) -> f64 {
        if self.total.is_zero() {
            return 1.0;
        }
        1.0 - (self.remaining.as_secs_f64() / self.total.as_secs_f64())
    }

    /// Remaining time formatted as MM:SS.
    pub fn remaining_display(&self) -> String {
        let secs = self.remaining.as_secs();
        format!("{:02}:{:02}", secs / 60, secs % 60)
    }

    pub fn toggle_pause(&mut self) {
        match self.status {
            TimerStatus::Running => {
                self.status = TimerStatus::Paused;
            }
            TimerStatus::Paused => {
                self.status = TimerStatus::Running;
                self.last_tick = Instant::now();
            }
            TimerStatus::WaitingToStart => {
                // Start the waiting break/work
                self.status = TimerStatus::Running;
                self.last_tick = Instant::now();
                self.phase_started_at = Some(chrono::Local::now());
            }
            TimerStatus::Finished => {}
        }
    }

    /// Called when the current phase timer hits zero. Transitions to next phase.
    pub fn advance_phase(&mut self) {
        // Record the completed segment
        self.completed.push(CompletedSegment {
            phase: self.phase,
            duration_secs: self.total.as_secs(),
            task: self.config.task.clone(),
        });

        match self.phase {
            Phase::Work => {
                self.session_count += 1;
                // Determine break type
                let next_phase =
                    if self.session_count % self.config.long_break_every == 0 {
                        Phase::LongBreak
                    } else {
                        Phase::ShortBreak
                    };
                let break_dur = match next_phase {
                    Phase::ShortBreak => {
                        Duration::from_secs(self.config.short_break as u64 * 60)
                    }
                    Phase::LongBreak => {
                        Duration::from_secs(self.config.long_break as u64 * 60)
                    }
                    _ => unreachable!(),
                };
                self.phase = next_phase;
                self.remaining = break_dur;
                self.total = break_dur;
                self.status = TimerStatus::WaitingToStart;
                self.phase_started_at = None;
            }
            Phase::ShortBreak | Phase::LongBreak => {
                let work_dur =
                    Duration::from_secs(self.config.work_minutes as u64 * 60);
                self.phase = Phase::Work;
                self.remaining = work_dur;
                self.total = work_dur;
                self.status = TimerStatus::WaitingToStart;
                self.phase_started_at = None;
            }
        }
    }

    pub fn add_minutes(&mut self, mins: u32) {
        let addition = Duration::from_secs(mins as u64 * 60);
        self.remaining += addition;
        self.total += addition;
    }

    pub fn restart(&mut self) {
        self.remaining = self.total;
        self.status = TimerStatus::Running;
        self.last_tick = Instant::now();
        self.phase_started_at = Some(chrono::Local::now());
    }

    pub fn skip_to_break(&mut self) {
        // End current work, go to break
        if self.phase == Phase::Work {
            self.remaining = Duration::ZERO;
            // advance_phase will be called by the main loop
        }
    }

    pub fn skip_to_work(&mut self) {
        // End current break, go to work
        if self.phase.is_break() {
            self.remaining = Duration::ZERO;
        }
    }

    pub fn toggle_view(&mut self) {
        self.view_mode = match self.view_mode {
            ViewMode::Digits => ViewMode::ProgressBar,
            ViewMode::ProgressBar => ViewMode::Digits,
        };
    }

    pub fn toggle_mute(&mut self) {
        self.muted = !self.muted;
    }
}
