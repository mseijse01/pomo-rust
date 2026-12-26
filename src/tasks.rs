use anyhow::Context;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

use crate::config;
use crate::names::{self, Match};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Task {
    pub id: u32,
    pub description: String,
    pub estimate: Option<u32>,
    pub actual: u32,
    pub done: bool,
    pub created: String,
    /// When it was marked done; tasks finished before this was recorded have none
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completed_on: Option<NaiveDate>,
}

/// What the timer works on: a task from the list, or a free-form name that
/// is logged but earns no task credit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskRef {
    /// The task's number; None for a free-form name
    pub id: Option<u32>,
    /// What history logs and the screen shows
    pub name: String,
}

impl TaskRef {
    pub fn task(task: &Task) -> Self {
        Self {
            id: Some(task.id),
            name: task.description.clone(),
        }
    }

    /// A free-form name that matches no task.
    pub fn label(name: impl Into<String>) -> Self {
        Self {
            id: None,
            name: name.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TaskStore {
    pub next_id: u32,
    pub tasks: Vec<Task>,
}

impl Default for TaskStore {
    fn default() -> Self {
        Self {
            next_id: 1,
            tasks: Vec::new(),
        }
    }
}

impl TaskStore {
    /// Load from `path`; a missing file is an empty store.
    pub fn load(path: &Path) -> anyhow::Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let data = std::fs::read_to_string(path)
            .with_context(|| format!("could not read {}", path.display()))?;
        serde_json::from_str(&data).with_context(|| format!("could not parse {}", path.display()))
    }

    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, serde_json::to_string_pretty(self)?)
            .with_context(|| format!("could not write {}", path.display()))
    }

    /// Ids are never reused, even after a task is removed.
    pub fn add(&mut self, description: &str, estimate: Option<u32>, created: &str) -> Task {
        let task = Task {
            id: self.next_id,
            description: description.to_string(),
            estimate,
            actual: 0,
            done: false,
            created: created.to_string(),
            completed_on: None,
        };
        self.next_id += 1;
        self.tasks.push(task.clone());
        task
    }

    pub fn mark_done(&mut self, id: u32, today: NaiveDate) -> anyhow::Result<()> {
        match self.tasks.iter_mut().find(|t| t.id == id) {
            Some(task) => {
                if !task.done {
                    task.done = true;
                    task.completed_on = Some(today);
                }
                Ok(())
            }
            None => anyhow::bail!("Task #{id} not found"),
        }
    }

    pub fn open(&self) -> impl Iterator<Item = &Task> {
        self.tasks.iter().filter(|t| !t.done)
    }

    /// The open task the timer should use for `query`: a task number like
    /// "3" or "#3", or a name matched like everywhere else. A bare number
    /// that is no task's number is tried as a name (a task called "2026").
    /// Ok(None) if nothing matches; an error for a finished task number, a
    /// number matching nothing, or an ambiguous name.
    pub fn find_for_timer(&self, query: &str) -> anyhow::Result<Option<usize>> {
        let query = query.trim();
        let by_number = query.starts_with('#');
        if let Ok(id) = query.trim_start_matches('#').parse::<u32>() {
            match self.tasks.iter().position(|t| t.id == id) {
                Some(i) if self.tasks[i].done => {
                    anyhow::bail!(
                        "Task #{id} \"{}\" is already done",
                        self.tasks[i].description
                    )
                }
                Some(i) => return Ok(Some(i)),
                None if by_number || matches!(self.find_open(query), Match::None) => {
                    anyhow::bail!("There is no task #{id}. See them with: pomo tasks")
                }
                None => {} // a task named like the number
            }
        }
        match self.find_open(query) {
            Match::Found(i) => Ok(Some(i)),
            Match::None => Ok(None),
            Match::Ambiguous(indexes) => {
                let options: Vec<String> = indexes
                    .iter()
                    .map(|&i| format!("#{} {}", self.tasks[i].id, self.tasks[i].description))
                    .collect();
                anyhow::bail!(
                    "\"{query}\" matches several open tasks: {}. Use more of the name, or the number.",
                    options.join(", ")
                )
            }
        }
    }

    pub fn remove(&mut self, id: u32) -> anyhow::Result<()> {
        let before = self.tasks.len();
        self.tasks.retain(|t| t.id != id);
        if self.tasks.len() == before {
            anyhow::bail!("Task #{id} not found")
        }
        Ok(())
    }

