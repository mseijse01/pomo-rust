//! `pomo guide` and the welcome shown on the first run.

use std::io::{self, BufRead, Write};

pub const GUIDE: &str = "\
How pomo works

A pomodoro is 25 minutes of focus on one task, followed by a 5-minute
break. After 4 pomodoros you get a 15-minute long break.

1. Add what you want to work on (optional)
     pomo add \"Answer emails\" -e 1    a task, estimated at 1 pomodoro
     pomo tasks                       your list, with numbers

2. Start
     pomo                             pick a task, then the timer starts
     pomo emails                      start straight on a task (name or number)

3. While the timer runs
     space    pause, or start the next break or pomodoro
     d        task done: mark it and start the break now
     t        pick the next task (between pomodoros)
     1 5 0    add 1, 5 or 10 minutes
     b / w    skip to the break / back to work
     v        big digits or progress bar
     q        quit; the time so far is kept

Finishing a task early is a win: past the halfway mark it still counts
as a full pomodoro.

4. See how it went
     pomo stats                       totals, streaks, tasks done
     pomo history                     the latest entries
";

const WELCOME: &str = "\
Welcome to pomo.

pomo times 25-minute pomodoros of focus with 5-minute breaks, and keeps
stats of how it goes. In the timer: space pauses, d marks your task done,
q quits. Tasks are optional; add one any time with: pomo add \"Email\"

Run `pomo guide` for the full walkthrough.
";

pub fn print() {
    print!("{GUIDE}");
}

/// Show the welcome and wait for Enter. Returns false if the user didn't
/// confirm (end of input), in which case the timer shouldn't start.
pub fn welcome() -> io::Result<bool> {
    welcome_with(&mut io::stdin().lock(), &mut io::stdout())
}

fn welcome_with(input: &mut impl BufRead, out: &mut impl Write) -> io::Result<bool> {
    write!(
        out,
        "{WELCOME}\nPress Enter to start your first pomodoro (Ctrl+C to cancel) "
    )?;
    out.flush()?;
    let mut line = String::new();
    let confirmed = input.read_line(&mut line)? > 0;
    writeln!(out)?;
    Ok(confirmed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn welcome_waits_for_enter() {
        let mut out = Vec::new();
        assert!(welcome_with(&mut "\n".as_bytes(), &mut out).unwrap());
        assert!(String::from_utf8(out).unwrap().contains("Welcome to pomo"));
        assert!(!welcome_with(&mut "".as_bytes(), &mut Vec::new()).unwrap());
    }

    #[test]
    fn texts_are_plain_and_fit_80_columns() {
        for text in [GUIDE, WELCOME] {
            for line in text.lines() {
                assert!(line.chars().count() <= 80, "too long: {line}");
                assert!(line.is_ascii(), "non-ASCII: {line}");
            }
        }
    }
}
