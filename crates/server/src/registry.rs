//! Access to the shared collection registry.
//!
//! The registry is built once and stored in Loco's [`SharedStore`], so any
//! handler can reach it through the app context without threading it through
//! every function signature.

use craft_zero_core::{default_registry, Registry};
use loco_rs::prelude::*;
use std::sync::Arc;

/// Build the registry and install it into the app context.
///
/// The collection tables are created at boot so a fresh database is immediately
/// usable. Loco's own migration still owns the `users` table used by auth.
pub async fn install(ctx: &AppContext) -> Result<()> {
    let registry = default_registry();

    registry
        .ensure_schema(&ctx.db)
        .await
        .map_err(|err| Error::string(&format!("could not create collection tables: {err}")))?;

    ctx.shared_store.insert(Arc::new(registry));

    Ok(())
}

/// Fetch the registry from the app context.
pub fn get(ctx: &AppContext) -> Result<Arc<Registry>> {
    ctx.shared_store
        .get::<Arc<Registry>>()
        .ok_or_else(|| Error::string("the collection registry is not initialised"))
}
