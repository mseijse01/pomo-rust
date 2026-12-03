use ratatui::{
    Frame,
    layout::{Alignment, Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Gauge, Paragraph, Row, Table},
};

use crate::timer::{Phase, TimerState, TimerStatus, ViewMode};

// ── Big digit font (5 rows high, 3 cols wide) ──────────────────────────────

const DIGIT_HEIGHT: usize = 5;

/// Each digit is 5 lines of 3-char-wide patterns using block chars.
fn digit_lines(ch: char) -> [&'static str; 5] {
    match ch {
        '0' => ["███", "█ █", "█ █", "█ █", "███"],
        '1' => ["  █", "  █", "  █", "  █", "  █"],
        '2' => ["███", "  █", "███", "█  ", "███"],
        '3' => ["███", "  █", "███", "  █", "███"],
        '4' => ["█ █", "█ █", "███", "  █", "  █"],
        '5' => ["███", "█  ", "███", "  █", "███"],
        '6' => ["███", "█  ", "███", "█ █", "███"],
        '7' => ["███", "  █", "  █", "  █", "  █"],
        '8' => ["███", "█ █", "███", "█ █", "███"],
        '9' => ["███", "█ █", "███", "  █", "███"],
        ':' => ["   ", " ● ", "   ", " ● ", "   "],
        _ => ["   ", "   ", "   ", "   ", "   "],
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

    // Vertical layout: header, big digits, progress gauge, history, help
    let chunks = Layout::vertical([
        Constraint::Length(3),  // header
        Constraint::Length(7),  // big digits
        Constraint::Length(3),  // progress gauge
        Constraint::Min(3),    // session history
        Constraint::Length(2), // help bar
    ])
    .split(area);

    // ── Header ──
    let session_label = format!(
        "{}  (Pomodoro {}/{})",
        state.phase.label(),
        state.session_count + if state.phase == Phase::Work { 1 } else { 0 },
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
    if state.status == TimerStatus::Paused {
        header_lines.push(Line::from(Span::styled(
            "⏸ PAUSED",
            Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD),
        )));
    } else if state.status == TimerStatus::WaitingToStart {
        header_lines.push(Line::from(Span::styled(
            "Press SPACE to start",
            Style::default().fg(Color::DarkGray),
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
    // Center vertically within the chunk
    let digit_area = centered_rect_vertical(chunks[1], DIGIT_HEIGHT as u16);
    frame.render_widget(digits, digit_area);

    // ── Progress gauge ──
    let pct = (state.progress() * 100.0).min(100.0) as u16;
    let gauge = Gauge::default()
        .block(Block::default())
        .gauge_style(Style::default().fg(color).bg(Color::DarkGray))
        .percent(pct)
        .label(format!("{pct}%"));
    frame.render_widget(gauge, chunks[2]);

    // ── Session history ──
    draw_history(frame, state, chunks[3]);

    // ── Help bar ──
    let mute_label = if state.muted { "m=unmute" } else { "m=mute" };
    let help_text = format!(
        " space=pause  v=view  b=break  w=work  r=restart  {mute_label}  1/5/0=+min  q=quit"
    );
    let help = Paragraph::new(Line::from(Span::styled(
        help_text,
        Style::default().fg(Color::DarkGray),
    )))
    .alignment(Alignment::Center);
    frame.render_widget(help, chunks[4]);
}

fn draw_progress_bar(frame: &mut Frame, state: &TimerState) {
    let area = frame.area();
    let color = status_fg(state);

    let chunks = Layout::vertical([
        Constraint::Min(1),    // top padding
        Constraint::Length(3), // progress bar
        Constraint::Length(3), // time + label
        Constraint::Length(2), // status / help
        Constraint::Min(1),   // bottom padding
    ])
    .split(area);

    // ── Large progress bar ──
    let pct = (state.progress() * 100.0).min(100.0) as u16;
    let gauge = Gauge::default()
        .block(Block::default())
        .gauge_style(Style::default().fg(color).bg(Color::DarkGray))
        .percent(pct);
    frame.render_widget(gauge, chunks[1]);

    // ── Time + phase ──
    let session_num = state.session_count
        + if state.phase == Phase::Work { 1 } else { 0 };
    let label = format!(
        "{}    {}  {}/{}",
        state.remaining_display(),
        state.phase.label(),
        session_num,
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
    let time_label = Paragraph::new(lines).alignment(Alignment::Center);
    frame.render_widget(time_label, chunks[2]);

    // ── Status line ──
    let status_text = match state.status {
        TimerStatus::Paused => "⏸ PAUSED — space to resume",
        TimerStatus::WaitingToStart => "Press SPACE to start",
        _ => "v=digits  space=pause  q=quit",
    };
    let status = Paragraph::new(Line::from(Span::styled(
        status_text,
        Style::default().fg(Color::DarkGray),
    )))
    .alignment(Alignment::Center);
    frame.render_widget(status, chunks[3]);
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
                .title(" Session History ")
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
            let phase_color = phase_color(seg.phase);
            let mins = seg.duration_secs / 60;
            let secs = seg.duration_secs % 60;
            Row::new(vec![
                format!("#{}", i + 1),
                format!("{:02}:{:02}", mins, secs),
                seg.phase.label().to_string(),
                seg.task.clone().unwrap_or_default(),
            ])
            .style(Style::default().fg(phase_color))
        })
        .collect();

    let table = Table::new(
        rows,
        [
            Constraint::Length(4),
            Constraint::Length(6),
            Constraint::Length(12),
            Constraint::Min(10),
        ],
    )
    .block(
        Block::default()
            .title(" Session History ")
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
