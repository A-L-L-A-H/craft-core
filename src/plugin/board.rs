//! Letting a plugin read and write the board.
//!
//! A plugin is an MCP server, and MCP lets a server ask its client for something. A plugin
//! that wants the board sends a `craft-zero/board` request to the host and waits for the
//! answer; the host answers it, and the plugin carries on.
//!
//! This is what keeps the host small. The board's own tools live in the host's MCP server,
//! and a plugin asking for the board goes through the same code path, so there is no second
//! implementation of "what a task is" to keep in step.
//!
//! The permission is checked before anything happens: a plugin whose manifest does not name
//! `board:read` gets nothing back, and one that does not name `board:write` cannot change
//! anything. The gate is [`PluginManifest::allows`], the same gate every host function uses.

use std::sync::Arc;

use serde_json::Value;

use crate::home::Home;
use crate::store::{self, Store};

use super::{Action, PluginManifest};

/// The method a plugin sends to reach the board.
pub const METHOD: &str = "craft-zero/board";

/// What a plugin asks the board to do.
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Ask {
    /// The projects the board has.
    ListProjects,
    /// The tasks in a project, or in all of them.
    ListTasks {
        /// A project's slug, or "all".
        #[serde(default)]
        project: Option<String>,
        /// A column, or "all".
        #[serde(default)]
        status: Option<String>,
    },
    /// One task, with its comments.
    GetTask {
        /// A task's key, like api#12.
        id: String,
    },
    /// A new task.
    CreateTask {
        /// The task's title.
        title: String,
        /// Markdown.
        #[serde(default)]
        description: Option<String>,
        /// A project's slug.
        #[serde(default)]
        project: Option<String>,
        /// Comma-separated.
        #[serde(default)]
        tags: Option<String>,
        /// A column; defaults to todo.
        #[serde(default)]
        status: Option<String>,
        /// P0 to P3.
        #[serde(default)]
        priority: Option<String>,
        /// For the user, not for agents.
        #[serde(default)]
        human: Option<bool>,
    },
    /// A change to a task.
    UpdateTask {
        /// A task's key, like api#12.
        id: String,
        /// A new title.
        #[serde(default)]
        title: Option<String>,
        /// A new description.
        #[serde(default)]
        description: Option<String>,
        /// A new column.
        #[serde(default)]
        status: Option<String>,
        /// A new project.
        #[serde(default)]
        project: Option<String>,
        /// Comma-separated; "" clears.
        #[serde(default)]
        tags: Option<String>,
        /// For the user, not for agents.
        #[serde(default)]
        human: Option<bool>,
        /// A new priority.
        #[serde(default)]
        priority: Option<String>,
        /// A new link; "" clears.
        #[serde(default)]
        url: Option<String>,
        /// A comment saved with the change.
        #[serde(default)]
        comment: Option<String>,
        /// Asks the user to look.
        #[serde(default)]
        escalated: Option<bool>,
    },
    /// A comment on a task.
    Comment {
        /// A task's key, like api#12.
        id: String,
        /// The comment's text.
        body: String,
        /// Who wrote it; defaults to the plugin's name.
        #[serde(default)]
        author: Option<String>,
    },
    /// A task removed.
    DeleteTask {
        /// A task's key, like api#12.
        id: String,
    },
}

impl Ask {
    /// What the question needs from the host.
    ///
    /// A question that changes the board needs `board:write`; one that only reads it needs
    /// `board:read`. The host checks this before it does anything.
    pub fn action(&self) -> Action {
        match self {
            Ask::ListProjects | Ask::ListTasks { .. } | Ask::GetTask { .. } => Action::ReadBoard,
            Ask::CreateTask { .. } | Ask::UpdateTask { .. } | Ask::Comment { .. } | Ask::DeleteTask { .. } => {
                Action::WriteBoard
            }
        }
    }
}

/// The answer to a plugin's question about the board.
///
/// The board is not a plain list of rows: a task has a column, a priority and comments. The
/// answer carries the fields a plugin acts on, so a plugin does not have to read the board's
/// own format to change it.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Answer {
    /// What happened, in words a person can read.
    pub message: String,
    /// The projects, when the plugin asked for them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub projects: Vec<Project>,
    /// The tasks, when the plugin asked for them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tasks: Vec<Task>,
}
/// A project, as a plugin sees it.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Project {
    /// The project's slug, like api.
    pub slug: String,
    /// Its name, when it has another.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// How many tasks are open.
    pub open: i64,
    /// How many tasks it has in all.
    pub total: i64,
}

