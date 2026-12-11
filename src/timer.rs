use std::time::{Duration, Instant};

use crate::config::Config;
use crate::tasks::TaskRef;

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

/// How a phase ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// The timer ran out.
    Completed,
    /// Work ended early with `d` because the task was done. `counted` if at
    /// least half the planned time had passed, making it a full pomodoro.
    FinishedEarly { counted: bool },
    /// Skipped or quit: the time is logged, nothing is credited.
    Interrupted,
}

impl Outcome {
    /// Whether a work phase ending this way counts as a pomodoro: task
    /// credit and a step in the long-break cycle.
    pub fn counts(self) -> bool {
        matches!(
            self,
            Outcome::Completed | Outcome::FinishedEarly { counted: true }
        )
    }
}

/// A finished stretch of a phase.
#[derive(Debug, Clone)]
pub struct Segment {
    pub phase: Phase,
    /// Time actually spent running (pauses excluded).
    pub elapsed: Duration,
    pub started_at: Option<chrono::DateTime<chrono::Local>>,
    pub outcome: Outcome,
    /// For a break, the task of the pomodoro before it.
    pub task: Option<TaskRef>,
}

impl Segment {
    /// A pomodoro that earns task credit and advances the long-break cycle.
    pub fn counts_as_pomodoro(&self) -> bool {
        self.phase == Phase::Work && self.outcome.counts()
    }

    /// Whether any time ran in it; a phase ended before it started didn't.
    pub fn ran(&self) -> bool {
        !self.elapsed.is_zero()
    }
}

/// How long a notice stays in the status line.
const NOTICE_FOR: Duration = Duration::from_secs(4);

pub struct TimerState {
    phase: Phase,
    status: TimerStatus,
    remaining: Duration,
    total: Duration,
    /// Pomodoros that counted, possibly carried over from a previous run
    session_count: u32,
    config: Config,
    /// Task of the current pomodoro, or of the next one during a break.
    /// One task per pomodoro: see `can_change_task`.
    task: Option<TaskRef>,
    /// Task of the last work phase, used to label the break after it
    last_work_task: Option<TaskRef>,
    /// Short message for the status line, with when it was set
    notice: Option<(String, Instant)>,
    muted: bool,
    view_mode: ViewMode,
    /// Every segment that ran this run, oldest first: pomodoros however
    /// they ended, and breaks
    segments: Vec<Segment>,

    /// Wall-clock instant when the phase started (for history logging).
    phase_started_at: Option<chrono::DateTime<chrono::Local>>,

    // Internal tracking for accurate ticks
    last_tick: Instant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    Digits,
    ProgressBar,
}

impl TimerState {
    /// A pomodoro about to run, on `task` if given.
    pub fn new(config: Config, task: Option<TaskRef>) -> Self {
        let work_dur = Duration::from_secs(config.work_minutes as u64 * 60);
        Self {
            phase: Phase::Work,
            status: TimerStatus::Running,
            remaining: work_dur,
            total: work_dur,
            session_count: 0,
            task,
            last_work_task: None,
            notice: None,
            config,
            muted: false,
            view_mode: ViewMode::Digits,
            segments: Vec::new(),
            phase_started_at: Some(chrono::Local::now()),
            last_tick: Instant::now(),
        }
    }

