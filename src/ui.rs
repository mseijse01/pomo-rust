use ratatui::{
    Frame,
    layout::{Alignment, Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Paragraph, Row, Table},
};

use crate::picker::Picker;
use crate::theme;
use crate::timer::{Outcome, Phase, TimerState, TimerStatus, ViewMode};

// ── Big digits ──────────────────────────────────────────────────────────────
// One 3x5 pixel font ('#' = lit), drawn two ways:
// - proportional: each pixel is two cells wide, since terminal cells are
//   about twice as tall as wide, so digits look square rather than tall
// - compact: half-blocks pack two pixel rows into one text row, for small
//   terminals

fn glyph(ch: char) -> [&'static str; 5] {
    match ch {
        '0' => ["###", "#.#", "#.#", "#.#", "###"],
        '1' => ["..#", "..#", "..#", "..#", "..#"],
        '2' => ["###", "..#", "###", "#..", "###"],
        '3' => ["###", "..#", "###", "..#", "###"],
        '4' => ["#.#", "#.#", "###", "..#", "..#"],
        '5' => ["###", "#..", "###", "..#", "###"],
        '6' => ["###", "#..", "###", "#.#", "###"],
        '7' => ["###", "..#", "..#", "..#", "..#"],
        '8' => ["###", "#.#", "###", "#.#", "###"],
        '9' => ["###", "#.#", "###", "..#", "###"],
        ':' => [".", "#", ".", "#", "."],
        _ => ["...", "...", "...", "...", "..."],
    }
}

/// Proportional digits: 5 rows, pixels two cells wide, one pixel between glyphs.
fn big_time(text: &str) -> Vec<String> {
    let mut rows = vec![String::new(); 5];
    for (i, ch) in text.chars().enumerate() {
        for (row, pixels) in rows.iter_mut().zip(glyph(ch)) {
            if i > 0 {
                row.push_str("  ");
            }
            for pixel in pixels.chars() {
                row.push_str(if pixel == '#' { "██" } else { "  " });
            }
        }
    }
    rows
}

/// Compact digits: 3 rows of half-blocks, one cell between glyphs.
fn compact_time(text: &str) -> Vec<String> {
    let mut rows = vec![String::new(); 3];
    for (i, ch) in text.chars().enumerate() {
        let g = glyph(ch);
        for (r, row) in rows.iter_mut().enumerate() {
            if i > 0 {
                row.push(' ');
            }
            let top = g[2 * r].as_bytes();
            let bottom = g.get(2 * r + 1).map(|b| b.as_bytes());
            for (c, &t) in top.iter().enumerate() {
                let b = bottom.is_some_and(|b| b[c] == b'#');
                row.push(match (t == b'#', b) {
                    (true, true) => '█',
                    (true, false) => '▀',
                    (false, true) => '▄',
                    (false, false) => ' ',
                });
            }
        }
    }
    rows
}

/// Proportional digits if they fit in `area` with some margin, else compact.
fn time_rows(text: &str, area: Rect) -> Vec<String> {
    let big = big_time(text);
    let width = big[0].chars().count() as u16;
    // Block around the digits: title, task, gap, 5 digit rows, gap, status
    if width + 4 <= area.width && area.height >= 10 {
        big
    } else {
        compact_time(text)
    }
}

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

