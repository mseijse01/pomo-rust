use serde::{Deserialize, Serialize};
use std::path::PathBuf;

use crate::config;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Task {
    pub id: u32,
    pub description: String,
    pub estimate: Option<u32>,
    pub actual: u32,
    pub done: bool,
    pub created: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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

fn tasks_path() -> PathBuf {
    config::data_dir().join("tasks.json")
}

pub fn load_store() -> anyhow::Result<TaskStore> {
    let path = tasks_path();
    if !path.exists() {
        return Ok(TaskStore::default());
    }
    let data = std::fs::read_to_string(&path)?;
    let store: TaskStore = serde_json::from_str(&data)?;
    Ok(store)
}

pub fn save_store(store: &TaskStore) -> anyhow::Result<()> {
    config::ensure_data_dir()?;
    let path = tasks_path();
    let data = serde_json::to_string_pretty(store)?;
    std::fs::write(&path, data)?;
    Ok(())
}

pub fn add_task(description: &str, estimate: Option<u32>) -> anyhow::Result<Task> {
    let mut store = load_store()?;
    let task = Task {
        id: store.next_id,
        description: description.to_string(),
        estimate,
        actual: 0,
        done: false,
        created: chrono::Local::now().format("%Y-%m-%d").to_string(),
    };
    store.next_id += 1;
    store.tasks.push(task.clone());
    save_store(&store)?;
    Ok(task)
}

pub fn list_tasks() -> anyhow::Result<Vec<Task>> {
    let store = load_store()?;
    Ok(store.tasks)
}

pub fn mark_done(id: u32) -> anyhow::Result<()> {
    let mut store = load_store()?;
    if let Some(task) = store.tasks.iter_mut().find(|t| t.id == id) {
        task.done = true;
        save_store(&store)?;
        Ok(())
    } else {
        anyhow::bail!("Task #{id} not found")
    }
}

pub fn remove_task(id: u32) -> anyhow::Result<()> {
    let mut store = load_store()?;
    let before = store.tasks.len();
    store.tasks.retain(|t| t.id != id);
    if store.tasks.len() == before {
        anyhow::bail!("Task #{id} not found")
    }
    save_store(&store)?;
    Ok(())
}

/// Pick the open task a session should be credited to: an exact description
/// match, otherwise the only open task containing the name.
fn find_task_index(tasks: &[Task], name: &str) -> Option<usize> {
    let open = || tasks.iter().enumerate().filter(|(_, t)| !t.done);
    if let Some((i, _)) = open().find(|(_, t)| t.description == name) {
        return Some(i);
    }
    let lower = name.to_lowercase();
    let mut matches = open().filter(|(_, t)| t.description.to_lowercase().contains(&lower));
    match (matches.next(), matches.next()) {
        (Some((i, _)), None) => Some(i),
        _ => None,
    }
}

pub fn increment_actual(task_name: &str) -> anyhow::Result<()> {
    let mut store = load_store()?;
    if let Some(i) = find_task_index(&store.tasks, task_name) {
        store.tasks[i].actual += 1;
        save_store(&store)?;
    }
    Ok(())
}

pub fn print_task_list() -> anyhow::Result<()> {
    let tasks = list_tasks()?;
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
        let status = if t.done { "✓" } else { "○" };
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

    fn task(description: &str, done: bool) -> Task {
        Task {
            id: 0,
            description: description.to_string(),
            estimate: None,
            actual: 0,
            done,
            created: String::new(),
        }
    }

    #[test]
    fn matches_only_open_and_unambiguous_tasks() {
        let tasks = [
            task("Write docs", true),
            task("Write docs for API", false),
            task("Write docs", false),
            task("Review PR", false),
        ];
        assert_eq!(find_task_index(&tasks, "Write docs"), Some(2));
        assert_eq!(find_task_index(&tasks, "review"), Some(3));
        assert_eq!(find_task_index(&tasks, "write"), None);
        assert_eq!(find_task_index(&tasks, "missing"), None);
    }
}
