//! The marketplace: installable templates for a tenant.

use axum::extract::{Path, State};
use craft_zero_core::query::{build_insert, build_select, insert_row, select_rows, ListParams};
use craft_zero_core::Scope;
use loco_rs::prelude::*;
use serde::Serialize;

use crate::{registry, scope};

/// A marketplace entry.
#[derive(Debug, Serialize)]
pub struct ItemResponse {
    pub id: i64,
    pub name: String,
    pub slug: String,
    pub description: Option<String>,
    pub category: Option<String>,
    pub icon: Option<String>,
    pub price_cents: i64,
    pub installed: bool,
}

/// The result of installing an item.
#[derive(Debug, Serialize)]
pub struct InstallResponse {
    pub item_id: i64,
    pub install_id: i64,
    pub created: Vec<String>,
}

/// List the published marketplace items.
#[debug_handler]
async fn index(auth: auth::JWT, State(ctx): State<AppContext>) -> Result<Response> {
    let scope = scope::from_claims(&auth.claims);
    let registry = registry::get(&ctx)?;

    let items = registry
        .require("marketplace_items")
        .map_err(|err| Error::BadRequest(err.to_string()))?;

    let params = ListParams {
        filters: vec![(
            "is_published".to_owned(),
            "eq".to_owned(),
            serde_json::Value::Bool(true),
        )],
        ..ListParams::default()
    }
    .normalised();

    let rows = select_rows(
        &ctx.db,
        &build_select(items, &Scope::global(), &params)
            .map_err(|err| Error::BadRequest(err.to_string()))?,
        items,
    )
    .await
    .map_err(|err| Error::string(&format!("{err}")))?;

    // Work out which items this tenant already installed.
    let installed_ids = installed_item_ids(&ctx, &scope).await;

    let data: Vec<ItemResponse> = rows
        .iter()
        .map(|row| {
            let id = row
                .get("id")
                .and_then(serde_json::Value::as_i64)
                .unwrap_or_default();
            ItemResponse {
                id,
                name: row
                    .get("name")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                slug: row
                    .get("slug")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                description: row
                    .get("description")
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_owned),
                category: row
                    .get("category")
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_owned),
                icon: row
                    .get("icon")
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_owned),
                price_cents: row
                    .get("price_cents")
                    .and_then(serde_json::Value::as_i64)
                    .unwrap_or(0),
                installed: installed_ids.contains(&id),
            }
        })
        .collect();

    format::json(serde_json::json!({ "data": data }))
}

/// The item ids this tenant has installed.
async fn installed_item_ids(ctx: &AppContext, scope: &Scope) -> Vec<i64> {
    let Ok(registry) = registry::get(ctx) else {
        return Vec::new();
    };
    let Ok(collection) = registry.require("marketplace_installs") else {
        return Vec::new();
    };
    let Ok(stmt) = build_select(collection, scope, &ListParams::default().normalised()) else {
        return Vec::new();
    };
    let Ok(rows) = select_rows(&ctx.db, &stmt, collection).await else {
        return Vec::new();
    };

    rows.iter()
        .filter_map(|row| row.get("item_id").and_then(serde_json::Value::as_i64))
        .collect()
}

