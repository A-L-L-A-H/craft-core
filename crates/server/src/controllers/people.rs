//! The people of a tenant.
//!
//! The records that name a person — a task assigned to someone, an issue
//! reported by someone — need the id of that person, but nobody knows the
//! numbers. This endpoint answers with the people of the caller's tenant, so
//! the interface can offer their names.

use axum::extract::State;
use loco_rs::prelude::*;
use serde::Serialize;

use crate::{models::users, scope};

/// A person.
#[derive(Debug, Serialize)]
pub struct Person {
    /// The numeric id the records refer to.
    pub id: i64,
    /// The public id.
    pub pid: String,
    /// Their name.
    pub name: String,
    /// Their email.
    pub email: String,
}

/// The people of the caller's tenant.
#[derive(Debug, Serialize)]
pub struct PeopleResponse {
    pub people: Vec<Person>,
}

/// List the people of the caller's tenant.
///
/// The tenant comes from the session, so a caller only ever sees the people
/// they share a tenant with.
#[debug_handler]
async fn index(auth: auth::JWT, State(ctx): State<AppContext>) -> Result<Response> {
    let scope = scope::from_claims(&auth.claims);

    // Without a tenant there is no set of people to list.
    let Some(tenant_id) = scope.tenant_id else {
        return format::json(PeopleResponse { people: Vec::new() });
    };

    let people: Vec<Person> = users::people_in_tenant(&ctx, tenant_id)
        .await?
        .into_iter()
        .map(|person| Person {
            id: person.id,
            pid: person.pid.to_string(),
            name: person.name,
            email: person.email,
        })
        .collect();

    format::json(PeopleResponse { people })
}

/// The people routes.
pub fn routes() -> Routes {
    Routes::new().prefix("/api/people").add("", get(index))
}
