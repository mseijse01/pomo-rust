//! End-to-end tests: run the real `pomo` binary against a temporary data
//! directory. The timer itself needs a terminal and is covered by unit tests.

use assert_cmd::Command;
use chrono::{Days, Local, NaiveDate};
use predicates::prelude::*;
use predicates::str::contains;
use tempfile::TempDir;

const HEADER: &str = "date,start,end,minutes,focus_min,break_min,task,args,pomodoro\n";
/// Header written by pomo before 0.2, without the `pomodoro` column
const OLD_HEADER: &str = "date,start,end,minutes,focus_min,break_min,task,args\n";

/// A `pomo` command using `dir` for data, with colours off.
fn pomo(dir: &TempDir) -> Command {
    let mut cmd = Command::cargo_bin("pomo").unwrap();
    cmd.env("POMO_DATA_DIR", dir.path()).env("NO_COLOR", "1");
    cmd
}

fn days_ago(n: u64) -> NaiveDate {
    Local::now().date_naive() - Days::new(n)
}

/// Write history.csv with the given rows: (days ago, start, focus, break, task).
/// Work rows of 25 minutes or more are flagged as pomodoros.
fn write_history(dir: &TempDir, rows: &[(u64, &str, f64, f64, &str)]) {
    let mut csv = HEADER.to_string();
    for (back, start, focus, brk, task) in rows {
        csv += &format!(
            "{},{start},{start},{},{focus},{brk},{task},,{}\n",
            days_ago(*back),
            focus + brk,
            *focus >= 25.0
        );
    }
    std::fs::write(dir.path().join("history.csv"), csv).unwrap();
}

#[test]
fn prints_version_and_help() {
    let dir = TempDir::new().unwrap();
    pomo(&dir)
        .arg("--version")
        .assert()
        .success()
        .stdout(contains(env!("CARGO_PKG_VERSION")));
    pomo(&dir)
        .arg("--help")
        .assert()
        .success()
        .stdout(contains("stats").and(contains("task")));
}

#[test]
fn rejects_invalid_options() {
    let dir = TempDir::new().unwrap();
    for args in [&["-e", "0"][..], &["-w", "0"], &["--notify", "loud"]] {
        pomo(&dir)
            .args(args)
            .assert()
            .failure()
            .stderr(contains("invalid value"));
    }
}

#[test]
fn task_lifecycle() {
    let dir = TempDir::new().unwrap();
    pomo(&dir)
        .args(["task", "list"])
        .assert()
        .success()
        .stdout(contains("No tasks"));
    pomo(&dir)
        .args(["task", "add", "Email", "-e", "1"])
        .assert()
        .success()
        .stdout(contains("Added task #1: Email, estimate 1 pomodoro"));
    pomo(&dir)
        .args(["task", "add", "Write docs"])
        .assert()
        .success()
        .stdout(contains("#2"));
    pomo(&dir).args(["task", "done", "1"]).assert().success();
    pomo(&dir).args(["task", "remove", "2"]).assert().success();
    pomo(&dir).args(["task", "list"]).assert().success().stdout(
        contains("done")
            .and(contains("Email"))
            .and(contains("Write docs").not()),
    );

    // Ids are never reused
    pomo(&dir)
        .args(["task", "add", "Review"])
        .assert()
        .success()
        .stdout(contains("#3"));
    pomo(&dir)
        .args(["task", "remove", "2"])
        .assert()
        .failure()
        .stderr(contains("Task #2 not found"));
}

#[test]
fn corrupt_tasks_file_names_the_file() {
    let dir = TempDir::new().unwrap();
    std::fs::write(dir.path().join("tasks.json"), "{ not json").unwrap();
    pomo(&dir)
        .args(["task", "list"])
        .assert()
        .failure()
        .stderr(contains("tasks.json"));
}

