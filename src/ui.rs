//! The timer screen. `draw` is the only entry point; its tests below render
//! whole screens.

mod digits;
mod overlay;
mod views;

use ratatui::{Frame, style::Style};

use crate::picker::Picker;
use crate::theme;
use crate::timer::{TimerState, ViewMode};

pub fn draw(frame: &mut Frame, state: &TimerState, picker: Option<&Picker>) {
    match state.view_mode() {
        ViewMode::Digits => views::draw_digits(frame, state),
        ViewMode::ProgressBar => views::draw_progress_bar(frame, state),
    }
    if let Some(picker) = picker {
        overlay::draw_picker(frame, picker);
    }
}

/// Darker grey for hints, borders and empty cells.
fn faint() -> Style {
    Style::default().fg(theme::FAINT.color())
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
