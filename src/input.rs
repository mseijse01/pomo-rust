use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use std::time::Duration;

/// Keys on the timer screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    TogglePause,
    ToggleView,
    SkipToBreak,
    SkipToWork,
    Restart,
    ToggleMute,
    AddMinutes(u32),
    /// `d`: the task is done
    FinishTask,
    /// `t`: pick the task for the next pomodoro
    PickTask,
    Quit,
}

/// Keys while the task picker is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickerKey {
    Up,
    Down,
    Choose,
    /// 1-9: choose that entry directly
    Number(usize),
    Close,
    Quit,
}

/// Wait up to `timeout` for a key press. Only key-down events count; on
/// Windows, release and repeat events would otherwise toggle things twice.
pub fn poll_key(timeout: Duration) -> std::io::Result<Option<KeyEvent>> {
    if event::poll(timeout)?
        && let Event::Key(key) = event::read()?
        && key.kind == KeyEventKind::Press
    {
        return Ok(Some(key));
    }
    Ok(None)
}

fn is_ctrl_c(key: &KeyEvent) -> bool {
    key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c')
}

pub fn timer_action(key: KeyEvent) -> Option<Action> {
    if is_ctrl_c(&key) {
        return Some(Action::Quit);
    }
    match key.code {
        KeyCode::Char(' ') | KeyCode::Enter | KeyCode::Char('p') => Some(Action::TogglePause),
        KeyCode::Char('v') => Some(Action::ToggleView),
        KeyCode::Char('b') => Some(Action::SkipToBreak),
        KeyCode::Char('w') => Some(Action::SkipToWork),
        KeyCode::Char('r') => Some(Action::Restart),
        KeyCode::Char('m') => Some(Action::ToggleMute),
        KeyCode::Char('d') => Some(Action::FinishTask),
        KeyCode::Char('t') => Some(Action::PickTask),
        KeyCode::Char('1') => Some(Action::AddMinutes(1)),
        KeyCode::Char('5') => Some(Action::AddMinutes(5)),
        KeyCode::Char('0') => Some(Action::AddMinutes(10)),
        KeyCode::Char('q') | KeyCode::Esc => Some(Action::Quit),
        _ => None,
    }
}

pub fn picker_key(key: KeyEvent) -> Option<PickerKey> {
    if is_ctrl_c(&key) {
        return Some(PickerKey::Quit);
    }
    match key.code {
        KeyCode::Up | KeyCode::Char('k') => Some(PickerKey::Up),
        KeyCode::Down | KeyCode::Char('j') => Some(PickerKey::Down),
        KeyCode::Enter | KeyCode::Char(' ') => Some(PickerKey::Choose),
        KeyCode::Char(c @ '1'..='9') => Some(PickerKey::Number(c as usize - '0' as usize)),
        KeyCode::Esc | KeyCode::Char('t') => Some(PickerKey::Close),
        KeyCode::Char('q') => Some(PickerKey::Quit),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    #[test]
    fn timer_keys() {
        assert_eq!(
            timer_action(key(KeyCode::Char('d'))),
            Some(Action::FinishTask)
        );
        assert_eq!(
            timer_action(key(KeyCode::Char('t'))),
            Some(Action::PickTask)
        );
        assert_eq!(
            timer_action(key(KeyCode::Char('0'))),
            Some(Action::AddMinutes(10))
        );
        assert_eq!(timer_action(key(KeyCode::Char('x'))), None);
        let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert_eq!(timer_action(ctrl_c), Some(Action::Quit));
    }

    #[test]
    fn picker_keys_do_not_trigger_timer_actions() {
        assert_eq!(
            picker_key(key(KeyCode::Char('3'))),
            Some(PickerKey::Number(3))
        );
        assert_eq!(picker_key(key(KeyCode::Char('j'))), Some(PickerKey::Down));
        assert_eq!(picker_key(key(KeyCode::Enter)), Some(PickerKey::Choose));
        assert_eq!(picker_key(key(KeyCode::Esc)), Some(PickerKey::Close));
        assert_eq!(picker_key(key(KeyCode::Char('0'))), None);
    }
}
