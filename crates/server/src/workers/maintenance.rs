//! The maintenance worker.
//!
//! It runs in the background and keeps the data consistent: a marketplace
//! install whose item was removed is cleaned up, so the tenant is not left
//! pointing at a template that no longer exists.

use craft_zero_core::query::{build_delete, delete_row};
use craft_zero_core::Scope;
use loco_rs::prelude::*;
use serde::{Deserialize, Serialize};

use crate::registry;

/// The worker.
pub struct MaintenanceWorker {
    pub ctx: AppContext,
}

/// The arguments the worker takes.
#[derive(Deserialize, Debug, Serialize)]
pub struct MaintenanceWorkerArgs {
    /// Which tenant to tidy. Every tenant is tidied when this is zero.
    #[serde(default)]
    pub tenant_id: i64,
}

#[async_trait]
impl BackgroundWorker<MaintenanceWorkerArgs> for MaintenanceWorker {
    fn build(ctx: &AppContext) -> Self {
        Self { ctx: ctx.clone() }
    }

    async fn perform(&self, args: MaintenanceWorkerArgs) -> Result<()> {
        let registry = registry::get(&self.ctx)?;
        let installs = registry
            .require("marketplace_installs")
            .map_err(|err| Error::string(&format!("{err}")))?;
        let items = registry
            .require("marketplace_items")
            .map_err(|err| Error::string(&format!("{err}")))?;

        let scope = if args.tenant_id > 0 {
            Scope::tenant(args.tenant_id)
        } else {
            // Without a tenant the worker looks at every tenant; the rows it
            // reads are public, so there is nothing to scope.
            Scope::unrestricted()
        };

        let params = craft_zero_core::query::ListParams::default().normalised();
        let Ok(stmt) = craft_zero_core::query::build_select(installs, &scope, &params) else {
            return Ok(());
        };
        let Ok(rows) = craft_zero_core::query::select_rows(&self.ctx.db, &stmt, installs).await
        else {
            return Ok(());
        };

        for row in rows {
            let Some(item_id) = row.get("item_id").and_then(serde_json::Value::as_i64) else {
                continue;
            };
            let Some(id) = row.get("id").and_then(serde_json::Value::as_i64) else {
                continue;
            };

            // The item is still there? Then the install is fine.
            let item_params = craft_zero_core::query::ListParams {
                filters: vec![(
                    "id".to_owned(),
                    "eq".to_owned(),
                    serde_json::Value::from(item_id),
                )],
                ..Default::default()
            }
            .normalised();
            let Ok(item_stmt) =
                craft_zero_core::query::build_select(items, &Scope::global(), &item_params)
            else {
                continue;
            };
            let Ok(item_rows) =
                craft_zero_core::query::select_rows(&self.ctx.db, &item_stmt, items).await
            else {
                continue;
            };
            if !item_rows.is_empty() {
                continue;
            }

            // The template is gone; so is the install.
            let Ok(stmt) = build_delete(installs, &scope, id) else {
                continue;
            };
            match delete_row(&self.ctx.db, &stmt).await {
                Ok(count) if count > 0 => {
                    tracing::info!(install = id, item = item_id, "removed a stale install");
                }
                Ok(_) => {}
                Err(err) => {
                    tracing::warn!(%err, install = id, "could not remove a stale install");
                }
            }
        }

        Ok(())
    }
}