#[test]
fn ambiguous_timer_task_fails_before_the_timer_starts() {
    let dir = TempDir::new().unwrap();
    for name in ["Write docs", "Write tests"] {
        pomo(&dir).args(["task", "add", name]).assert().success();
    }
    pomo(&dir)
        .args(["-t", "write"])
        .assert()
        .failure()
        .stderr(contains("#1 Write docs, #2 Write tests"));
}

#[test]
fn empty_history_and_stats() {
    let dir = TempDir::new().unwrap();
    pomo(&dir)
        .arg("history")
        .assert()
        .success()
        .stdout(contains("No pomodoros logged yet."));
    pomo(&dir)
        .arg("stats")
        .assert()
        .success()
        .stdout(contains("No pomodoros logged yet."));
}

#[test]
fn history_lists_newest_first() {
    let dir = TempDir::new().unwrap();
    write_history(
        &dir,
        &[
            (1, "09:00", 25.0, 0.0, "Old"),
            (0, "10:00", 25.0, 0.0, "New"),
        ],
    );
    let out = pomo(&dir).arg("history").assert().success();
    let stdout = String::from_utf8(out.get_output().stdout.clone()).unwrap();
    assert!(
        stdout.find("New").unwrap() < stdout.find("Old").unwrap(),
        "{stdout}"
    );
}

#[test]
fn stats_show_totals_and_streaks() {
    let dir = TempDir::new().unwrap();
    write_history(
        &dir,
        &[
            (1, "14:00", 50.0, 0.0, "Write docs"),
            (0, "09:00", 25.0, 0.0, "Email"),
            (0, "09:25", 0.0, 5.0, "Email"),
        ],
    );
    pomo(&dir).arg("stats").assert().success().stdout(
        contains("Today:       25.0m focus |  5.0m break (1 pomodoro)")
            .and(contains("All-Time:    75.0m focus"))
            .and(contains("Streaks:    2d current | 2d best record"))
            .and(contains("Peak Hour:  14:00 - 14:59"))
            .and(contains('\x1b').not()),
    );
}

#[test]
fn stats_task_filter_matches_like_the_timer() {
    let dir = TempDir::new().unwrap();
    write_history(
        &dir,
        &[
            (0, "09:00", 25.0, 0.0, "Write docs"),
            (0, "10:00", 30.0, 0.0, "Write docs for API"),
            (0, "11:00", 20.0, 0.0, "Email"),
        ],
    );
    pomo(&dir)
        .args(["stats", "-t", "write docs"])
        .assert()
        .success()
        .stdout(contains("(task: Write docs)").and(contains("All-Time:    25.0m focus")));
    pomo(&dir)
        .args(["stats", "-t", "MAIL"])
        .assert()
        .success()
        .stdout(contains("All-Time:    20.0m focus"));
    pomo(&dir)
        .args(["stats", "-t", "docs"])
        .assert()
        .failure()
        .stderr(contains("Write docs, Write docs for API"));
    pomo(&dir)
        .args(["stats", "-t", "nothing"])
        .assert()
        .success()
        .stdout(contains("No pomodoros found for task \"nothing\"."));
}

#[test]
fn stats_survive_damaged_history() {
    let dir = TempDir::new().unwrap();
    let today = days_ago(0);
    // An old-format file, as left by pomo 0.1
    let csv = format!(
        "{OLD_HEADER}\
         {today},09:00,09:25,25.0,25.0,0.0,Email,\n\
         {today},,,10.0,10.0,0.0,Email,\n\
         {today},é,,5.0,5.0,0.0,Email,\n\
         not-a-date,09:00,09:25,25.0,25.0,0.0,Email,\n\
         {today},09:00,09:25,NaN,NaN,0.0,Email,\n\
         {today},09:00\n"
    );
    std::fs::write(dir.path().join("history.csv"), csv).unwrap();
    pomo(&dir)
        .arg("stats")
        .assert()
        .success()
        .stdout(contains("All-Time:    40.0m focus"))
        .stderr(contains("skipped 3 unreadable rows"));
    pomo(&dir)
        .arg("history")
        .assert()
        .success()
        .stderr(contains("skipped 3 unreadable rows"));
}

