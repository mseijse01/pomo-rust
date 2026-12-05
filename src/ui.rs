use ratatui::{
    Frame,
    layout::{Alignment, Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph, Row, Table},
};

use crate::timer::{Phase, TimerState, TimerStatus, ViewMode};

// ── Big digit font (5 rows high, 5 cols wide) ──────────────────────────────
// Matches cli-pomodoro's FONT table exactly: digits are 5 cells wide,
// colon is 3 cells wide.

const DIGIT_HEIGHT: usize = 5;

fn digit_lines(ch: char) -> [&'static str; 5] {
    match ch {
        '0' => ["█████", "█   █", "█   █", "█   █", "█████"],
        '1' => ["    █", "    █", "    █", "    █", "    █"],
        '2' => ["█████", "    █", "█████", "█    ", "█████"],
        '3' => ["█████", "    █", "█████", "    █", "█████"],
        '4' => ["█   █", "█   █", "█████", "    █", "    █"],
        '5' => ["█████", "█    ", "█████", "    █", "█████"],
        '6' => ["█████", "█    ", "█████", "█   █", "█████"],
        '7' => ["█████", "    █", "    █", "    █", "    █"],
        '8' => ["█████", "█   █", "█████", "█   █", "█████"],
        '9' => ["█████", "█   █", "█████", "    █", "█████"],
        ':' => ["   ", " █ ", "   ", " █ ", "   "],
        _ => ["     ", "     ", "     ", "     ", "     "],
    }
}

fn build_big_time(time_str: &str) -> Vec<String> {
    let chars: Vec<char> = time_str.chars().collect();
    let mut rows = vec![String::new(); DIGIT_HEIGHT];
    for (i, &ch) in chars.iter().enumerate() {
        let lines = digit_lines(ch);
        for (row_idx, line) in lines.iter().enumerate() {
            if i > 0 {
                rows[row_idx].push(' ');
            }
            rows[row_idx].push_str(line);
        }
    }
    rows
}

// ── Colors ──────────────────────────────────────────────────────────────────

fn phase_color(phase: Phase) -> Color {
    match phase {
        Phase::Work => Color::Red,
        Phase::ShortBreak => Color::Green,
        Phase::LongBreak => Color::Cyan,
    }
}

fn status_fg(state: &TimerState) -> Color {
    match state.status {
        TimerStatus::Paused => Color::Yellow,
        TimerStatus::WaitingToStart => Color::DarkGray,
        _ => phase_color(state.phase),
    }
}

// ── Main draw ───────────────────────────────────────────────────────────────

pub fn draw(frame: &mut Frame, state: &TimerState) {
    match state.view_mode {
        ViewMode::Digits => draw_digits(frame, state),
        ViewMode::ProgressBar => draw_progress_bar(frame, state),
    }
}

fn draw_digits(frame: &mut Frame, state: &TimerState) {
    let area = frame.area();
    let color = status_fg(state);

    // Vertical layout: header, big digits, spacer, history, help
    let chunks = Layout::vertical([
        Constraint::Length(3), // header
        Constraint::Length(7), // big digits (5 rows + padding)
        Constraint::Length(2), // status line
        Constraint::Min(3),    // session history
        Constraint::Length(2), // help bar
    ])
    .split(area);

    // ── Header ──
    let session_label = format!(
        "{}  (Pomodoro {}/{})",
        state.phase.label(),
        state.cycle_position(),
        state.config.long_break_every
    );
    let mut header_lines = vec![Line::from(Span::styled(
        session_label,
        Style::default().fg(color).add_modifier(Modifier::BOLD),
    ))];
    if let Some(ref task) = state.config.task {
        header_lines.push(Line::from(Span::styled(
            format!("Task: {task}"),
            Style::default().fg(Color::White),
        )));
    }
    let header = Paragraph::new(header_lines)
        .alignment(Alignment::Center)
        .block(
            Block::default()
                .borders(Borders::BOTTOM)
                .border_style(Style::default().fg(Color::DarkGray)),
        );
    frame.render_widget(header, chunks[0]);

    // ── Big digits ──
    let time_str = state.remaining_display();
    let big_lines = build_big_time(&time_str);
    let digit_text: Vec<Line> = big_lines
        .iter()
        .map(|row| Line::from(Span::styled(row.as_str(), Style::default().fg(color))))
        .collect();
    let digits = Paragraph::new(digit_text).alignment(Alignment::Center);
    let digit_area = centered_rect_vertical(chunks[1], DIGIT_HEIGHT as u16);
    frame.render_widget(digits, digit_area);

    // ── Status line ──
    let status_text = match state.status {
        TimerStatus::Paused => "⏸ PAUSED",
        TimerStatus::WaitingToStart => "Ready — press space to start",
        TimerStatus::Running => "Running",
    };
    let mut status_lines = vec![Line::from(Span::styled(
        status_text,
        Style::default().fg(match state.status {
            TimerStatus::Paused => Color::Yellow,
            TimerStatus::WaitingToStart => Color::DarkGray,
            TimerStatus::Running => Color::DarkGray,
        }),
    ))];
    if state.muted {
        status_lines[0].spans.push(Span::styled(
            "  [muted]",
            Style::default().fg(Color::DarkGray),
        ));
    }
    let status = Paragraph::new(status_lines).alignment(Alignment::Center);
    frame.render_widget(status, chunks[2]);

    // ── Session history ──
    draw_history(frame, state, chunks[3]);

    // ── Help bar ──
    let mute_label = if state.muted { "m unmute" } else { "m mute" };
    let help_style = Style::default().fg(Color::DarkGray);
    let help = Paragraph::new(vec![
        Line::from(Span::styled(
            "space pause    1/5/0 +1/5/10m    r restart    v bar",
            help_style,
        )),
        Line::from(Span::styled(
            format!("b break    w work    {mute_label}    q quit"),
            help_style,
        )),
    ])
    .alignment(Alignment::Center);
    frame.render_widget(help, chunks[4]);
}

