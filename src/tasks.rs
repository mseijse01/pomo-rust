use anyhow::Context;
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
        };
        self.next_id += 1;
        self.tasks.push(task.clone());
        task
    }

    pub fn mark_done(&mut self, id: u32) -> anyhow::Result<()> {
        match self.tasks.iter_mut().find(|t| t.id == id) {
            Some(task) => {
                task.done = true;
                Ok(())
            }
            None => anyhow::bail!("Task #{id} not found"),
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

    /// Add one pomodoro to the open task matching `name`. Returns false if
    /// no single task matches.
    pub fn credit(&mut self, name: &str) -> bool {
        match self.find_open(name) {
            Match::Found(i) => {
                self.tasks[i].actual += 1;
                true
            }
            _ => false,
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

pub fn mark_done(id: u32) -> anyhow::Result<()> {
    let path = tasks_path();
    let mut store = TaskStore::load(&path)?;
    store.mark_done(id)?;
    store.save(&path)
}

pub fn remove_task(id: u32) -> anyhow::Result<()> {
    let path = tasks_path();
    let mut store = TaskStore::load(&path)?;
    store.remove(id)?;
    store.save(&path)
}

pub fn increment_actual(task_name: &str) -> anyhow::Result<()> {
    let path = tasks_path();
    let mut store = TaskStore::load(&path)?;
    if store.credit(task_name) {
        store.save(&path)?;
    }
    Ok(())
}

/// Turn the `--task` argument into the name the timer logs. A matching open
/// task gives its full description, so history and task credit agree; a name
/// matching no task is kept as a free-form label without task credit.
pub fn resolve_timer_task(query: &str) -> anyhow::Result<(String, bool)> {
    let store = TaskStore::load(&tasks_path())?;
    match store.find_open(query) {
        Match::Found(i) => Ok((store.tasks[i].description.clone(), true)),
        Match::None => Ok((query.trim().to_string(), false)),
        Match::Ambiguous(indexes) => {
            let options: Vec<String> = indexes
                .iter()
                .map(|&i| format!("#{} {}", store.tasks[i].id, store.tasks[i].description))
                .collect();
            anyhow::bail!(
                "\"{query}\" matches several open tasks: {}. Use more of the name.",
                options.join(", ")
            )
        }
    }
}

pub fn print_task_list() -> anyhow::Result<()> {
    let tasks = TaskStore::load(&tasks_path())?.tasks;
    if tasks.is_empty() {
        println!("No tasks. Add one with: pomo task add \"description\"");
        return Ok(());
    }

    println!(
        "\n{:<4} {:<6} {:<40} {:>5} / {:<5}",
        "ID", "Status", "Description", "Done", "Est"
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

    fn store(tasks: &[(&str, bool)]) -> TaskStore {
        let mut s = TaskStore::default();
        for (description, done) in tasks {
            let id = s.add(description, None, "2026-01-01").id;
            if *done {
                s.mark_done(id).unwrap();
            }
        }
        s
    }

    #[test]
    fn credits_only_open_and_unambiguous_tasks() {
        let mut s = store(&[
            ("Write docs", true),
            ("Write docs for API", false),
            ("Write docs", false),
            ("Review PR", false),
        ]);
        assert_eq!(s.find_open("write docs"), Match::Found(2));
        assert_eq!(s.find_open("review"), Match::Found(3));
        assert_eq!(s.find_open("write"), Match::Ambiguous(vec![1, 2]));
        assert!(!s.credit("missing"));
        assert!(s.credit("Write docs"));
        assert_eq!(s.tasks[2].actual, 1);
        assert_eq!(s.tasks[0].actual, 0);
    }

    #[test]
    fn ids_are_not_reused_after_removal() {
        let mut s = store(&[("a", false), ("b", false)]);
        s.remove(2).unwrap();
        assert_eq!(s.add("c", None, "2026-01-01").id, 3);
        assert!(s.remove(2).is_err());
        assert!(s.mark_done(9).is_err());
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
}
