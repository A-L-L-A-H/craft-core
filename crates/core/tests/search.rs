//! Integration tests for the search and the multi-value filter.
//!
//! A reader looking for a record types a word and expects to find it; a
//! reader filtering by a list of states expects the filter to match any of
//! them. Both are answered by the query layer, so the tests run against a
//! real database.

use craft_zero_core::query::{
    build_insert, build_select, build_select_one, insert_row, select_one, select_rows, ListParams,
};
use craft_zero_core::{default_registry, Collection, Scope};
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

fn tasks() -> Collection {
    default_registry()
        .get("tasks")
        .expect("tasks collection")
        .clone()
}

async fn seed_task(db: &DatabaseConnection, title: &str, status: &str) -> i64 {
    let collection = tasks();
    let scope = Scope::tenant(1);
    let body = serde_json::json!({ "title": title, "status": status });
    let stmt = build_insert(&collection, &scope, &body).expect("build insert");
    insert_row(db, &stmt).await.expect("insert task")
}

/// The rows a list query returns.
async fn listed(db: &DatabaseConnection, params: ListParams) -> Vec<serde_json::Value> {
    let collection = tasks();
    select_rows(
        db,
        &build_select(&collection, &Scope::tenant(1), &params).unwrap(),
        &collection,
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn a_search_finds_a_record_by_its_text() {
    let db = connect().await;

    seed_task(&db, "Write the quarterly report", "todo").await;
    seed_task(&db, "Fix the login page", "done").await;

    let rows = listed(
        &db,
        ListParams {
            search: Some("quarterly".to_owned()),
            ..ListParams::default()
        }
        .normalised(),
    )
    .await;

    assert_eq!(rows.len(), 1, "the search should find one row");
    assert_eq!(
        rows[0]["title"],
        serde_json::json!("Write the quarterly report")
    );
}

#[tokio::test]
async fn a_search_matches_any_text_column() {
    let db = connect().await;

    seed_task(&db, "Write the report", "todo").await;
    seed_task(&db, "Something else", "in_progress").await;

    // The description is a text column too, so a term in it is found as well.
    let collection = tasks();
    let scope = Scope::tenant(1);
    let body = serde_json::json!({ "title": "Another", "description": "urgent matter" });
    let stmt = build_insert(&collection, &scope, &body).expect("build insert");
    insert_row(&db, &stmt).await.expect("insert task");

    let rows = listed(
        &db,
        ListParams {
            search: Some("urgent".to_owned()),
            ..ListParams::default()
        }
        .normalised(),
    )
    .await;

    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["title"], serde_json::json!("Another"));
}

#[tokio::test]
async fn a_search_matches_a_part_of_a_word() {
    let db = connect().await;

    seed_task(&db, "Refactor the authentication layer", "todo").await;

    let rows = listed(
        &db,
        ListParams {
            search: Some("authentic".to_owned()),
            ..ListParams::default()
        }
        .normalised(),
    )
    .await;

    assert_eq!(rows.len(), 1, "the search should match a part of the text");
}

#[tokio::test]
async fn a_search_that_matches_nothing_returns_no_rows() {
    let db = connect().await;

    seed_task(&db, "Write the report", "todo").await;

    let rows = listed(
        &db,
        ListParams {
            search: Some("nothing here".to_owned()),
            ..ListParams::default()
        }
        .normalised(),
    )
    .await;

    assert_eq!(rows.len(), 0);
}

#[tokio::test]
async fn a_search_is_scoped_to_the_tenant() {
    let db = connect().await;

    // A row in another tenant that mentions the same word.
    let collection = tasks();
    let body = serde_json::json!({ "title": "Confidential report", "status": "todo" });
    let stmt = build_insert(&collection, &Scope::tenant(2), &body).expect("build insert");
    insert_row(&db, &stmt).await.expect("insert task");

    let rows = listed(
        &db,
        ListParams {
            search: Some("confidential".to_owned()),
            ..ListParams::default()
        }
        .normalised(),
    )
    .await;

    assert!(
        rows.is_empty(),
        "a search must not reach another tenant's rows",
    );
}

#[tokio::test]
async fn an_in_filter_matches_any_of_the_values() {
    let db = connect().await;

    seed_task(&db, "One", "todo").await;
    seed_task(&db, "Two", "in_progress").await;
    seed_task(&db, "Three", "done").await;

    let rows = listed(
        &db,
        ListParams {
            filters: vec![(
                "status".to_owned(),
                "in".to_owned(),
                serde_json::json!(["todo", "done"]),
            )],
            ..ListParams::default()
        }
        .normalised(),
    )
    .await;

    assert_eq!(rows.len(), 2, "the filter should match two rows");
    let titles: Vec<&str> = rows
        .iter()
        .filter_map(|row| row["title"].as_str())
        .collect();
    assert!(titles.contains(&"One"));
    assert!(titles.contains(&"Three"));
    assert!(!titles.contains(&"Two"));
}

#[tokio::test]
async fn an_in_filter_with_one_value_matches_that_value() {
    let db = connect().await;

    seed_task(&db, "One", "todo").await;
    seed_task(&db, "Two", "done").await;

    let rows = listed(
        &db,
        ListParams {
            filters: vec![(
                "status".to_owned(),
                "in".to_owned(),
                serde_json::json!(["todo"]),
            )],
            ..ListParams::default()
        }
        .normalised(),
    )
    .await;

    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["title"], serde_json::json!("One"));
}