fn draw_progress_bar(frame: &mut Frame, state: &TimerState) {
    let area = frame.area();
    let color = status_fg(state);
    let dim_color = Color::DarkGray;

    // The progress bar fills the full screen, same as cli-pomodoro:
    // 5 rows of solid bar, centered vertically, with time + label below.
    let chunks = Layout::vertical([
        Constraint::Min(1),    // top padding
        Constraint::Length(5), // progress bar (5 rows, matching digit height)
        Constraint::Length(1), // spacer
        Constraint::Length(3), // time + phase + status
        Constraint::Min(1),    // bottom padding
    ])
    .split(area);

    // ── 5-row progress bar using block chars ──
    // Uses █ for filled and ░ for empty, with 1/8-cell fractional fill
    // via Unicode eighth-blocks (▏▎▍▌▋▊▉), just like cli-pomodoro.
    let bar_width = (area.width as usize).saturating_sub(4).min(60);
    let progress = state.progress().clamp(0.0, 1.0);
    let eighths = (progress * bar_width as f64 * 8.0) as usize;
    let full_cells = eighths / 8;
    let partial = eighths % 8;

    let eighth_chars = ["", "▏", "▎", "▍", "▌", "▋", "▊", "▉"];
    let mut bar_str = String::new();
    for _ in 0..full_cells {
        bar_str.push('█');
    }
    bar_str.push_str(eighth_chars[partial]);
    let remaining = bar_width - full_cells - if partial > 0 { 1 } else { 0 };
    for _ in 0..remaining {
        bar_str.push('░');
    }

    // Render the same bar on all 5 rows
    let bar_lines: Vec<Line> = (0..5)
        .map(|_| {
            let mut spans = Vec::new();
            // Split the bar string into filled part (colored) and empty part (dim)
            let fill_chars = full_cells + if partial > 0 { 1 } else { 0 };
            let filled: String = bar_str.chars().take(fill_chars).collect();
            let empty: String = bar_str.chars().skip(fill_chars).collect();
            spans.push(Span::styled(filled, Style::default().fg(color)));
            spans.push(Span::styled(empty, Style::default().fg(dim_color)));
            Line::from(spans)
        })
        .collect();

    let bar = Paragraph::new(bar_lines).alignment(Alignment::Center);
    frame.render_widget(bar, chunks[1]);

    // ── Time + phase label ──
    let label = format!(
        "{}    {}  {}/{}",
        state.remaining_display(),
        state.phase.label(),
        state.cycle_position(),
        state.config.long_break_every
    );
    let mut lines = vec![Line::from(Span::styled(
        label,
        Style::default().fg(color).add_modifier(Modifier::BOLD),
    ))];
    if let Some(ref task) = state.config.task {
        lines.push(Line::from(Span::styled(
            task.as_str(),
            Style::default().fg(Color::White),
        )));
    }

    // Status
    let status_text = match state.status {
        TimerStatus::Paused => "⏸ PAUSED — space to resume",
        TimerStatus::WaitingToStart => "Ready — press space to start",
        _ => "v digits    space pause    q quit",
    };
    lines.push(Line::from(Span::styled(
        status_text,
        Style::default().fg(Color::DarkGray),
    )));

    let time_label = Paragraph::new(lines).alignment(Alignment::Center);
    frame.render_widget(time_label, chunks[3]);
}