/// Install a marketplace item into the caller's tenant.
#[debug_handler]
async fn install(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Path(item_id): Path<i64>,
) -> Result<Response> {
    let tenant_scope = Scope::tenant(scope::require_tenant(&scope::from_claims(&auth.claims))?);
    let registry = registry::get(&ctx)?;

    let items = registry
        .require("marketplace_items")
        .map_err(|err| Error::BadRequest(err.to_string()))?;

    // The item must exist and be published.
    let params = ListParams {
        filters: vec![
            (
                "id".to_owned(),
                "eq".to_owned(),
                serde_json::Value::from(item_id),
            ),
            (
                "is_published".to_owned(),
                "eq".to_owned(),
                serde_json::Value::Bool(true),
            ),
        ],
        ..ListParams::default()
    }
    .normalised();

    let rows = select_rows(
        &ctx.db,
        &build_select(items, &Scope::global(), &params)
            .map_err(|err| Error::BadRequest(err.to_string()))?,
        items,
    )
    .await
    .map_err(|err| Error::string(&format!("{err}")))?;

    let Some(item) = rows.first() else {
        return Err(Error::NotFound);
    };

    let manifest = item
        .get("manifest")
        .cloned()
        .unwrap_or_else(|| serde_json::json!({}));
    let created = apply_manifest(&ctx, &tenant_scope, &manifest).await?;

    let installs = registry
        .require("marketplace_installs")
        .map_err(|err| Error::BadRequest(err.to_string()))?;
    let stmt = build_insert(
        installs,
        &tenant_scope,
        &serde_json::json!({ "item_id": item_id }),
    )
    .map_err(|err| Error::BadRequest(err.to_string()))?;
    let install_id = insert_row(&ctx.db, &stmt)
        .await
        .map_err(|err| Error::string(&format!("{err}")))?;

    format::json(InstallResponse {
        item_id,
        install_id,
        created,
    })
}

/// Apply the manifest of a marketplace item.
///
/// A manifest is a list of `{ collection, values }` entries; each is inserted
/// into the tenant's own copy of that collection.
///
/// An entry may name the row it belongs to with `from`: the value is then the
/// id of the row that a previous entry created, which is how a template can
/// add statuses to the tracker it just created.
///
/// ```json
/// { "create": [
///     { "collection": "trackers", "key": "board", "values": { "name": "Board" } },
///     { "collection": "tracker_statuses", "from": { "tracker_id": "board" },
///       "values": { "name": "To Do", "slug": "to-do" } }
/// ] }
/// ```
async fn apply_manifest(
    ctx: &AppContext,
    tenant_scope: &Scope,
    manifest: &serde_json::Value,
) -> Result<Vec<String>> {
    let Some(entries) = manifest.get("create").and_then(serde_json::Value::as_array) else {
        return Ok(Vec::new());
    };

    let registry = registry::get(ctx)?;
    let mut created = Vec::new();
    // The ids of the rows this manifest created, keyed by the name an entry
    // gives itself.
    let mut created_ids: std::collections::HashMap<String, i64> = std::collections::HashMap::new();

    for entry in entries {
        let Some(collection_name) = entry.get("collection").and_then(serde_json::Value::as_str)
        else {
            continue;
        };
        let Some(values) = entry.get("values").and_then(serde_json::Value::as_object) else {
            continue;
        };

        let Ok(collection) = registry.require(collection_name) else {
            continue;
        };

        let mut body = values.clone();

        // Resolve the references to the rows created earlier in this manifest.
        if let Some(references) = entry.get("from").and_then(serde_json::Value::as_object) {
            for (column, source) in references {
                let Some(key) = source.as_str() else {
                    continue;
                };
                let Some(id) = created_ids.get(key) else {
                    continue;
                };
                body.insert(column.clone(), serde_json::Value::from(*id));
            }
        }

        let body = serde_json::Value::Object(body);
        let stmt = build_insert(collection, tenant_scope, &body)
            .map_err(|err| Error::BadRequest(format!("{collection_name}: {err}")))?;

        match insert_row(&ctx.db, &stmt).await {
            Ok(id) => {
                created.push(collection_name.to_owned());
                // Remember the row under every name the entry gave it.
                if let Some(key) = entry.get("key").and_then(serde_json::Value::as_str) {
                    created_ids.insert(key.to_owned(), id);
                }
            }
            Err(err) => {
                return Err(Error::string(&format!(
                    "could not create {collection_name}: {err}"
                )));
            }
        }
    }

    Ok(created)
}

/// The marketplace routes.
pub fn routes() -> Routes {
    Routes::new()
        .prefix("/api/marketplace")
        .add("", get(index))
        .add("/{id}/install", post(install))
}
