use async_trait::async_trait;
use loco_rs::{
    app::{AppContext, Hooks, Initializer},
    bgworker::{BackgroundWorker, Queue},
    boot::{create_app, BootResult, StartMode},
    config::Config,
    controller::AppRoutes,
    db::{self, truncate_table},
    environment::Environment,
    task::Tasks,
    Result,
};
use migration::Migrator;
use std::path::{Path, PathBuf};

#[allow(unused_imports)]
use crate::{
    controllers, marketplace_seed,
    middleware::api_token,
    models::_entities::users,
    registry, tasks,
    workers::maintenance::{MaintenanceWorker, MaintenanceWorkerArgs},
};

pub struct App;
#[async_trait]
impl Hooks for App {
    fn app_name() -> &'static str {
        env!("CARGO_CRATE_NAME")
    }

    fn app_version() -> String {
        format!(
            "{} ({})",
            env!("CARGO_PKG_VERSION"),
            option_env!("BUILD_SHA")
                .or(option_env!("GITHUB_SHA"))
                .unwrap_or("dev")
        )
    }

    async fn boot(
        mode: StartMode,
        environment: &Environment,
        config: Config,
    ) -> Result<BootResult> {
        create_app::<Self, Migrator>(mode, environment, config).await
    }

    async fn initializers(_ctx: &AppContext) -> Result<Vec<Box<dyn Initializer>>> {
        Ok(vec![])
    }

    /// Build the collection tables, install the registry and seed the
    /// marketplace.
    ///
    /// The marketplace is seeded at boot rather than through `cargo loco db
    /// seed`, because a fresh install should offer templates right away. The
    /// seed is idempotent, so booting again does not duplicate anything.
    async fn after_context(ctx: AppContext) -> Result<AppContext> {
        registry::install(&ctx).await?;
        marketplace_seed::seed(&ctx, &fixtures_path()).await?;

        // The maintenance work runs in the background, so the server is up
        // without waiting for it.
        let maintenance_ctx = ctx.clone();
        tokio::spawn(async move {
            if let Err(err) = MaintenanceWorker::build(&maintenance_ctx)
                .perform(MaintenanceWorkerArgs { tenant_id: 0 })
                .await
            {
                tracing::warn!(%err, "the maintenance pass failed");
            }
        });

        Ok(ctx)
    }

    /// Add the shared-secret middleware when `API_TOKEN` is configured.
    fn middlewares(
        ctx: &AppContext,
    ) -> Vec<Box<dyn loco_rs::controller::middleware::MiddlewareLayer>> {
        let mut stack = loco_rs::controller::middleware::default_middleware_stack(ctx);
        let token = api_token::from_env();
        if token.is_active() {
            stack.push(Box::new(token));
        }
        stack
    }

    fn routes(_ctx: &AppContext) -> AppRoutes {
        AppRoutes::with_default_routes()
            .add_route(controllers::auth::routes())
            .add_route(controllers::schema::routes())
            .add_route(controllers::collections::routes())
            .add_route(controllers::dashboard::routes())
            .add_route(controllers::marketplace::routes())
            .add_route(controllers::onboarding::routes())
            .add_route(controllers::inbox::routes())
            .add_route(controllers::people::routes())
    }
    async fn connect_workers(ctx: &AppContext, queue: &Queue) -> Result<()> {
        queue.register(MaintenanceWorker::build(ctx)).await?;
        Ok(())
    }

    #[allow(unused_variables)]
    fn register_tasks(tasks: &mut Tasks) {
        // tasks-inject (do not remove)
        tasks.register(tasks::user_create::UserCreate);
        tasks.register(tasks::user_delete::UserDelete);
    }
    async fn truncate(ctx: &AppContext) -> Result<()> {
        truncate_table(&ctx.db, users::Entity).await?;
        Ok(())
    }
    async fn seed(ctx: &AppContext, base: &Path) -> Result<()> {
        db::seed::<users::ActiveModel>(&ctx.db, &base.join("users.yaml").display().to_string())
            .await?;
        // The marketplace lives in the collection registry, not in a Loco
        // entity, so it is seeded through the registry instead.
        marketplace_seed::seed(ctx, base).await?;

        Ok(())
    }
}

/// Where the fixture files live.
///
/// They sit next to the crate's sources, which is where a development build
/// and a `cargo loco db seed` run both look. The desktop sidecar has no
/// sources, so it falls back to the folder it was given.
fn fixtures_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("src")
        .join("fixtures")
}
