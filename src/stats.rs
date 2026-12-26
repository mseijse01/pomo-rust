use chrono::{Days, Local, NaiveDate};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::io::IsTerminal;

use crate::history::{self, SessionRecord};
use crate::names::{self, Match};
use crate::tasks::{self, Task, TaskStore};
use crate::theme;

/// Focus and break minutes over a set of history rows.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Totals {
    pub focus: f64,
    pub brk: f64,
    /// Work rows that count as pomodoros (see `SessionRecord::is_pomodoro`)
    pub pomodoros: usize,
}

impl Totals {
    // Folding from 0.0 also avoids sum()'s -0.0 for no rows, which prints as "-0"
    fn of<'a>(rows: impl Iterator<Item = &'a SessionRecord>) -> Self {
        rows.fold(Self::default(), |mut t, r| {
            t.focus += r.focus_min;
            t.brk += r.break_min;
            if r.focus_min > 0.0 && r.is_pomodoro() {
                t.pomodoros += 1;
            }
            t
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Day {
    pub date: NaiveDate,
    pub focus: f64,
    pub brk: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Records {
    pub avg_per_day: f64,
    /// Average focus of a pomodoro; None if no row counts as one
    pub avg_per_pomodoro: Option<f64>,
    pub best_day: NaiveDate,
    pub best_day_focus: f64,
    pub longest: f64,
    /// Start hour with the most focus, and those minutes
    pub peak_hour: Option<(u32, f64)>,
    /// Percent of focus in morning, afternoon, evening, night
    pub time_split: Option<[f64; 4]>,
}

/// Everything `pomo stats` shows, computed for a given day.
#[derive(Debug, Clone, PartialEq)]
pub struct Summary {
    pub today: Totals,
    pub week: Totals,
    pub all: Totals,
    pub current_streak: u32,
    pub best_streak: u32,
    /// Oldest first, ending today
    pub last_7_days: Vec<Day>,
    /// None when there is no focus time at all
    pub records: Option<Records>,
}

pub fn summarize(rows: &[&SessionRecord], today: NaiveDate) -> Summary {
    let on = |date: NaiveDate| Totals::of(rows.iter().copied().filter(move |r| r.date == date));
    let week_start = today - Days::new(6);
    let all = Totals::of(rows.iter().copied());
    let active: BTreeSet<NaiveDate> = rows
        .iter()
        .filter(|r| r.focus_min > 0.0)
        .map(|r| r.date)
        .collect();
    let (current_streak, best_streak) = streaks(&active, today);

    Summary {
        today: on(today),
        week: Totals::of(
            rows.iter()
                .copied()
                .filter(|r| r.date >= week_start && r.date <= today),
        ),
        all,
        current_streak,
        best_streak,
        last_7_days: (0..7)
            .rev()
            .map(|back| {
                let date = today - Days::new(back);
                let t = on(date);
                Day {
                    date,
                    focus: t.focus,
                    brk: t.brk,
                }
            })
            .collect(),
        records: records(rows, &active, all),
    }
}

/// (current, best) runs of consecutive days with focus. The current streak
/// is still alive if the last active day is today or yesterday.
fn streaks(active: &BTreeSet<NaiveDate>, today: NaiveDate) -> (u32, u32) {
    let (mut best, mut run) = (0, 0);
    let mut prev: Option<NaiveDate> = None;
    for &day in active {
        run = match prev {
            Some(p) if (day - p).num_days() == 1 => run + 1,
            _ => 1,
        };
        best = best.max(run);
        prev = Some(day);
    }
    let current = match prev {
        Some(last) if (0..=1).contains(&(today - last).num_days()) => run,
        _ => 0,
    };
    (current, best)
}

fn records(rows: &[&SessionRecord], active: &BTreeSet<NaiveDate>, all: Totals) -> Option<Records> {
    let focus_rows: Vec<&SessionRecord> =
        rows.iter().copied().filter(|r| r.focus_min > 0.0).collect();
    if focus_rows.is_empty() {
        return None;
    }

    let mut by_day: BTreeMap<NaiveDate, f64> = BTreeMap::new();
    let mut by_hour: BTreeMap<u32, f64> = BTreeMap::new();
    let mut split = [0.0; 4];
    for r in &focus_rows {
        *by_day.entry(r.date).or_default() += r.focus_min;
        if let Some(hour) = r.start_hour() {
            *by_hour.entry(hour).or_default() += r.focus_min;
            split[part_of_day(hour)] += r.focus_min;
        }
    }
    let (best_day, best_day_focus) = largest(&by_day)?;
    let timed = split.iter().fold(0.0, |acc, m| acc + m);

    Some(Records {
        avg_per_day: all.focus / active.len() as f64,
        avg_per_pomodoro: {
            let (sum, count) = focus_rows
                .iter()
                .filter(|r| r.is_pomodoro())
                .fold((0.0, 0), |(sum, n), r| (sum + r.focus_min, n + 1));
            (count > 0).then_some(sum / count as f64)
        },
        best_day,
        best_day_focus,
        longest: focus_rows.iter().map(|r| r.focus_min).fold(0.0, f64::max),
        peak_hour: largest(&by_hour),
        time_split: (timed > 0.0).then(|| split.map(|m| m * 100.0 / timed)),
    })
}

/// Entry with the largest value; the smallest key wins ties.
fn largest<K: Copy>(map: &BTreeMap<K, f64>) -> Option<(K, f64)> {
    map.iter().fold(None, |best, (&k, &v)| match best {
        Some((_, b)) if b >= v => best,
        _ => Some((k, v)),
    })
}

/// Index into the time split: morning 5-11, afternoon 12-16, evening 17-21, night.
fn part_of_day(hour: u32) -> usize {
    match hour {
        5..=11 => 0,
        12..=16 => 1,
        17..=21 => 2,
        _ => 3,
    }
}

/// Tasks marked done: today, in the last 7 days, and ever. Tasks finished
/// before completion dates were recorded only count in `all`.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct TaskTotals {
    pub today: usize,
    pub week: usize,
    pub all: usize,
}

pub fn task_totals(tasks: &[Task], today: NaiveDate) -> TaskTotals {
    let week_start = today - Days::new(6);
    tasks
        .iter()
        .filter(|t| t.done)
        .fold(TaskTotals::default(), |mut t, task| {
            t.all += 1;
            if let Some(day) = task.completed_on {
                t.today += usize::from(day == today);
                t.week += usize::from(day >= week_start && day <= today);
            }
            t
        })
}

/// Rows for `stats --task`, matched against task names in history with the
/// same rule the timer uses. Ok(None) if nothing matches.
pub fn filter_by_task<'a>(
    records: &'a [SessionRecord],
    query: &str,
) -> anyhow::Result<Option<(&'a str, Vec<&'a SessionRecord>)>> {
    let names: BTreeSet<&str> = records
        .iter()
        .map(|r| r.task.as_str())
        .filter(|t| !t.is_empty())
        .collect();
    match names::resolve(names.iter().map(|n| (*n, *n)), query) {
        Match::Found(name) => Ok(Some((
            name,
            records.iter().filter(|r| r.task == name).collect(),
        ))),
        Match::None => Ok(None),
        Match::Ambiguous(found) => anyhow::bail!(
            "\"{query}\" matches several tasks in history: {}. Use more of the name.",
            found.join(", ")
        ),
    }
}

pub fn print_stats(task_filter: Option<&str>) -> anyhow::Result<()> {
    let history = history::load_history()?;
    if let Some(warning) = history.warning() {
        eprintln!("{warning}");
    }
    if history.records.is_empty() {
        println!("No pomodoros logged yet. Start one with: pomo   (new here? try: pomo guide)");
        return Ok(());
    }

    let (label, rows) = match task_filter {
        None => (None, history.records.iter().collect::<Vec<_>>()),
        Some(query) => match filter_by_task(&history.records, query)? {
            Some((name, rows)) => (Some(name), rows),
            None => {
                println!("No pomodoros found for task \"{query}\".");
                return Ok(());
            }
        },
    };

    let today = Local::now().date_naive();
    let summary = summarize(&rows, today);
    // Task counts only make sense for the whole history, not one task
    let task_counts = match label {
        Some(_) => None,
        None => match TaskStore::load(&tasks::tasks_path()) {
            Ok(store) if !store.tasks.is_empty() => Some(task_totals(&store.tasks, today)),
            Ok(_) => None,
            Err(e) => {
                eprintln!("warning: task counts left out: {e:#}");
                None
            }
        },
    };
    let recent: Vec<&SessionRecord> = rows.iter().rev().take(5).copied().collect();
    let color = std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none();
    print!("{}", render(&summary, task_counts, &recent, label, color)?);
    println!(
        "{}\n",
        Paint(color).wrap(
            &theme::FAINT.ansi(),
            &format!("History file: {}", history::history_path().display())
        )
    );
    Ok(())
}

/// "1 pomodoro", "3 pomodoros"
fn plural(n: usize, word: &str) -> String {
    if n == 1 {
        format!("1 {word}")
    } else {
        format!("{n} {word}s")
    }
}

/// ANSI colouring that can be switched off (pipes, NO_COLOR).
struct Paint(bool);

impl Paint {
    fn heading(&self, title: &str) -> String {
        self.wrap(&theme::LONG_BREAK.ansi(), &format!("--- {title} ---"))
    }

    fn wrap(&self, code: &str, text: &str) -> String {
        if self.0 {
            format!("\x1b[{code}m{text}\x1b[0m")
        } else {
            text.to_string()
        }
    }
}

fn render(
    s: &Summary,
    task_counts: Option<TaskTotals>,
    recent: &[&SessionRecord],
    task: Option<&str>,
    color: bool,
) -> Result<String, std::fmt::Error> {
    let p = Paint(color);
    let mut out = String::new();
    render_totals(&mut out, s, task_counts, task, &p)?;
    render_balance(&mut out, s.all, &p)?;
    render_week(&mut out, &s.last_7_days, &p)?;
    if let Some(r) = &s.records {
        render_records(&mut out, r, &p)?;
    }
    writeln!(out)?;
    writeln!(out, "{}", p.heading("Recent Entries"))?;
    out.push_str(&entries_table(recent));
    writeln!(out)?;
    Ok(out)
}

type Section = Result<(), std::fmt::Error>;

/// Title, today / 7 days / all time, streaks and tasks done.
fn render_totals(
    out: &mut String,
    s: &Summary,
    task_counts: Option<TaskTotals>,
    task: Option<&str>,
    p: &Paint,
) -> Section {
    writeln!(out)?;
    writeln!(out, "================ POMODORO ANALYTICS ================")?;
    if let Some(task) = task {
        writeln!(out, "  (task: {task})")?;
    }
    writeln!(
        out,
        "Today:      {:>5.1}m focus | {:>4.1}m break ({})",
        s.today.focus,
        s.today.brk,
        plural(s.today.pomodoros, "pomodoro")
    )?;
    for (label, t) in [("Last 7d:", s.week), ("All-Time:", s.all)] {
        writeln!(
            out,
            "{label:<11} {:>5.1}m focus | {:>4.1}m break ({:.1} hrs, {})",
            t.focus,
            t.brk,
            t.focus / 60.0,
            plural(t.pomodoros, "pomodoro")
        )?;
    }
    writeln!(
        out,
        "{}",
        p.wrap(
            &theme::SHORT_BREAK.ansi(),
            &format!(
                "Streaks:    {}d current | {}d best record",
                s.current_streak, s.best_streak
            )
        )
    )?;
    if let Some(t) = task_counts {
        writeln!(
            out,
            "{}",
            p.wrap(
                &theme::TASK.ansi(),
                &format!(
                    "Tasks done: {} today | {} last 7d | {} all-time",
                    t.today, t.week, t.all
                )
            )
        )?;
    }
    Ok(())
}

/// All-time focus vs. break bar and ratio; nothing if nothing is logged.
fn render_balance(out: &mut String, all: Totals, p: &Paint) -> Section {
    let total = all.focus + all.brk;
    if total <= 0.0 {
        return Ok(());
    }
    writeln!(out)?;
    writeln!(out, "{}", p.heading("Focus vs. Break Balance"))?;
    let focus_pct = all.focus / total * 100.0;
    let filled = ((focus_pct / 100.0 * 24.0).round() as usize).min(24);
    let bar: String = "█".repeat(filled) + &"░".repeat(24 - filled);
    let ratio = if all.brk > 0.0 {
        format!("{:.1} : 1", all.focus / all.brk)
    } else {
        "All Focus (no breaks logged)".to_string()
    };
    writeln!(
        out,
        "{}",
        p.wrap(
            &theme::PAUSED.ansi(),
            &format!(
                "[{bar}] {focus_pct:.1}% Focus / {:.1}% Break",
                100.0 - focus_pct
            )
        )
    )?;
    writeln!(
        out,
        "Ratio:      {ratio}  (Standard 25/5 Pomodoro = 5.0 : 1)"
    )
}

/// One bar per day, scaled to the best of the 7.
fn render_week(out: &mut String, days: &[Day], p: &Paint) -> Section {
    writeln!(out)?;
    writeln!(out, "{}", p.heading("Last 7 Days (Focus)"))?;
    let max_day = days.iter().map(|d| d.focus).fold(1.0_f64, f64::max);
    for day in days {
        let visual = if day.focus > 0.0 {
            let len = ((day.focus / max_day) * 20.0).round() as usize;
            "▇".repeat(len.max(1))
        } else {
            "-".to_string()
        };
        writeln!(
            out,
            "{} | {visual:<20} {:>5.0}m focus (+{:.0}m break)",
            day.date.format("%a %m-%d"),
            day.focus,
            day.brk
        )?;
    }
    Ok(())
}

fn render_records(out: &mut String, r: &Records, p: &Paint) -> Section {
    writeln!(out)?;
    writeln!(out, "{}", p.heading("Deep Stats & Records"))?;
    writeln!(
        out,
        "Averages:   {:.1}m / active day | {}",
        r.avg_per_day,
        match r.avg_per_pomodoro {
            Some(avg) => format!("{avg:.1}m / pomodoro"),
            None => "no full pomodoros yet".to_string(),
        }
    )?;
    writeln!(
        out,
        "Records:    Best day {} ({:.0}m) | Longest focus {:.0}m",
        r.best_day, r.best_day_focus, r.longest
    )?;
    if let Some((hour, minutes)) = r.peak_hour {
        writeln!(
            out,
            "Peak Hour:  {hour:02}:00 - {hour:02}:59 ({minutes:.0}m total focus)"
        )?;
    }
    if let Some([morning, afternoon, evening, night]) = r.time_split {
        writeln!(
            out,
            "Time Split: Morning {morning:.0}% | Afternoon {afternoon:.0}% | Evening {evening:.0}% | Night {night:.0}%"
        )?;
    }
    Ok(())
}

/// History rows as a table, in the order given. Shared by `pomo stats`
/// and `pomo history`.
pub fn entries_table(rows: &[&SessionRecord]) -> String {
    let mut out = format!(
        "{:<12} {:<6} {:<6} {:>7} {:>7}  Task\n{}\n",
        "Date",
        "Start",
        "End",
        "Focus",
        "Break",
        "-".repeat(60)
    );
    for r in rows {
        out += &format!(
            "{:<12} {:<6} {:<6} {:>6.1}m {:>6.1}m  {}\n",
            r.date.to_string(),
            r.start,
            r.end,
            r.focus_min,
            r.break_min,
            r.task
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const TODAY: &str = "2026-12-05";

    fn day(back: u64) -> NaiveDate {
        TODAY.parse::<NaiveDate>().unwrap() - Days::new(back)
    }

    fn work(back: u64, start: &str, minutes: f64, task: &str) -> SessionRecord {
        SessionRecord {
            date: day(back),
            start: start.to_string(),
            end: String::new(),
            minutes,
            focus_min: minutes,
            break_min: 0.0,
            task: task.to_string(),
            args: String::new(),
            pomodoro: Some(minutes >= 25.0),
        }
    }

    fn rest(back: u64, minutes: f64) -> SessionRecord {
        SessionRecord {
            focus_min: 0.0,
            break_min: minutes,
            ..work(back, "10:00", minutes, "")
        }
    }

    fn summary(rows: &[SessionRecord]) -> Summary {
        summarize(&rows.iter().collect::<Vec<_>>(), day(0))
    }

    #[test]
    fn totals_cover_today_week_and_all_time() {
        let s = summary(&[
            work(0, "09:00", 25.0, ""),
            rest(0, 5.0),
            work(6, "09:00", 50.0, ""),
            work(7, "09:00", 10.0, ""),
            work(400, "09:00", 1.0, ""),
        ]);
        assert_eq!(
            s.today,
            Totals {
                focus: 25.0,
                brk: 5.0,
                pomodoros: 1
            }
        );
        assert_eq!(s.week.focus, 75.0);
        assert_eq!(s.all.focus, 86.0);
        assert_eq!(s.last_7_days.len(), 7);
        assert_eq!(s.last_7_days[0].date, day(6));
        assert_eq!(s.last_7_days[0].focus, 50.0);
        assert_eq!(s.last_7_days[6].brk, 5.0);
    }

    #[test]
    fn empty_days_are_positive_zero() {
        let s = summary(&[work(3, "09:00", 25.0, "")]);
        assert!(s.today.focus.is_sign_positive());
        assert!(s.last_7_days.iter().all(|d| d.brk.is_sign_positive()));
    }

    #[test]
    fn streak_continues_through_yesterday() {
        // Active 1..=3 days ago and 6..=9 days ago, but not today
        let rows: Vec<_> = [1, 2, 3, 6, 7, 8, 9]
            .into_iter()
            .map(|b| work(b, "09:00", 25.0, ""))
            .collect();
        let s = summary(&rows);
        assert_eq!((s.current_streak, s.best_streak), (3, 4));
    }

    #[test]
    fn streak_breaks_after_a_missed_day() {
        let s = summary(&[work(2, "09:00", 25.0, ""), work(3, "09:00", 25.0, "")]);
        assert_eq!((s.current_streak, s.best_streak), (0, 2));
    }

    #[test]
    fn break_only_days_do_not_count_as_active() {
        let s = summary(&[rest(0, 5.0)]);
        assert_eq!((s.current_streak, s.best_streak), (0, 0));
        assert!(s.records.is_none());
    }

    #[test]
    fn records_pick_best_day_peak_hour_and_split() {
        let s = summary(&[
            work(0, "09:00", 25.0, ""),
            work(0, "14:30", 50.0, ""),
            work(1, "14:00", 25.0, ""),
            work(1, "23:00", 25.0, ""),
        ]);
        let r = s.records.unwrap();
        assert_eq!(r.best_day, day(0));
        assert_eq!(r.best_day_focus, 75.0);
        assert_eq!(r.longest, 50.0);
        assert_eq!(r.peak_hour, Some((14, 75.0)));
        assert_eq!(r.avg_per_day, 62.5);
        assert_eq!(r.avg_per_pomodoro, Some(31.25));
        assert_eq!(r.time_split, Some([20.0, 60.0, 0.0, 20.0]));
    }

    #[test]
    fn ties_go_to_the_earliest_day_and_hour() {
        let r = summary(&[work(1, "15:00", 25.0, ""), work(0, "09:00", 25.0, "")])
            .records
            .unwrap();
        assert_eq!(r.best_day, day(1));
        assert_eq!(r.peak_hour, Some((9, 25.0)));
    }

    #[test]
    fn unreadable_start_times_are_left_out_of_hour_stats() {
        let r = summary(&[work(0, "", 25.0, ""), work(0, "é", 10.0, "")])
            .records
            .unwrap();
        assert_eq!(r.peak_hour, None);
        assert_eq!(r.time_split, None);
        assert_eq!(r.longest, 25.0);
    }

    #[test]
    fn task_filter_uses_the_shared_matching_rule() {
        let rows = [
            work(0, "09:00", 25.0, "Write docs"),
            work(0, "10:00", 25.0, "Write docs for API"),
            work(0, "11:00", 25.0, "Email"),
            rest(0, 5.0),
        ];
        let (name, found) = filter_by_task(&rows, "write docs").unwrap().unwrap();
        assert_eq!((name, found.len()), ("Write docs", 1));
        let (name, _) = filter_by_task(&rows, "mail").unwrap().unwrap();
        assert_eq!(name, "Email");
        assert!(filter_by_task(&rows, "nothing").unwrap().is_none());
        let err = filter_by_task(&rows, "docs").unwrap_err().to_string();
        assert!(err.contains("Write docs, Write docs for API"), "{err}");
    }

    #[test]
    fn plain_render_has_no_colour_codes_or_negative_zeros() {
        let rows = [work(3, "09:00", 25.0, "Email")];
        let s = summary(&rows);
        let text = render(&s, None, &[&rows[0]], Some("Email"), false).unwrap();
        assert!(!text.contains('\x1b'));
        // Dates contain "-0", so look for the minute values specifically
        assert!(!text.contains(" -0m") && !text.contains("+-0m"), "{text}");
        assert!(text.contains("(task: Email)"));
        assert!(text.contains("Today:        0.0m focus"));
        assert!(text.contains("Streaks:    0d current | 1d best record"));
    }

    #[test]
    fn coloured_render_wraps_headings() {
        let s = summary(&[work(0, "09:00", 25.0, "")]);
        let text = render(&s, None, &[], None, true).unwrap();
        assert!(text.contains("\x1b[38;5;153m--- Last 7 Days (Focus) ---\x1b[0m"));
    }

    #[test]
    fn task_totals_use_completion_dates() {
        let task = |done: bool, completed_on: Option<NaiveDate>| Task {
            id: 1,
            description: "t".into(),
            estimate: None,
            actual: 0,
            done,
            created: String::new(),
            completed_on,
        };
        let tasks = [
            task(true, Some(day(0))),
            task(true, Some(day(6))),
            task(true, Some(day(7))),
            task(true, None),
            task(false, None),
        ];
        assert_eq!(
            task_totals(&tasks, day(0)),
            TaskTotals {
                today: 1,
                week: 2,
                all: 4
            }
        );
    }

    #[test]
    fn only_rows_that_count_are_pomodoros() {
        let mut interrupted = work(0, "09:00", 30.0, "");
        interrupted.pomodoro = Some(false);
        let mut old_short = work(0, "10:00", 10.0, "");
        old_short.pomodoro = None;
        let mut old_full = work(0, "11:00", 25.0, "");
        old_full.pomodoro = None;
        let s = summary(&[interrupted, old_short, old_full, rest(0, 5.0)]);
        assert_eq!(s.today.pomodoros, 1);
        assert_eq!(s.today.focus, 65.0);
        assert_eq!(s.records.unwrap().avg_per_pomodoro, Some(25.0));
    }

    #[test]
    fn render_shows_task_counts_and_pomodoro_wording() {
        let rows = [work(0, "09:00", 25.0, "Email")];
        let s = summary(&rows);
        let counts = TaskTotals {
            today: 1,
            week: 2,
            all: 3,
        };
        let text = render(&s, Some(counts), &[], None, false).unwrap();
        assert!(text.contains("(1 pomodoro)"), "{text}");
        assert!(text.contains("Tasks done: 1 today | 2 last 7d | 3 all-time"));
        assert!(!text.to_lowercase().contains("session"), "{text}");
    }
}
