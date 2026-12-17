//! Resolving which tenant and team a user belongs to.
//!
//! A user may belong to several tenants; the first membership wins for now and
//! becomes the active scope carried in the JWT.

use craft_zero_core::query::{build_select, select_rows, ListParams};
use craft_zero_core::Scope;
use loco_rs::prelude::*;

/// Find the active tenant and team for a user.
///
/// Returns `(tenant_id, team_id)`, either of which may be `None` when the user
/// has not been attached to a tenant yet.
pub async fn for_user(ctx: &AppContext, user_id: i64) -> (Option<i64>, Option<i64>) {
    let Ok(registry) = crate::registry::get(ctx) else {
        return (None, None);
    };
    let Ok(collection) = registry.require("team_members") else {
        return (None, None);
    };

    // The membership rows are keyed by the numeric user id.
    let params = ListParams {
        filters: vec![(
            "user_id".to_owned(),
            "eq".to_owned(),
            serde_json::Value::from(user_id),
        )],
        ..ListParams::default()
    }
    .normalised();

    // Memberships are read across tenants here on purpose: this is the lookup
    // that decides *which* tenant the caller belongs to, so it cannot itself
    // be scoped to one.
    let Ok(stmt) = build_select(collection, &Scope::unrestricted(), &params) else {
        return (None, None);
    };
    let Ok(rows) = select_rows(&ctx.db, &stmt, collection).await else {
        return (None, None);
    };

    let Some(row) = rows.first() else {
        return (None, None);
    };

    let tenant_id = row.get("tenant_id").and_then(serde_json::Value::as_i64);
    let team_id = row.get("team_id").and_then(serde_json::Value::as_i64);

    (tenant_id, team_id)
}
