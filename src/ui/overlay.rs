//! The task picker, drawn over the timer.

use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::Line,
    widgets::{Block, Borders, Clear, Paragraph},
};

use super::faint;
use crate::picker::Picker;
use crate::theme;

pub(super) fn draw_picker(frame: &mut Frame, picker: &Picker) {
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
