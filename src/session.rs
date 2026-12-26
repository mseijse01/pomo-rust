//! One run of the timer: what each key and tick does to the timer, the
//! task picker, the task list and history. The terminal loop in main.rs
//! only draws, reads keys and plays alerts.

use chrono::Utc;
use crossterm::event::KeyEvent;

use crate::config::Config;
use crate::input::{self, Action};
use crate::notification::Event;
use crate::picker::{self, Picker};
use crate::tasks::{Task, TaskRef};
use crate::timer::{Outcome, Phase, Segment, TimerState, TimerStatus};
use crate::{cycle, history, tasks};

/// Where a run reads and keeps its data. `Files` is the real one.
pub trait Store {
    /// Pomodoros counted so far in the set, if pomo ran a moment ago.
    fn resume_count(&mut self) -> u32;
    fn open_tasks(&mut self) -> anyhow::Result<Vec<Task>>;
    /// Mark the task done. False for a free-form name or a missing task.
    fn complete_task(&mut self, task: &TaskRef) -> anyhow::Result<bool>;
    /// Append the segment to history (if long enough to show).
    fn log(&mut self, segment: &Segment) -> anyhow::Result<()>;
    fn credit(&mut self, task: &TaskRef) -> anyhow::Result<()>;
    /// Remember the set position, for resuming after a restart.
    fn save_set(&mut self, pomodoros: u32) -> anyhow::Result<()>;
}

/// The data files in pomo's data directory.
pub struct Files;

impl Store for Files {
    fn resume_count(&mut self) -> u32 {
        cycle::resume_count(cycle::load(&cycle::cycle_path()).as_ref(), Utc::now())
    }

    fn open_tasks(&mut self) -> anyhow::Result<Vec<Task>> {
        tasks::open_tasks()
    }

    fn complete_task(&mut self, task: &TaskRef) -> anyhow::Result<bool> {
        tasks::complete_task(task)
    }

    fn log(&mut self, segment: &Segment) -> anyhow::Result<()> {
        match history::SessionRecord::from_segment(segment, chrono::Local::now()) {
            Some(record) => history::append_session(&record),
            None => Ok(()),
        }
    }

    fn credit(&mut self, task: &TaskRef) -> anyhow::Result<()> {
        tasks::credit(task)
    }

    fn save_set(&mut self, pomodoros: u32) -> anyhow::Result<()> {
        cycle::save(&cycle::cycle_path(), pomodoros, Utc::now())
    }
}

/// What the loop should do after a key or a tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Continue,
    /// A phase ran out: play the alert
    Alert(Event),
    Quit,
}

pub struct Session<S: Store> {
    pub state: TimerState,
    /// The task picker, when open
    pub picker: Option<Picker>,
    store: S,
}

impl<S: Store> Session<S> {
    /// Resume the set if pomo ran a moment ago and, without a task, offer
    /// the open tasks before starting.
    pub fn start(config: Config, task: Option<TaskRef>, mut store: S) -> Self {
        let mut state = TimerState::new(config, task);
        state.session_count = store.resume_count();
        if !state
            .session_count
            .is_multiple_of(state.config.long_break_every)
        {
            state.show_notice(format!(
                "Continuing your set: pomodoro {}/{}",
                state.cycle_position(),
                state.config.long_break_every
            ));
        }

        let mut picker = None;
        if state.task.is_none() {
            let open = store.open_tasks().unwrap_or_default();
            if !open.is_empty() {
                state.wait_to_start();
                picker = Some(Picker::new(&open, None, true));
            }
        }
        Self {
            state,
            picker,
            store,
        }
    }

