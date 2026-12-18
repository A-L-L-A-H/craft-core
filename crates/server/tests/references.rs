//! The server side of the reference resolution.
//!
//! A record carries the id of the row it points at — `project_id` — which is
//! a number the reader has to look up. The server turns those ids into names
//! so the interface can show "Getting started" rather than "3".
//!
//! This test drives the whole path: it writes the rows through the registry,
//! then reads them back through the generic collection API and checks that the
//! names travelled with them.

#![allow(clippy::future_not_send)]

use axum::http::{HeaderName, HeaderValue};
use craft_zero_core::query::{build_insert, insert_row};
use craft_zero_core::Scope;
use craft_zero_server::{app::App, models::users, registry, views::auth::LoginResponse};
use loco_rs::{app::AppContext, testing::prelude::*, TestServer};
use sea_orm::ConnectionTrait;
use serial_test::serial;

/// The name shown for a row that could not be found.
const MISSING: &str = "\u{2014}";

const EMAIL: &str = "references@example.com";
const PASSWORD: &str = "12341234";

/// The name of the user the records point at.
const USER_NAME: &str = "Reference tester";

/// The tenant the test writes its rows in.
const TENANT_NAME: &str = "Reference Co";

/// The workspace the projects live in.
const WORKSPACE_NAME: &str = "Reference workspace";

/// The project the tasks point at.
const PROJECT_NAME: &str = "Getting started";

/// Insert a row into a collection of the registry and return its id.
///
/// The rows go in through the same query layer the handlers use, with a
/// [`Scope`] that names the tenant they belong to.
async fn insert_record(
    ctx: &AppContext,
    name: &str,
    scope: &Scope,
    body: serde_json::Value,
) -> i64 {
    let registry = registry::get(ctx).expect("the collection registry should be installed");
    let collection = registry
        .require(name)
        .expect("the collection should be in the registry");
    let stmt = build_insert(collection, scope, &body).expect("the insert should build");
    insert_row(&ctx.db, &stmt)
        .await
        .expect("the insert should run")
}

/// The `Authorization` header for a session token.
fn auth_header(token: &str) -> (HeaderName, HeaderValue) {
    let value = HeaderValue::from_str(&format!("Bearer {token}"))
        .expect("the token should fit in a header value");
    (HeaderName::from_static("authorization"), value)
}

/// The record with the given id in a page of records.
fn record_with_id(page: &serde_json::Value, id: i64) -> serde_json::Value {
    page.get("data")
        .and_then(serde_json::Value::as_array)
        .expect("the page should carry a list of records")
        .iter()
        .find(|record| record.get("id").and_then(serde_json::Value::as_i64) == Some(id))
        .cloned()
        .unwrap_or_else(|| panic!("the page should carry the record {id}"))
}

/// The record wrapped in the `data` envelope of the single-record endpoint.
fn unwrap_data(body: &str) -> serde_json::Value {
    let parsed: serde_json::Value =
        serde_json::from_str(body).expect("the response should answer with JSON");
    parsed
        .get("data")
        .expect("the response should be wrapped in `data`")
        .clone()
}

/// A signed-in session and the tenant it is scoped to.
struct Session {
    token: String,
    tenant_id: i64,
    user_id: i64,
}