#[test]
fn short_task_commands() {
    let dir = TempDir::new().unwrap();
    pomo(&dir)
        .args(["add", "Answer emails", "-e", "2"])
        .assert()
        .success()
        .stdout(contains(
            "Added task #1: Answer emails, estimate 2 pomodoros",
        ));
    pomo(&dir).args(["add", "Write docs"]).assert().success();
    pomo(&dir)
        .arg("tasks")
        .assert()
        .success()
        .stdout(contains("Answer emails").and(contains("Write docs")));
    pomo(&dir)
        .args(["done", "1"])
        .assert()
        .success()
        .stdout(contains("Done: #1 Answer emails"));
    pomo(&dir).args(["remove", "2"]).assert().success();
    pomo(&dir)
        .arg("tasks")
        .assert()
        .success()
        .stdout(contains("done").and(contains("Write docs").not()));
}

#[test]
fn guide_walks_through_the_flow() {
    let dir = TempDir::new().unwrap();
    pomo(&dir).arg("guide").assert().success().stdout(
        contains("How pomo works")
            .and(contains("pomo add"))
            .and(contains("task done")),
    );
}

#[test]
fn help_explains_how_to_start() {
    let dir = TempDir::new().unwrap();
    pomo(&dir).arg("--help").assert().success().stdout(
        contains("pomo [TASK] [OPTIONS]")
            .and(contains("pomo guide"))
            .and(contains("-w <MIN>"))
            .and(contains("-w, --work").not()),
    );
}

#[test]
fn first_run_welcomes_and_waits_for_enter() {
    let dir = TempDir::new().unwrap();
    // No input: the welcome is shown and the timer doesn't start
    pomo(&dir)
        .write_stdin("")
        .assert()
        .success()
        .stdout(contains("Welcome to pomo").and(contains("pomo guide")));
}

#[test]
fn timer_task_by_number_or_name_is_checked_up_front() {
    let dir = TempDir::new().unwrap();
    pomo(&dir).args(["add", "Email"]).assert().success();
    pomo(&dir).args(["done", "1"]).assert().success();
    pomo(&dir)
        .arg("1")
        .assert()
        .failure()
        .stderr(contains("Task #1 \"Email\" is already done"));
    pomo(&dir)
        .arg("7")
        .assert()
        .failure()
        .stderr(contains("There is no task #7"));
}

#[test]
fn foreign_history_files_are_refused_before_the_timer_starts() {
    let dir = TempDir::new().unwrap();
    let foreign = "Date,Minutes,Note\n12/01/2026,25,email\n";
    std::fs::write(dir.path().join("history.csv"), foreign).unwrap();
    pomo(&dir)
        .assert()
        .failure()
        .stderr(contains("columns pomo doesn't recognise").and(contains("POMO_DATA_DIR")));
    pomo(&dir)
        .arg("stats")
        .assert()
        .success()
        .stderr(contains("columns pomo doesn't recognise"));
    assert_eq!(
        std::fs::read_to_string(dir.path().join("history.csv")).unwrap(),
        foreign,
        "left untouched"
    );
}

#[test]
fn stats_show_tasks_done_and_the_history_file() {
    let dir = TempDir::new().unwrap();
    write_history(&dir, &[(0, "09:00", 25.0, 0.0, "Email")]);
    pomo(&dir).args(["add", "Email"]).assert().success();
    pomo(&dir).args(["done", "1"]).assert().success();
    pomo(&dir).arg("stats").assert().success().stdout(
        contains("Tasks done: 1 today | 1 last 7d | 1 all-time")
            .and(contains("History file:"))
            .and(contains("history.csv")),
    );
    pomo(&dir)
        .arg("history")
        .assert()
        .success()
        .stdout(contains("History file:"));
}
