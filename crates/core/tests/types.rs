//! Integration tests for the shape of the values the API returns.
//!
//! The domain is defined at runtime, so the API is the only contract the
//! frontend has. These tests pin the JSON types that come back for each
//! declared field kind, because a value that changes shape on the way out
//! (a boolean arriving as `1`, a document arriving as a string) breaks the
//! schema-driven frontend in ways that are easy to miss.

use craft_zero_core::query::{build_insert, build_select, insert_row, select_rows, ListParams};
use craft_zero_core::{default_registry, Collection, Scope};
use sea_orm::{ConnectOptions, ConnectionTrait, Database, DatabaseConnection};

async fn connect() -> DatabaseConnection {
    let mut options = ConnectOptions::new("sqlite::memory:".to_owned());
    options.max_connections(1).sqlx_logging(false);
    let db = Database::connect(options)
        .await
        .expect("connect to in-memory sqlite");
    default_registry()
        .ensure_schema(&db)
        .await
        .expect("create collection tables");
    db
}

fn collection(name: &str) -> Collection {
    default_registry()
        .get(name)
        .unwrap_or_else(|| panic!("{name} collection"))
        .clone()
}

/// Insert a row and read it back, returning the rendered JSON.
async fn insert_and_read(
    db: &DatabaseConnection,
    name: &str,
    scope: &Scope,
    body: &serde_json::Value,
) -> serde_json::Value {
    let collection = collection(name);
    let stmt = build_insert(&collection, scope, body).expect("build insert");
    let id = insert_row(db, &stmt).await.expect("insert row");

    let params = ListParams::default().normalised();
    let rows = select_rows(
        db,
        &build_select(&collection, scope, &params).unwrap(),
        &collection,
    )
    .await
    .expect("select rows");

    rows.into_iter()
        .find(|row| row["id"] == serde_json::json!(id))
        .expect("the inserted row")
}

#[tokio::test]
async fn a_boolean_field_reads_back_as_a_boolean() {
    let db = connect().await;
    let scope = Scope::tenant(1);

    let row = insert_and_read(
        &db,
        "trackers",
        &scope,
        &serde_json::json!({
            "name": "Kanban",
            "slug": "kanban",
            "is_public": true,
        }),
    )
    .await;

    assert_eq!(
        row["is_public"],
        serde_json::json!(true),
        "a bool field must not be rendered as the number 1",
    );

    let row = insert_and_read(
        &db,
        "trackers",
        &scope,
        &serde_json::json!({
            "name": "Private",
            "slug": "private",
            "is_public": false,
        }),
    )
    .await;

    assert_eq!(
        row["is_public"],
        serde_json::json!(false),
        "a bool field must not be rendered as the number 0",
    );
}

#[tokio::test]
async fn a_boolean_field_defaults_to_a_boolean() {
    let db = connect().await;
    let scope = Scope::tenant(1);

    // `is_public` defaults to false, and the default must survive the round
    // trip with the same shape as an explicitly supplied value.
    let row = insert_and_read(
        &db,
        "trackers",
        &scope,
        &serde_json::json!({
            "name": "Defaulted",
            "slug": "defaulted",
        }),
    )
    .await;

    assert_eq!(row["is_public"], serde_json::json!(false));
}

#[tokio::test]
async fn a_json_field_reads_back_as_an_object() {
    let db = connect().await;
    let scope = Scope::tenant(1);

    let manifest = serde_json::json!({
        "templates": ["sprint", "kanban"],
        "nested": { "depth": 2 },
    });

    let row = insert_and_read(
        &db,
        "marketplace_items",
        &scope,
        &serde_json::json!({
            "name": "Item",
            "slug": "item",
            "manifest": manifest,
        }),
    )
    .await;

    assert_eq!(
        row["manifest"], manifest,
        "a json field must not be rendered as its serialised text",
    );
    assert!(
        row["manifest"].is_object(),
        "a json field must stay an object, got {}",
        row["manifest"],
    );
}

#[tokio::test]
async fn a_json_field_holding_an_array_stays_an_array() {
    let db = connect().await;
    let scope = Scope::tenant(1);

    let row = insert_and_read(
        &db,
        "marketplace_items",
        &scope,
        &serde_json::json!({
            "name": "Array Item",
            "slug": "array-item",
            "manifest": ["a", "b"],
        }),
    )
    .await;

    assert_eq!(row["manifest"], serde_json::json!(["a", "b"]));
    assert!(row["manifest"].is_array());
}

#[tokio::test]
async fn a_text_field_keeps_its_text_shape() {
    let db = connect().await;
    let scope = Scope::tenant(1);

    // A title that looks like a number must not come back as one.
    let row = insert_and_read(
        &db,
        "tasks",
        &scope,
        &serde_json::json!({
            "title": "42",
            "description": "007",
        }),
    )
    .await;

    assert_eq!(row["title"], serde_json::json!("42"));
    assert_eq!(row["description"], serde_json::json!("007"));
}

#[tokio::test]
async fn a_datetime_field_reads_back_as_a_timestamp() {
    let db = connect().await;
    let scope = Scope::tenant(1);

    let row = insert_and_read(
        &db,
        "tasks",
        &scope,
        &serde_json::json!({
            "title": "Scheduled",
            "due_at": "2026-12-31T15:30:00Z",
        }),
    )
    .await;

    let due_at = row["due_at"].as_str().expect("due_at is a string");
    assert!(
        due_at.starts_with("2026-12-31"),
        "due_at should be an RFC 3339 timestamp, got {due_at}",
    );
}

#[tokio::test]
async fn the_onboarding_state_keeps_its_workspace_and_team() {
    let db = connect().await;
    let scope = Scope::tenant(1);

    // These two columns are written by the onboarding controller, so they must
    // survive the round trip instead of being dropped as unknown fields.
    let row = insert_and_read(
        &db,
        "onboarding_states",
        &scope,
        &serde_json::json!({
            "step": "done",
            "completed": true,
            "workspace_id": 7,
            "team_id": 9,
        }),
    )
    .await;

    assert_eq!(row["workspace_id"], serde_json::json!(7));
    assert_eq!(row["team_id"], serde_json::json!(9));
    assert_eq!(row["completed"], serde_json::json!(true));
    assert_eq!(row["step"], serde_json::json!("done"));
}

#[tokio::test]
async fn a_column_added_later_reaches_an_existing_table() {
    // A table created by an older build, missing the columns the registry has
    // since gained. Booting against it must add them, otherwise every write
    // to the new column fails against an existing database.
    let mut options = ConnectOptions::new("sqlite::memory:".to_owned());
    options.max_connections(1).sqlx_logging(false);
    let db = Database::connect(options)
        .await
        .expect("connect to in-memory sqlite");

    db.execute_unprepared(
        "CREATE TABLE onboarding_states (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
            updated_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
            tenant_id INTEGER NOT NULL,
            user_id INTEGER,
            step TEXT,
            completed BOOLEAN,
            payload TEXT
        )",
    )
    .await
    .expect("create the old table");

    // Booting reconciles the table with the registry.
    default_registry()
        .ensure_schema(&db)
        .await
        .expect("reconcile the collection tables");

    let row = insert_and_read(
        &db,
        "onboarding_states",
        &Scope::tenant(1),
        &serde_json::json!({
            "step": "done",
            "workspace_id": 7,
            "team_id": 9,
        }),
    )
    .await;

    assert_eq!(
        row["workspace_id"],
        serde_json::json!(7),
        "the column added after the table was created must be writable",
    );
    assert_eq!(row["team_id"], serde_json::json!(9));
}
