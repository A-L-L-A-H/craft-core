//! The inbox: what the signed-in user has to deal with.
//!
//! One endpoint answers "what is mine?". It gathers the rows across the
//! collections that refer to a user — the tasks assigned to them, the issues
//! they reported, the comments they wrote — into a single list, so the app
//! has one place to start the day.

use axum::extract::State;
use craft_zero_core::query::{build_select, select_rows, ListParams};
use loco_rs::prelude::*;
use serde::Serialize;

use crate::{references, registry, scope};

/// One item of work.
#[derive(Debug, Serialize)]
pub struct Item {
    /// The collection the row belongs to.
    pub collection: String,
    /// The row's id.
    pub id: i64,
    /// The row itself.
    pub record: serde_json::Value,
}

/// The inbox.
#[derive(Debug, Serialize)]
pub struct InboxResponse {
    /// The rows that name the user.
    pub items: Vec<Item>,
    /// How many there are.
    pub total: u64,
}

/// How many rows of each kind are gathered.
const LIMIT: usize = 25;

/// The inbox for the caller's tenant.
#[debug_handler]
async fn inbox(auth: auth::JWT, State(ctx): State<AppContext>) -> Result<Response> {
    let scope = scope::from_claims(&auth.claims);
    let Some(user_id) = scope::user_id(&auth.claims) else {
        // A session without the user id cannot say what is mine.
        return format::json(InboxResponse {
            items: Vec::new(),
            total: 0,
        });
    };

    let registry = registry::get(&ctx)?;

    // The collections that name a user, and the column that names them.
    let sources: [(&str, &str); 3] = [
        ("tasks", "assignee_id"),
        ("issues", "assignee_id"),
        ("task_comments", "user_id"),
    ];

    let mut items: Vec<Item> = Vec::new();

    for (collection_name, column) in sources {
        let Ok(collection) = registry.require(collection_name) else {
            continue;
        };

        let params = ListParams {
            filters: vec![(
                column.to_owned(),
                "eq".to_owned(),
                serde_json::Value::from(user_id),
            )],
            per_page: LIMIT as u64,
            ..ListParams::default()
        }
        .normalised();

        let Ok(stmt) = build_select(collection, &scope, &params) else {
            continue;
        };
        let Ok(mut records) = select_rows(&ctx.db, &stmt, collection).await else {
            continue;
        };

        // The rows a record points at are named beside their ids.
        let _ = references::resolve_all(&ctx, collection, &mut records, &scope).await;

        for record in records {
            let Some(id) = record.get("id").and_then(serde_json::Value::as_i64) else {
                continue;
            };
            items.push(Item {
                collection: collection_name.to_owned(),
                id,
                record,
            });
        }
    }

    // The newest first, so the thing that just happened is at the top.
    items.sort_by(|left, right| {
        right
            .record
            .get("created_at")
            .and_then(serde_json::Value::as_str)
            .cmp(
                &left
                    .record
                    .get("created_at")
                    .and_then(serde_json::Value::as_str),
            )
    });

    let total = items.len() as u64;

    format::json(InboxResponse { items, total })
}

/// The inbox routes.
pub fn routes() -> Routes {
    Routes::new().prefix("/api/inbox").add("", get(inbox))
}
