//! Resolving the references in a page of records.
//!
//! A record carries the id of the row it points at — `project_id`, `tracker_id`
//! — which is a number the reader has to look up. This module turns those ids
//! into the names of the rows they point at, so the interface can show
//! "Getting started" instead of "3".
//!
//! The lookups are done one per target collection per page rather than one per
//! row, so a page of fifty records costs a handful of queries rather than
//! fifty.

use craft_zero_core::query::{build_select, select_rows, ListParams};
use craft_zero_core::Scope;
use loco_rs::prelude::*;
use serde_json::{Map, Value};

/// The name shown for a row that could not be found.
const MISSING: &str = "—";

/// Add the referenced rows to the records.
///
/// The `references` are the fields of the collection that point at another
/// one, and the `target` is the collection they point at. The target rows are
/// looked up once and every record that refers to them is filled in.
pub async fn resolve(
    ctx: &AppContext,
    target: &str,
    records: &mut [Value],
    references: &[String],
    scope: &Scope,
) -> Result<()> {
    if records.is_empty() || references.is_empty() {
        return Ok(());
    }

    let registry = crate::registry::get(ctx)?;
    let Ok(collection) = registry.require(target) else {
        return Ok(());
    };

    // The ids worth looking up: every value of every reference field.
    let mut wanted: std::collections::HashSet<i64> = std::collections::HashSet::new();
    for record in records.iter() {
        for reference in references {
            if let Some(id) = record.get(reference).and_then(Value::as_i64) {
                wanted.insert(id);
            }
        }
    }

    if wanted.is_empty() {
        return Ok(());
    }

    let names = lookup(ctx, collection, &wanted, scope).await?;
    if names.is_empty() {
        return Ok(());
    }

    for record in records.iter_mut() {
        let Some(map) = record.as_object_mut() else {
            continue;
        };
        for reference in references {
            let Some(id) = map.get(reference).and_then(Value::as_i64) else {
                continue;
            };
            let label = names
                .get(&id)
                .cloned()
                .unwrap_or_else(|| MISSING.to_owned());
            // The resolved name travels beside the id, under the field name
            // with a suffix, so the interface can show both.
            map.insert(format!("{reference}_label"), Value::from(label));
        }
    }

    Ok(())
}

/// Look up the names of the wanted ids in one query.
async fn lookup(
    ctx: &AppContext,
    collection: &craft_zero_core::Collection,
    wanted: &std::collections::HashSet<i64>,
    scope: &Scope,
) -> Result<std::collections::HashMap<i64, String>> {
    let params = ListParams::default().normalised();
    let Ok(stmt) = build_select(collection, scope, &params) else {
        return Ok(std::collections::HashMap::new());
    };
    let Ok(rows) = select_rows(&ctx.db, &stmt, collection).await else {
        return Ok(std::collections::HashMap::new());
    };

    let mut names = std::collections::HashMap::new();
    for row in rows {
        let Some(id) = row.get("id").and_then(Value::as_i64) else {
            continue;
        };
        if !wanted.contains(&id) {
            continue;
        }
        names.insert(id, label_of(&row));
    }

    Ok(names)
}

/// The text to show for a row.
///
/// The name is preferred; a row without one falls back to its title, and then
/// to its slug.
fn label_of(row: &Value) -> String {
    let Some(map) = row.as_object() else {
        return MISSING.to_owned();
    };

    for key in ["name", "title", "slug"] {
        if let Some(text) = map.get(key).and_then(Value::as_str) {
            if !text.is_empty() {
                return text.to_owned();
            }
        }
    }

    MISSING.to_owned()
}

/// The references of a collection, and where they point.
///
/// A field is a reference when it is declared as one, or when it is named
/// after another collection. The declared kind comes first: it is the
/// authoritative answer.
pub fn references_of(
    registry: &craft_zero_core::Registry,
    collection: &craft_zero_core::Collection,
) -> Vec<(String, String)> {
    let mut references = Vec::new();

    for field in &collection.fields {
        let Some(target) = field.reference() else {
            continue;
        };
        if registry.contains(target) {
            references.push((field.name.clone(), target.to_owned()));
        }
    }

    references
}

/// The rows of a page with their references resolved.
pub async fn resolve_all(
    ctx: &AppContext,
    collection: &craft_zero_core::Collection,
    records: &mut [Value],
    scope: &Scope,
) -> Result<()> {
    let registry = crate::registry::get(ctx)?;

    for (reference, target) in references_of(&registry, collection) {
        let fields = vec![reference];
        resolve(ctx, &target, records, &fields, scope).await?;
    }

    // The fields that name a person point at the `users` table, which is a
    // Loco entity rather than a collection in the registry, so they are
    // resolved on their own.
    resolve_people(ctx, collection, records).await;

    Ok(())
}

/// The fields of a collection that name a person.
fn people_fields(collection: &craft_zero_core::Collection) -> Vec<String> {
    collection
        .fields
        .iter()
        .filter(|field| {
            field.name == "user_id" || field.name == "assignee_id" || field.name == "reporter_id"
        })
        .map(|field| field.name.clone())
        .collect()
}

/// Name the people the records refer to.
///
/// The people live in the `users` table, which the registry does not own, so
/// they are read through the entity instead of through the generic query
/// layer.
async fn resolve_people(
    ctx: &AppContext,
    collection: &craft_zero_core::Collection,
    records: &mut [Value],
) {
    let fields = people_fields(collection);
    if fields.is_empty() || records.is_empty() {
        return;
    }

    let mut wanted: std::collections::HashSet<i64> = std::collections::HashSet::new();
    for record in records.iter() {
        for field in &fields {
            if let Some(id) = record.get(field).and_then(Value::as_i64) {
                wanted.insert(id);
            }
        }
    }

    if wanted.is_empty() {
        return;
    }

    let names = user_names(ctx, &wanted).await;
    if names.is_empty() {
        return;
    }

    for record in records.iter_mut() {
        let Some(map) = record.as_object_mut() else {
            continue;
        };
        for field in &fields {
            let Some(id) = map.get(field).and_then(Value::as_i64) else {
                continue;
            };
            let label = names
                .get(&id)
                .cloned()
                .unwrap_or_else(|| MISSING.to_owned());
            map.insert(format!("{field}_label"), Value::from(label));
        }
    }
}

/// The names of the wanted users, read in one query.
async fn user_names(
    ctx: &AppContext,
    wanted: &std::collections::HashSet<i64>,
) -> std::collections::HashMap<i64, String> {
    use sea_orm::ColumnTrait;
    use sea_orm::EntityTrait;
    use sea_orm::QueryFilter;

    let ids: Vec<i64> = wanted.iter().copied().collect();

    let Ok(rows) = crate::models::_entities::users::Entity::find()
        .filter(crate::models::_entities::users::Column::Id.is_in(ids))
        .all(&ctx.db)
        .await
    else {
        return std::collections::HashMap::new();
    };

    rows.into_iter().map(|user| (user.id, user.name)).collect()
}

/// The empty map a record without references carries.
#[must_use]
pub fn empty_labels() -> Map<String, Value> {
    Map::new()
}
