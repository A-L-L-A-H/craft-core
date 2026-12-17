//! Integration tests against a real PostgreSQL server.
//!
//! SQLite is forgiving about types: it stores a boolean as an integer and a
//! JSON document as text, and the query layer compensates for that. Postgres
//! has real boolean and JSON types and is strict about the DDL, so the same
//! registry has to be exercised there too. Without this file the Postgres
//! branches of the DDL builder would never run.
//!
//! The tests are skipped when `DATABASE_URL` is not set, so the suite still
//! passes without a server:
//!
//! ```text
//! docker run -d --name cz-pg -p 55432:5432 \
//!   -e POSTGRES_PASSWORD=postgres -e POSTGRES_DB=craft_zero \
//!   postgres:17-alpine
//! DATABASE_URL=postgres://postgres:postgres@127.0.0.1:55432/craft_zero \
//!   cargo test -p craft-zero-core --test postgres
//! ```

use craft_zero_core::query::{
    build_insert, build_select, build_select_one, build_update, count_rows, insert_row, select_one,
    select_rows, update_row, ListParams,
};
use craft_zero_core::{default_registry, Collection, Scope};
use sea_orm::{ConnectOptions, ConnectionTrait, Database, DatabaseConnection};

/// The Postgres URL, or `None` when no server is configured.
fn database_url() -> Option<String> {
    std::env::var("DATABASE_URL")
        .ok()
        .filter(|url| url.starts_with("postgres"))
}

/// Connect to Postgres and prepare the schema.
///
/// Every test gets its own schema, so the tests can run at the same time
/// without fighting over the same tables.
///
/// Returns `None` when `DATABASE_URL` is unset, so the caller can skip.
async fn connect() -> Option<DatabaseConnection> {
    let url = database_url()?;

    let mut options = ConnectOptions::new(url);
    options.max_connections(1).sqlx_logging(false);
    let db = Database::connect(options)
        .await
        .expect("connect to postgres");

    // A schema per test keeps them independent when the suite runs in
    // parallel.
    let schema = format!("test_{}", unique_suffix());
    db.execute_unprepared(&format!("DROP SCHEMA IF EXISTS {schema} CASCADE"))
        .await
        .expect("drop the schema");
    db.execute_unprepared(&format!("CREATE SCHEMA {schema}"))
        .await
        .expect("create the schema");
    db.execute_unprepared(&format!("SET search_path TO {schema}"))
        .await
        .expect("set the search path");

    default_registry()
        .ensure_schema(&db)
        .await
        .expect("create collection tables");

    Some(db)
}

/// A suffix that makes a schema name unique to this test run.
///
/// The tests run in parallel, so the name has to differ between them even
/// when they start within the same clock tick.
fn unique_suffix() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);

    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let seq = COUNTER.fetch_add(1, Ordering::Relaxed);

    format!("test_{nanos}_{seq:x}")
}

/// Skip the test when there is no Postgres to talk to.
macro_rules! postgres {
    ($db:ident) => {
        let Some($db) = connect().await else {
            eprintln!("skipping: DATABASE_URL is not set");
            return;
        };
    };
}

fn collection(name: &str) -> Collection {
    default_registry()
        .get(name)
        .unwrap_or_else(|| panic!("{name} collection"))
        .clone()
}

#[tokio::test]
async fn the_schema_is_created_on_postgres() {
    postgres!(db);

    // Every collection must have a table, so the generic API can serve them.
    for collection in default_registry().iter() {
        let rows = db
            .query_all_raw(sea_orm::Statement::from_string(
                sea_orm::DbBackend::Postgres,
                format!("SELECT 1 FROM {} LIMIT 1", collection.table),
            ))
            .await
            .unwrap_or_else(|err| panic!("{} is missing: {err}", collection.table));

        assert_eq!(rows.len(), 0, "the table should exist and be empty");
    }
}

