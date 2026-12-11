mod config;
mod cycle;
mod guide;
mod history;
mod input;
mod names;
mod notification;
mod picker;
mod stats;
mod taskbar;
mod tasks;
mod theme;
mod timer;
mod ui;

use chrono::Utc;
use clap::{Parser, Subcommand};
use ratatui::DefaultTerminal;
use std::time::Duration;

use config::{Config, NotifyMode};
use input::Action;
use picker::Picker;
use tasks::TaskRef;
use timer::{Outcome, Phase, Segment, TimerState, TimerStatus};

const USAGE: &str = "pomo [TASK] [OPTIONS]    Start the timer, optionally on a task
       pomo <COMMAND>           Run a command (listed below)";

const EXAMPLES: &str = "Examples:
  pomo                         Pick a task, then start a 25-minute pomodoro
  pomo email                   Start on the open task matching \"email\"
  pomo 3                       Start on task #3
  pomo -w 50 -s 10             50 min work, 10 min short breaks
  pomo add \"Email\" -e 1        Add a task estimated at 1 pomodoro
  pomo stats                   Focus totals, streaks and records

New here? Run: pomo guide
Long option names (--work, --notify, ...) also work.";

#[derive(Parser)]
#[command(
    name = "pomo",
    version,
    about = "Terminal pomodoro timer with stats and tasks",
    override_usage = USAGE,
    after_help = EXAMPLES
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,

    /// Task to work on: its number, or its name or any part of it
    #[arg(value_name = "TASK")]
    task_arg: Option<String>,

    /// Work minutes
    #[arg(short = 'w', alias = "work", value_name = "MIN", default_value_t = 25,
          value_parser = clap::value_parser!(u32).range(1..))]
    work: u32,

    /// Short break minutes
    #[arg(short = 's', alias = "short-break", value_name = "MIN", default_value_t = 5,
          value_parser = clap::value_parser!(u32).range(1..))]
    short_break: u32,

    /// Long break minutes
    #[arg(short = 'l', alias = "long-break", value_name = "MIN", default_value_t = 15,
          value_parser = clap::value_parser!(u32).range(1..))]
    long_break: u32,

    /// Long break after every N pomodoros
    #[arg(short = 'e', alias = "every", value_name = "N", default_value_t = 4,
          value_parser = clap::value_parser!(u32).range(1..))]
    every: u32,

    /// Notifications when a timer ends
    #[arg(short = 'n', alias = "notify", value_name = "MODE", value_enum,
          default_value_t = NotifyMode::Both)]
    notify: NotifyMode,

    /// Same as TASK (older form)
    #[arg(
        short = 't',
        alias = "task",
        value_name = "TASK",
        hide = true,
        conflicts_with = "task_arg"
    )]
    task: Option<String>,
}

#[derive(Subcommand)]
enum Commands {
    /// Add a task
    Add {
        /// What the task is
        description: String,
        /// Estimated pomodoros
        #[arg(short = 'e', alias = "estimate", value_name = "N")]
        estimate: Option<u32>,
    },
    /// List your tasks
    Tasks,
    /// Mark a task as done
    Done {
        /// Task number, as shown by `pomo tasks`
        id: u32,
    },
    /// Remove a task
    Remove {
        /// Task number, as shown by `pomo tasks`
        id: u32,
    },
    /// Show focus totals, streaks and records
    Stats {
        /// Only this task (name or part of it)
        #[arg(short = 't', alias = "task", value_name = "TASK")]
        task: Option<String>,
    },
    /// Show the last 20 history entries
    History,
    /// A short walkthrough of how pomo works
    Guide,
    /// Older form of add, tasks, done and remove
    #[command(hide = true)]
    Task {
        #[command(subcommand)]
        action: TaskAction,
    },
}

#[derive(Subcommand)]
enum TaskAction {
    Add {
        description: String,
        #[arg(short = 'e', alias = "estimate", value_name = "N")]
        estimate: Option<u32>,
    },
    List,
    Done {
        id: u32,
    },
    Remove {
        id: u32,
    },
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    config::ensure_data_dir()?;