    /// Match `name` against open tasks; returns indexes into `tasks`.
    pub fn find_open(&self, name: &str) -> Match<usize> {
        let open = self
            .tasks
            .iter()
            .enumerate()
            .filter(|(_, t)| !t.done)
            .map(|(i, t)| (i, t.description.as_str()));
        names::resolve(open, name)
    }

    /// Add one pomodoro to task `id`, done or not: the time went into it.
    /// Returns false if there is no such task (e.g. it was removed).
    pub fn credit(&mut self, id: u32) -> bool {
        match self.tasks.iter_mut().find(|t| t.id == id) {
            Some(task) => {
                task.actual += 1;
                true
            }
            None => false,
        }
    }
}

pub fn tasks_path() -> PathBuf {
    config::data_dir().join("tasks.json")
}

pub fn add_task(description: &str, estimate: Option<u32>) -> anyhow::Result<Task> {
    let path = tasks_path();
    let mut store = TaskStore::load(&path)?;
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let task = store.add(description, estimate, &today);
    store.save(&path)?;
    Ok(task)
}

fn today() -> NaiveDate {
    chrono::Local::now().date_naive()
}

/// Mark task `id` done; returns its description.
pub fn mark_done(id: u32) -> anyhow::Result<String> {
    let path = tasks_path();
    let mut store = TaskStore::load(&path)?;
    store.mark_done(id, today())?;
    store.save(&path)?;
    let task = store.tasks.iter().find(|t| t.id == id);
    Ok(task.map(|t| t.description.clone()).unwrap_or_default())
}

/// Mark the timer's task done (`d`). Returns false for a free-form name or
/// a task that no longer exists.
pub fn complete_task(task: &TaskRef) -> anyhow::Result<bool> {
    let Some(id) = task.id else {
        return Ok(false);
    };
    let path = tasks_path();
    let mut store = TaskStore::load(&path)?;
    if store.mark_done(id, today()).is_err() {
        return Ok(false);
    }
    store.save(&path)?;
    Ok(true)
}

pub fn open_tasks() -> anyhow::Result<Vec<Task>> {
    Ok(TaskStore::load(&tasks_path())?.open().cloned().collect())
}

pub fn remove_task(id: u32) -> anyhow::Result<()> {
    let path = tasks_path();
    let mut store = TaskStore::load(&path)?;
    store.remove(id)?;
    store.save(&path)
}

/// Give the timer's task credit for one pomodoro. Free-form names get none.
pub fn credit(task: &TaskRef) -> anyhow::Result<()> {
    let Some(id) = task.id else {
        return Ok(());
    };
    let path = tasks_path();
    let mut store = TaskStore::load(&path)?;
    if store.credit(id) {
        store.save(&path)?;
    }
    Ok(())
}

/// Turn the TASK argument into what the timer works on: a matching open task
/// (by number or name), or else the text itself as a free-form name.
pub fn resolve_timer_task(query: &str) -> anyhow::Result<TaskRef> {
    let store = TaskStore::load(&tasks_path())?;
    Ok(match store.find_for_timer(query)? {
        Some(i) => TaskRef::task(&store.tasks[i]),
        None => TaskRef::label(query.trim()),
    })
}

