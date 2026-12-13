//! What changed on the board, in the shape the MCP Events extension uses.
//!
//! The board keeps a record of every change, and three things read it: an agent that wants
//! to know what happened, a plugin that wants to hear about it, and a service that polls
//! the board's own endpoint. All three get the same shape, so there is one answer to what
//! changed rather than three.
//!
//! The shape is the MCP Events extension's: an *occurrence* is `{eventId, name, timestamp,
//! data, cursor}`. The cursor is opaque — the board makes it and a reader passes it back
//! without knowing what it means.
//!
//! One event type is offered, `board.changed`, and what changed is in its `data`. The kinds
//! the board has always had — a task made, moved, changed or removed, a comment written —
//! are in `data.kind`, so a reader can ask for the ones it cares about.

use serde::{Deserialize, Serialize};

use crate::store::Event;

/// The extension this board speaks.
pub const EXTENSION: &str = "io.modelcontextprotocol/events";

/// The event type the board offers. One type, and what changed is in its data.
pub const NAME: &str = "board.changed";

/// How often a reader should come back when there is nothing new. The board's own page
/// looks twice a second, so this is the same.
pub const NEXT_POLL_MS: u64 = 2000;

/// How many events a reader gets at once when it does not say.
pub const DEFAULT_MAX_EVENTS: usize = 500;

/// One change on the board, as the Events extension reports it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Occurrence {
    /// The event's own name, so a reader knows what it is looking at.
    #[serde(rename = "eventId")]
    pub event_id: String,
    /// The event type: `board.changed`.
    pub name: String,
    /// When it happened, as the board writes its times.
    pub timestamp: String,
    /// What changed.
    pub data: Data,
    /// Where to go on from, as an opaque string the board made.
    pub cursor: String,
}

/// What changed on the board.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Data {
    /// What happened: `task.created`, `task.moved`, `task.updated`, `task.deleted` or
    /// `comment.added`.
    pub kind: String,
    /// The task it happened to, like `api#12`.
    pub task: String,
    /// The project it belongs to.
    pub project: String,
    /// The column before a move or a removal.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    /// The column after the change.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    /// Who did it: a person, or the name of the agent that acted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actor: Option<String>,
}

/// What changed, in the shape the Events extension uses.
pub fn data(event: &Event) -> Data {
    Data {
        kind: event.kind.clone(),
        task: event.task.clone(),
        project: event.project.clone(),
        from: event.from.clone(),
        to: event.to.clone(),
        actor: event.author.clone(),
    }
}

/// One change, as the board keeps it, in the shape the Events extension uses.
pub fn occurrence(event: &Event, cursor: String) -> Occurrence {
    Occurrence {
        event_id: event.id.to_string(),
        name: NAME.to_string(),
        timestamp: event.at.clone(),
        data: data(event),
        cursor,
    }
}

/// What a reader asks for when it subscribes.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Filter {
    /// Only the kinds it names, like `task.moved`.
    #[serde(default)]
    pub kind: Option<String>,
    /// Only the project it names.
    #[serde(default)]
    pub project: Option<String>,
}

impl Filter {
    /// True when the event is one the reader wants.
    pub fn wants(&self, event: &Event) -> bool {
        if let Some(kind) = &self.kind
            && !kind.is_empty()
            && &event.kind != kind
        {
            return false;
        }
        if let Some(project) = &self.project
            && !project.is_empty()
            && &event.project != project
        {
            return false;
        }
        true
    }
}

/// The answer to a poll: the events, where to go on from, and whether anything was missed.
///
/// The names on the wire are the extension's: `nextPollMs`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    /// The events, oldest first.
    pub events: Vec<Occurrence>,
    /// Where to go on from, as an opaque string the board made.
    pub cursor: String,
    /// True when the reader missed events: its cursor named something the board no longer
    /// has, so the board started from where it could.
    pub truncated: bool,
    /// True when there are more events beyond this batch.
    pub has_more: bool,
    /// How long to wait before coming back, when there is nothing more now.
    pub next_poll_ms: u64,
}

/// The answer to a list: the event types the board offers.
#[derive(Debug, Clone, Serialize)]
pub struct List {
    /// The event types.
    pub events: Vec<Type>,
}

/// One event type the board offers.
///
/// The names on the wire are the extension's: `inputSchema` and `payloadSchema`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Type {
    /// The type's name.
    pub name: String,
    /// What it is for.
    pub description: String,
    /// How it can be delivered. The board answers a poll; the others are not offered yet.
    pub delivery: Vec<&'static str>,
    /// What a reader may ask for.
    pub input_schema: serde_json::Value,
    /// What the event's data holds.
    pub payload_schema: serde_json::Value,
}