    match cli.command {
        Some(Commands::Add {
            description,
            estimate,
        })
        | Some(Commands::Task {
            action:
                TaskAction::Add {
                    description,
                    estimate,
                },
        }) => {
            let task = tasks::add_task(&description, estimate)?;
            let estimate = match task.estimate {
                Some(1) => ", estimate 1 pomodoro".to_string(),
                Some(n) => format!(", estimate {n} pomodoros"),
                None => String::new(),
            };
            println!("Added task #{}: {}{estimate}", task.id, task.description);
        }
        Some(Commands::Tasks)
        | Some(Commands::Task {
            action: TaskAction::List,
        }) => tasks::print_task_list()?,
        Some(Commands::Done { id })
        | Some(Commands::Task {
            action: TaskAction::Done { id },
        }) => {
            let description = tasks::mark_done(id)?;
            println!("Done: #{id} {description}");
        }
        Some(Commands::Remove { id })
        | Some(Commands::Task {
            action: TaskAction::Remove { id },
        }) => {
            tasks::remove_task(id)?;
            println!("Task #{id} removed.");
        }
        Some(Commands::Stats { task }) => stats::print_stats(task.as_deref())?,
        Some(Commands::History) => print_history()?,
        Some(Commands::Guide) => guide::print(),
        None => {
            let query = cli.task_arg.or(cli.task);
            let config = Config {
                work_minutes: cli.work,
                short_break: cli.short_break,
                long_break: cli.long_break,
                long_break_every: cli.every,
                notify_mode: cli.notify,
            };
            let task = query.as_deref().map(resolve_task).transpose()?;
            // Check the history file before the screen takes over, so a
            // problem is reported here and not halfway through a pomodoro
            history::prepare(&history::history_path())?;
            if is_first_run() && !guide::welcome()? {
                return Ok(());
            }
            run_timer(config, task)?;
        }
    }

    Ok(())
}

/// No trace of an earlier run. A first timer quit within seconds logs no
/// history but does save the cycle, so that counts too.
fn is_first_run() -> bool {
    [
        history::history_path(),
        tasks::tasks_path(),
        cycle::cycle_path(),
    ]
    .iter()
    .all(|path| !path.exists())
}

fn print_history() -> anyhow::Result<()> {
    let history = history::load_history()?;
    if let Some(warning) = history.warning() {
        eprintln!("{warning}");
    }
    if history.records.is_empty() {
        println!("No pomodoros logged yet. Start one with: pomo");
    } else {
        println!(
            "\n{:<12} {:<6} {:<6} {:>7} {:>7}  Task",
            "Date", "Start", "End", "Focus", "Break"
        );
        println!("{}", "-".repeat(60));
        for r in history.records.iter().rev().take(20) {
            println!(
                "{:<12} {:<6} {:<6} {:>6.1}m {:>6.1}m  {}",
                r.date.to_string(),
                r.start,
                r.end,
                r.focus_min,
                r.break_min,
                r.task
            );
        }
    }
    println!("\nHistory file: {}\n", history::history_path().display());
    Ok(())
}

/// Resolve the task argument before the timer starts, so a typo or an
/// ambiguous name is reported up front rather than silently earning no credit.
fn resolve_task(query: &str) -> anyhow::Result<TaskRef> {
    let task = tasks::resolve_timer_task(query)?;
    if task.id.is_none() {
        eprintln!(
            "note: no open task matches \"{}\"; pomodoros are logged under that name without task credit.",
            task.name
        );
    }
    Ok(task)
}

fn run_timer(config: Config, task: Option<TaskRef>) -> anyhow::Result<()> {
    let mut state = TimerState::new(config, task);

    // Pick up the long-break cycle if pomo ran a moment ago
    state.session_count =
        cycle::resume_count(cycle::load(&cycle::cycle_path()).as_ref(), Utc::now());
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

    // Without a task given, offer the open tasks before starting
    let mut picker = None;
    if state.task.is_none() {
        let open = tasks::open_tasks().unwrap_or_default();
        if !open.is_empty() {
            state.wait_to_start();
            picker = Some(Picker::new(&open, None, true));
        }
    }

    // try_init also installs a panic hook that restores the terminal.
    let mut terminal = ratatui::try_init()?;
    let mut taskbar = taskbar::TaskbarProgress::from_env();
    let result = run_timer_loop(&mut terminal, &mut state, &mut picker, &mut taskbar);
    taskbar.clear(&mut std::io::stdout())?;
    ratatui::try_restore()?;
    result
}

fn run_timer_loop(
    terminal: &mut DefaultTerminal,
    state: &mut TimerState,
    picker: &mut Option<Picker>,
    taskbar: &mut taskbar::TaskbarProgress,
) -> anyhow::Result<()> {
    loop {
        terminal.draw(|f| ui::draw(f, state, picker.as_ref()))?;
        taskbar.update(&mut std::io::stdout(), state)?;

        if let Some(key) = input::poll_key(Duration::from_millis(100))? {
            if let Some(open) = picker.as_mut() {
                if let Some(key) = input::picker_key(key) {
                    match open.handle(key) {
                        picker::Outcome::Pending => {}
                        picker::Outcome::Chosen(task) => {
                            let start = open.start_after;
                            *picker = None;
                            state.set_task(task);
                            if start && state.status == TimerStatus::WaitingToStart {
                                state.toggle_pause();
                            }
                        }
                        picker::Outcome::Closed => *picker = None,
                        picker::Outcome::Quit => {
                            record(&state.stop(), state)?;
                            break;
                        }
                    }
                }
            } else if let Some(action) = input::timer_action(key) {
                match action {
                    Action::Quit => {
                        // Keep the time so far in history, like a skip
                        record(&state.stop(), state)?;
                        break;
                    }
                    Action::SkipToBreak => {
                        if let Some(segment) = state.skip_to_break() {
                            record(&segment, state)?;
                        }
                    }
                    Action::SkipToWork => {
                        if let Some(segment) = state.skip_to_work() {
                            record(&segment, state)?;
                        }
                    }
                    Action::FinishTask => finish_task(state, picker)?,
                    Action::PickTask => *picker = open_picker(state),
                    Action::TogglePause => state.toggle_pause(),
                    Action::ToggleView => state.toggle_view(),
                    Action::Restart => state.restart(),
                    Action::ToggleMute => state.toggle_mute(),
                    Action::AddMinutes(m) => state.add_minutes(m),
                }
            }
        }

        if state.tick() {
            let segment = state.complete();
            record(&segment, state)?;
            let event = if segment.phase == Phase::Work {
                notification::Event::WorkDone
            } else {
                notification::Event::BreakDone
            };
            notification::notify(&state.config.notify_mode, state.muted, event);
        }
    }
    Ok(())
}

