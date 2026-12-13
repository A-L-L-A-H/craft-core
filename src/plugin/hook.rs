//! Telling plugins what changed on the board.
//!
//! The board already keeps a record of every change in its `events` table, written by the same
//! transaction as the change itself. So a hook is a reader of that record: the host notices
//! events that no plugin has heard yet, and tells the plugins that asked to hear.
//!
//! A plugin hears about a change through a tool of its own, named after the kind of change:
//! `on_task_moved` for a task that moved, `on_comment_added` for a new comment. The tool takes
//! the event as its argument.
//!
//! The host calls a plugin after the change is saved, never inside the same transaction: a plugin
//! that is slow, or that fails, must not hold up the board or undo what it did.

use std::sync::Arc;

use serde_json::{Map, Value};
use tokio_util::sync::CancellationToken;

use crate::home::Home;
use crate::store::Event;

use super::runtime::Running;

/// How often the board looks for changes a plugin has not heard about.
const WATCH_EVERY: std::time::Duration = std::time::Duration::from_secs(2);

/// The tool a plugin hears a kind of change through.
pub fn tool_for(kind: &str) -> String {
    format!("on_{}", kind.replace('.', "_"))
}

/// The plugins that want to hear about a change, and the tool to call for it.
fn listeners(running: &[Arc<Running>], kind: &str) -> Vec<(Arc<Running>, String)> {
    let tool = tool_for(kind);
    running.iter().filter(|p| p.hooks() && p.offers(&tool)).map(|p| (p.clone(), tool.clone())).collect()
}

/// True when a plugin wants to hear about changes and offers the tool for one.
#[cfg(test)]
fn wants(running: &Running, kind: &str) -> bool {
    running.hooks() && running.offers(&tool_for(kind))
}

/// Watches the board and tells the plugins about what changes.
///
/// The board keeps the last events in its database, so the host reads the ones that came after
/// the last it told any plugin about, and hands them over. A plugin that is slow holds up only
/// itself: the board carries on, and the plugin hears the next change when it is ready.
pub async fn watch(running: Vec<Arc<Running>>, home: Home, shutdown: CancellationToken) {
    // The cursor starts before the first event, so every change is heard once.
    let mut seen = "0".to_string();
    loop {
        if shutdown.is_cancelled() {
            return;
        }
        // A plugin that is not listening does not make the board look.
        if !running.iter().any(|p| p.hooks()) {
            tokio::time::sleep(WATCH_EVERY).await;
            continue;
        }
        let events = match read_new(&home, &seen) {
            Ok((events, cursor)) => {
                if events.is_empty() {
                    tokio::time::sleep(WATCH_EVERY).await;
                    continue;
                }
                seen = cursor;
                events
            }
            Err(e) => {
                eprintln!("craft-zero: cannot read the board's changes: {e}");
                Vec::new()
            }
        };
        tell(&running, &events).await;
    }
}

/// The events after the cursor, and the cursor to go on from.
fn read_new(home: &Home, since: &str) -> crate::store::Result<(Vec<Event>, String)> {
    let store = home.store()?;
    let page = store.events_after(Some(since), None, 100)?;
    Ok((page.events, page.last))
}

/// Tells the plugins about the events that just happened.
///
/// The events are the ones the board has not told any plugin about yet, so a plugin hears each
/// one once. A plugin that fails is reported and skipped: the board carries on.
pub async fn tell(running: &[Arc<Running>], events: &[Event]) {
    for event in events {
        for (plugin, tool) in listeners(running, &event.kind) {
            let mut arguments = Map::new();
            arguments.insert("event".into(), event_json(event));
            if let Err(e) = super::runtime::call_named(&plugin, &tool, Some(arguments)).await {
                eprintln!("craft-zero: {} failed on {}: {e}", plugin.name, tool);
            }
        }
    }
}

/// The event as a plugin sees it.
fn event_json(event: &Event) -> Value {
    let mut map = Map::new();
    map.insert("kind".into(), Value::String(event.kind.clone()));
    map.insert("task".into(), Value::String(event.task.clone()));
    map.insert("project".into(), Value::String(event.project.clone()));
    if let Some(from) = &event.from {
        map.insert("from".into(), Value::String(from.clone()));
    }
    if let Some(to) = &event.to {
        map.insert("to".into(), Value::String(to.clone()));
    }
    if let Some(author) = &event.author {
        map.insert("author".into(), Value::String(author.clone()));
    }
    map.insert("at".into(), Value::String(event.at.clone()));
    Value::Object(map)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hook_is_told_through_a_tool_named_after_the_change() {
        assert_eq!(tool_for("task.moved"), "on_task_moved");
        assert_eq!(tool_for("comment.added"), "on_comment_added");
        assert_eq!(tool_for("task.created"), "on_task_created");
    }
}

#[cfg(test)]
mod listen_tests {
    use super::*;
    use crate::plugin::Capability;

    /// A plugin that wants to hear about a change is called through the tool named after it.
    #[test]
    fn a_plugin_that_wants_to_hear_is_listed() {
        // The tool the plugin offers has the name the hook calls.
        let tool: rmcp::model::Tool = serde_json::from_value(serde_json::json!({
            "name": "on_task_created",
            "inputSchema": { "type": "object" }
        }))
        .unwrap();
        let running = Running::described("p", vec![tool], vec![Capability::Hook]);
        assert!(wants(&running, "task.created"));
        // A change the plugin has no tool for is not told to it.
        assert!(!wants(&running, "task.moved"));
    }

    /// A plugin that did not ask to hear is left alone, whatever tools it has.
    #[test]
    fn a_plugin_that_did_not_ask_is_left_alone() {
        let tool: rmcp::model::Tool = serde_json::from_value(serde_json::json!({
            "name": "on_task_created",
            "inputSchema": { "type": "object" }
        }))
        .unwrap();
        let running = Running::described("p", vec![tool], vec![Capability::Tool]);
        assert!(!wants(&running, "task.created"));
    }
}