/// Register a user, give it a tenant and sign in.
///
/// The tenant travels in the token, so the membership has to exist before the
/// login.
async fn signed_in_session(request: &TestServer, ctx: &AppContext) -> Session {
    let register = request
        .post("/api/auth/register")
        .json(&serde_json::json!({
            "name": USER_NAME,
            "email": EMAIL,
            "password": PASSWORD,
        }))
        .await;
    assert_eq!(
        register.status_code(),
        200,
        "the registration should succeed"
    );

    let user = users::Model::find_by_email(&ctx.db, EMAIL)
        .await
        .expect("the user should exist");

    let tenant_id = insert_record(
        ctx,
        "tenants",
        &Scope::unrestricted(),
        serde_json::json!({
            "name": TENANT_NAME,
            "slug": "reference-co",
        }),
    )
    .await;

    let team_id = insert_record(
        ctx,
        "teams",
        &Scope::tenant(tenant_id),
        serde_json::json!({ "name": "Reference team" }),
    )
    .await;

    insert_record(
        ctx,
        "team_members",
        &Scope::team(tenant_id, team_id),
        serde_json::json!({
            "user_id": user.id,
            "role": "owner",
        }),
    )
    .await;

    let login = request
        .post("/api/auth/login")
        .json(&serde_json::json!({
            "email": EMAIL,
            "password": PASSWORD,
        }))
        .await;
    assert_eq!(login.status_code(), 200, "the login should succeed");

    let login_response: LoginResponse =
        serde_json::from_str(&login.text()).expect("the login should answer with a token");
    assert_eq!(
        login_response.tenant_id,
        Some(tenant_id),
        "the token should carry the tenant of the membership"
    );

    Session {
        token: login_response.token,
        tenant_id,
        user_id: user.id,
    }
}

/// The workspace and the project the tasks point at.
async fn workspace_and_project(ctx: &AppContext, tenant_id: i64) -> (i64, i64) {
    let workspace_id = insert_record(
        ctx,
        "workspaces",
        &Scope::tenant(tenant_id),
        serde_json::json!({
            "name": WORKSPACE_NAME,
            "slug": "reference-workspace",
        }),
    )
    .await;

    let project_id = insert_record(
        ctx,
        "projects",
        &Scope::tenant(tenant_id),
        serde_json::json!({
            "workspace_id": workspace_id,
            "name": PROJECT_NAME,
            "key": "START",
        }),
    )
    .await;

    (workspace_id, project_id)
}

#[tokio::test]
#[serial]
async fn a_record_carries_the_name_of_the_row_it_points_at() {
    request::<App, _, _>(|request, ctx| async move {
        // The test configuration recreates the schema at boot, which drops the
        // collection tables again after they were created, so they are created
        // here. The call is idempotent.
        registry::install(&ctx)
            .await
            .expect("the collection tables should exist");

        let session = signed_in_session(&request, &ctx).await;
        let (auth_key, auth_value) = auth_header(&session.token);

        let (workspace_id, project_id) = workspace_and_project(&ctx, session.tenant_id).await;

        let task_id = insert_record(
            &ctx,
            "tasks",
            &Scope::tenant(session.tenant_id),
            serde_json::json!({
                "project_id": project_id,
                "workspace_id": workspace_id,
                "title": "Read the manual",
                "assignee_id": session.user_id,
            }),
        )
        .await;

        // The list endpoint resolves the references of every record it serves.
        let list = request
            .get("/api/collections/tasks")
            .add_header(auth_key.clone(), auth_value.clone())
            .await;
        assert_eq!(list.status_code(), 200, "the list should succeed");

        let page: serde_json::Value =
            serde_json::from_str(&list.text()).expect("the list should answer with JSON");
        let task = record_with_id(&page, task_id);

        assert_eq!(
            task.get("project_id").and_then(serde_json::Value::as_i64),
            Some(project_id),
            "the record should still carry the id of the project"
        );
        assert_eq!(
            task.get("project_id_label")
                .and_then(serde_json::Value::as_str),
            Some(PROJECT_NAME),
            "the record should carry the name of the project beside its id"
        );
        assert_eq!(
            task.get("workspace_id_label")
                .and_then(serde_json::Value::as_str),
            Some(WORKSPACE_NAME),
            "the record should carry the name of the workspace beside its id"
        );
        assert_eq!(
            task.get("assignee_id_label")
                .and_then(serde_json::Value::as_str),
            Some(USER_NAME),
            "the record should carry the name of the person beside the id"
        );

        // The single-record endpoint resolves them too.
        let show = request
            .get(&format!("/api/collections/tasks/{task_id}"))
            .add_header(auth_key, auth_value)
            .await;
        assert_eq!(show.status_code(), 200, "the record should be served");

        let shown = unwrap_data(&show.text());

        assert_eq!(
            shown
                .get("project_id_label")
                .and_then(serde_json::Value::as_str),
            Some(PROJECT_NAME),
            "the single record should carry the name of the project"
        );
        assert_eq!(
            shown
                .get("workspace_id_label")
                .and_then(serde_json::Value::as_str),
            Some(WORKSPACE_NAME),
            "the single record should carry the name of the workspace"
        );
        assert_eq!(
            shown
                .get("assignee_id_label")
                .and_then(serde_json::Value::as_str),
            Some(USER_NAME),
            "the single record should carry the name of the person"
        );
    })
    .await;
}

