//! Serves the collection registry so the frontend can build dynamic forms and
//! tables without hardcoding the domain.

use axum::extract::State;
use loco_rs::prelude::*;
use serde::Serialize;

use crate::registry;

/// A single collection in the schema response.
#[derive(Debug, Serialize)]
pub struct SchemaResponse {
    pub collections: Vec<craft_zero_core::CollectionView>,
}

/// Return the registry.
#[debug_handler]
async fn show(_auth: auth::JWT, State(ctx): State<AppContext>) -> Result<Response> {
    let registry = registry::get(&ctx)?;
    format::json(SchemaResponse {
        collections: registry.views(),
    })
}

/// The schema routes.
pub fn routes() -> Routes {
    Routes::new().prefix("/api/schema").add("", get(show))
}
