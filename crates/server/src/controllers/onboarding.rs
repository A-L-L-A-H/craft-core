//! Onboarding: turning a fresh account into a working tenant.
//!
//! The wizard creates the tenant, a team, a workspace and a starter project in
//! one step, then records its progress so the UI can resume where it left off.

use axum::extract::{Path, State};
use craft_zero_core::query::{build_insert, build_select, insert_row, select_rows, ListParams};
use craft_zero_core::{Collection, Scope};
use loco_rs::prelude::*;
use serde::{Deserialize, Serialize};

use crate::{registry, scope};

/// The body of the onboarding start request.
#[derive(Debug, Deserialize)]
pub struct StartParams {
    /// The tenant (organisation) name.
    pub tenant_name: String,
    /// The first workspace name. Defaults to "My Workspace".
    #[serde(default)]
    pub workspace_name: Option<String>,
    /// The first team name. Defaults to "My Team".
    #[serde(default)]
    pub team_name: Option<String>,
    /// Whether to seed a starter project. Defaults to true.
    #[serde(default = "default_true")]
    pub with_starter_project: bool,
}

const fn default_true() -> bool {
    true
}

/// The result of the onboarding start.
#[derive(Debug, Serialize)]
pub struct StartResponse {
    pub tenant_id: i64,
    pub workspace_id: i64,
    pub team_id: i64,
    pub project_id: Option<i64>,
    pub step: String,
    pub completed: bool,
    /// A new token scoped to the tenant, when one was just created.
    pub token: Option<String>,
}

/// The current onboarding state.
#[derive(Debug, Serialize)]
pub struct StateResponse {
    pub step: String,
    pub completed: bool,
    pub tenant_id: Option<i64>,
    pub workspace_id: Option<i64>,
    pub team_id: Option<i64>,
}

/// Turn a name into a URL-safe slug.
fn slugify(value: &str) -> String {
    let slug: String = value
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let slug = slug
        .split('-')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    if slug.is_empty() {
        "workspace".to_owned()
    } else {
        slug
    }
}

/// Insert a row into a collection and return its id.
async fn insert_record(
    ctx: &AppContext,
    collection_name: &str,
    scope: &Scope,
    body: &serde_json::Value,
) -> Result<i64> {
    let registry = registry::get(ctx)?;
    let collection: &Collection = registry
        .require(collection_name)
        .map_err(|err| Error::BadRequest(err.to_string()))?;

    let stmt =
        build_insert(collection, scope, body).map_err(|err| Error::BadRequest(err.to_string()))?;

    insert_row(&ctx.db, &stmt)
        .await
        .map_err(|err| Error::string(&format!("{err}")))
}

/// Read the onboarding state for the caller's tenant.
#[debug_handler]
async fn state(auth: auth::JWT, State(ctx): State<AppContext>) -> Result<Response> {
    let scope = scope::from_claims(&auth.claims);

    let registry = registry::get(&ctx)?;
    let collection = registry
        .require("onboarding_states")
        .map_err(|err| Error::BadRequest(err.to_string()))?;

    let params = ListParams::default().normalised();
    let rows = select_rows(
        &ctx.db,
        &build_select(collection, &scope, &params)
            .map_err(|err| Error::BadRequest(err.to_string()))?,
        collection,
    )
    .await
    .map_err(|err| Error::string(&format!("{err}")))?;

    let Some(tenant_id) = scope.tenant_id else {
        return format::json(StateResponse {
            step: "start".to_owned(),
            completed: false,
            tenant_id: None,
            workspace_id: None,
            team_id: None,
        });
    };

    let Some(row) = rows.first() else {
        return format::json(StateResponse {
            step: "start".to_owned(),
            completed: false,
            tenant_id: Some(tenant_id),
            workspace_id: None,
            team_id: None,
        });
    };

    format::json(StateResponse {
        step: row
            .get("step")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("start")
            .to_owned(),
        completed: row
            .get("completed")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false),
        tenant_id: Some(tenant_id),
        workspace_id: row.get("workspace_id").and_then(serde_json::Value::as_i64),
        team_id: row.get("team_id").and_then(serde_json::Value::as_i64),
    })
}

