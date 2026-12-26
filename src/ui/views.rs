//! The two timer views (big digits, progress bar) and the run's history table.

use ratatui::{
    Frame,
    layout::{Alignment, Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph, Row, Table},
};

use super::digits::time_rows;
use super::faint;
use crate::theme;
use crate::timer::{Outcome, Phase, TimerState, TimerStatus};

// ── Colours ─────────────────────────────────────────────────────────────────

fn phase_color(phase: Phase) -> Color {
    match phase {
        Phase::Work => theme::WORK,
        Phase::ShortBreak => theme::SHORT_BREAK,
        Phase::LongBreak => theme::LONG_BREAK,
    }
    .color()
}

fn status_fg(state: &TimerState) -> Color {
    match state.status() {
        TimerStatus::Paused => theme::PAUSED.color(),
        TimerStatus::WaitingToStart => theme::MUTED.color(),
        TimerStatus::Running => phase_color(state.phase()),
    }
}

/// The task line: the current task while working, the next one otherwise.
fn task_line(state: &TimerState) -> Line<'static> {
    let working = state.phase() == Phase::Work && state.status() != TimerStatus::WaitingToStart;
    match state.task() {
        Some(task) if working => Line::styled(
            format!("Task: {}", task.name),
            Style::default().fg(theme::TASK.color()),
        ),
        Some(task) => Line::styled(
            format!("Next: {}", task.name),
            Style::default().fg(theme::TASK.color()),
        ),
        None => Line::styled("No task, press t to pick one", faint()),
    }
}

/// The status line: a recent notice if there is one, else the timer state.
fn status_line(state: &TimerState, color: Color) -> Line<'static> {
    let mut spans = match state.notice() {
        Some(notice) => vec![Span::styled(
            notice.to_string(),
            Style::default().fg(theme::TASK.color()),
        )],
        None => vec![Span::styled(status_text(state), Style::default().fg(color))],
    };
    if state.muted() {
        spans.push(Span::styled("  [muted]", faint()));
    }
    Line::from(spans)
}

fn status_text(state: &TimerState) -> &'static str {
    match state.status() {
        TimerStatus::Paused => "PAUSED, press space to resume",
        TimerStatus::WaitingToStart => "Ready, press space to start",
        TimerStatus::Running => "",
    }
}

pub(super) fn draw_digits(frame: &mut Frame, state: &TimerState) {
    let color = status_fg(state);
    let [body, help_area] =
        Layout::vertical([Constraint::Min(0), Constraint::Length(2)]).areas(frame.area());

    // The title, digits and status form one block centred on the screen;
    // the history goes underneath if there is room.
    let digits = time_rows(&state.remaining_display(), body);
    let block = center_vertically(body, digits.len() as u16 + 5);
    let [title_area, task_area, _, digits_area, _, status_area] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(digits.len() as u16),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(block);

    let title = format!(
        "{}  (Pomodoro {}/{})",
        state.phase().label(),
        state.cycle_position(),
        state.config().long_break_every
    );
    frame.render_widget(
        Paragraph::new(Span::styled(
            title,
            Style::default().fg(color).add_modifier(Modifier::BOLD),
        ))
        .alignment(Alignment::Center),
        title_area,
    );
    frame.render_widget(
        Paragraph::new(task_line(state)).alignment(Alignment::Center),
        task_area,
    );

    let digit_lines: Vec<Line> = digits
        .into_iter()
        .map(|row| Line::styled(row, Style::default().fg(color)))
        .collect();
    frame.render_widget(
        Paragraph::new(digit_lines).alignment(Alignment::Center),
        digits_area,
    );

    frame.render_widget(
        Paragraph::new(status_line(state, color)).alignment(Alignment::Center),
        status_area,
    );

    let history_top = block.bottom() + 1;
    if body.bottom() >= history_top + 3 {
        let history = Rect {
            y: history_top,
            height: body.bottom() - history_top,
            ..body
        };
        draw_history(frame, state, history);
    }

    let mute_label = if state.muted() { "m unmute" } else { "m mute" };
    let help = Paragraph::new(vec![
        Line::styled(
            "space pause    d task done    t pick task    v bar",
            faint(),
        ),
        Line::styled(
            format!("1/5/0 +1/5/10m    b break    w work    r restart    {mute_label}    q quit"),
            faint(),
        ),
    ])
    .alignment(Alignment::Center);
    frame.render_widget(help, help_area);
}

