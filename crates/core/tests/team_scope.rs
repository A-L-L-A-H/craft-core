//! Integration tests for the team scoping guarantee.
//!
//! A tenant may contain several teams. On a team-scoped collection, a request
//! that carries one team's scope must see only that team's rows — not the
//! other teams in the same tenant, and not the other tenants.

use craft_zero_core::query::{
    build_delete, build_insert, build_select, build_select_one, build_update, delete_row,
    insert_row, select_one, select_rows, update_row, ListParams,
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

fn team_members() -> Collection {
    default_registry()
        .get("team_members")
        .expect("team_members collection")
        .clone()
}

/// Insert a membership row for a team.
async fn seed_member(db: &DatabaseConnection, tenant_id: i64, team_id: i64, user_id: i64) -> i64 {
    let collection = team_members();
    let scope = Scope::team(tenant_id, team_id);
    let body = serde_json::json!({ "user_id": user_id });
    let stmt = build_insert(&collection, &scope, &body).expect("build insert");
    insert_row(db, &stmt).await.expect("insert member")
}

/// The memberships a scope can see.
async fn visible_members(db: &DatabaseConnection, scope: &Scope) -> Vec<serde_json::Value> {
    let collection = team_members();
    let params = ListParams::default().normalised();
    select_rows(
        db,
        &build_select(&collection, scope, &params).unwrap(),
        &collection,
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn a_team_only_sees_its_own_members() {
    let db = connect().await;

    let mine = seed_member(&db, 1, 10, 100).await;
    let other_team = seed_member(&db, 1, 20, 200).await;

    let rows = visible_members(&db, &Scope::team(1, 10)).await;

    assert_eq!(
        rows.len(),
        1,
        "a team scope must not return another team's members",
    );
    assert_eq!(rows[0]["id"], serde_json::json!(mine));
    assert_ne!(rows[0]["id"], serde_json::json!(other_team));
}

#[tokio::test]
async fn a_team_cannot_see_another_tenants_members() {
    let db = connect().await;

    let theirs = seed_member(&db, 2, 10, 300).await;

    let rows = visible_members(&db, &Scope::team(1, 10)).await;

    assert!(rows.is_empty(), "a team must not reach across tenants");
    assert_ne!(rows.len(), 1);
    assert_ne!(
        theirs,
        rows.first()
            .and_then(|row| row["id"].as_i64())
            .unwrap_or_default(),
    );
}

#[tokio::test]
async fn reading_another_teams_member_by_id_returns_nothing() {
    let db = connect().await;

    let theirs = seed_member(&db, 1, 20, 200).await;

    let collection = team_members();
    let found = select_one(
        &db,
        &build_select_one(&collection, &Scope::team(1, 10), theirs).unwrap(),
        &collection,
    )
    .await
    .unwrap();

    assert!(
        found.is_none(),
        "a member of another team must not be readable by id",
    );
}

#[tokio::test]
async fn updating_another_teams_member_affects_nothing() {
    let db = connect().await;

    let theirs = seed_member(&db, 1, 20, 200).await;

    let collection = team_members();
    let body = serde_json::json!({ "role": "admin" });
    let stmt = build_update(&collection, &Scope::team(1, 10), theirs, &body).unwrap();
    let affected = update_row(&db, &stmt).await.unwrap();

    assert_eq!(affected, 0, "another team's member must not be updated");

    let row = select_one(
        &db,
        &build_select_one(&collection, &Scope::team(1, 20), theirs).unwrap(),
        &collection,
    )
    .await
    .unwrap()
    .expect("the member still exists for its own team");

    assert_eq!(
        row["role"],
        serde_json::json!("member"),
        "the row must be untouched",
    );
}

#[tokio::test]
async fn deleting_another_teams_member_affects_nothing() {
    let db = connect().await;

    let theirs = seed_member(&db, 1, 20, 200).await;

    let collection = team_members();
    let stmt = build_delete(&collection, &Scope::team(1, 10), theirs).unwrap();
    let affected = delete_row(&db, &stmt).await.unwrap();

    assert_eq!(affected, 0, "another team's member must not be deleted");

    let still_there = select_one(
        &db,
        &build_select_one(&collection, &Scope::team(1, 20), theirs).unwrap(),
        &collection,
    )
    .await
    .unwrap();

    assert!(still_there.is_some(), "the member must still exist");
}

#[tokio::test]
async fn a_client_supplied_team_id_is_ignored_on_insert() {
    let db = connect().await;

    let collection = team_members();
    let scope = Scope::team(1, 10);
    // The body names another team; the scope must win.
    let body = serde_json::json!({ "team_id": 99, "user_id": 100 });
    let stmt = build_insert(&collection, &scope, &body).unwrap();
    let id = insert_row(&db, &stmt).await.unwrap();

    let row = select_one(
        &db,
        &build_select_one(&collection, &scope, id).unwrap(),
        &collection,
    )
    .await
    .unwrap()
    .expect("the row was inserted");

    assert_eq!(
        row["team_id"],
        serde_json::json!(10),
        "the team must come from the scope, not the body",
    );
}

#[tokio::test]
async fn a_client_supplied_team_id_is_ignored_on_update() {
    let db = connect().await;

    let mine = seed_member(&db, 1, 10, 100).await;

    let collection = team_members();
    let body = serde_json::json!({ "team_id": 99, "role": "admin" });
    let stmt = build_update(&collection, &Scope::team(1, 10), mine, &body).unwrap();
    let affected = update_row(&db, &stmt).await.unwrap();

    assert_eq!(affected, 1, "the update should have applied");

    let row = select_one(
        &db,
        &build_select_one(&collection, &Scope::team(1, 10), mine).unwrap(),
        &collection,
    )
    .await
    .unwrap()
    .expect("the row exists");

    assert_eq!(
        row["team_id"],
        serde_json::json!(10),
        "the team must not be movable by the client",
    );
    assert_eq!(row["role"], serde_json::json!("admin"));
}

#[tokio::test]
async fn a_team_scope_without_a_team_is_rejected() {
    let collection = team_members();

    // A tenant scope carries no team, so it cannot address a team-scoped
    // collection: the query is refused rather than run unscoped.
    let err = build_select(&collection, &Scope::tenant(1), &ListParams::default()).unwrap_err();
    assert!(
        matches!(err, craft_zero_core::CoreError::Unscoped),
        "expected an unscoped error, got {err:?}",
    );

    let err = build_delete(&collection, &Scope::tenant(1), 1).unwrap_err();
    assert!(matches!(err, craft_zero_core::CoreError::Unscoped));

    let err = build_update(&collection, &Scope::tenant(1), 1, &serde_json::json!({})).unwrap_err();
    assert!(matches!(err, craft_zero_core::CoreError::Unscoped));
}

#[tokio::test]
async fn the_unrestricted_scope_still_reaches_every_team() {
    let db = connect().await;

    seed_member(&db, 1, 10, 100).await;
    seed_member(&db, 1, 20, 200).await;

    // The membership lookup that decides which tenant a caller belongs to
    // cannot itself be scoped to a team.
    let rows = visible_members(&db, &Scope::unrestricted()).await;

    assert_eq!(rows.len(), 2, "the unrestricted scope sees every team");
}