#[tokio::test]
async fn an_in_filter_on_a_number_column_matches_the_number() {
    let db = connect().await;

    let mine = seed_task(&db, "Mine", "todo").await;

    let rows = listed(
        &db,
        ListParams {
            filters: vec![("id".to_owned(), "in".to_owned(), serde_json::json!([mine]))],
            ..ListParams::default()
        }
        .normalised(),
    )
    .await;

    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["id"], serde_json::json!(mine));
}

#[tokio::test]
async fn a_filter_and_a_search_narrow_the_same_rows() {
    let db = connect().await;

    seed_task(&db, "Report for the board", "todo").await;
    seed_task(&db, "Report for the team", "done").await;
    seed_task(&db, "Notes for the board", "todo").await;

    let rows = listed(
        &db,
        ListParams {
            search: Some("report".to_owned()),
            filters: vec![(
                "status".to_owned(),
                "eq".to_owned(),
                serde_json::json!("todo"),
            )],
            ..ListParams::default()
        }
        .normalised(),
    )
    .await;

    assert_eq!(rows.len(), 1, "both conditions have to hold");
    assert_eq!(rows[0]["title"], serde_json::json!("Report for the board"));
}

#[tokio::test]
async fn a_sort_orders_the_rows() {
    let db = connect().await;

    seed_task(&db, "Bravo", "todo").await;
    seed_task(&db, "Alpha", "todo").await;

    let rows = listed(
        &db,
        ListParams {
            sort: Some("title".to_owned()),
            ..ListParams::default()
        }
        .normalised(),
    )
    .await;

    assert_eq!(rows[0]["title"], serde_json::json!("Alpha"));

    let rows = listed(
        &db,
        ListParams {
            sort: Some("-title".to_owned()),
            ..ListParams::default()
        }
        .normalised(),
    )
    .await;

    assert_eq!(rows[0]["title"], serde_json::json!("Bravo"));
}

#[tokio::test]
async fn a_page_returns_its_own_slice_of_the_rows() {
    let db = connect().await;

    for index in 0..5 {
        seed_task(&db, &format!("Task {index}"), "todo").await;
    }

    let all = listed(&db, ListParams::default().normalised()).await;
    assert_eq!(all.len(), 5, "the default page holds every row");

    let first = listed(
        &db,
        ListParams {
            page: 1,
            per_page: 2,
            ..ListParams::default()
        }
        .normalised(),
    )
    .await;
    let second = listed(
        &db,
        ListParams {
            page: 2,
            per_page: 2,
            ..ListParams::default()
        }
        .normalised(),
    )
    .await;

    assert_eq!(first.len(), 2);
    assert_eq!(second.len(), 2);

    // The pages do not overlap.
    let first_ids: Vec<i64> = first.iter().filter_map(|row| row["id"].as_i64()).collect();
    let second_ids: Vec<i64> = second.iter().filter_map(|row| row["id"].as_i64()).collect();
    for id in &first_ids {
        assert!(!second_ids.contains(id), "the pages overlap");
    }
}

#[tokio::test]
async fn reading_a_record_by_id_still_works() {
    let db = connect().await;

    let id = seed_task(&db, "Findable", "todo").await;

    let collection = tasks();
    let row = select_one(
        &db,
        &build_select_one(&collection, &Scope::tenant(1), id).unwrap(),
        &collection,
    )
    .await
    .unwrap();

    assert!(row.is_some());
}
