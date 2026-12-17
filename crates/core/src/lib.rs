//! Domain core for craft-zero.
//!
//! The domain is described as *data* rather than generated code: a [`registry`] of
//! [`schema::Collection`] definitions is built once at boot, turned into DDL, and
//! then queried through a single generic CRUD surface. Tenancy is enforced in
//! [`scope`] + [`query`], so every read and write is filtered by the caller's
//! tenant without any per-collection boilerplate.

// The lints below are about the shape of the documentation rather than its
// content. Every function here is internal to the crate and its error is
// mapped to an HTTP response a few layers up, so an `# Errors` section would
// only repeat what [`error::CoreError`] already says.
#![allow(clippy::missing_errors_doc, clippy::missing_panics_doc)]
// A getter that returns a value should be used, but the attribute on most of
// the accessors would be noise rather than documentation.
#![allow(clippy::must_use_candidate)]
// Some of the kinds map onto the same storage type — a reference is stored
// as the id it points at — so the arms share a body on purpose.
#![allow(clippy::match_same_arms)]
// The collection list reads as one table, which is clearer than splitting it
// across several functions.
#![allow(clippy::too_many_lines)]

pub mod error;
pub mod query;
pub mod registry;
pub mod schema;
pub mod scope;

pub use error::{CoreError, CoreResult};
pub use query::{ListParams, Page, PageMeta};
pub use registry::Registry;
pub use schema::{Collection, CollectionView, DefaultVal, Field, FieldKind, Visibility};
pub use scope::Scope;