    /// Continue a set already under way: `counted` pomodoros so far.
    pub fn resume(&mut self, counted: u32) {
        self.session_count = counted;
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn status(&self) -> TimerStatus {
        self.status
    }

    /// Task of the current pomodoro, or of the next one during a break.
    pub fn task(&self) -> Option<&TaskRef> {
        self.task.as_ref()
    }

    /// Clear the task and return it, e.g. once it is marked done between
    /// pomodoros.
    pub fn take_task(&mut self) -> Option<TaskRef> {
        self.task.take()
    }

    /// Pomodoros that counted, including any carried over by `resume`.
    pub fn session_count(&self) -> u32 {
        self.session_count
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn muted(&self) -> bool {
        self.muted
    }

    pub fn view_mode(&self) -> ViewMode {
        self.view_mode
    }

    /// Every segment that ran this run, oldest first.
    pub fn segments(&self) -> &[Segment] {
        &self.segments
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

    /// Hold the current phase at the ready screen, e.g. while a task is
    /// being picked at launch.
    pub fn wait_to_start(&mut self) {
        self.status = TimerStatus::WaitingToStart;
        self.phase_started_at = None;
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
        self.finish(Outcome::Completed)
    }

    /// `d` during a pomodoro: the task is done, so end it now and start the
    /// break straight away. It counts as a full pomodoro if at least half the
    /// planned time has passed. The next pomodoro starts without a task.
    /// None unless a work phase is under way. If the time ran out at that
    /// very moment, the segment is `Completed`, as if `d` came a bit later.
    pub fn finish_early(&mut self) -> Option<Segment> {
        if self.phase != Phase::Work || self.status == TimerStatus::WaitingToStart {
            return None;
        }
        let outcome = if self.tick() {
            Outcome::Completed
        } else {
            let elapsed = self.total.saturating_sub(self.remaining);
            Outcome::FinishedEarly {
                counted: elapsed * 2 >= self.total,
            }
        };
        let segment = self.finish(outcome);
        self.task = None;
        self.toggle_pause(); // queued break -> running
        Some(segment)
    }

    /// One task per pomodoro: the task can change between pomodoros (during
    /// a break or before work starts), or be set on a pomodoro without one.
    pub fn can_change_task(&self) -> bool {
        self.phase.is_break() || self.status == TimerStatus::WaitingToStart || self.task.is_none()
    }

    /// Set the task if `can_change_task` allows it. Returns whether it did.
    pub fn set_task(&mut self, task: Option<TaskRef>) -> bool {
        let allowed = self.can_change_task();
        if allowed {
            self.task = task;
        }
        allowed
    }

    pub fn show_notice(&mut self, text: impl Into<String>) {
        self.notice = Some((text.into(), Instant::now()));
    }

    /// The current notice, if it hasn't expired.
    pub fn notice(&self) -> Option<&str> {
        self.notice
            .as_ref()
            .filter(|(_, at)| at.elapsed() < NOTICE_FOR)
            .map(|(text, _)| text.as_str())
    }

    /// Record the current segment and queue the next phase. Only work that
    /// counts advances the long-break cycle.
    fn finish(&mut self, outcome: Outcome) -> Segment {
        let segment = Segment {
            phase: self.phase,
            elapsed: self.total.saturating_sub(self.remaining),
            started_at: self.phase_started_at,
            outcome,
            task: if self.phase == Phase::Work {
                self.task.clone()
            } else {
                self.last_work_task.clone()
            },
        };
        if segment.ran() {
            self.segments.push(segment.clone());
        }

        let (next_phase, minutes) = if self.phase.is_break() {
            (Phase::Work, self.config.work_minutes)
        } else {
            self.last_work_task = self.task.clone();
            let counts = outcome.counts();
            if counts {
                self.session_count += 1;
            }
            if counts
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
        self.finish(Outcome::Interrupted)
    }

    /// End the current work phase early. None if not in a work phase.
    pub fn skip_to_break(&mut self) -> Option<Segment> {
        (self.phase == Phase::Work).then(|| self.finish(Outcome::Interrupted))
    }

    /// End the current break early. None if not on a break.
    pub fn skip_to_work(&mut self) -> Option<Segment> {
        self.phase
            .is_break()
            .then(|| self.finish(Outcome::Interrupted))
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
        TimerState::new(Config::default(), None)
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
        assert_eq!(seg.outcome, Outcome::Interrupted);
        assert_eq!(seg.elapsed, mins(3));
        assert_eq!(s.session_count, 0);
        assert_eq!(s.phase, Phase::ShortBreak);
    }

    #[test]
    fn quitting_mid_phase_keeps_elapsed_time() {
        let mut s = state();
        s.advance_by(mins(3));
        let seg = s.stop();
        assert_eq!(seg.outcome, Outcome::Interrupted);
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
        assert!(!s.stop().ran());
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
        assert_eq!(s.segments.len(), 1);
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

    fn task(name: &str) -> Option<TaskRef> {
        Some(TaskRef::label(name))
    }

    fn with_task(name: &str) -> TimerState {
        TimerState::new(Config::default(), task(name))
    }

    #[test]
    fn finishing_early_after_half_counts_as_a_pomodoro() {
        let mut s = with_task("Email");
        s.advance_by(Duration::from_secs(750)); // exactly half of 25 min
        let seg = s.finish_early().unwrap();
        assert_eq!(seg.outcome, Outcome::FinishedEarly { counted: true });
        assert!(seg.counts_as_pomodoro());
        assert_eq!(seg.task, task("Email"));
        assert_eq!(s.session_count, 1);
        assert_eq!(s.phase, Phase::ShortBreak);
        assert_eq!(
            s.status,
            TimerStatus::Running,
            "the break starts right away"
        );
        assert_eq!(s.task, None, "the next pomodoro needs a new task");
    }

    #[test]
    fn finishing_early_before_half_is_not_a_pomodoro() {
        let mut s = with_task("Email");
        s.advance_by(mins(5));
        let seg = s.finish_early().unwrap();
        assert_eq!(seg.outcome, Outcome::FinishedEarly { counted: false });
        assert!(!seg.counts_as_pomodoro());
        assert_eq!(s.session_count, 0);
        assert_eq!(s.phase, Phase::ShortBreak);
    }

    #[test]
    fn early_finishes_that_count_lead_to_the_long_break() {
        let mut s = state();
        for _ in 0..4 {
            if s.status == TimerStatus::WaitingToStart {
                s.toggle_pause();
            }
            s.advance_by(mins(20));
            s.finish_early().unwrap();
            if s.phase == Phase::LongBreak {
                break;
            }
            s.skip_to_work();
        }
        assert_eq!((s.phase, s.session_count), (Phase::LongBreak, 4));
    }

    #[test]
    fn done_as_the_time_runs_out_is_a_completed_pomodoro() {
        let mut s = with_task("Email");
        s.advance_by(mins(25) - Duration::from_millis(1));
        // The last tick was a moment ago: the time runs out on `d`'s own tick
        s.last_tick = Instant::now() - Duration::from_millis(50);
        let seg = s.finish_early().unwrap();
        assert_eq!(seg.outcome, Outcome::Completed);
        assert_eq!(seg.elapsed, mins(25));
        assert_eq!(
            (s.phase, s.status),
            (Phase::ShortBreak, TimerStatus::Running)
        );
    }

    #[test]
    fn finish_early_needs_a_started_work_phase() {
        let mut s = state();
        run_phase(&mut s);
        assert!(s.finish_early().is_none(), "on a break");
        s.skip_to_work();
        assert!(s.finish_early().is_none(), "work not started yet");
    }

    #[test]
    fn one_task_per_pomodoro() {
        let mut s = with_task("Email");
        assert!(!s.set_task(task("Docs")), "locked while working");
        assert_eq!(s.task, task("Email"));

        run_phase(&mut s);
        assert!(s.set_task(task("Docs")), "free during the break");
        let brk = run_phase(&mut s);
        assert_eq!(brk.task, task("Email"), "break belongs to Email");
        assert!(s.set_task(task("Review")), "free before work starts");
        s.toggle_pause();
        assert_eq!(run_phase(&mut s).task, task("Review"));
    }

    #[test]
    fn a_pomodoro_without_a_task_can_get_one() {
        let mut s = state();
        s.advance_by(mins(3));
        assert!(s.set_task(task("Email")));
        assert!(!s.set_task(None), "and then it's locked");
        assert_eq!(run_phase(&mut s).task, task("Email"));
    }

    #[test]
    fn notices_expire() {
        let mut s = state();
        assert_eq!(s.notice(), None);
        s.show_notice("hello");
        assert_eq!(s.notice(), Some("hello"));
        let at = &mut s.notice.as_mut().unwrap().1;
        *at = at.checked_sub(NOTICE_FOR).unwrap();
        assert_eq!(s.notice(), None);
    }
}