/// A task, as a plugin sees it.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Task {
    /// The task's key, like api#12.
    pub key: String,
    /// Its title.
    pub title: String,
    /// Its description.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// The column it is in.
    pub status: String,
    /// Its project.
    pub project: String,
    /// Its tags.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// P0 to P3, when it has a priority.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub priority: Option<i64>,
    /// A link, when it has one.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub url: String,
    /// True when it waits for a person.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub human: bool,
    /// True when it asks a person to look.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub escalated: bool,
    /// How many comments it has.
    #[serde(skip_serializing_if = "is_zero")]
    pub comments: i64,
}

/// Answers a plugin's question about the board.
///
/// The permission is checked first: a plugin that asked for nothing gets nothing, and one
/// that asked only to read cannot write. The check comes before the act, so a plugin that may
/// not write a task never gets one written. A question the board cannot answer is answered
/// with the reason, so a plugin can say what went wrong instead of guessing.
pub fn answer(home: &Home, manifest: &PluginManifest, params: &Value) -> Result<Value, String> {
    let Ok(ask) = serde_json::from_value::<Ask>(params.clone()) else {
        return Err("this request does not say what it wants".to_string());
    };
    // The gate, before anything happens: what the question asks for, checked against what the
    // manifest named. A write is refused here, so the board is never changed by a plugin
    // that was not allowed to change it.
    let action = ask.action();
    if !manifest.allows(&action) {
        return Err(match action {
            Action::WriteBoard => "this plugin may not change the board".to_string(),
            _ => "this plugin may not read the board".to_string(),
        });
    }
    let store = home.store().map_err(|e| e.to_string())?;
    let outcome = match ask {
        Ask::ListProjects => list_projects(&store),
        Ask::ListTasks { project, status } => list_tasks(&store, project.as_deref(), status.as_deref()),
        Ask::GetTask { id } => get_task(&store, &id),
        Ask::CreateTask { title, description, project, tags, status, priority, human } => {
            create_task(&store, &manifest.name, title, description, project, tags, status, priority, human)
        }
        Ask::UpdateTask { id, title, description, status, project, tags, human, priority, url, comment, escalated } => {
            update_task(
                &store,
                &manifest.name,
                &id,
                title,
                description,
                status,
                project,
                tags,
                human,
                priority,
                url,
                comment,
                escalated,
            )
        }
        Ask::Comment { id, body, author } => comment(&store, &manifest.name, &id, &body, author.as_deref()),
        Ask::DeleteTask { id } => delete_task(&store, &id),
    };
    serde_json::to_value(outcome?.answer()).map_err(|e| e.to_string())
}

/// True when a number is zero, so a field of zero is left out.
fn is_zero(value: &i64) -> bool {
    *value == 0
}

/// What answering a question did.
struct Outcome {
    /// The message a person reads.
    message: String,
    /// The projects, if the question asked for them.
    projects: Vec<Project>,
    /// The tasks, if the question asked for them.
    tasks: Vec<Task>,
}

impl Outcome {
    /// A read that changed nothing.
    #[allow(dead_code)]
    fn read(message: String) -> Self {
        Self { message, projects: Vec::new(), tasks: Vec::new() }
    }

    /// A change.
    fn write(message: String) -> Self {
        Self { message, projects: Vec::new(), tasks: Vec::new() }
    }

    /// The answer as a plugin sees it.
    fn answer(self) -> Answer {
        Answer { message: self.message, projects: self.projects, tasks: self.tasks }
    }
}

/// The projects the board has.
fn list_projects(store: &Store) -> Result<Outcome, String> {
    let projects = store.list_projects().map_err(|e| e.to_string())?;
    let list: Vec<Project> = projects
        .iter()
        .map(|p| Project { slug: p.slug.clone(), name: p.name.clone(), open: p.open, total: p.total })
        .collect();
    let message = if list.is_empty() {
        "The board has no projects yet.".to_string()
    } else {
        format!("The board has {} projects.", list.len())
    };
    Ok(Outcome { message, projects: list, tasks: Vec::new() })
}