/// Everything that happens when a stretch of work or break ends: log it,
/// credit the task if it was a pomodoro, and remember the cycle position.
/// A phase that never ran (quit before starting) is not activity, so it
/// doesn't extend the window for resuming the cycle.
fn record(segment: &Segment, state: &TimerState) -> anyhow::Result<()> {
    if !segment.ran() {
        return Ok(());
    }
    log_session(segment)?;
    if segment.counts_as_pomodoro()
        && let Some(task) = &segment.task
    {
        let _ = tasks::credit(task);
    }
    let _ = cycle::save(&cycle::cycle_path(), state.session_count, Utc::now());
    Ok(())
}

/// `d`: the task is done. During a pomodoro this ends it and starts the
/// break; between pomodoros it just marks the next task done. Either way the
/// picker opens for what comes next.
fn finish_task(state: &mut TimerState, picker: &mut Option<Picker>) -> anyhow::Result<()> {
    let (task, counted) = match state.finish_early() {
        Some(segment) => {
            record(&segment, state)?;
            if segment.outcome == Outcome::Completed {
                // The time ran out as `d` was pressed: alert as usual
                notification::notify(
                    &state.config.notify_mode,
                    state.muted,
                    notification::Event::WorkDone,
                );
            }
            (segment.task.clone(), Some(segment.counts_as_pomodoro()))
        }
        None => (state.task.take(), None),
    };

    let Some(task) = task else {
        if counted.is_some() {
            state.show_notice("Pomodoro ended early. Enjoy the break.");
        } else {
            state.show_notice("No task to mark done. Press t to pick one.");
        }
        return Ok(());
    };
    let done = match tasks::complete_task(&task) {
        Ok(true) => format!("Done: {}.", task.name),
        Ok(false) => format!("Finished: {}.", task.name),
        Err(e) => format!("Could not update tasks: {e}"),
    };
    let message = match counted {
        Some(true) => format!("{done} Pomodoro counted, enjoy the break."),
        Some(false) => format!("{done} Nice and quick, enjoy the break."),
        None => format!("{done} Pick the next task."),
    };
    *picker = open_picker(state);
    state.show_notice(message);
    Ok(())
}

/// `t`: open the picker, if the task may change now and there is anything
/// to pick. Otherwise explain why not.
fn open_picker(state: &mut TimerState) -> Option<Picker> {
    if !state.can_change_task() {
        state.show_notice("One task per pomodoro: pick the next one during the break.");
        return None;
    }
    match tasks::open_tasks() {
        Ok(open) if !open.is_empty() => Some(Picker::new(&open, state.task.as_ref(), false)),
        Ok(_) => {
            state.show_notice("No open tasks. Add one with: pomo add \"...\"");
            None
        }
        Err(e) => {
            state.show_notice(format!("Could not read tasks: {e}"));
            None
        }
    }
}

fn log_session(segment: &Segment) -> anyhow::Result<()> {
    let duration_min = (segment.elapsed.as_secs_f64() / 60.0 * 10.0).round() / 10.0;
    // Too short to show up at 0.1 minute precision
    if duration_min == 0.0 {
        return Ok(());
    }

    let now = chrono::Local::now();
    let start_time = segment.started_at.unwrap_or(now);
    let (focus, brk) = if segment.phase == Phase::Work {
        (duration_min, 0.0)
    } else {
        (0.0, duration_min)
    };

    let record = history::SessionRecord {
        date: start_time.date_naive(),
        start: start_time.format("%H:%M").to_string(),
        end: now.format("%H:%M").to_string(),
        minutes: duration_min,
        focus_min: focus,
        break_min: brk,
        task: segment
            .task
            .as_ref()
            .map(|t| t.name.clone())
            .unwrap_or_default(),
        args: String::new(),
        pomodoro: Some(segment.counts_as_pomodoro()),
    };
    history::append_session(&record)
}