#[tokio::test]
async fn a_missing_column_is_added_to_an_existing_table() {
    let Some(url) = database_url() else {
        eprintln!("skipping: DATABASE_URL is not set");
        return;
    };

    let mut options = ConnectOptions::new(url);
    options.max_connections(1).sqlx_logging(false);
    let db = Database::connect(options)
        .await
        .expect("connect to postgres");

    let schema = format!("test_{}", unique_suffix());
    db.execute_unprepared(&format!("DROP SCHEMA IF EXISTS {schema} CASCADE"))
        .await
        .expect("drop the schema");
    db.execute_unprepared(&format!("CREATE SCHEMA {schema}"))
        .await
        .expect("create the schema");
    db.execute_unprepared(&format!("SET search_path TO {schema}"))
        .await
        .expect("set the search path");

    // A table created by an older build, missing a column the registry has
    // since gained.
    db.execute_unprepared(
        "CREATE TABLE onboarding_states (
            id BIGSERIAL PRIMARY KEY,
            created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
            updated_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
            tenant_id BIGINT NOT NULL,
            user_id BIGINT,
            step TEXT,
            completed BOOLEAN,
            payload JSONB
        )",
    )
    .await
    .expect("create the old table");

    default_registry()
        .ensure_schema(&db)
        .await
        .expect("reconcile the collection tables");

    // The column must be there now, and writable.
    let onboarding = collection("onboarding_states");
    let scope = Scope::tenant(1);
    let body = serde_json::json!({
        "step": "done",
        "workspace_id": 7,
        "team_id": 9,
    });
    let stmt = build_insert(&onboarding, &scope, &body).expect("build insert");
    let id = insert_row(&db, &stmt).await.expect("insert row");

    let row = select_one(
        &db,
        &build_select_one(&onboarding, &scope, id).unwrap(),
        &onboarding,
    )
    .await
    .unwrap()
    .expect("the row exists");

    assert_eq!(row["workspace_id"], serde_json::json!(7));
    assert_eq!(row["team_id"], serde_json::json!(9));

    // Leave the database as it was found.
    db.execute_unprepared(&format!("DROP SCHEMA IF EXISTS {schema} CASCADE"))
        .await
        .expect("drop the schema");
}

#[tokio::test]
async fn a_boolean_reads_back_as_a_boolean() {
    postgres!(db);

    let trackers = collection("trackers");
    let scope = Scope::tenant(1);
    let body = serde_json::json!({
        "name": "Kanban",
        "slug": "kanban",
        "is_public": true,
    });
    let stmt = build_insert(&trackers, &scope, &body).expect("build insert");
    let id = insert_row(&db, &stmt).await.expect("insert row");

    let row = select_one(
        &db,
        &build_select_one(&trackers, &scope, id).unwrap(),
        &trackers,
    )
    .await
    .unwrap()
    .expect("the row exists");

    assert_eq!(
        row["is_public"],
        serde_json::json!(true),
        "a bool must not be rendered as the number 1",
    );
    assert!(row["is_public"].is_boolean());
}

#[tokio::test]
async fn a_json_document_reads_back_as_an_object() {
    postgres!(db);

    let items = collection("marketplace_items");
    let scope = Scope::tenant(1);
    let manifest = serde_json::json!({
        "templates": ["sprint", "kanban"],
        "nested": { "depth": 2 },
    });
    let body = serde_json::json!({
        "name": "Item",
        "slug": "item",
        "manifest": manifest,
    });
    let stmt = build_insert(&items, &scope, &body).expect("build insert");
    let id = insert_row(&db, &stmt).await.expect("insert row");

    let row = select_one(&db, &build_select_one(&items, &scope, id).unwrap(), &items)
        .await
        .unwrap()
        .expect("the row exists");

    assert_eq!(
        row["manifest"], manifest,
        "a json document must not be rendered as its serialised text",
    );
    assert!(row["manifest"].is_object());
}

#[tokio::test]
async fn a_datetime_reads_back_as_a_timestamp() {
    postgres!(db);

    let tasks = collection("tasks");
    let scope = Scope::tenant(1);
    let body = serde_json::json!({
        "title": "Scheduled",
        "due_at": "2026-12-31T15:30:00Z",
    });
    let stmt = build_insert(&tasks, &scope, &body).expect("build insert");
    let id = insert_row(&db, &stmt).await.expect("insert row");

    let row = select_one(&db, &build_select_one(&tasks, &scope, id).unwrap(), &tasks)
        .await
        .unwrap()
        .expect("the row exists");

    let due_at = row["due_at"].as_str().expect("due_at is a string");
    assert!(
        due_at.starts_with("2026-12-31"),
        "due_at should be an RFC 3339 timestamp, got {due_at}",
    );
}

