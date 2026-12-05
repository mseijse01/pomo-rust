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
}

/// A finished stretch of a phase, either run to zero or skipped.
#[derive(Debug, Clone)]
pub struct Segment {
    pub phase: Phase,
    /// Time actually spent running (pauses excluded).
    pub elapsed: Duration,
    pub started_at: Option<chrono::DateTime<chrono::Local>>,
    /// True if the timer reached zero, false if it was skipped.
    pub completed: bool,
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
    pub completed: Vec<Segment>,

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
        let now = Instant::now();
        let elapsed = now.duration_since(self.last_tick);
        self.last_tick = now;
        self.advance_by(elapsed)
    }

    /// Count down by `elapsed` if running. Returns true if the timer hit zero.
    pub(crate) fn advance_by(&mut self, elapsed: Duration) -> bool {
        if self.status != TimerStatus::Running {
            return false;
        }
        self.remaining = self.remaining.saturating_sub(elapsed);
        self.remaining.is_zero()
    }

    /// 1-based position of the current (or just finished) pomodoro in the
    /// long-break cycle.
    pub fn cycle_position(&self) -> u32 {
        let every = self.config.long_break_every;
        if self.phase == Phase::Work {
            self.session_count % every + 1
        } else {
            self.session_count.saturating_sub(1) % every + 1
        }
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
        }
    }

    /// Call when `tick` returns true.
    pub fn complete(&mut self) -> Segment {
        self.finish(true)
    }

    /// Record the current segment and queue the next phase. Only completed
    /// work counts toward the long break.
    fn finish(&mut self, completed: bool) -> Segment {
        let segment = Segment {
            phase: self.phase,
            elapsed: self.total.saturating_sub(self.remaining),
            started_at: self.phase_started_at,
            completed,
            task: self.config.task.clone(),
        };
        if !segment.elapsed.is_zero() {
            self.completed.push(segment.clone());
        }

        let (next_phase, minutes) = if self.phase.is_break() {
            (Phase::Work, self.config.work_minutes)
        } else {
            if completed {
                self.session_count += 1;
            }
            if completed
                && self
                    .session_count
                    .is_multiple_of(self.config.long_break_every)
            {
                (Phase::LongBreak, self.config.long_break)
            } else {
                (Phase::ShortBreak, self.config.short_break)
            }
        };
        let duration = Duration::from_secs(minutes as u64 * 60);
        self.phase = next_phase;
        self.remaining = duration;
        self.total = duration;
        self.status = TimerStatus::WaitingToStart;
        self.phase_started_at = None;

        segment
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

    /// End the current phase because the app is quitting. Elapsed time is
    /// kept, but the segment counts as interrupted, like a skip.
    pub fn stop(&mut self) -> Segment {
        // Count the time since the last tick so nothing is lost on quit
        self.tick();
        self.finish(false)
    }

    /// End the current work phase early. None if not in a work phase.
    pub fn skip_to_break(&mut self) -> Option<Segment> {
        (self.phase == Phase::Work).then(|| self.finish(false))
    }

    /// End the current break early. None if not on a break.
    pub fn skip_to_work(&mut self) -> Option<Segment> {
        self.phase.is_break().then(|| self.finish(false))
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

#[cfg(test)]
mod tests {
    use super::*;

    fn mins(m: u64) -> Duration {
        Duration::from_secs(m * 60)
    }

    fn state() -> TimerState {
        TimerState::new(Config::default())
    }

    fn run_phase(s: &mut TimerState) -> Segment {
        if s.status == TimerStatus::WaitingToStart {
            s.toggle_pause();
        }
        assert!(s.advance_by(s.remaining));
        s.complete()
    }

    #[test]
    fn skipped_work_reports_only_elapsed_time() {
        let mut s = state();
        s.advance_by(mins(3));
        let seg = s.skip_to_break().unwrap();
        assert!(!seg.completed);
        assert_eq!(seg.elapsed, mins(3));
        assert_eq!(s.session_count, 0);
        assert_eq!(s.phase, Phase::ShortBreak);
    }

    #[test]
    fn quitting_mid_phase_keeps_elapsed_time() {
        let mut s = state();
        s.advance_by(mins(3));
        let seg = s.stop();
        assert!(!seg.completed);
        // stop() also counts the real time since the last tick: a few microseconds here
        assert!(seg.elapsed >= mins(3) && seg.elapsed < mins(3) + Duration::from_secs(1));
        assert_eq!(s.session_count, 0);
    }

    #[test]
    fn quitting_while_paused_ignores_paused_time() {
        let mut s = state();
        s.advance_by(mins(4));
        s.toggle_pause();
        assert_eq!(s.stop().elapsed, mins(4));
    }

    #[test]
    fn quitting_a_queued_phase_records_nothing() {
        let mut s = state();
        run_phase(&mut s);
        assert!(s.stop().elapsed.is_zero());
    }

    #[test]
    fn skip_while_paused_transitions_immediately() {
        let mut s = state();
        s.advance_by(mins(2));
        s.toggle_pause();
        s.advance_by(mins(10));
        let seg = s.skip_to_break().unwrap();
        assert_eq!(seg.elapsed, mins(2));
        assert_eq!(s.status, TimerStatus::WaitingToStart);
    }

    #[test]
    fn skipping_a_queued_phase_records_nothing() {
        let mut s = state();
        run_phase(&mut s);
        let seg = s.skip_to_work().unwrap();
        assert!(seg.elapsed.is_zero());
        assert_eq!(s.completed.len(), 1);
        assert_eq!(s.phase, Phase::Work);
    }

    #[test]
    fn skip_ignores_the_wrong_phase() {
        let mut s = state();
        assert!(s.skip_to_work().is_none());
        assert_eq!(s.phase, Phase::Work);
    }

    #[test]
    fn long_break_follows_every_fourth_completed_pomodoro() {
        let mut s = state();
        for n in 1..=8 {
            assert_eq!(s.cycle_position(), (n - 1) % 4 + 1);
            run_phase(&mut s);
            let expected = if n % 4 == 0 {
                Phase::LongBreak
            } else {
                Phase::ShortBreak
            };
            assert_eq!(s.phase, expected);
            assert_eq!(s.cycle_position(), (n - 1) % 4 + 1);
            run_phase(&mut s);
        }
    }
}