pub fn print_task_list() -> anyhow::Result<()> {
    let tasks = TaskStore::load(&tasks_path())?.tasks;
    if tasks.is_empty() {
        println!("No tasks. Add one with: pomo add \"description\"");
        return Ok(());
    }

    println!(
        "\n{:<4} {:<6} {:<40} {:>5} / {:<5}",
        "ID", "Status", "Description", "Pomos", "Est"
    );
    println!("{}", "-".repeat(70));
    for t in &tasks {
        let status = if t.done { "done" } else { "open" };
        let est = t
            .estimate
            .map(|e| e.to_string())
            .unwrap_or_else(|| "-".to_string());
        println!(
            "{:<4} {:<6} {:<40} {:>5} / {:<5}",
            t.id, status, t.description, t.actual, est
        );
    }
    println!();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 11).unwrap()
    }

    fn store(tasks: &[(&str, bool)]) -> TaskStore {
        let mut s = TaskStore::default();
        for (description, done) in tasks {
            let id = s.add(description, None, "2026-01-01").id;
            if *done {
                s.mark_done(id, day()).unwrap();
            }
        }
        s
    }

    #[test]
    fn open_tasks_match_by_name() {
        let s = store(&[
            ("Write docs", true),
            ("Write docs for API", false),
            ("Write docs", false),
            ("Review PR", false),
        ]);
        assert_eq!(s.find_open("write docs"), Match::Found(2));
        assert_eq!(s.find_open("review"), Match::Found(3));
        assert_eq!(s.find_open("write"), Match::Ambiguous(vec![1, 2]));
    }

    #[test]
    fn credit_goes_to_the_task_by_number_even_with_the_same_name() {
        let mut s = store(&[("Email", false), ("Email", false), ("Email boss", false)]);
        assert!(s.credit(2));
        let actual: Vec<u32> = s.tasks.iter().map(|t| t.actual).collect();
        assert_eq!(actual, [0, 1, 0]);
        assert!(!s.credit(9), "no such task");
    }

    #[test]
    fn credit_still_counts_for_a_task_marked_done_meanwhile() {
        let mut s = store(&[("Email", true)]);
        assert!(s.credit(1));
        assert_eq!(s.tasks[0].actual, 1);
    }

    #[test]
    fn ids_are_not_reused_after_removal() {
        let mut s = store(&[("a", false), ("b", false)]);
        s.remove(2).unwrap();
        assert_eq!(s.add("c", None, "2026-01-01").id, 3);
        assert!(s.remove(2).is_err());
        assert!(s.mark_done(9, day()).is_err());
    }

    #[test]
    fn store_round_trips_through_disk() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("tasks.json");
        assert_eq!(TaskStore::load(&path).unwrap(), TaskStore::default());

        let mut s = store(&[("Email", false)]);
        s.tasks[0].estimate = Some(2);
        s.save(&path).unwrap();
        assert_eq!(TaskStore::load(&path).unwrap(), s);
    }

    #[test]
    fn corrupt_file_is_an_error_naming_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tasks.json");
        std::fs::write(&path, "{ not json").unwrap();
        let err = TaskStore::load(&path).unwrap_err().to_string();
        assert!(err.contains("tasks.json"), "{err}");
    }

    #[test]
    fn marking_done_records_the_date_once() {
        let mut s = store(&[("Email", false)]);
        s.mark_done(1, day()).unwrap();
        s.mark_done(1, day().succ_opt().unwrap()).unwrap();
        assert_eq!(s.tasks[0].completed_on, Some(day()));
    }

    #[test]
    fn timer_finds_tasks_by_number_or_name() {
        let s = store(&[
            ("Email", true),
            ("Write docs", false),
            ("Write tests", false),
        ]);
        assert_eq!(s.find_for_timer("2").unwrap(), Some(1));
        assert_eq!(s.find_for_timer("#3").unwrap(), Some(2));
        assert_eq!(s.find_for_timer("docs").unwrap(), Some(1));
        assert_eq!(s.find_for_timer("lunch").unwrap(), None);
        let done = s.find_for_timer("1").unwrap_err().to_string();
        assert!(done.contains("already done"), "{done}");
        assert!(
            s.find_for_timer("9")
                .unwrap_err()
                .to_string()
                .contains("no task #9")
        );
        let ambiguous = s.find_for_timer("write").unwrap_err().to_string();
        assert!(
            ambiguous.contains("#2 Write docs, #3 Write tests"),
            "{ambiguous}"
        );
    }

    #[test]
    fn numbers_fall_back_to_names_unless_marked_with_a_hash() {
        let s = store(&[("Email", false), ("2026 planning", false)]);
        assert_eq!(s.find_for_timer("2").unwrap(), Some(1), "task #2");
        assert_eq!(s.find_for_timer("2026").unwrap(), Some(1), "by name");
        assert!(s.find_for_timer("#2026").is_err(), "# means a number");
        assert!(s.find_for_timer("45").is_err(), "matches nothing");
    }

    #[test]
    fn old_files_without_completion_dates_still_load() {
        let json = r#"{"next_id":2,"tasks":[{"id":1,"description":"Email","estimate":null,"actual":1,"done":true,"created":"2026-12-01"}]}"#;
        let s: TaskStore = serde_json::from_str(json).unwrap();
        assert_eq!(s.tasks[0].completed_on, None);
        assert!(!serde_json::to_string(&s).unwrap().contains("completed_on"));
    }
}