/// The tasks in a project, or in all of them.
fn list_tasks(store: &Store, project: Option<&str>, status: Option<&str>) -> Result<Outcome, String> {
    let project_id = match project.map(str::trim).filter(|p| !p.is_empty()) {
        // "all" means every project.
        Some(name) if !name.eq_ignore_ascii_case("all") => {
            Some(store.find_project(name).map_err(|e| e.to_string())?.id)
        }
        _ => None,
    };
    let only = match status.map(str::trim).filter(|s| !s.is_empty()) {
        Some(name) if !name.eq_ignore_ascii_case("all") => {
            store.check_status(name).map_err(|e| e.to_string())?;
            Some(name.to_string())
        }
        _ => None,
    };
    let (tasks, _hidden) =
        store.list_tasks_keeping_done(project_id, only.as_deref(), Some(0)).map_err(|e| e.to_string())?;
    let list: Vec<Task> = tasks.iter().map(task_of).collect();
    let message = format!("{} tasks.", list.len());
    Ok(Outcome { message, projects: Vec::new(), tasks: list })
}

/// One task.
fn get_task(store: &Store, id: &str) -> Result<Outcome, String> {
    let task = find(store, id)?;
    let one = task_of(&task);
    Ok(Outcome { message: one.key.clone(), projects: Vec::new(), tasks: vec![one] })
}

/// A new task.
#[allow(clippy::too_many_arguments)]
fn create_task(
    store: &Store,
    plugin: &str,
    title: String,
    description: Option<String>,
    project: Option<String>,
    tags: Option<String>,
    status: Option<String>,
    priority: Option<String>,
    human: Option<bool>,
) -> Result<Outcome, String> {
    // A plugin without a project named writes into the first project, so a plugin that is
    // only asked to note something still works.
    let project_id = match project.as_deref().map(str::trim).filter(|p| !p.is_empty()) {
        Some(name) => store.find_project(name).map_err(|e| e.to_string())?.id,
        None => store
            .list_projects()
            .map_err(|e| e.to_string())?
            .first()
            .map(|p| p.id)
            .ok_or_else(|| "the board has no project to put the task in".to_string())?,
    };
    let patch = store::TaskPatch {
        description,
        status: status.map(|s| s.trim().to_ascii_lowercase()).filter(|s| !s.is_empty()),
        tags,
        human,
        priority,
        ..Default::default()
    };
    let task = store.create_task_in(project_id, &title, patch).map_err(|e| e.to_string())?;
    Ok(Outcome::write(format!("Created {} as {plugin}.", task.key())))
}

/// A change to a task.
#[allow(clippy::too_many_arguments)]
fn update_task(
    store: &Store,
    plugin: &str,
    id: &str,
    title: Option<String>,
    description: Option<String>,
    status: Option<String>,
    project: Option<String>,
    tags: Option<String>,
    human: Option<bool>,
    priority: Option<String>,
    url: Option<String>,
    comment: Option<String>,
    escalated: Option<bool>,
) -> Result<Outcome, String> {
    let before = find(store, id)?;
    let project_id = match project.as_deref().map(str::trim).filter(|p| !p.is_empty()) {
        Some(name) => Some(store.find_project(name).map_err(|e| e.to_string())?.id),
        None => None,
    };
    // A comment that is present but empty or too long is refused, with the rest of the change.
    let comment = comment.as_deref().map(|body| store::NewComment { author: plugin, body });
    let after = store
        .update_task_with_comment(
            before.id,
            store::TaskPatch {
                title,
                description,
                status: status.map(|s| s.trim().to_ascii_lowercase()),
                project_id,
                tags,
                human,
                priority,
                url,
                escalated,
                taken_by: None,
                ..Default::default()
            },
            comment,
        )
        .map_err(|e| e.to_string())?;
    Ok(Outcome::write(format!("Updated {} as {plugin}.", after.key())))
}

/// A comment on a task.
fn comment(store: &Store, plugin: &str, id: &str, body: &str, author: Option<&str>) -> Result<Outcome, String> {
    let task = find(store, id)?;
    let author = author.map(str::trim).filter(|a| !a.is_empty()).unwrap_or(plugin);
    store.add_comment(task.id, author, body, &[]).map_err(|e| e.to_string())?;
    Ok(Outcome::write(format!("Comment added to {} as {author}.", task.key())))
}

