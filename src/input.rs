use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use std::time::Duration;

/// Actions the user can trigger from the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    TogglePause,
    ToggleView,
    SkipToBreak,
    SkipToWork,
    Restart,
    ToggleMute,
    AddMinutes(u32),
    Quit,
}

/// Poll for a keyboard event with the given timeout. Returns Some(Action) if a
/// recognized key was pressed. Only reacts to Press events — ignores Release
/// and Repeat to avoid the "sticky toggle" problem on Windows.
pub fn poll_action(timeout: Duration) -> std::io::Result<Option<Action>> {
    if event::poll(timeout)? {
        if let Event::Key(KeyEvent {
            code,
            modifiers,
            kind,
            ..
        }) = event::read()?
        {
            // Only process key-down (Press) events
            if kind != KeyEventKind::Press {
                return Ok(None);
            }

            // Ctrl+C always quits
            if modifiers.contains(KeyModifiers::CONTROL) && code == KeyCode::Char('c') {
                return Ok(Some(Action::Quit));
            }

            let action = match code {
                KeyCode::Char(' ') | KeyCode::Enter | KeyCode::Char('p') => {
                    Some(Action::TogglePause)
                }
                KeyCode::Char('v') => Some(Action::ToggleView),
                KeyCode::Char('b') => Some(Action::SkipToBreak),
                KeyCode::Char('w') => Some(Action::SkipToWork),
                KeyCode::Char('r') => Some(Action::Restart),
                KeyCode::Char('m') => Some(Action::ToggleMute),
                KeyCode::Char('1') => Some(Action::AddMinutes(1)),
                KeyCode::Char('5') => Some(Action::AddMinutes(5)),
                KeyCode::Char('0') => Some(Action::AddMinutes(10)),
                KeyCode::Char('q') | KeyCode::Esc => Some(Action::Quit),
                _ => None,
            };
            return Ok(action);
        }
    }
    Ok(None)
}
