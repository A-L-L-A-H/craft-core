//! The generic collection API.
//!
//! One set of routes serves every domain concept. The collection name is looked
//! up in the registry; unknown names are a 404 and every query is scoped to the
//! caller's tenant.

use axum::extract::{Path, Query, State};
use craft_zero_core::query::{
    build_count, build_delete, build_insert, build_select, build_select_one, build_update,
    count_rows, delete_row, insert_row, select_one, select_rows, update_row, ListParams, Page,
    PageMeta,
};
use craft_zero_core::CoreError;
use loco_rs::prelude::*;
use serde::{Deserialize, Serialize};

use crate::{references, registry, scope};

/// Query parameters accepted by the list endpoint.
#[derive(Debug, Deserialize)]
pub struct ListQuery {
    pub page: Option<u64>,
    pub per_page: Option<u64>,
    /// Column to sort by; prefix with `-` for descending.
    pub sort: Option<String>,
    /// A term to look for in the text columns.
    pub search: Option<String>,
    /// Filters, given as `filter[column]=operator:value`.
    #[serde(flatten)]
    pub filter: std::collections::HashMap<String, String>,
}

/// The body of a create request.
#[derive(Debug, Serialize)]
pub struct RecordResponse {
    pub data: serde_json::Value,
}

fn map_error(err: CoreError) -> Error {
    match err {
        CoreError::UnknownCollection(_name) => Error::NotFound,
        CoreError::UnknownField { collection, field } => Error::BadRequest(format!(
            "unknown field `{field}` on collection `{collection}`"
        )),
        CoreError::MissingField(field) => Error::BadRequest(format!("field `{field}` is required")),
        CoreError::InvalidField(message) => Error::BadRequest(message),
        CoreError::NotFound => Error::NotFound,
        CoreError::Unscoped => {
            Error::Unauthorized("this account is not attached to a tenant".to_owned())
        }
        CoreError::Database(message) => Error::string(&message),
        CoreError::Serialization(message) => Error::string(&message),
    }
}

/// Parse the `filter[column]=operator:value` parameters.
fn parse_filters(
    collection: &craft_zero_core::Collection,
    raw: &std::collections::HashMap<String, String>,
) -> Result<Vec<(String, String, serde_json::Value)>> {
    let mut filters = Vec::new();

    for (key, value) in raw {
        let Some(column) = key
            .strip_prefix("filter[")
            .and_then(|k| k.strip_suffix(']'))
        else {
            continue;
        };

        let (operator, raw_value) = value.split_once(':').ok_or_else(|| {
            Error::BadRequest(format!(
                "filter `{column}` must use the `operator:value` form, e.g. `eq:todo`"
            ))
        })?;

        if !collection.has_column(column) {
            return Err(Error::BadRequest(format!(
                "unknown field `{column}` on collection `{}`",
                collection.name
            )));
        }

        // The value is parsed against the column type so numbers stay numbers.
        // The `id` column counts as an integer even though it is not a
        // declared field.
        let kind = collection.column_kind(column);

        // The `in` operator takes a list; every other operator takes one
        // value.
        if operator == "in" || operator == "not_in" {
            let values: Vec<serde_json::Value> = raw_value
                .split(',')
                .map(str::trim)
                .filter(|part| !part.is_empty())
                .map(|part| parse_value(part, &kind))
                .collect();

            if values.is_empty() {
                return Err(Error::BadRequest(format!(
                    "the `{operator}` filter on `{column}` needs at least one value"
                )));
            }

            filters.push((
                column.to_owned(),
                operator.to_owned(),
                serde_json::Value::Array(values),
            ));
            continue;
        }

        filters.push((
            column.to_owned(),
            operator.to_owned(),
            parse_value(raw_value, &kind),
        ));
    }

    Ok(filters)
}

/// Parse a filter value against the type of its column.
///
/// A value that does not match the type is kept as text rather than
/// rejected, so a filter on the wrong kind of column simply matches nothing
/// instead of failing the whole request.
fn parse_value(raw: &str, kind: &craft_zero_core::FieldKind) -> serde_json::Value {
    match kind {
        craft_zero_core::FieldKind::Int => raw.parse::<i64>().map_or_else(
            |_| serde_json::Value::String(raw.to_owned()),
            serde_json::Value::from,
        ),
        craft_zero_core::FieldKind::Float => raw.parse::<f64>().map_or_else(
            |_| serde_json::Value::String(raw.to_owned()),
            serde_json::Value::from,
        ),
        craft_zero_core::FieldKind::Bool => match raw {
            "true" => serde_json::Value::Bool(true),
            "false" => serde_json::Value::Bool(false),
            _ => serde_json::Value::String(raw.to_owned()),
        },
        _ => serde_json::Value::String(raw.to_owned()),
    }
}