// ── History table in digit view ─────────────────────────────────────────────

fn draw_history(frame: &mut Frame, state: &TimerState, area: Rect) {
    if state.completed.is_empty() {
        let empty = Paragraph::new(Line::from(Span::styled(
            "No completed sessions yet",
            Style::default().fg(Color::DarkGray),
        )))
        .alignment(Alignment::Center)
        .block(
            Block::default()
                .title(" History ")
                .borders(Borders::TOP)
                .border_style(Style::default().fg(Color::DarkGray)),
        );
        frame.render_widget(empty, area);
        return;
    }

    let rows: Vec<Row> = state
        .completed
        .iter()
        .enumerate()
        .rev()
        .take(area.height.saturating_sub(2) as usize)
        .map(|(i, seg)| {
            // Skipped segments are dimmed so they don't read as full pomodoros
            let pc = if seg.completed {
                phase_color(seg.phase)
            } else {
                Color::DarkGray
            };
            let mins = seg.elapsed.as_secs() / 60;
            let secs = seg.elapsed.as_secs() % 60;
            Row::new(vec![
                format!("#{}", i + 1),
                format!("{:02}:{:02}", mins, secs),
                seg.phase.label().to_string(),
                if seg.completed { "" } else { "skipped" }.to_string(),
                seg.task.clone().unwrap_or_default(),
            ])
            .style(Style::default().fg(pc))
        })
        .collect();

    let table = Table::new(
        rows,
        [
            Constraint::Length(4),
            Constraint::Length(6),
            Constraint::Length(12),
            Constraint::Length(8),
            Constraint::Min(10),
        ],
    )
    .block(
        Block::default()
            .title(" History ")
            .borders(Borders::TOP)
            .border_style(Style::default().fg(Color::DarkGray)),
    );
    frame.render_widget(table, area);
}

// ── Helpers ─────────────────────────────────────────────────────────────────

fn centered_rect_vertical(area: Rect, height: u16) -> Rect {
    if area.height <= height {
        return area;
    }
    let pad = (area.height - height) / 2;
    Rect {
        x: area.x,
        y: area.y + pad,
        width: area.width,
        height,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use ratatui::{Terminal, backend::TestBackend};

    /// Draw `state` on a `width` x `height` screen and return its text rows.
    fn render(state: &TimerState, width: u16, height: u16) -> Vec<String> {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|f| draw(f, state)).unwrap();
        let buffer = terminal.backend().buffer();
        (0..height)
            .map(|y| (0..width).map(|x| buffer[(x, y)].symbol()).collect())
            .collect()
    }

    fn screen(state: &TimerState, width: u16, height: u16) -> String {
        render(state, width, height).join("\n")
    }

    #[test]
    fn digit_view_shows_phase_counter_and_full_help_at_80x24() {
        let state = TimerState::new(Config {
            task: Some("Email".to_string()),
            ..Config::default()
        });
        let text = screen(&state, 80, 24);
        assert!(text.contains("WORK  (Pomodoro 1/4)"), "{text}");
        assert!(text.contains("Task: Email"));
        assert!(text.contains("q quit"), "help line cut off:\n{text}");
        assert!(text.contains("█████"), "big digits missing");
    }

    #[test]
    fn progress_view_shows_time_and_phase() {
        let mut state = TimerState::new(Config::default());
        state.toggle_view();
        let text = screen(&state, 80, 24);
        assert!(text.contains("25:00    WORK  1/4"), "{text}");
    }

    #[test]
    fn skipped_segments_are_marked_in_history() {
        let mut state = TimerState::new(Config::default());
        state.advance_by(std::time::Duration::from_secs(90));
        state.skip_to_break();
        let text = screen(&state, 80, 24);
        assert!(text.contains("skipped"), "{text}");
    }

    #[test]
    fn tiny_terminals_do_not_panic() {
        let mut state = TimerState::new(Config::default());
        for _ in 0..2 {
            for (w, h) in [(1, 1), (10, 3), (20, 5), (40, 10), (200, 60)] {
                render(&state, w, h);
            }
            state.toggle_view();
        }
    }
}