#[tokio::test]
async fn a_tenant_only_sees_its_own_rows() {
    postgres!(db);

    let tasks = collection("tasks");

    for (tenant_id, title) in [(1_i64, "mine"), (2_i64, "theirs")] {
        let scope = Scope::tenant(tenant_id);
        let body = serde_json::json!({ "title": title });
        let stmt = build_insert(&tasks, &scope, &body).expect("build insert");
        insert_row(&db, &stmt).await.expect("insert task");
    }

    let params = ListParams::default().normalised();
    let rows = select_rows(
        &db,
        &build_select(&tasks, &Scope::tenant(1), &params).unwrap(),
        &tasks,
    )
    .await
    .unwrap();

    assert_eq!(rows.len(), 1, "tenant 1 should see exactly one row");
    assert_eq!(rows[0]["title"], serde_json::json!("mine"));
}

#[tokio::test]
async fn updating_another_tenants_row_affects_nothing() {
    postgres!(db);

    let tasks = collection("tasks");
    let scope = Scope::tenant(2);
    let body = serde_json::json!({ "title": "theirs" });
    let stmt = build_insert(&tasks, &scope, &body).expect("build insert");
    let id = insert_row(&db, &stmt).await.expect("insert task");

    // Tenant 1 tries to write to tenant 2's row.
    let stmt = build_update(
        &tasks,
        &Scope::tenant(1),
        id,
        &serde_json::json!({ "title": "hijacked" }),
    )
    .unwrap();
    let affected = update_row(&db, &stmt).await.unwrap();

    assert_eq!(affected, 0, "no row should have been updated");

    let row = select_one(
        &db,
        &build_select_one(&tasks, &Scope::tenant(2), id).unwrap(),
        &tasks,
    )
    .await
    .unwrap()
    .expect("the row still exists");

    assert_eq!(row["title"], serde_json::json!("theirs"));
}

#[tokio::test]
async fn counts_are_scoped_to_the_tenant() {
    postgres!(db);

    let tasks = collection("tasks");

    for (tenant_id, title) in [(1_i64, "a"), (1_i64, "b"), (2_i64, "c")] {
        let scope = Scope::tenant(tenant_id);
        let body = serde_json::json!({ "title": title });
        let stmt = build_insert(&tasks, &scope, &body).expect("build insert");
        insert_row(&db, &stmt).await.expect("insert task");
    }

    let params = ListParams::default().normalised();
    let total = count_rows(
        &db,
        &build_select(&tasks, &Scope::tenant(1), &params).unwrap(),
    )
    .await
    .unwrap();

    assert_eq!(total, 2, "the count must be scoped to the tenant");
}

#[tokio::test]
async fn a_reference_must_point_at_a_real_row() {
    postgres!(db);

    let tasks = collection("tasks");
    let scope = Scope::tenant(1);

    // A task pointing at a project that does not exist: the foreign key has
    // to reject it.
    let body = serde_json::json!({ "title": "Orphan", "project_id": 999_999 });
    let stmt = build_insert(&tasks, &scope, &body).expect("build insert");
    let err = insert_row(&db, &stmt)
        .await
        .expect_err("the insert should fail");

    assert!(
        err.to_string().contains("foreign key"),
        "expected a foreign key error, got {err}",
    );
}

#[tokio::test]
async fn a_reference_to_a_real_row_is_accepted() {
    postgres!(db);

    let projects = collection("projects");
    let tasks = collection("tasks");
    let scope = Scope::tenant(1);

    // The project has to exist first: the workspace it belongs to as well.
    let workspaces = collection("workspaces");
    let body = serde_json::json!({ "name": "WS", "slug": "ws" });
    let stmt = build_insert(&workspaces, &scope, &body).expect("build insert");
    let workspace_id = insert_row(&db, &stmt).await.expect("insert workspace");

    let body = serde_json::json!({
        "name": "Project",
        "key": "PRJ",
        "workspace_id": workspace_id,
    });
    let stmt = build_insert(&projects, &scope, &body).expect("build insert");
    let project_id = insert_row(&db, &stmt).await.expect("insert project");

    let body = serde_json::json!({ "title": "Linked", "project_id": project_id });
    let stmt = build_insert(&tasks, &scope, &body).expect("build insert");
    let task_id = insert_row(&db, &stmt).await.expect("insert task");

    let row = select_one(
        &db,
        &build_select_one(&tasks, &scope, task_id).unwrap(),
        &tasks,
    )
    .await
    .unwrap()
    .expect("the row exists");

    assert_eq!(row["project_id"], serde_json::json!(project_id));
}