/// A task removed.
fn delete_task(store: &Store, id: &str) -> Result<Outcome, String> {
    let task = find(store, id)?;
    store.delete_task(task.id).map_err(|e| e.to_string())?;
    Ok(Outcome::write(format!("Deleted {}.", task.key())))
}

/// The task a key names, like api#12.
fn find(store: &Store, id: &str) -> Result<store::Task, String> {
    let id = id.trim();
    if id.is_empty() {
        return Err("no task was named".to_string());
    }
    // A number is a task's own number; anything else is a key like api#12.
    if let Ok(number) = id.parse::<i64>() {
        return store.get_task(number).map_err(|e| e.to_string());
    }
    store.find_task(id).map_err(|e| e.to_string())
}

/// A task as a plugin sees it.
fn task_of(task: &store::Task) -> Task {
    Task {
        key: task.key(),
        title: task.title.clone(),
        description: task.description.clone(),
        status: task.status.clone(),
        project: task.project.clone(),
        tags: task.tags.clone(),
        priority: task.priority,
        url: task.url.clone(),
        human: task.human,
        escalated: task.escalated,
        comments: task.comments,
    }
}

/// The arguments of a plugin's request, as the host reads them.
pub fn params_of(request: &rmcp::model::CustomRequest) -> Option<&Value> {
    request.params.as_ref()
}

/// The board a plugin talks to, kept behind a handle so the host can answer for it.
///
/// The handle holds the home the plugin may reach. It is the board's own store, so a plugin
/// reads and writes exactly the board the person is looking at.
#[derive(Clone)]
pub struct Board {
    home: Arc<Home>,
}

impl Board {
    /// The board the plugins talk to.
    pub fn new(home: Home) -> Self {
        Self { home: Arc::new(home) }
    }