/// Start the onboarding flow.
///
/// A user without a tenant gets one created here, plus a team membership, and
/// receives a **new token** scoped to it. The workspace and starter project are
/// created in the same tenant.
#[debug_handler]
async fn start(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Json(params): Json<StartParams>,
) -> Result<Response> {
    let tenant_name = params.tenant_name.trim();
    if tenant_name.is_empty() {
        return Err(Error::BadRequest("the tenant name is required".to_owned()));
    }

    let user = crate::models::users::Model::find_by_pid(&ctx.db, &auth.claims.pid).await?;

    let workspace_name = params
        .workspace_name
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("My Workspace")
        .to_owned();
    let team_name = params
        .team_name
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("My Team")
        .to_owned();

    let existing = scope::from_claims(&auth.claims);

    // A user without a tenant becomes the owner of a new one. A user with one
    // keeps it: the id always comes from the token, never the body.
    let (tenant_id, team_id, token) = if let Some(tenant_id) = existing.tenant_id {
        (tenant_id, existing.team_id, None)
    } else {
        let tenant_id = insert_record(
            &ctx,
            "tenants",
            &Scope::unrestricted(),
            &serde_json::json!({
                "name": tenant_name,
                "slug": slugify(tenant_name),
                "plan": "free",
            }),
        )
        .await?;

        let tenant_scope = Scope::tenant(tenant_id);
        let team_id = insert_record(
            &ctx,
            "teams",
            &tenant_scope,
            &serde_json::json!({
                "name": team_name,
                "description": "Created during onboarding",
            }),
        )
        .await?;

        insert_record(
            &ctx,
            "team_members",
            // `team_members` is team-scoped, so the insert needs the team
            // it belongs to; the scope supplies it and ignores the body.
            &Scope::team(tenant_id, team_id),
            &serde_json::json!({
                "user_id": user.id,
                "role": "owner",
            }),
        )
        .await?;

        // Hand back a token scoped to the new tenant so the client can
        // keep working without logging in again.
        let jwt_secret = ctx.config.get_jwt_config()?;
        let claims = scope::claims_for(user.id, Some(tenant_id), Some(team_id));
        let token = user
            .generate_jwt_with_claims(&jwt_secret.secret, jwt_secret.expiration, claims)
            .map_err(|err| Error::string(&err.to_string()))?;

        (tenant_id, Some(team_id), Some(token))
    };

    let tenant_scope = Scope::tenant(tenant_id);

    let team_id = match team_id {
        Some(team_id) => team_id,
        None => {
            insert_record(
                &ctx,
                "teams",
                &tenant_scope,
                &serde_json::json!({
                    "name": team_name,
                    "description": "Created during onboarding",
                }),
            )
            .await?
        }
    };

    let workspace_id = insert_record(
        &ctx,
        "workspaces",
        &tenant_scope,
        &serde_json::json!({
            "name": workspace_name,
            "slug": slugify(&workspace_name),
        }),
    )
    .await?;

    let project_id = if params.with_starter_project {
        Some(
            insert_record(
                &ctx,
                "projects",
                &tenant_scope,
                &serde_json::json!({
                    "workspace_id": workspace_id,
                    "name": "Getting started",
                    "key": "START",
                    "description": "Your first project. Add tasks, tickets and issues here.",
                }),
            )
            .await?,
        )
    } else {
        None
    };

    insert_record(
        &ctx,
        "onboarding_states",
        &tenant_scope,
        &serde_json::json!({
            "step": "done",
            "completed": true,
            "workspace_id": workspace_id,
            "team_id": team_id,
            "payload": serde_json::json!({ "tenant_name": tenant_name }),
        }),
    )
    .await?;

    format::json(StartResponse {
        tenant_id,
        workspace_id,
        team_id,
        project_id,
        step: "done".to_owned(),
        completed: true,
        token,
    })
}

/// Mark the onboarding as complete without creating anything.
#[debug_handler]
async fn complete(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Path(_id): Path<i64>,
) -> Result<Response> {
    let tenant_scope = Scope::tenant(scope::require_tenant(&scope::from_claims(&auth.claims))?);

    insert_record(
        &ctx,
        "onboarding_states",
        &tenant_scope,
        &serde_json::json!({ "step": "done", "completed": true }),
    )
    .await?;

    format::json(serde_json::json!({ "completed": true }))
}

/// The onboarding routes.
pub fn routes() -> Routes {
    Routes::new()
        .prefix("/api/onboarding")
        .add("/state", get(state))
        .add("/start", post(start))
        .add("/complete/{id}", post(complete))
}