/// List the records of a collection.
#[debug_handler]
async fn index(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Path(name): Path<String>,
    Query(query): Query<ListQuery>,
) -> Result<Response> {
    let registry = registry::get(&ctx)?;
    let collection = registry.require(&name).map_err(map_error)?;
    let scope = scope::from_claims(&auth.claims);

    let params = ListParams {
        page: query.page.unwrap_or(1),
        per_page: query.per_page.unwrap_or(20),
        sort: query.sort,
        filters: parse_filters(collection, &query.filter)?,
        search: query.search.filter(|term| !term.trim().is_empty()),
    }
    .normalised();

    let total = count_rows(
        &ctx.db,
        &build_count(collection, &scope, &params).map_err(map_error)?,
    )
    .await
    .map_err(|err| Error::string(&format!("{err}")))?;

    let mut data = select_rows(
        &ctx.db,
        &build_select(collection, &scope, &params).map_err(map_error)?,
        collection,
    )
    .await
    .map_err(|err| Error::string(&format!("{err}")))?;

    // The rows a record points at are named beside their ids, so the
    // interface can show "Getting started" rather than "3".
    references::resolve_all(&ctx, collection, &mut data, &scope).await?;

    format::json(Page {
        data,
        meta: PageMeta {
            page: params.page,
            per_page: params.per_page,
            total,
            total_pages: params.total_pages(total),
        },
    })
}

/// Fetch a single record.
#[debug_handler]
async fn show(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Path((name, id)): Path<(String, i64)>,
) -> Result<Response> {
    let registry = registry::get(&ctx)?;
    let collection = registry.require(&name).map_err(map_error)?;
    let scope = scope::from_claims(&auth.claims);

    let mut row = select_one(
        &ctx.db,
        &build_select_one(collection, &scope, id).map_err(map_error)?,
        collection,
    )
    .await
    .map_err(|err| Error::string(&format!("{err}")))?;

    if let Some(record) = row.as_mut() {
        let mut records = vec![std::mem::take(record)];
        references::resolve_all(&ctx, collection, &mut records, &scope).await?;
        *record = records.remove(0);
    }

    match row {
        Some(row) => format::json(RecordResponse { data: row }),
        None => Err(Error::NotFound),
    }
}

/// Create a record.
#[debug_handler]
async fn create(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Path(name): Path<String>,
    Json(body): Json<serde_json::Value>,
) -> Result<Response> {
    let registry = registry::get(&ctx)?;
    let collection = registry.require(&name).map_err(map_error)?;
    let scope = scope::from_claims(&auth.claims);

    let stmt = build_insert(collection, &scope, &body).map_err(map_error)?;
    let id = insert_row(&ctx.db, &stmt)
        .await
        .map_err(|err| Error::string(&format!("{err}")))?;

    let row = select_one(
        &ctx.db,
        &build_select_one(collection, &scope, id).map_err(map_error)?,
        collection,
    )
    .await
    .map_err(|err| Error::string(&format!("{err}")))?;

    match row {
        Some(row) => format::json(RecordResponse { data: row }),
        None => Err(Error::string("the record could not be read back")),
    }
}

/// Update a record.
#[debug_handler]
async fn update(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Path((name, id)): Path<(String, i64)>,
    Json(body): Json<serde_json::Value>,
) -> Result<Response> {
    let registry = registry::get(&ctx)?;
    let collection = registry.require(&name).map_err(map_error)?;
    let scope = scope::from_claims(&auth.claims);

    let stmt = build_update(collection, &scope, id, &body).map_err(map_error)?;
    let affected = update_row(&ctx.db, &stmt)
        .await
        .map_err(|err| Error::string(&format!("{err}")))?;

    if affected == 0 {
        return Err(Error::NotFound);
    }

    let row = select_one(
        &ctx.db,
        &build_select_one(collection, &scope, id).map_err(map_error)?,
        collection,
    )
    .await
    .map_err(|err| Error::string(&format!("{err}")))?;

    match row {
        Some(row) => format::json(RecordResponse { data: row }),
        None => Err(Error::NotFound),
    }
}

/// Delete a record.
#[debug_handler]
async fn destroy(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Path((name, id)): Path<(String, i64)>,
) -> Result<Response> {
    let registry = registry::get(&ctx)?;
    let collection = registry.require(&name).map_err(map_error)?;
    let scope = scope::from_claims(&auth.claims);

    let stmt = build_delete(collection, &scope, id).map_err(map_error)?;
    let affected = delete_row(&ctx.db, &stmt)
        .await
        .map_err(|err| Error::string(&format!("{err}")))?;

    if affected == 0 {
        return Err(Error::NotFound);
    }

    format::json(serde_json::json!({ "deleted": true, "id": id }))
}

/// The collection routes.
pub fn routes() -> Routes {
    Routes::new()
        .prefix("/api/collections")
        .add("/{name}", get(index))
        .add("/{name}", post(create))
        .add("/{name}/{id}", get(show))
        .add("/{name}/{id}", put(update))
        .add("/{name}/{id}", patch(update))
        .add("/{name}/{id}", delete(destroy))
}