/// The event types the board offers.
pub fn list() -> List {
    List {
        events: vec![Type {
            name: NAME.to_string(),
            description: "Something changed on the board".to_string(),
            delivery: vec!["poll"],
            input_schema: serde_json::json!({
                "type": "object",
                "properties": {
                    "kind": {
                        "type": "string",
                        "description": "Only this kind of change: task.created, task.moved, task.updated, task.deleted or comment.added."
                    },
                    "project": {
                        "type": "string",
                        "description": "Only the changes in this project."
                    }
                }
            }),
            payload_schema: serde_json::json!({
                "type": "object",
                "properties": {
                    "kind": { "type": "string" },
                    "task": { "type": "string", "description": "Like api#12." },
                    "project": { "type": "string" },
                    "from": { "type": "string", "description": "The column before the change." },
                    "to": { "type": "string", "description": "The column after the change." },
                    "actor": { "type": "string", "description": "Who did it." }
                },
                "required": ["kind", "task", "project"]
            }),
        }],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event() -> Event {
        Event {
            id: 7,
            at: "2026-12-14T10:00:00Z".into(),
            kind: "task.moved".into(),
            task: "api#3".into(),
            project: "api".into(),
            from: Some("todo".into()),
            to: Some("doing".into()),
            author: Some("Budi".into()),
            data: None,
        }
    }

    /// An occurrence is what the Events extension says it is.
    #[test]
    fn an_occurrence_is_what_the_extension_says_it_is() {
        let one = occurrence(&event(), "7.abc".into());
        assert_eq!(one.event_id, "7");
        assert_eq!(one.name, NAME);
        assert_eq!(one.timestamp, "2026-12-14T10:00:00Z");
        assert_eq!(one.cursor, "7.abc");
        assert_eq!(one.data.kind, "task.moved");
        assert_eq!(one.data.task, "api#3");
        assert_eq!(one.data.project, "api");
        assert_eq!(one.data.from.as_deref(), Some("todo"));
        assert_eq!(one.data.to.as_deref(), Some("doing"));
        assert_eq!(one.data.actor.as_deref(), Some("Budi"));
    }

    /// The names on the wire are the extension's, not ours.
    #[test]
    fn the_names_on_the_wire_are_the_extensions() {
        let json = serde_json::to_value(occurrence(&event(), "7.abc".into())).unwrap();
        assert!(json.get("eventId").is_some(), "{json}");
        assert!(json.get("name").is_some(), "{json}");
        assert!(json.get("timestamp").is_some(), "{json}");
        assert!(json.get("data").is_some(), "{json}");
        assert!(json.get("cursor").is_some(), "{json}");
    }

    /// A reader that asks for a kind gets that kind, and only that kind.
    #[test]
    fn a_filter_keeps_what_the_reader_asked_for() {
        let only_moved = Filter { kind: Some("task.moved".into()), project: None };
        assert!(only_moved.wants(&event()));
        let only_created = Filter { kind: Some("task.created".into()), project: None };
        assert!(!only_created.wants(&event()));
        // No filter at all means everything.
        assert!(Filter::default().wants(&event()));
    }

    /// A filter by project keeps only that project's changes.
    #[test]
    fn a_filter_by_project_keeps_only_that_project() {
        let api = Filter { kind: None, project: Some("api".into()) };
        assert!(api.wants(&event()));
        let web = Filter { kind: None, project: Some("web".into()) };
        assert!(!web.wants(&event()));
    }

    /// The board offers one type, and a reader can poll it.
    #[test]
    fn the_board_offers_one_type_a_reader_can_poll() {
        let list = list();
        assert_eq!(list.events.len(), 1);
        assert_eq!(list.events[0].name, NAME);
        assert!(list.events[0].delivery.contains(&"poll"));
    }
}

#[cfg(test)]
mod parse_tests {
    /// A custom request is what a method the board does not know would be.
    ///
    /// This is where the extension's methods have to arrive: rmcp parses a request it does
    /// not know into a custom one, and the board answers it there.
    #[test]
    fn a_method_the_board_does_not_know_parses_into_a_custom_request() {
        let json = serde_json::json!({
            "method": "events/list",
            "params": { "cursor": null }
        });
        let parsed = serde_json::from_value::<rmcp::model::ClientRequest>(json);
        match parsed {
            Ok(rmcp::model::ClientRequest::CustomRequest(request)) => {
                assert_eq!(request.method, "events/list");
            }
            Ok(other) => panic!("expected a custom request, got {other:?}"),
            Err(e) => panic!("a custom request could not be parsed: {e}"),
        }
    }
}
