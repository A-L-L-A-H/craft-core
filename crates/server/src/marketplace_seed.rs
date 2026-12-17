//! Seeding the marketplace.
//!
//! The marketplace items are not a Loco entity — they live in the runtime
//! collection registry like every other domain table — so they are seeded
//! through the registry rather than through `db::seed`.
//!
//! Seeding is idempotent: an item that is already there is left alone, so
//! booting twice does not duplicate the catalogue.

use craft_zero_core::query::{build_insert, insert_row};
use craft_zero_core::Scope;
use loco_rs::prelude::*;
use serde::Deserialize;

/// One row of `marketplace_items.yaml`.
///
/// The `id` is only there so the fixture reads like a database row; the
/// database assigns the id itself.
#[derive(Debug, Deserialize)]
struct ItemFixture {
    #[serde(rename = "id")]
    _id: i64,
    name: String,
    slug: String,
    description: Option<String>,
    category: Option<String>,
    icon: Option<String>,
    is_published: bool,
    price_cents: i64,
    manifest: serde_json::Value,
}

/// Seed the marketplace from the fixture file.
///
/// A fixture that cannot be read is reported but does not stop the boot: the
/// marketplace is optional, the rest of the app is not.
pub async fn seed(ctx: &AppContext, base: &std::path::Path) -> Result<()> {
    let path = base.join("marketplace_items.yaml");
    if !path.exists() {
        return Ok(());
    }

    let contents = match std::fs::read_to_string(&path) {
        Ok(contents) => contents,
        Err(err) => {
            tracing::warn!(%err, path = %path.display(), "could not read the marketplace fixture");
            return Ok(());
        }
    };

    let items: Vec<ItemFixture> = match serde_yaml::from_str(&contents) {
        Ok(items) => items,
        Err(err) => {
            tracing::warn!(%err, path = %path.display(), "could not parse the marketplace fixture");
            return Ok(());
        }
    };

    let registry = crate::registry::get(ctx)?;
    let collection = registry
        .require("marketplace_items")
        .map_err(|err| Error::string(&format!("{err}")))?;

    for item in items {
        // An item that is already there is left as it is, so a template can be
        // edited in the database without the seed overwriting it.
        if item_exists(ctx, collection, &item.slug).await {
            continue;
        }

        let body = serde_json::json!({
            "name": item.name,
            "slug": item.slug,
            "description": item.description,
            "category": item.category,
            "icon": item.icon,
            "is_published": item.is_published,
            "price_cents": item.price_cents,
            "manifest": item.manifest,
        });

        // The marketplace is a public collection: it has no tenant.
        let stmt = build_insert(collection, &Scope::unrestricted(), &body)
            .map_err(|err| Error::string(&format!("{err}")))?;

        match insert_row(&ctx.db, &stmt).await {
            Ok(_) => tracing::info!(slug = %item.slug, "seeded a marketplace item"),
            Err(err) => {
                tracing::warn!(%err, slug = %item.slug, "could not seed the marketplace item");
            }
        }
    }

    Ok(())
}

/// Whether a marketplace item with this slug already exists.
async fn item_exists(
    ctx: &AppContext,
    collection: &craft_zero_core::Collection,
    slug: &str,
) -> bool {
    let params = craft_zero_core::query::ListParams {
        filters: vec![(
            "slug".to_owned(),
            "eq".to_owned(),
            serde_json::Value::String(slug.to_owned()),
        )],
        ..Default::default()
    }
    .normalised();

    let Ok(stmt) =
        craft_zero_core::query::build_select(collection, &Scope::unrestricted(), &params)
    else {
        return false;
    };

    craft_zero_core::query::select_rows(&ctx.db, &stmt, collection)
        .await
        .is_ok_and(|rows| !rows.is_empty())
}