pub(super) fn draw_progress_bar(frame: &mut Frame, state: &TimerState) {
    let area = frame.area();
    let color = status_fg(state);

    // Full-screen bar like cli-pomodoro: 5 rows, with time and labels below,
    // the whole group centred vertically.
    let group = center_vertically(area, 5 + 1 + 3);
    let [bar_area, _, label_area] = Layout::vertical([
        Constraint::Length(5),
        Constraint::Length(1),
        Constraint::Length(3),
    ])
    .areas(group);

    // █ for filled and ░ for empty, with 1/8-cell precision via the
    // eighth blocks (▏▎▍▌▋▊▉)
    let bar_width = (area.width as usize).saturating_sub(4).min(60);
    let progress = state.progress().clamp(0.0, 1.0);
    let eighths = (progress * bar_width as f64 * 8.0) as usize;
    let full_cells = eighths / 8;
    let partial = eighths % 8;
    let eighth_chars = ["", "▏", "▎", "▍", "▌", "▋", "▊", "▉"];
    let filled = "█".repeat(full_cells) + eighth_chars[partial];
    let empty_cells = bar_width - full_cells - usize::from(partial > 0);
    let empty = "░".repeat(empty_cells);

    let bar_lines: Vec<Line> = (0..5)
        .map(|_| {
            Line::from(vec![
                Span::styled(filled.clone(), Style::default().fg(color)),
                Span::styled(empty.clone(), faint()),
            ])
        })
        .collect();
    frame.render_widget(
        Paragraph::new(bar_lines).alignment(Alignment::Center),
        bar_area,
    );

    let label = format!(
        "{}    {}  {}/{}",
        state.remaining_display(),
        state.phase().label(),
        state.cycle_position(),
        state.config().long_break_every
    );
    let mut lines = vec![Line::styled(
        label,
        Style::default().fg(color).add_modifier(Modifier::BOLD),
    )];
    lines.push(task_line(state));
    lines.push(match (state.notice(), state.status()) {
        (Some(_), _) | (None, TimerStatus::Paused | TimerStatus::WaitingToStart) => {
            status_line(state, color)
        }
        (None, TimerStatus::Running) => {
            Line::styled("v digits    space pause    d task done    q quit", faint())
        }
    });
    frame.render_widget(
        Paragraph::new(lines).alignment(Alignment::Center),
        label_area,
    );
}

// ── History table in digit view ─────────────────────────────────────────────

fn draw_history(frame: &mut Frame, state: &TimerState, area: Rect) {
    let block = Block::default()
        .title(" History ")
        .borders(Borders::TOP)
        .border_style(faint());

    if state.segments().is_empty() {
        let empty = Paragraph::new(Line::styled("Nothing logged yet", faint()))
            .alignment(Alignment::Center)
            .block(block);
        frame.render_widget(empty, area);
        return;
    }

    // Number the pomodoros only, so "#2" is the second pomodoro, not a break
    let mut pomodoros = 0;
    let numbers: Vec<String> = state
        .segments()
        .iter()
        .map(|seg| {
            if seg.phase == Phase::Work {
                pomodoros += 1;
                format!("#{pomodoros}")
            } else {
                String::new()
            }
        })
        .collect();

    let rows: Vec<Row> = state
        .segments()
        .iter()
        .zip(numbers)
        .rev()
        .take(area.height.saturating_sub(2) as usize)
        .map(|(seg, number)| {
            // Interrupted segments are dimmed so they don't read as pomodoros
            let (label, color) = match seg.outcome {
                Outcome::Completed => ("", phase_color(seg.phase)),
                Outcome::FinishedEarly { .. } => ("done early", phase_color(seg.phase)),
                Outcome::Interrupted => ("skipped", theme::FAINT.color()),
            };
            let mins = seg.elapsed.as_secs() / 60;
            let secs = seg.elapsed.as_secs() % 60;
            Row::new(vec![
                number,
                format!("{:02}:{:02}", mins, secs),
                seg.phase.label().to_string(),
                label.to_string(),
                seg.task
                    .as_ref()
                    .map(|t| t.name.clone())
                    .unwrap_or_default(),
            ])
            .style(Style::default().fg(color))
        })
        .collect();

    let table = Table::new(
        rows,
        [
            Constraint::Length(4),
            Constraint::Length(6),
            Constraint::Length(12),
            Constraint::Length(11),
            Constraint::Min(10),
        ],
    )
    .block(block);
    frame.render_widget(table, area);
}

// ── Helpers ─────────────────────────────────────────────────────────────────

/// A `height`-row strip centred vertically in `area` (all of it if too small).
fn center_vertically(area: Rect, height: u16) -> Rect {
    if area.height <= height {
        return area;
    }
    Rect {
        y: area.y + (area.height - height) / 2,
        height,
        ..area
    }
}
