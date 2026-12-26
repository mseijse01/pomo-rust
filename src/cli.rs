//! The command line: clap definitions, turned into one `Command` so the rest
//! of pomo never sees clap or the older command forms.

use clap::{Parser, Subcommand};

use crate::config::{Config, NotifyMode};

/// What the user asked pomo to do.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// Run the timer, on the task matching `task` if given
    Timer {
        config: Config,
        task: Option<String>,
    },
    Add {
        description: String,
        estimate: Option<u32>,
    },
    Tasks,
    Done {
        id: u32,
    },
    Remove {
        id: u32,
    },
    Stats {
        task: Option<String>,
    },
    History,
    Guide,
}

/// Parse the process arguments; exits with help or an error like clap does.
pub fn parse() -> Command {
    Cli::parse().into_command()
}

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

impl Cli {
    fn into_command(self) -> Command {
        let Some(command) = self.command else {
            return Command::Timer {
                config: Config {
                    work_minutes: self.work,
                    short_break: self.short_break,
                    long_break: self.long_break,
                    long_break_every: self.every,
                    notify_mode: self.notify,
                },
                task: self.task_arg.or(self.task),
            };
        };
        match command {
            Commands::Add {
                description,
                estimate,
            }
            | Commands::Task {
                action:
                    TaskAction::Add {
                        description,
                        estimate,
                    },
            } => Command::Add {
                description,
                estimate,
            },
            Commands::Tasks
            | Commands::Task {
                action: TaskAction::List,
            } => Command::Tasks,
            Commands::Done { id }
            | Commands::Task {
                action: TaskAction::Done { id },
            } => Command::Done { id },
            Commands::Remove { id }
            | Commands::Task {
                action: TaskAction::Remove { id },
            } => Command::Remove { id },
            Commands::Stats { task } => Command::Stats { task },
            Commands::History => Command::History,
            Commands::Guide => Command::Guide,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Command {
        Cli::try_parse_from(std::iter::once("pomo").chain(args.iter().copied()))
            .unwrap()
            .into_command()
    }

    #[test]
    fn older_task_forms_mean_the_same_as_the_short_ones() {
        assert_eq!(
            parse(&["task", "add", "Email", "-e", "2"]),
            parse(&["add", "Email", "-e", "2"])
        );
        assert_eq!(parse(&["task", "list"]), Command::Tasks);
        assert_eq!(parse(&["task", "done", "3"]), Command::Done { id: 3 });
        assert_eq!(parse(&["task", "remove", "3"]), Command::Remove { id: 3 });
    }

    #[test]
    fn no_command_runs_the_timer_with_its_options() {
        let Command::Timer { config, task } = parse(&["email", "-w", "50", "-e", "2"]) else {
            panic!("expected the timer");
        };
        assert_eq!(task.as_deref(), Some("email"));
        assert_eq!((config.work_minutes, config.long_break_every), (50, 2));
        assert_eq!(config.short_break, 5);
        let Command::Timer { task, .. } = parse(&["-t", "docs"]) else {
            panic!("expected the timer");
        };
        assert_eq!(task.as_deref(), Some("docs"), "older -t form");
    }
}
