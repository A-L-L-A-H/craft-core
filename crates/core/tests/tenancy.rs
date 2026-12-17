//! Integration tests for the tenancy guarantee.
//!
//! These run against a real in-memory SQLite database: the registry creates the
//! tables, rows are inserted for two different tenants, and the generic query
//! layer must never return one tenant's rows to the other.

use craft_zero_core::query::{
    build_insert, build_select, build_select_one, build_update, count_rows, delete_row, insert_row,
    select_one, select_rows, update_row, ListParams,
};
use craft_zero_core::{default_registry, Scope};
use sea_orm::{ConnectOptions, Database, DatabaseConnection};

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

fn tasks() -> craft_zero_core::Collection {
    default_registry()
        .get("tasks")
        .expect("tasks collection")
        .clone()
}

async fn seed_task(db: &DatabaseConnection, tenant_id: i64, title: &str) -> i64 {
    let collection = tasks();
    let scope = Scope::tenant(tenant_id);
    let body = serde_json::json!({ "title": title });
    let stmt = build_insert(&collection, &scope, &body).expect("build insert");
    insert_row(db, &stmt).await.expect("insert task")
}

#[tokio::test]
async fn a_tenant_only_sees_its_own_rows() {
    let db = connect().await;

    let mine = seed_task(&db, 1, "mine").await;
    let theirs = seed_task(&db, 2, "theirs").await;

    let collection = tasks();
    let params = ListParams::default().normalised();

    let rows = select_rows(
        &db,
        &build_select(&collection, &Scope::tenant(1), &params).unwrap(),
        &collection,
    )
    .await
    .unwrap();

    assert_eq!(rows.len(), 1, "tenant 1 should see exactly one row");
    assert_eq!(rows[0]["id"], serde_json::json!(mine));
    assert_eq!(rows[0]["title"], serde_json::json!("mine"));

    // The other tenant's row must be invisible, not merely filtered later.
    let rows = select_rows(
        &db,
        &build_select(&collection, &Scope::tenant(2), &params).unwrap(),
        &collection,
    )
    .await
    .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["id"], serde_json::json!(theirs));
}

#[tokio::test]
async fn reading_another_tenants_row_by_id_returns_nothing() {
    let db = connect().await;
    let theirs = seed_task(&db, 2, "theirs").await;

    let collection = tasks();
    let found = select_one(
        &db,
        &build_select_one(&collection, &Scope::tenant(1), theirs).unwrap(),
        &collection,
    )
    .await
    .unwrap();

    assert!(
        found.is_none(),
        "tenant 1 must not read tenant 2's row by id"
    );
}

#[tokio::test]
async fn a_client_supplied_tenant_id_is_ignored_on_insert() {
    let db = connect().await;

    let collection = tasks();
    let scope = Scope::tenant(1);
    let body = serde_json::json!({ "title": "spoofed", "tenant_id": 2 });
    let stmt = build_insert(&collection, &scope, &body).unwrap();
    let id = insert_row(&db, &stmt).await.unwrap();

    // The row must belong to tenant 1, not to the tenant the client asked for.
    let row = select_one(
        &db,
        &build_select_one(&collection, &Scope::tenant(1), id).unwrap(),
        &collection,
    )
    .await
    .unwrap()
    .expect("row visible to its real tenant");

    assert_eq!(row["tenant_id"], serde_json::json!(1));

    let visible_to_2 = select_one(
        &db,
        &build_select_one(&collection, &Scope::tenant(2), id).unwrap(),
        &collection,
    )
    .await
    .unwrap();
    assert!(visible_to_2.is_none(), "row must not leak into tenant 2");
}

#[tokio::test]
async fn a_client_supplied_tenant_id_is_ignored_on_update() {
    let db = connect().await;
    let id = seed_task(&db, 1, "original").await;

    let collection = tasks();
    let body = serde_json::json!({ "title": "updated", "tenant_id": 2 });
    let stmt = build_update(&collection, &Scope::tenant(1), id, &body).unwrap();

    let affected = update_row(&db, &stmt).await.unwrap();
    assert_eq!(affected, 1, "the update should have applied");

    let row = select_one(
        &db,
        &build_select_one(&collection, &Scope::tenant(1), id).unwrap(),
        &collection,
    )
    .await
    .unwrap()
    .unwrap();

    assert_eq!(row["title"], serde_json::json!("updated"));
    assert_eq!(
        row["tenant_id"],
        serde_json::json!(1),
        "the tenant must not have changed"
    );
}

