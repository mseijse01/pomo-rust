//! The task picker: open tasks plus "No task", chosen with the keyboard.

use crate::input::PickerKey;
use crate::tasks::{Task, TaskRef};

#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    /// What the list shows, e.g. "Answer emails  1/2"
    pub label: String,
    /// The task to use; None for "No task"
    pub task: Option<TaskRef>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// Still open
    Pending,
    Chosen(Option<TaskRef>),
    Closed,
    Quit,
}

#[derive(Debug, Clone)]
pub struct Picker {
    pub choices: Vec<Choice>,
    pub selected: usize,
    /// Start the timer once a task is chosen (the picker shown at launch)
    pub start_after: bool,
}

impl Picker {
    /// Open tasks in list order, then "No task". The current task, if any,
    /// starts selected.
    pub fn new(open_tasks: &[Task], current: Option<&TaskRef>, start_after: bool) -> Self {
        let mut choices: Vec<Choice> = open_tasks
            .iter()
            .map(|t| Choice {
                label: match t.estimate {
                    Some(est) => format!("{}  {}/{est}", t.description, t.actual),
                    None => t.description.clone(),
                },
                task: Some(TaskRef::task(t)),
            })
            .collect();
        choices.push(Choice {
            label: "No task".to_string(),
            task: None,
        });
        let selected = current
            .and_then(|cur| choices.iter().position(|c| c.task.as_ref() == Some(cur)))
            .unwrap_or(0);
        Self {
            choices,
            selected,
            start_after,
        }
    }

    pub fn handle(&mut self, key: PickerKey) -> Outcome {
        let last = self.choices.len() - 1;
        match key {
            PickerKey::Up => self.selected = self.selected.checked_sub(1).unwrap_or(last),
            PickerKey::Down => {
                self.selected = if self.selected == last {
                    0
                } else {
                    self.selected + 1
                }
            }
            PickerKey::Choose => return Outcome::Chosen(self.choices[self.selected].task.clone()),
            PickerKey::Number(n) if (1..=self.choices.len()).contains(&n) => {
                return Outcome::Chosen(self.choices[n - 1].task.clone());
            }
            PickerKey::Number(_) => {}
            PickerKey::Close => return Outcome::Closed,
            PickerKey::Quit => return Outcome::Quit,
        }
        Outcome::Pending
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(id: u32, description: &str, estimate: Option<u32>, actual: u32) -> Task {
        Task {
            id,
            description: description.to_string(),
            estimate,
            actual,
            done: false,
            created: String::new(),
            completed_on: None,
        }
    }

    fn tasks() -> [Task; 3] {
        [
            task(1, "Email", Some(2), 1),
            task(2, "Write docs", None, 0),
            task(3, "Write docs", None, 0),
        ]
    }

    fn picker(current: Option<&TaskRef>) -> Picker {
        Picker::new(&tasks(), current, false)
    }

    #[test]
    fn lists_tasks_with_progress_then_no_task() {
        let p = picker(None);
        let labels: Vec<&str> = p.choices.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(
            labels,
            ["Email  1/2", "Write docs", "Write docs", "No task"]
        );
        assert_eq!(p.selected, 0);
        let second = TaskRef::task(&tasks()[2]);
        assert_eq!(
            picker(Some(&second)).selected,
            2,
            "the same task, not the same name"
        );
    }

    #[test]
    fn moves_and_wraps_around() {
        let mut p = picker(None);
        assert_eq!(p.handle(PickerKey::Up), Outcome::Pending);
        assert_eq!(p.selected, 3);
        p.handle(PickerKey::Down);
        assert_eq!(p.selected, 0);
        p.handle(PickerKey::Down);
        assert_eq!(
            p.handle(PickerKey::Choose),
            Outcome::Chosen(Some(TaskRef::task(&tasks()[1])))
        );
    }

    #[test]
    fn numbers_choose_directly() {
        let mut p = picker(None);
        assert_eq!(p.handle(PickerKey::Number(4)), Outcome::Chosen(None));
        assert_eq!(
            p.handle(PickerKey::Number(9)),
            Outcome::Pending,
            "no 9th entry"
        );
        assert_eq!(p.handle(PickerKey::Close), Outcome::Closed);
        assert_eq!(p.handle(PickerKey::Quit), Outcome::Quit);
    }
}