    /// Call about every 100 ms.
    pub fn tick(&mut self) -> anyhow::Result<Step> {
        if !self.state.tick() {
            return Ok(Step::Continue);
        }
        let segment = self.state.complete();
        self.record(&segment)?;
        Ok(Step::Alert(if segment.phase == Phase::Work {
            Event::WorkDone
        } else {
            Event::BreakDone
        }))
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> anyhow::Result<Step> {
        if self.picker.is_some() {
            return match input::picker_key(key) {
                Some(key) => self.picker_key(key),
                None => Ok(Step::Continue),
            };
        }
        let Some(action) = input::timer_action(key) else {
            return Ok(Step::Continue);
        };
        let state = &mut self.state;
        match action {
            Action::Quit => return self.quit(),
            Action::SkipToBreak => {
                if let Some(segment) = state.skip_to_break() {
                    self.record(&segment)?;
                }
            }
            Action::SkipToWork => {
                if let Some(segment) = state.skip_to_work() {
                    self.record(&segment)?;
                }
            }
            Action::FinishTask => return self.finish_task(),
            Action::PickTask => self.picker = self.open_picker(),
            Action::TogglePause => state.toggle_pause(),
            Action::ToggleView => state.toggle_view(),
            Action::Restart => state.restart(),
            Action::ToggleMute => state.toggle_mute(),
            Action::AddMinutes(m) => state.add_minutes(m),
        }
        Ok(Step::Continue)
    }

    fn picker_key(&mut self, key: input::PickerKey) -> anyhow::Result<Step> {
        let Some(open) = self.picker.as_mut() else {
            return Ok(Step::Continue);
        };
        match open.handle(key) {
            picker::Outcome::Pending => {}
            picker::Outcome::Chosen(task) => {
                let start = open.start_after;
                self.picker = None;
                self.state.set_task(task);
                if start && self.state.status == TimerStatus::WaitingToStart {
                    self.state.toggle_pause();
                }
            }
            picker::Outcome::Closed => self.picker = None,
            picker::Outcome::Quit => return self.quit(),
        }
        Ok(Step::Continue)
    }

    /// Keep the time so far in history, like a skip.
    fn quit(&mut self) -> anyhow::Result<Step> {
        let segment = self.state.stop();
        self.record(&segment)?;
        Ok(Step::Quit)
    }

    /// Everything that happens when a stretch of work or break ends: log it,
    /// credit the task if it was a pomodoro, and remember the set position.
    /// A phase that never ran (quit before starting) is not activity, so it
    /// doesn't extend the window for resuming the set.
    fn record(&mut self, segment: &Segment) -> anyhow::Result<()> {
        if !segment.ran() {
            return Ok(());
        }
        self.store.log(segment)?;
        if segment.counts_as_pomodoro()
            && let Some(task) = &segment.task
        {
            let _ = self.store.credit(task);
        }
        let _ = self.store.save_set(self.state.session_count);
        Ok(())
    }

    /// `d`: the task is done. During a pomodoro this ends it and starts the
    /// break; between pomodoros it just marks the next task done. Either way
    /// the picker opens for what comes next.
    fn finish_task(&mut self) -> anyhow::Result<Step> {
        let mut step = Step::Continue;
        let (task, counted) = match self.state.finish_early() {
            Some(segment) => {
                self.record(&segment)?;
                if segment.outcome == Outcome::Completed {
                    // The time ran out as `d` was pressed: alert as usual
                    step = Step::Alert(Event::WorkDone);
                }
                (segment.task.clone(), Some(segment.counts_as_pomodoro()))
            }
            None => (self.state.task.take(), None),
        };

        let Some(task) = task else {
            self.state.show_notice(if counted.is_some() {
                "Pomodoro ended early. Enjoy the break."
            } else {
                "No task to mark done. Press t to pick one."
            });
            return Ok(step);
        };
        let done = match self.store.complete_task(&task) {
            Ok(true) => format!("Done: {}.", task.name),
            Ok(false) => format!("Finished: {}.", task.name),
            Err(e) => format!("Could not update tasks: {e}"),
        };
        let message = match counted {
            Some(true) => format!("{done} Pomodoro counted, enjoy the break."),
            Some(false) => format!("{done} Nice and quick, enjoy the break."),
            None => format!("{done} Pick the next task."),
        };
        self.picker = self.open_picker();
        self.state.show_notice(message);
        Ok(step)
    }

    /// `t`: open the picker, if the task may change now and there is
    /// anything to pick. Otherwise explain why not.
    fn open_picker(&mut self) -> Option<Picker> {
        if !self.state.can_change_task() {
            self.state
                .show_notice("One task per pomodoro: pick the next one during the break.");
            return None;
        }
        match self.store.open_tasks() {
            Ok(open) if !open.is_empty() => {
                Some(Picker::new(&open, self.state.task.as_ref(), false))
            }
            Ok(_) => {
                self.state
                    .show_notice("No open tasks. Add one with: pomo add \"...\"");
                None
            }
            Err(e) => {
                self.state.show_notice(format!("Could not read tasks: {e}"));
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyCode, KeyModifiers};
    use std::time::Duration;

    /// An in-memory store that remembers what it was asked to do.
    #[derive(Default)]
    struct Memory {
        tasks: Vec<Task>,
        resume: u32,
        logged: Vec<Segment>,
        credited: Vec<TaskRef>,
        completed: Vec<TaskRef>,
        saved_set: Option<u32>,
    }

    impl Store for Memory {
        fn resume_count(&mut self) -> u32 {
            self.resume
        }
        fn open_tasks(&mut self) -> anyhow::Result<Vec<Task>> {
            Ok(self.tasks.iter().filter(|t| !t.done).cloned().collect())
        }
        fn complete_task(&mut self, task: &TaskRef) -> anyhow::Result<bool> {
            self.completed.push(task.clone());
            Ok(task.id.is_some())
        }
        fn log(&mut self, segment: &Segment) -> anyhow::Result<()> {
            self.logged.push(segment.clone());
            Ok(())
        }
        fn credit(&mut self, task: &TaskRef) -> anyhow::Result<()> {
            self.credited.push(task.clone());
            Ok(())
        }
        fn save_set(&mut self, pomodoros: u32) -> anyhow::Result<()> {
            self.saved_set = Some(pomodoros);
            Ok(())
        }
    }

    fn memory(names: &[&str]) -> Memory {
        let mut list = tasks::TaskStore::default();
        for name in names {
            list.add(name, None, "2026-12-11");
        }
        Memory {
            tasks: list.tasks,
            ..Memory::default()
        }
    }

    fn email() -> TaskRef {
        TaskRef {
            id: Some(1),
            name: "Email".into(),
        }
    }

    fn on_email() -> Session<Memory> {
        Session::start(Config::default(), Some(email()), memory(&["Email", "Docs"]))
    }

    fn press(s: &mut Session<Memory>, c: char) -> Step {
        let key = KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE);
        s.handle_key(key).unwrap()
    }

    fn mins(m: u64) -> Duration {
        Duration::from_secs(m * 60)
    }

    #[test]
    fn without_a_task_the_picker_comes_first_and_choosing_starts() {
        let mut s = Session::start(Config::default(), None, memory(&["Email", "Docs"]));
        assert!(s.picker.is_some());
        assert_eq!(s.state.status, TimerStatus::WaitingToStart);
        press(&mut s, '1');
        assert!(s.picker.is_none());
        assert_eq!(s.state.task, Some(email()));
        assert_eq!(s.state.status, TimerStatus::Running);
    }

    #[test]
    fn without_open_tasks_the_timer_just_starts() {
        let s = Session::start(Config::default(), None, Memory::default());
        assert!(s.picker.is_none());
        assert_eq!(s.state.status, TimerStatus::Running);
    }

    #[test]
    fn a_recent_set_is_resumed() {
        let store = Memory {
            resume: 2,
            ..Memory::default()
        };
        let s = Session::start(Config::default(), None, store);
        assert_eq!(s.state.cycle_position(), 3);
        assert!(s.state.notice().unwrap().contains("pomodoro 3/4"));
    }

    #[test]
    fn a_pomodoro_running_out_is_logged_credited_and_alerted() {
        let mut s = on_email();
        s.state.advance_by(mins(25));
        assert_eq!(s.tick().unwrap(), Step::Alert(Event::WorkDone));
        assert_eq!(s.store.logged.len(), 1);
        assert_eq!(s.store.credited, [email()]);
        assert_eq!(s.store.saved_set, Some(1));
    }

    #[test]
    fn done_past_half_counts_completes_the_task_and_offers_the_next() {
        let mut s = on_email();
        s.state.advance_by(mins(15));
        assert_eq!(press(&mut s, 'd'), Step::Continue);
        assert_eq!(
            s.store.logged[0].outcome,
            Outcome::FinishedEarly { counted: true }
        );
        assert_eq!(s.store.credited, [email()]);
        assert_eq!(s.store.completed, [email()]);
        assert!(s.picker.is_some(), "pick the next task");
        assert!(s.state.notice().unwrap().contains("Pomodoro counted"));
        assert_eq!(
            (s.state.phase, s.state.status),
            (Phase::ShortBreak, TimerStatus::Running)
        );
    }

    #[test]
    fn done_early_marks_the_task_but_gives_no_credit() {
        let mut s = on_email();
        s.state.advance_by(mins(5));
        press(&mut s, 'd');
        assert!(s.store.credited.is_empty());
        assert_eq!(s.store.completed, [email()]);
        assert!(s.state.notice().unwrap().contains("Nice and quick"));
    }

    #[test]
    fn done_during_a_break_marks_the_next_task() {
        let mut s = on_email();
        s.state.advance_by(mins(25));
        s.tick().unwrap();
        press(&mut s, 'd');
        assert_eq!(s.store.completed, [email()]);
        assert_eq!(s.state.task, None);
        assert!(s.state.notice().unwrap().contains("Pick the next task"));
    }

    #[test]
    fn the_task_is_locked_while_working() {
        let mut s = on_email();
        press(&mut s, 't');
        assert!(s.picker.is_none());
        assert!(s.state.notice().unwrap().contains("One task per pomodoro"));
    }

    #[test]
    fn quitting_logs_the_time_so_far_without_credit() {
        let mut s = on_email();
        s.state.advance_by(mins(3));
        assert_eq!(press(&mut s, 'q'), Step::Quit);
        assert_eq!(s.store.logged[0].outcome, Outcome::Interrupted);
        assert!(s.store.credited.is_empty());
        assert_eq!(s.store.saved_set, Some(0));
    }

    #[test]
    fn quitting_from_the_first_picker_leaves_no_trace() {
        let mut s = Session::start(Config::default(), None, memory(&["Email"]));
        assert_eq!(press(&mut s, 'q'), Step::Quit);
        assert!(s.store.logged.is_empty());
        assert_eq!(s.store.saved_set, None, "doesn't extend the resume window");
    }
}