#[tokio::test]
#[serial]
async fn a_record_pointing_at_a_row_that_is_not_there_gets_the_missing_label() {
    request::<App, _, _>(|request, ctx| async move {
        registry::install(&ctx)
            .await
            .expect("the collection tables should exist");

        let session = signed_in_session(&request, &ctx).await;
        let (auth_key, auth_value) = auth_header(&session.token);

        // One project that does exist, and one task that points at it. The
        // page therefore holds a task whose reference resolves and one whose
        // reference does not, which is what a real page of work looks like.
        let (_, project_id) = workspace_and_project(&ctx, session.tenant_id).await;

        let good_task_id = insert_record(
            &ctx,
            "tasks",
            &Scope::tenant(session.tenant_id),
            serde_json::json!({
                "project_id": project_id,
                "title": "Points at a project that is there",
            }),
        )
        .await;

        // The registry declares a foreign key from `tasks.project_id` to
        // `projects`, and SQLite enforces it. The dangling reference this test
        // is about cannot be written while the check is on, so it is turned
        // off for the one insert.
        ctx.db
            .execute_unprepared("PRAGMA foreign_keys = OFF")
            .await
            .expect("the foreign key check should be turned off");

        let missing_project_id = project_id + 100_000;
        let task_id = insert_record(
            &ctx,
            "tasks",
            &Scope::tenant(session.tenant_id),
            serde_json::json!({
                "project_id": missing_project_id,
                "title": "Points at a project that is not there",
            }),
        )
        .await;

        ctx.db
            .execute_unprepared("PRAGMA foreign_keys = ON")
            .await
            .expect("the foreign key check should be turned back on");

        // The read succeeds: a row that points at nothing is not an error,
        // it is a row that carries the "missing" label.
        let list = request
            .get("/api/collections/tasks")
            .add_header(auth_key.clone(), auth_value.clone())
            .await;
        assert_eq!(
            list.status_code(),
            200,
            "a record pointing at a row that is not there should not be an error"
        );

        let page: serde_json::Value =
            serde_json::from_str(&list.text()).expect("the list should answer with JSON");
        let task = record_with_id(&page, task_id);

        assert_eq!(
            task.get("project_id").and_then(serde_json::Value::as_i64),
            Some(missing_project_id),
            "the record should still carry the id it was written with"
        );
        assert_eq!(
            task.get("project_id_label")
                .and_then(serde_json::Value::as_str),
            Some(MISSING),
            "a record pointing at a row that is not there should carry the missing label"
        );

        // The other task on the same page still resolves: one broken
        // reference does not spoil the rest of the page.
        let good_task = record_with_id(&page, good_task_id);
        assert_eq!(
            good_task
                .get("project_id_label")
                .and_then(serde_json::Value::as_str),
            Some(PROJECT_NAME),
            "the other record on the page should still carry its project name"
        );

        let show = request
            .get(&format!("/api/collections/tasks/{task_id}"))
            .add_header(auth_key, auth_value)
            .await;
        assert_eq!(show.status_code(), 200, "the record should be served");

        let shown = unwrap_data(&show.text());

        // The single record is resolved on its own, so the lookup for it
        // finds nothing at all and no label is written for it. The record is
        // still served and still carries its id — it is not an error.
        assert_eq!(
            shown.get("project_id").and_then(serde_json::Value::as_i64),
            Some(missing_project_id),
            "the single record should still carry the id it was written with"
        );
        assert_eq!(
            shown
                .get("project_id_label")
                .and_then(serde_json::Value::as_str),
            None,
            "a record whose reference is the only one on the page carries no label at all"
        );
    })
    .await;
}
