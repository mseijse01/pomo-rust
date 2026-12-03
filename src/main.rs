mod config;
mod history;
mod input;
mod notification;
mod stats;
mod tasks;
mod timer;
mod ui;

use clap::{Parser, Subcommand};
use crossterm::{
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;
use std::io;
use std::time::Duration;

use config::{Config, NotifyMode};
use timer::{Phase, TimerState};

#[derive(Parser)]
#[command(name = "pomo", about = "Terminal pomodoro timer with stats & tasks")]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,

    /// Work duration in minutes
    #[arg(short = 'w', long, default_value_t = 25)]
    work: u32,

    /// Short break in minutes
    #[arg(short = 's', long = "short-break", default_value_t = 5)]
    short_break: u32,

    /// Long break in minutes
    #[arg(short = 'l', long = "long-break", default_value_t = 15)]
    long_break: u32,

    /// Long break every N pomodoros
    #[arg(short = 'e', long = "every", default_value_t = 4)]
    every: u32,

    /// Notification mode: both, sound, desktop, none
    #[arg(short = 'n', long = "notify", default_value = "both")]
    notify: String,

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
            let records = history::load_history()?;
            if records.is_empty() {
                println!("No sessions logged yet.");
            } else {
                println!(
                    "\n{:<12} {:<6} {:<6} {:>7} {:>7}  {}",
                    "Date", "Start", "End", "Focus", "Break", "Task"
                );
                println!("{}", "-".repeat(60));
                for r in records.iter().rev().take(20) {
                    println!(
                        "{:<12} {:<6} {:<6} {:>5.1}m {:>5.1}m  {}",
                        r.date, r.start, r.end, r.focus_min, r.break_min, r.task
                    );
                }
                println!();
            }
        }
        None => {
            // Timer mode
            let notify_mode: NotifyMode = cli
                .notify
                .parse()
                .unwrap_or(NotifyMode::Both);
            let config = Config {
                work_minutes: cli.work,
                short_break: cli.short_break,
                long_break: cli.long_break,
                long_break_every: cli.every,
                notify_mode,
                task: cli.task,
            };
            run_timer(config)?;
        }
    }

    Ok(())
}

fn run_timer(config: Config) -> anyhow::Result<()> {
    // Setup terminal
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let args_str = String::new(); // Could reconstruct from config, but not critical
    let mut state = TimerState::new(config);

    let result = run_timer_loop(&mut terminal, &mut state, &args_str);

    // Restore terminal
    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;

    result
}

fn run_timer_loop(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    state: &mut TimerState,
    args_str: &str,
) -> anyhow::Result<()> {
    loop {
        // Draw
        terminal.draw(|f| ui::draw(f, state))?;

        // Poll input
        if let Some(action) = input::poll_action(Duration::from_millis(100))? {
            match action {
                input::Action::Quit => break,
                input::Action::TogglePause => state.toggle_pause(),
                input::Action::ToggleView => state.toggle_view(),
                input::Action::SkipToBreak => state.skip_to_break(),
                input::Action::SkipToWork => state.skip_to_work(),
                input::Action::Restart => state.restart(),
                input::Action::ToggleMute => state.toggle_mute(),
                input::Action::AddMinutes(m) => state.add_minutes(m),
            }
        }

        // Tick
        let expired = state.tick();
        if expired {
            // Log the completed session
            log_session(state, args_str)?;

            // Notify
            if !state.muted {
                let (title, body, sound) = match state.phase {
                    Phase::Work => (
                        "Work Complete!",
                        "Time for a break.",
                        "tada.wav",
                    ),
                    Phase::ShortBreak | Phase::LongBreak => (
                        "Break Over!",
                        "Back to work.",
                        "chimes.wav",
                    ),
                };
                notification::notify(&state.config.notify_mode, title, body, sound);
                notification::beep();
            }

            // If work just finished, increment task actual count
            if state.phase == Phase::Work {
                if let Some(ref task_name) = state.config.task {
                    let _ = tasks::increment_actual(task_name);
                }
            }

            // Advance to next phase
            state.advance_phase();
        }
    }
    Ok(())
}

fn log_session(state: &TimerState, args_str: &str) -> anyhow::Result<()> {
    let now = chrono::Local::now();
    let start_time = state
        .phase_started_at
        .unwrap_or(now);
    let duration_min = state.total.as_secs_f64() / 60.0;

    let (focus, brk) = if state.phase == Phase::Work {
        (duration_min, 0.0)
    } else {
        (0.0, duration_min)
    };

    let record = history::SessionRecord {
        date: start_time.format("%Y-%m-%d").to_string(),
        start: start_time.format("%H:%M").to_string(),
        end: now.format("%H:%M").to_string(),
        minutes: (duration_min * 10.0).round() / 10.0,
        focus_min: (focus * 10.0).round() / 10.0,
        break_min: (brk * 10.0).round() / 10.0,
        task: state.config.task.clone().unwrap_or_default(),
        args: args_str.to_string(),
    };

    history::append_session(&record)?;
    Ok(())
}
