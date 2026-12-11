mod cli;
mod config;
mod cycle;
mod guide;
mod history;
mod input;
mod names;
mod notification;
mod picker;
mod session;
mod stats;
mod taskbar;
mod tasks;
mod theme;
mod timer;
mod ui;

use ratatui::DefaultTerminal;
use std::time::Duration;

use cli::Command;
use config::Config;
use session::{Session, Step};
use tasks::TaskRef;

fn main() -> anyhow::Result<()> {
    let command = cli::parse();
    config::ensure_data_dir()?;

    match command {
        Command::Add {
            description,
            estimate,
        } => {
            let task = tasks::add_task(&description, estimate)?;
            let estimate = match task.estimate {
                Some(1) => ", estimate 1 pomodoro".to_string(),
                Some(n) => format!(", estimate {n} pomodoros"),
                None => String::new(),
            };
            println!("Added task #{}: {}{estimate}", task.id, task.description);
        }
        Command::Tasks => tasks::print_task_list()?,
        Command::Done { id } => {
            let description = tasks::mark_done(id)?;
            println!("Done: #{id} {description}");
        }
        Command::Remove { id } => {
            tasks::remove_task(id)?;
            println!("Task #{id} removed.");
        }
        Command::Stats { task } => stats::print_stats(task.as_deref())?,
        Command::History => print_history()?,
        Command::Guide => guide::print(),
        Command::Timer { config, task } => {
            let task = task.as_deref().map(resolve_task).transpose()?;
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
        let latest: Vec<_> = history.records.iter().rev().take(20).collect();
        print!("\n{}", stats::entries_table(&latest));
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
    let mut session = Session::start(config, task, session::Files);
    // try_init also installs a panic hook that restores the terminal.
    let mut terminal = ratatui::try_init()?;
    let mut taskbar = taskbar::TaskbarProgress::from_env();
    let result = run_timer_loop(&mut terminal, &mut session, &mut taskbar);
    taskbar.clear(&mut std::io::stdout())?;
    ratatui::try_restore()?;
    result
}

/// Draw, read a key, tick, alert; `Session` decides what everything means.
fn run_timer_loop(
    terminal: &mut DefaultTerminal,
    session: &mut Session<session::Files>,
    taskbar: &mut taskbar::TaskbarProgress,
) -> anyhow::Result<()> {
    loop {
        terminal.draw(|f| ui::draw(f, &session.state, session.picker.as_ref()))?;
        taskbar.update(&mut std::io::stdout(), &session.state)?;

        let mut steps = Vec::with_capacity(2);
        if let Some(key) = input::poll_key(Duration::from_millis(100))? {
            steps.push(session.handle_key(key)?);
        }
        if !steps.contains(&Step::Quit) {
            steps.push(session.tick()?);
        }
        for step in steps {
            match step {
                Step::Continue => {}
                Step::Alert(event) => notification::notify(
                    &session.state.config().notify_mode,
                    session.state.muted(),
                    event,
                ),
                Step::Quit => return Ok(()),
            }
        }
    }
}
