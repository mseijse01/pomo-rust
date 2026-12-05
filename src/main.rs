mod config;
mod history;
mod input;
mod names;
mod notification;
mod stats;
mod tasks;
mod timer;
mod ui;

use clap::{Parser, Subcommand};
use ratatui::DefaultTerminal;
use std::time::Duration;

use config::{Config, NotifyMode};
use timer::{Phase, Segment, TimerState};

#[derive(Parser)]
#[command(
    name = "pomo",
    version,
    about = "Terminal pomodoro timer with stats & tasks"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,

    /// Work duration in minutes
    #[arg(short = 'w', long, default_value_t = 25,
          value_parser = clap::value_parser!(u32).range(1..))]
    work: u32,

    /// Short break in minutes
    #[arg(short = 's', long = "short-break", default_value_t = 5,
          value_parser = clap::value_parser!(u32).range(1..))]
    short_break: u32,

    /// Long break in minutes
    #[arg(short = 'l', long = "long-break", default_value_t = 15,
          value_parser = clap::value_parser!(u32).range(1..))]
    long_break: u32,

    /// Long break every N pomodoros
    #[arg(short = 'e', long = "every", default_value_t = 4,
          value_parser = clap::value_parser!(u32).range(1..))]
    every: u32,

    /// Notification mode: both, sound, desktop, none
    #[arg(short = 'n', long = "notify", value_enum, default_value_t = NotifyMode::Both)]
    notify: NotifyMode,

    /// Link this pomodoro to a task
    #[arg(short = 't', long = "task")]
    task: Option<String>,
}

#[derive(Subcommand)]
enum Commands {
    /// Show analytics dashboard
    Stats {
        /// Filter stats by task name
        #[arg(short = 't', long = "task")]
        task: Option<String>,
    },
    /// Manage tasks
    Task {
        #[command(subcommand)]
        action: TaskAction,
    },
    /// Show recent session history
    History,
}

#[derive(Subcommand)]
enum TaskAction {
    /// Add a new task
    Add {
        /// Task description
        description: String,
        /// Estimated pomodoros
        #[arg(short = 'e', long = "estimate")]
        estimate: Option<u32>,
    },
    /// List all tasks
    List,
    /// Mark a task as done
    Done {
        /// Task ID
        id: u32,
    },
    /// Remove a task
    Remove {
        /// Task ID
        id: u32,
    },
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();

    // Ensure data directory exists
    config::ensure_data_dir()?;

    match cli.command {
        Some(Commands::Stats { task }) => {
            stats::print_stats(task.as_deref())?;
        }
        Some(Commands::Task { action }) => match action {
            TaskAction::Add {
                description,
                estimate,
            } => {
                let task = tasks::add_task(&description, estimate)?;
                println!(
                    "Added task #{}: \"{}\" (estimate: {})",
                    task.id,
                    task.description,
                    task.estimate
                        .map(|e| format!("{e} pomodoros"))
                        .unwrap_or_else(|| "-".into())
                );
            }
            TaskAction::List => {
                tasks::print_task_list()?;
            }
            TaskAction::Done { id } => {
                tasks::mark_done(id)?;
                println!("Task #{id} marked as done.");
            }
            TaskAction::Remove { id } => {
                tasks::remove_task(id)?;
                println!("Task #{id} removed.");
            }
        },
        Some(Commands::History) => {
            let history = history::load_history()?;
            if let Some(warning) = history.warning() {
                eprintln!("{warning}");
            }
            if history.records.is_empty() {
                println!("No sessions logged yet.");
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
                println!();
            }
        }
        None => {
            // Timer mode
            let config = Config {
                work_minutes: cli.work,
                short_break: cli.short_break,
                long_break: cli.long_break,
                long_break_every: cli.every,
                notify_mode: cli.notify,
                task: cli.task.as_deref().map(resolve_task).transpose()?,
            };
            run_timer(config)?;
        }
    }

    Ok(())
}

/// Resolve `--task` before the timer starts, so a typo or an ambiguous name
/// is reported up front rather than silently earning no credit.
fn resolve_task(query: &str) -> anyhow::Result<String> {
    let (name, is_task) = tasks::resolve_timer_task(query)?;
    if !is_task {
        eprintln!(
            "note: no open task matches \"{name}\"; sessions are logged under that name without task credit."
        );
    }
    Ok(name)
}

fn run_timer(config: Config) -> anyhow::Result<()> {
    // try_init also installs a panic hook that restores the terminal.
    let mut terminal = ratatui::try_init()?;

    let args_str = String::new(); // Could reconstruct from config, but not critical
    let mut state = TimerState::new(config);

    let result = run_timer_loop(&mut terminal, &mut state, &args_str);

    ratatui::try_restore()?;

    result
}

fn run_timer_loop(
    terminal: &mut DefaultTerminal,
    state: &mut TimerState,
    args_str: &str,
) -> anyhow::Result<()> {
    loop {
        // Draw
        terminal.draw(|f| ui::draw(f, state))?;

        // Poll input
        if let Some(action) = input::poll_action(Duration::from_millis(100))? {
            let skipped = match action {
                input::Action::Quit => {
                    // Keep the partial session in history, like a skip
                    log_session(&state.stop(), args_str)?;
                    break;
                }
                input::Action::SkipToBreak => state.skip_to_break(),
                input::Action::SkipToWork => state.skip_to_work(),
                input::Action::TogglePause => {
                    state.toggle_pause();
                    None
                }
                input::Action::ToggleView => {
                    state.toggle_view();
                    None
                }
                input::Action::Restart => {
                    state.restart();
                    None
                }
                input::Action::ToggleMute => {
                    state.toggle_mute();
                    None
                }
                input::Action::AddMinutes(m) => {
                    state.add_minutes(m);
                    None
                }
            };
            // Skipped phases are logged, but raise no alert and get no task credit.
            if let Some(segment) = skipped {
                log_session(&segment, args_str)?;
            }
        }

        // Tick
        if state.tick() {
            let segment = state.complete();
            log_session(&segment, args_str)?;

            let event = if segment.phase == Phase::Work {
                notification::Event::WorkDone
            } else {
                notification::Event::BreakDone
            };
            notification::notify(&state.config.notify_mode, state.muted, event);

            // If work just finished, increment task actual count
            if segment.phase == Phase::Work
                && let Some(ref task_name) = segment.task
            {
                let _ = tasks::increment_actual(task_name);
            }
        }
    }
    Ok(())
}

fn log_session(segment: &Segment, args_str: &str) -> anyhow::Result<()> {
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
        task: segment.task.clone().unwrap_or_default(),
        args: args_str.to_string(),
    };

    history::append_session(&record)?;
    Ok(())
}