/// Every collection in the product, in one place.
///
/// The order matters only for readability of generated DDL; the registry itself
/// is a map and lookups are by collection name.
#[must_use]
pub fn collections() -> Vec<Collection> {
    vec![
        // ---- Tenancy --------------------------------------------------------
        Collection::new("tenants", "tenants")
            .field("name", FieldKind::Text, true)
            .field("slug", FieldKind::Text, true)
            .field("plan", FieldKind::Text, false)
            .field("is_active", FieldKind::Bool, false)
            .default("plan", DefaultVal::Text("free".into()))
            .default("is_active", DefaultVal::Bool(true))
            .public(),
        // ---- Identity -------------------------------------------------------
        Collection::new("teams", "teams")
            .field("tenant_id", FieldKind::Int, true)
            .field("name", FieldKind::Text, true)
            .field("description", FieldKind::Text, false)
            .field("is_active", FieldKind::Bool, false)
            .default("is_active", DefaultVal::Bool(true))
            .tenant_scoped(),
        Collection::new("team_members", "team_members")
            .field("tenant_id", FieldKind::Int, true)
            .field("team_id", FieldKind::Int, true)
            .field("user_id", FieldKind::Int, true)
            .field("role", FieldKind::Text, false)
            .default("role", DefaultVal::Text("member".into()))
            .tenant_scoped()
            // A member list belongs to one team: a request scoped to a team
            // sees only that team's members, never the whole tenant.
            .team_scoped(),
        // ---- Structure ------------------------------------------------------
        Collection::new("workspaces", "workspaces")
            .field("tenant_id", FieldKind::Int, true)
            .field("name", FieldKind::Text, true)
            .field("slug", FieldKind::Text, true)
            .field("description", FieldKind::Text, false)
            .field("is_archived", FieldKind::Bool, false)
            .default("is_archived", DefaultVal::Bool(false))
            .tenant_scoped(),
        Collection::new("workspace_members", "workspace_members")
            .field("tenant_id", FieldKind::Int, true)
            .field("workspace_id", FieldKind::Ref("workspaces".into()), true)
            .field("user_id", FieldKind::Int, true)
            .field("role", FieldKind::Text, false)
            .default("role", DefaultVal::Text("member".into()))
            .tenant_scoped(),
        Collection::new("projects", "projects")
            .field("tenant_id", FieldKind::Int, true)
            .field("workspace_id", FieldKind::Ref("workspaces".into()), true)
            .field("name", FieldKind::Text, true)
            .field("key", FieldKind::Text, false)
            .field("description", FieldKind::Text, false)
            .field("status", FieldKind::Text, false)
            .field("is_archived", FieldKind::Bool, false)
            .default("status", DefaultVal::Text("active".into()))
            .default("is_archived", DefaultVal::Bool(false))
            .tenant_scoped(),
        // ---- Work -----------------------------------------------------------
        Collection::new("tasks", "tasks")
            .field("tenant_id", FieldKind::Int, true)
            .field("project_id", FieldKind::Ref("projects".into()), false)
            .field("workspace_id", FieldKind::Ref("workspaces".into()), false)
            .field("title", FieldKind::Text, true)
            .field("description", FieldKind::Text, false)
            .field("status", FieldKind::Text, false)
            .field("priority", FieldKind::Text, false)
            .field("assignee_id", FieldKind::Int, false)
            .field("due_at", FieldKind::DateTime, false)
            .field("position", FieldKind::Int, false)
            .default("status", DefaultVal::Text("todo".into()))
            .default("priority", DefaultVal::Text("normal".into()))
            .default("position", DefaultVal::Int(0))
            .tenant_scoped(),
        Collection::new("task_comments", "task_comments")
            .field("tenant_id", FieldKind::Int, true)
            .field("task_id", FieldKind::Ref("tasks".into()), true)
            .field("user_id", FieldKind::Int, false)
            .field("body", FieldKind::Text, true)
            .tenant_scoped(),
        Collection::new("tickets", "tickets")
            .field("tenant_id", FieldKind::Int, true)
            .field("project_id", FieldKind::Ref("projects".into()), false)
            .field("title", FieldKind::Text, true)
            .field("body", FieldKind::Text, false)
            .field("status", FieldKind::Text, false)
            .field("priority", FieldKind::Text, false)
            .field("reporter_id", FieldKind::Int, false)
            .field("due_at", FieldKind::DateTime, false)
            .default("status", DefaultVal::Text("open".into()))
            .default("priority", DefaultVal::Text("normal".into()))
            .tenant_scoped(),
        Collection::new("issues", "issues")
            .field("tenant_id", FieldKind::Int, true)
            .field("project_id", FieldKind::Ref("projects".into()), false)
            .field("tracker_id", FieldKind::Ref("trackers".into()), false)
            .field("title", FieldKind::Text, true)
            .field("body", FieldKind::Text, false)
            .field("status", FieldKind::Text, false)
            .field("priority", FieldKind::Text, false)
            .field("reporter_id", FieldKind::Int, false)
            .field("assignee_id", FieldKind::Int, false)
            .default("status", DefaultVal::Text("open".into()))
            .default("priority", DefaultVal::Text("normal".into()))
            .tenant_scoped(),
        // ---- Trackers -------------------------------------------------------
        Collection::new("trackers", "trackers")
            .field("tenant_id", FieldKind::Int, true)
            .field("name", FieldKind::Text, true)
            .field("slug", FieldKind::Text, true)
            .field("description", FieldKind::Text, false)
            .field("is_public", FieldKind::Bool, false)
            .default("is_public", DefaultVal::Bool(false))
            .tenant_scoped(),
        Collection::new("tracker_statuses", "tracker_statuses")
            .field("tenant_id", FieldKind::Int, true)
            .field("tracker_id", FieldKind::Ref("trackers".into()), true)
            .field("name", FieldKind::Text, true)
            .field("slug", FieldKind::Text, true)
            .field("category", FieldKind::Text, false)
            .field("position", FieldKind::Int, false)
            .default("category", DefaultVal::Text("open".into()))
            .default("position", DefaultVal::Int(0))
            .tenant_scoped(),
        // ---- Marketplace ----------------------------------------------------
        Collection::new("marketplace_items", "marketplace_items")
            .field("name", FieldKind::Text, true)
            .field("slug", FieldKind::Text, true)
            .field("description", FieldKind::Text, false)
            .field("category", FieldKind::Text, false)
            .field("icon", FieldKind::Text, false)
            .field("is_published", FieldKind::Bool, false)
            .field("price_cents", FieldKind::Int, false)
            .field("manifest", FieldKind::Json, false)
            .default("is_published", DefaultVal::Bool(false))
            .default("price_cents", DefaultVal::Int(0))
            .public(),
        Collection::new("marketplace_installs", "marketplace_installs")
            .field("tenant_id", FieldKind::Int, true)
            .field("item_id", FieldKind::Ref("marketplace_items".into()), true)
            .field("installed_at", FieldKind::DateTime, false)
            .tenant_scoped(),
        // ---- Onboarding -----------------------------------------------------
        Collection::new("onboarding_states", "onboarding_states")
            .field("tenant_id", FieldKind::Int, true)
            .field("user_id", FieldKind::Int, false)
            .field("workspace_id", FieldKind::Int, false)
            .field("team_id", FieldKind::Int, false)
            .field("step", FieldKind::Text, false)
            .field("completed", FieldKind::Bool, false)
            .field("payload", FieldKind::Json, false)
            .default("step", DefaultVal::Text("start".into()))
            .default("completed", DefaultVal::Bool(false))
            .tenant_scoped(),
    ]
}

/// Convenience: build the registry from the canonical collection list.
#[must_use]
pub fn default_registry() -> Registry {
    Registry::new(&collections())
}