#[tokio::test]
async fn updating_another_tenants_row_affects_nothing() {
    let db = connect().await;
    let theirs = seed_task(&db, 2, "theirs").await;

    let collection = tasks();
    let body = serde_json::json!({ "title": "hijacked" });
    let stmt = build_update(&collection, &Scope::tenant(1), theirs, &body).unwrap();

    let affected = update_row(&db, &stmt).await.unwrap();
    assert_eq!(affected, 0, "no row should have been updated");

    let row = select_one(
        &db,
        &build_select_one(&collection, &Scope::tenant(2), theirs).unwrap(),
        &collection,
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(row["title"], serde_json::json!("theirs"));
}

#[tokio::test]
async fn deleting_another_tenants_row_affects_nothing() {
    let db = connect().await;
    let theirs = seed_task(&db, 2, "theirs").await;

    let collection = tasks();
    let stmt =
        craft_zero_core::query::build_delete(&collection, &Scope::tenant(1), theirs).unwrap();

    let affected = delete_row(&db, &stmt).await.unwrap();
    assert_eq!(affected, 0, "no row should have been deleted");

    let still_there = select_one(
        &db,
        &build_select_one(&collection, &Scope::tenant(2), theirs).unwrap(),
        &collection,
    )
    .await
    .unwrap();
    assert!(still_there.is_some());
}

#[tokio::test]
async fn counts_are_scoped_to_the_tenant() {
    let db = connect().await;
    seed_task(&db, 1, "a").await;
    seed_task(&db, 1, "b").await;
    seed_task(&db, 2, "c").await;

    let collection = tasks();
    let params = ListParams::default().normalised();

    let total = count_rows(
        &db,
        &build_select(&collection, &Scope::tenant(1), &params).unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(total, 2);

    let count_stmt =
        craft_zero_core::query::build_count(&collection, &Scope::tenant(1), &params).unwrap();
    let total = count_rows(&db, &count_stmt).await.unwrap();
    assert_eq!(total, 2);
}

#[tokio::test]
async fn filters_apply_within_the_tenant() {
    let db = connect().await;
    seed_task(&db, 1, "alpha").await;
    seed_task(&db, 1, "beta").await;
    seed_task(&db, 2, "alpha").await;

    let collection = tasks();
    let params = ListParams {
        filters: vec![("title".into(), "eq".into(), serde_json::json!("alpha"))],
        ..Default::default()
    }
    .normalised();

    let rows = select_rows(
        &db,
        &build_select(&collection, &Scope::tenant(1), &params).unwrap(),
        &collection,
    )
    .await
    .unwrap();

    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["title"], serde_json::json!("alpha"));
}

#[tokio::test]
async fn public_collections_are_readable_without_a_tenant() {
    let db = connect().await;

    let items = default_registry()
        .get("marketplace_items")
        .expect("marketplace collection")
        .clone();

    let body = serde_json::json!({ "name": "Kanban", "slug": "kanban" });
    let stmt = build_insert(&items, &Scope::global(), &body).unwrap();
    insert_row(&db, &stmt).await.unwrap();

    let rows = select_rows(
        &db,
        &build_select(&items, &Scope::global(), &ListParams::default()).unwrap(),
        &items,
    )
    .await
    .unwrap();

    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["name"], serde_json::json!("Kanban"));
}

#[tokio::test]
async fn required_fields_are_enforced() {
    let collection = tasks();
    let scope = Scope::tenant(1);
    let err = build_insert(&collection, &scope, &serde_json::json!({})).unwrap_err();
    assert!(matches!(err, craft_zero_core::CoreError::MissingField(_)));
}

#[tokio::test]
async fn a_filter_on_the_id_column_matches() {
    let db = connect().await;

    let mine = seed_task(&db, 1, "mine").await;
    seed_task(&db, 1, "other").await;

    let collection = tasks();
    let params = ListParams {
        filters: vec![(
            "id".to_owned(),
            "eq".to_owned(),
            serde_json::Value::from(mine),
        )],
        ..ListParams::default()
    }
    .normalised();

    let rows = select_rows(
        &db,
        &build_select(&collection, &Scope::tenant(1), &params).unwrap(),
        &collection,
    )
    .await
    .unwrap();

    assert_eq!(rows.len(), 1, "the id filter should match one row");
    assert_eq!(rows[0]["id"], serde_json::json!(mine));
}

#[tokio::test]
async fn a_filter_on_the_id_column_is_scoped_to_the_tenant() {
    let db = connect().await;

    let theirs = seed_task(&db, 2, "theirs").await;

    let collection = tasks();
    let params = ListParams {
        filters: vec![(
            "id".to_owned(),
            "eq".to_owned(),
            serde_json::Value::from(theirs),
        )],
        ..ListParams::default()
    }
    .normalised();

    let rows = select_rows(
        &db,
        &build_select(&collection, &Scope::tenant(1), &params).unwrap(),
        &collection,
    )
    .await
    .unwrap();

    assert!(
        rows.is_empty(),
        "an id filter must not reach another tenant's row",
    );
}