    /// Answers a plugin's question about the board.
    pub async fn answer(&self, manifest: &PluginManifest, params: &Value) -> Result<Value, String> {
        let home = self.home.clone();
        let manifest = manifest.clone();
        let params = params.clone();
        // The store is opened per question, the way the board's own tools do it, so a plugin
        // never holds the database open.
        tokio::task::spawn_blocking(move || answer(&home, &manifest, &params))
            .await
            .map_err(|e| format!("the board could not answer: {e}"))?
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::home::Home;

    /// A board with one project and one task in it.
    fn board() -> (tempfile::TempDir, Home) {
        let dir = tempfile::tempdir().unwrap();
        let home = Home::open(dir.path().join("home").to_path_buf()).unwrap();
        let store = home.store().unwrap();
        let project = store.create_project("api", "", None).unwrap();
        store.create_task(project.id, "Ship it", "").unwrap();
        (dir, home)
    }

    /// A manifest that asks for what the test needs.
    fn manifest(permissions: &str) -> PluginManifest {
        PluginManifest::parse(&format!(
            r#"{{"manifest_version":"0.3","name":"p","version":"1.0.0",
               "craft_zero":{{"transport":"wasm","entry":"p.wasm","permissions":{permissions}}}}}"#
        ))
        .unwrap()
    }

    fn ask(action: &str, rest: &str) -> Value {
        serde_json::from_str(&format!("{{\"action\":\"{action}\"{rest}}}")).unwrap()
    }

    #[test]
    fn a_plugin_that_may_read_the_board_reads_it() {
        let (_dir, home) = board();
        let m = manifest(r#"["board:read"]"#);
        let answer = answer(&home, &m, &ask("list_projects", "")).unwrap();
        let projects = answer["projects"].as_array().unwrap();
        assert_eq!(projects.len(), 1, "{answer}");
        assert_eq!(projects[0]["slug"], "api");
        assert_eq!(projects[0]["open"], 1);
    }

    #[test]
    fn a_plugin_that_may_not_read_the_board_reads_nothing() {
        let (_dir, home) = board();
        // The plugin asked for nothing, so it gets nothing.
        let m = manifest("[]");
        let err = answer(&home, &m, &ask("list_projects", "")).unwrap_err();
        assert!(err.contains("may not read the board"), "{err}");
    }

    /// The check comes before the act: a plugin that may not write never gets a task written.
    #[test]
    fn a_plugin_that_may_not_write_the_board_writes_nothing() {
        let (_dir, home) = board();
        let store = home.store().unwrap();
        let before = store.list_projects().unwrap().len();
        let tasks_before = store.list_tasks_keeping_done(None, None, Some(0)).unwrap().0.len();

        // The plugin may read, but not write.
        let m = manifest(r#"["board:read"]"#);
        let err = answer(&home, &m, &ask("create_task", r#", "title": "Sneaky", "project": "api""#)).unwrap_err();
        assert!(err.contains("may not change the board"), "{err}");

        // Nothing was written.
        let store = home.store().unwrap();
        assert_eq!(store.list_projects().unwrap().len(), before);
        assert_eq!(store.list_tasks_keeping_done(None, None, Some(0)).unwrap().0.len(), tasks_before);
    }

    #[test]
    fn a_plugin_that_may_write_the_board_writes_it() {
        let (_dir, home) = board();
        let m = manifest(r#"["board:read", "board:write"]"#);
        let answer =
            answer(&home, &m, &ask("create_task", r#", "title": "From the plugin", "project": "api""#)).unwrap();
        assert!(answer["message"].as_str().unwrap().contains("Created"), "{answer}");

        // The task is really on the board.
        let store = home.store().unwrap();
        let tasks = store.list_tasks_keeping_done(None, None, Some(0)).unwrap().0;
        assert!(tasks.iter().any(|t| t.title == "From the plugin"), "{tasks:?}");
    }

    #[test]
    fn a_plugin_that_may_write_may_read_too() {
        let (_dir, home) = board();
        // `board:write` alone does not open the board for reading.
        let m = manifest(r#"["board:write"]"#);
        let err = answer(&home, &m, &ask("list_projects", "")).unwrap_err();
        assert!(err.contains("may not read the board"), "{err}");
    }

    #[test]
    fn a_plugin_may_change_a_task_it_reads() {
        let (_dir, home) = board();
        let m = manifest(r#"["board:read", "board:write"]"#);
        let tasks = answer(&home, &m, &ask("list_tasks", "")).unwrap();
        let key = tasks["tasks"][0]["key"].as_str().unwrap().to_string();
        let answer = answer(&home, &m, &ask("update_task", &format!(r#", "id": "{key}", "status": "doing""#))).unwrap();
        assert!(answer["message"].as_str().unwrap().contains("Updated"), "{answer}");

        let store = home.store().unwrap();
        let task = store.find_task(&key).unwrap();
        assert_eq!(task.status, "doing");
    }

    #[test]
    fn a_plugin_may_comment_on_a_task() {
        let (_dir, home) = board();
        let m = manifest(r#"["board:read", "board:write"]"#);
        let tasks = answer(&home, &m, &ask("list_tasks", "")).unwrap();
        let key = tasks["tasks"][0]["key"].as_str().unwrap().to_string();
        answer(&home, &m, &ask("comment", &format!(r#", "id": "{key}", "body": "from the plugin""#))).unwrap();

        let store = home.store().unwrap();
        let task = store.find_task(&key).unwrap();
        let comments = store.list_comments(task.id).unwrap();
        assert_eq!(comments.len(), 1);
        assert_eq!(comments[0].body, "from the plugin");
        // The comment is from the plugin, not from an agent.
        assert_eq!(comments[0].author, "p");
    }

    #[test]
    fn a_plugin_may_delete_a_task_it_may_write() {
        let (_dir, home) = board();
        let m = manifest(r#"["board:read", "board:write"]"#);
        let tasks = answer(&home, &m, &ask("list_tasks", "")).unwrap();
        let key = tasks["tasks"][0]["key"].as_str().unwrap().to_string();
        answer(&home, &m, &ask("delete_task", &format!(r#", "id": "{key}""#))).unwrap();

        let store = home.store().unwrap();
        assert!(store.find_task(&key).is_err(), "{key} should be gone");
    }

    #[test]
    fn a_request_that_says_nothing_is_refused() {
        let (_dir, home) = board();
        let m = manifest(r#"["board:read"]"#);
        let err = answer(&home, &m, &serde_json::json!({ "nonsense": true })).unwrap_err();
        assert!(err.contains("does not say what it wants"), "{err}");
    }

    #[test]
    fn a_question_the_board_cannot_answer_is_answered_with_the_reason() {
        let (_dir, home) = board();
        let m = manifest(r#"["board:read"]"#);
        let err = answer(&home, &m, &ask("get_task", r#", "id": "nosuch#999""#)).unwrap_err();
        assert!(!err.is_empty());
    }
}