fn faint() -> Style {
    Style::default().fg(theme::FAINT.color())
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

// ── Main draw ───────────────────────────────────────────────────────────────

pub fn draw(frame: &mut Frame, state: &TimerState, picker: Option<&Picker>) {
    match state.view_mode() {
        ViewMode::Digits => draw_digits(frame, state),
        ViewMode::ProgressBar => draw_progress_bar(frame, state),
    }
    if let Some(picker) = picker {
        draw_picker(frame, picker);
    }
}

fn draw_digits(frame: &mut Frame, state: &TimerState) {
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

fn draw_progress_bar(frame: &mut Frame, state: &TimerState) {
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

// ── Task picker ─────────────────────────────────────────────────────────────

fn draw_picker(frame: &mut Frame, picker: &Picker) {
    let area = frame.area();
    let widest = picker
        .choices
        .iter()
        .map(|c| c.label.chars().count())
        .max()
        .unwrap_or(0) as u16;
    let width = (widest + 10).max(38).min(area.width);
    // Borders, a blank line and the hint take 4 rows
    let visible = (picker.choices.len() as u16)
        .min(area.height.saturating_sub(4))
        .max(1) as usize;
    let height = (visible as u16 + 4).min(area.height);
    let rect = Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    };

    // Scroll so the selected entry stays visible
    let first = picker.selected.saturating_sub(visible - 1);
    let mut lines: Vec<Line> = picker
        .choices
        .iter()
        .enumerate()
        .skip(first)
        .take(visible)
        .map(|(i, choice)| {
            let selected = i == picker.selected;
            let marker = if selected { ">" } else { " " };
            let style = if selected {
                Style::default()
                    .fg(theme::WORK.color())
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(theme::MUTED.color())
            };
            Line::styled(format!("{marker} {}. {}", i + 1, choice.label), style)
        })
        .collect();
    lines.push(Line::default());
    lines.push(Line::styled(
        "enter choose    1-9 jump    esc close",
        faint(),
    ));

    let block = Block::default()
        .title(" Pick a task ")
        .borders(Borders::ALL)
        .border_style(faint());
    frame.render_widget(Clear, rect);
    frame.render_widget(Paragraph::new(lines).block(block), rect);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use ratatui::{Terminal, backend::TestBackend};

    /// Draw `state` on a `width` x `height` screen and return its text rows.
    fn render(state: &TimerState, width: u16, height: u16) -> Vec<String> {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|f| draw(f, state, None)).unwrap();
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
        let state = TimerState::new(
            Config::default(),
            Some(crate::tasks::TaskRef::label("Email")),
        );
        let text = screen(&state, 80, 24);
        assert!(text.contains("WORK  (Pomodoro 1/4)"), "{text}");
        assert!(text.contains("Task: Email"));
        assert!(text.contains("q quit"), "help line cut off:\n{text}");
        assert!(text.contains("██████"), "big digits missing");
    }

    #[test]
    fn progress_view_shows_time_and_phase() {
        let mut state = TimerState::new(Config::default(), None);
        state.toggle_view();
        let text = screen(&state, 80, 24);
        assert!(text.contains("25:00    WORK  1/4"), "{text}");
    }

    #[test]
    fn skipped_segments_are_marked_in_history() {
        let mut state = TimerState::new(Config::default(), None);
        state.advance_by(std::time::Duration::from_secs(90));
        state.skip_to_break();
        let text = screen(&state, 80, 24);
        assert!(text.contains("skipped"), "{text}");
    }

    #[test]
    fn history_numbers_pomodoros_not_breaks() {
        let mut state = TimerState::new(Config::default(), None);
        for _ in 0..2 {
            // A minute of work, then a minute of break
            state.advance_by(std::time::Duration::from_secs(60));
            state.skip_to_break();
            state.toggle_pause();
            state.advance_by(std::time::Duration::from_secs(60));
            state.skip_to_work();
            state.toggle_pause();
        }
        // Tall enough to list all four segments
        let text = screen(&state, 80, 40);
        assert!(text.contains("#1") && text.contains("#2"), "{text}");
        assert!(!text.contains("#3") && !text.contains("#4"), "{text}");
    }

    #[test]
    fn empty_history_says_nothing_is_logged() {
        let text = screen(&TimerState::new(Config::default(), None), 80, 24);
        assert!(text.contains("Nothing logged yet"), "{text}");
    }

    #[test]
    fn tiny_terminals_do_not_panic() {
        let mut state = TimerState::new(Config::default(), None);
        for _ in 0..2 {
            for (w, h) in [(1, 1), (10, 3), (20, 5), (40, 10), (200, 60)] {
                render(&state, w, h);
            }
            state.toggle_view();
        }
    }

    #[test]
    fn digits_match_the_chosen_styles() {
        assert_eq!(
            big_time("25:00"),
            [
                "██████  ██████      ██████  ██████",
                "    ██  ██      ██  ██  ██  ██  ██",
                "██████  ██████      ██  ██  ██  ██",
                "██          ██  ██  ██  ██  ██  ██",
                "██████  ██████      ██████  ██████",
            ]
        );
        assert_eq!(
            compact_time("25:00"),
            [
                "▀▀█ █▀▀ ▄ █▀█ █▀█",
                "█▀▀ ▀▀█ ▄ █ █ █ █",
                "▀▀▀ ▀▀▀   ▀▀▀ ▀▀▀"
            ]
        );
    }

    #[test]
    fn digits_are_centred_both_ways() {
        let rows = render(&TimerState::new(Config::default(), None), 80, 24);
        let digit_rows: Vec<usize> = (0..rows.len())
            .filter(|&y| rows[y].contains("██"))
            .collect();
        assert_eq!(digit_rows.len(), 5);
        // The body is 22 rows (2 are the help bar); the 10-row block sits mid-body
        let middle = (digit_rows[0] + digit_rows[4]) as f64 / 2.0;
        assert!(
            (middle - 11.0).abs() <= 1.0,
            "digits centred at row {middle}"
        );
        let first = &rows[digit_rows[0]];
        let left = first.chars().take_while(|c| *c == ' ').count();
        let right = first.chars().rev().take_while(|c| *c == ' ').count();
        assert!(left.abs_diff(right) <= 1, "left {left}, right {right}");
    }

    #[test]
    fn small_terminals_get_compact_digits() {
        let text = screen(&TimerState::new(Config::default(), None), 30, 12);
        assert!(text.contains("▀▀█"), "{text}");
        assert!(!text.contains("██████"));
    }

    #[test]
    fn screens_have_no_emoji() {
        let allowed = "█▀▄░▏▎▍▌▋▊▉─│┌┐└┘";
        let mut state = TimerState::new(Config::default(), None);
        state.toggle_pause();
        for _ in 0..2 {
            let text = screen(&state, 80, 24);
            assert!(text.contains("PAUSED"), "{text}");
            let odd: String = text
                .chars()
                .filter(|c| !c.is_ascii() && !allowed.contains(*c))
                .collect();
            assert!(odd.is_empty(), "unexpected symbols: {odd}");
            state.toggle_view();
        }
    }

    fn render_with_picker(state: &TimerState, picker: &Picker, width: u16, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|f| draw(f, state, Some(picker))).unwrap();
        let buffer = terminal.backend().buffer();
        (0..height)
            .map(|y| {
                (0..width)
                    .map(|x| buffer[(x, y)].symbol())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn tasks(names: &[&str]) -> Vec<crate::tasks::Task> {
        let mut store = crate::tasks::TaskStore::default();
        for name in names {
            store.add(name, None, "2026-12-11");
        }
        store.tasks
    }

    #[test]
    fn picker_lists_tasks_and_marks_the_selection() {
        let state = TimerState::new(Config::default(), None);
        let mut picker = Picker::new(&tasks(&["Answer emails", "Write docs"]), None, true);
        picker.selected = 1;
        let text = render_with_picker(&state, &picker, 80, 24);
        assert!(text.contains("Pick a task"), "{text}");
        assert!(text.contains("  1. Answer emails"));
        assert!(text.contains("> 2. Write docs"));
        assert!(text.contains("  3. No task"));
    }

    #[test]
    fn long_picker_lists_scroll_to_the_selection() {
        let names: Vec<String> = (1..=30).map(|i| format!("Task {i}")).collect();
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let mut picker = Picker::new(&tasks(&refs), None, false);
        picker.selected = 29;
        let state = TimerState::new(Config::default(), None);
        let text = render_with_picker(&state, &picker, 60, 12);
        assert!(text.contains("> 30. Task 30"), "{text}");
        // Tiny screens must not panic
        render_with_picker(&state, &picker, 3, 2);
        render_with_picker(&state, &picker, 1, 1);
    }

    #[test]
    fn breaks_show_the_next_task_or_how_to_pick_one() {
        let mut state = TimerState::new(
            Config::default(),
            Some(crate::tasks::TaskRef::label("Email")),
        );
        state.advance_by(std::time::Duration::from_secs(25 * 60));
        state.complete();
        assert!(screen(&state, 80, 24).contains("Next: Email"));
        state.take_task();
        assert!(screen(&state, 80, 24).contains("No task, press t to pick one"));
    }

    #[test]
    fn early_finishes_and_notices_are_shown() {
        let mut state = TimerState::new(
            Config::default(),
            Some(crate::tasks::TaskRef::label("Email")),
        );
        state.advance_by(std::time::Duration::from_secs(15 * 60));
        state.finish_early();
        state.show_notice("Done: Email");
        let text = screen(&state, 80, 24);
        assert!(text.contains("done early"), "{text}");
        assert!(text.contains("Done: Email"));
    }
}
