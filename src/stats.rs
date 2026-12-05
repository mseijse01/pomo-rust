use chrono::{Local, NaiveDate};
use std::collections::HashMap;

use crate::history::{self, SessionRecord};

/// Fold with this instead of `sum()`: an empty f64 sum is -0.0, which prints as "-0".
fn add(acc: f64, x: f64) -> f64 {
    acc + x
}

pub fn print_stats(task_filter: Option<&str>) -> anyhow::Result<()> {
    let all_rows = history::load_history()?;
    if all_rows.is_empty() {
        println!("No sessions logged yet. Run 'pomo' for at least 1 minute first.");
        return Ok(());
    }

    let rows: Vec<&SessionRecord> = if let Some(filter) = task_filter {
        let f = filter.to_lowercase();
        all_rows
            .iter()
            .filter(|r| r.task.to_lowercase().contains(&f))
            .collect()
    } else {
        all_rows.iter().collect()
    };

    if rows.is_empty() {
        println!("No sessions found for task filter: {:?}", task_filter);
        return Ok(());
    }

    let today_str = Local::now().format("%Y-%m-%d").to_string();
    let week_cutoff = (Local::now() - chrono::Duration::days(6))
        .format("%Y-%m-%d")
        .to_string();

    let today_rows: Vec<&&SessionRecord> = rows.iter().filter(|r| r.date == today_str).collect();
    let week_rows: Vec<&&SessionRecord> = rows
        .iter()
        .filter(|r| r.date.as_str() >= week_cutoff.as_str())
        .collect();

    let today_focus: f64 = today_rows.iter().map(|r| r.focus_min).fold(0.0, add);
    let today_break: f64 = today_rows.iter().map(|r| r.break_min).fold(0.0, add);
    let week_focus: f64 = week_rows.iter().map(|r| r.focus_min).fold(0.0, add);
    let week_break: f64 = week_rows.iter().map(|r| r.break_min).fold(0.0, add);
    let all_focus: f64 = rows.iter().map(|r| r.focus_min).fold(0.0, add);
    let all_break: f64 = rows.iter().map(|r| r.break_min).fold(0.0, add);
    let all_total = all_focus + all_break;

    // ── Streaks ──
    let mut active_dates: Vec<NaiveDate> = rows
        .iter()
        .filter(|r| r.focus_min > 0.0)
        .filter_map(|r| NaiveDate::parse_from_str(&r.date, "%Y-%m-%d").ok())
        .collect();
    active_dates.sort();
    active_dates.dedup();

    let (mut best_streak, mut run) = (0u32, 0u32);
    let mut prev_date: Option<NaiveDate> = None;
    for &d in &active_dates {
        if let Some(prev) = prev_date {
            if (d - prev).num_days() == 1 {
                run += 1;
            } else {
                run = 1;
            }
        } else {
            run = 1;
        }
        if run > best_streak {
            best_streak = run;
        }
        prev_date = Some(d);
    }

    let cur_streak = if let Some(&last) = active_dates.last() {
        let today = Local::now().date_naive();
        if (today - last).num_days() <= 1 {
            run
        } else {
            0
        }
    } else {
        0
    };

    // ── Print ──
    let fill = '\u{2588}';
    let empty = '\u{2591}';
    let bar_ch = '\u{2587}';

    println!();
    println!("================ POMODORO ANALYTICS ================");
    if let Some(f) = task_filter {
        println!("  (filtered: {f})");
    }
    println!(
        "Today:      {:>5.1}m focus | {:>4.1}m break ({} sessions)",
        today_focus,
        today_break,
        today_rows.len()
    );
    println!(
        "Last 7d:    {:>5.1}m focus | {:>4.1}m break ({:.1} hrs focus)",
        week_focus,
        week_break,
        week_focus / 60.0
    );
    println!(
        "All-Time:   {:>5.1}m focus | {:>4.1}m break ({:.1} hrs focus)",
        all_focus,
        all_break,
        all_focus / 60.0
    );
    println!(
        "\x1b[32mStreaks:    {}d current | {}d best record\x1b[0m",
        cur_streak, best_streak
    );

    // ── Focus vs Break Balance ──
    println!();
    println!("\x1b[36m--- Focus vs. Break Balance ---\x1b[0m");
    if all_total > 0.0 {
        let focus_pct = (all_focus / all_total) * 100.0;
        let break_pct = (all_break / all_total) * 100.0;
        let filled = ((focus_pct / 100.0) * 24.0).round() as usize;
        let bar: String = std::iter::repeat_n(fill, filled)
            .chain(std::iter::repeat_n(empty, 24 - filled))
            .collect();
        let ratio_str = if all_break > 0.0 {
            format!("{:.1} : 1", all_focus / all_break)
        } else {
            "All Focus (no breaks logged)".to_string()
        };
        println!("\x1b[33m[{bar}] {focus_pct:.1}% Focus / {break_pct:.1}% Break\x1b[0m");
        println!("Ratio:      {ratio_str}  (Standard 25/5 Pomodoro = 5.0 : 1)");
    }

    // ── 7-Day Focus Bar Chart ──
    println!();
    println!("\x1b[36m--- Last 7 Days (Focus) ---\x1b[0m");

    let mut daily: Vec<(String, f64, f64)> = Vec::new();
    for d in (0..7).rev() {
        let dt = Local::now().date_naive() - chrono::Duration::days(d);
        let ds = dt.format("%Y-%m-%d").to_string();
        let label = dt.format("%a %m-%d").to_string();
        let f_sum: f64 = rows
            .iter()
            .filter(|r| r.date == ds)
            .map(|r| r.focus_min)
            .fold(0.0, add);
        let b_sum: f64 = rows
            .iter()
            .filter(|r| r.date == ds)
            .map(|r| r.break_min)
            .fold(0.0, add);
        daily.push((label, f_sum, b_sum));
    }
    let max_day = daily
        .iter()
        .map(|(_, f, _)| *f)
        .fold(0.0_f64, f64::max)
        .max(1.0);

    for (label, focus, brk) in &daily {
        let len = ((focus / max_day) * 20.0).round() as usize;
        let visual = if *focus > 0.0 {
            std::iter::repeat_n(bar_ch, len.max(1)).collect::<String>()
        } else {
            "-".to_string()
        };
        println!(
            "{label} | {visual:<20} {:>5.0}m focus (+{:.0}m break)",
            focus, brk
        );
    }

    // ── Deep Stats & Records ──
    println!();
    println!("\x1b[36m--- Deep Stats & Records ---\x1b[0m");

    let focus_rows: Vec<&&SessionRecord> = rows.iter().filter(|r| r.focus_min > 0.0).collect();
    if !focus_rows.is_empty() {
        let active_days = active_dates.len().max(1);
        let avg_per_day = all_focus / active_days as f64;
        let avg_per_sess = all_focus / focus_rows.len() as f64;
        let longest = focus_rows
            .iter()
            .map(|r| r.focus_min)
            .fold(0.0_f64, f64::max);

        // Best day
        let mut day_sums: HashMap<&str, f64> = HashMap::new();
        for r in &focus_rows {
            *day_sums.entry(r.date.as_str()).or_default() += r.focus_min;
        }
        let (best_day, best_day_sum) = day_sums
            .iter()
            .max_by(|a, b| a.1.partial_cmp(b.1).unwrap())
            .unwrap();

        // Peak hour
        let mut hour_sums: HashMap<&str, f64> = HashMap::new();
        for r in &focus_rows {
            if r.start.len() >= 2 {
                let hh = &r.start[..2];
                *hour_sums.entry(hh).or_default() += r.focus_min;
            }
        }
        let (peak_hour, peak_sum) = hour_sums
            .iter()
            .max_by(|a, b| a.1.partial_cmp(b.1).unwrap())
            .unwrap_or((&"??", &0.0));

        // Time of day split
        let (mut morning, mut afternoon, mut evening, mut night) = (0.0, 0.0, 0.0, 0.0);
        for r in &focus_rows {
            if let Ok(hr) = r.start[..2].parse::<u32>() {
                let fm = r.focus_min;
                match hr {
                    5..=11 => morning += fm,
                    12..=16 => afternoon += fm,
                    17..=21 => evening += fm,
                    _ => night += fm,
                }
            }
        }

        println!("Averages:   {avg_per_day:.1}m / active day | {avg_per_sess:.1}m / session");
        println!(
            "Records:    Best day {best_day} ({best_day_sum:.0}m) | Longest session {longest:.0}m"
        );
        println!("Peak Hour:  {peak_hour}:00 - {peak_hour}:59 ({peak_sum:.0}m total focus)");
        if all_focus > 0.0 {
            println!(
                "Time Split: Morning {:.0}% | Afternoon {:.0}% | Evening {:.0}% | Night {:.0}%",
                (morning / all_focus) * 100.0,
                (afternoon / all_focus) * 100.0,
                (evening / all_focus) * 100.0,
                (night / all_focus) * 100.0
            );
        }
    }

    // ── Recent Sessions ──
    println!();
    println!("\x1b[36m--- Recent Sessions ---\x1b[0m");
    println!(
        "{:<12} {:<6} {:<6} {:>7} {:>7}  Task",
        "Date", "Start", "End", "Focus", "Break"
    );
    for r in rows.iter().rev().take(5) {
        println!(
            "{:<12} {:<6} {:<6} {:>5.1}m {:>5.1}m  {}",
            r.date, r.start, r.end, r.focus_min, r.break_min, r.task
        );
    }
    println!();

    Ok(())
}
