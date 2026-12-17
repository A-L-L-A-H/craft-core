//! Aggregated numbers for the dashboard.

use axum::extract::State;
use craft_zero_core::query::{
    build_count, build_group_count, count_rows, group_counts, ListParams,
};
use loco_rs::prelude::*;
use serde::Serialize;

use crate::{registry, scope};

/// A labelled count.
#[derive(Debug, Serialize)]
pub struct Count {
    pub label: String,
    pub count: u64,
}

/// The dashboard summary.
#[derive(Debug, Serialize)]
pub struct SummaryResponse {
    pub tasks: Vec<Count>,
    pub tickets: Vec<Count>,
    pub issues: Vec<Count>,
    pub projects: u64,
    pub workspaces: u64,
    pub teams: u64,
}

/// Count the rows of a collection, optionally grouped by a column.
async fn count_by(
    ctx: &AppContext,
    collection_name: &str,
    group_by: Option<&str>,
    scope: &craft_zero_core::Scope,
) -> Vec<Count> {
    let Ok(registry) = registry::get(ctx) else {
        return Vec::new();
    };
    let Some(collection) = registry.get(collection_name) else {
        return Vec::new();
    };

    let params = ListParams::default().normalised();

    let Ok(count_stmt) = build_count(collection, scope, &params) else {
        return Vec::new();
    };
    let Ok(total) = count_rows(&ctx.db, &count_stmt).await else {
        return Vec::new();
    };

    let Some(column) = group_by else {
        return vec![Count {
            label: "total".to_owned(),
            count: total,
        }];
    };

    // The breakdown comes from the data itself, so a status the product does
    // not know about — one a customer added, or one a template brought with
    // it — still shows up.
    let Ok(stmt) = build_group_count(collection, scope, column) else {
        return Vec::new();
    };
    let Ok(rows) = group_counts(&ctx.db, &stmt).await else {
        return Vec::new();
    };

    rows.into_iter()
        .map(|(label, count)| Count { label, count })
        .collect()
}

/// Build the dashboard summary for the caller's tenant.
#[debug_handler]
async fn summary(auth: auth::JWT, State(ctx): State<AppContext>) -> Result<Response> {
    let scope = scope::from_claims(&auth.claims);

    let tasks = count_by(&ctx, "tasks", Some("status"), &scope).await;
    let tickets = count_by(&ctx, "tickets", Some("status"), &scope).await;
    let issues = count_by(&ctx, "issues", Some("status"), &scope).await;

    let projects = count_by(&ctx, "projects", None, &scope)
        .await
        .first()
        .map_or(0, |c| c.count);
    let workspaces = count_by(&ctx, "workspaces", None, &scope)
        .await
        .first()
        .map_or(0, |c| c.count);
    let teams = count_by(&ctx, "teams", None, &scope)
        .await
        .first()
        .map_or(0, |c| c.count);

    format::json(SummaryResponse {
        tasks,
        tickets,
        issues,
        projects,
        workspaces,
        teams,
    })
}

/// The dashboard routes.
pub fn routes() -> Routes {
    Routes::new()
        .prefix("/api/dashboard")
        .add("/summary", get(summary))
}
