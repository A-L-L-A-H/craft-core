use serde::{Deserialize, Serialize};

use crate::models::_entities::users;

/// The response of a successful login.
#[derive(Debug, Deserialize, Serialize)]
pub struct LoginResponse {
    pub token: String,
    pub pid: String,
    pub name: String,
    pub is_verified: bool,
    /// The numeric id of the user.
    ///
    /// The assignments, the memberships and the comments are keyed by it, so
    /// the client needs it to ask "what is mine?".
    pub user_id: i64,
    /// The tenant the session is scoped to.
    pub tenant_id: Option<i64>,
    /// The team the session is scoped to.
    pub team_id: Option<i64>,
}

impl LoginResponse {
    /// Build a login response for a user without a tenant yet.
    #[must_use]
    pub fn new(user: &users::Model, token: &str) -> Self {
        Self {
            token: token.to_owned(),
            pid: user.pid.to_string(),
            name: user.name.clone(),
            is_verified: user.email_verified_at.is_some(),
            user_id: user.id,
            tenant_id: None,
            team_id: None,
        }
    }
}

/// The response of the `current` endpoint.
#[derive(Debug, Deserialize, Serialize)]
pub struct CurrentResponse {
    pub pid: String,
    pub name: String,
    pub email: String,
    /// The numeric id of the user.
    ///
    /// The assignments, the memberships and the comments are keyed by it, so
    /// the client needs it to ask "what is mine?".
    pub user_id: i64,
    /// The tenant the session is scoped to.
    pub tenant_id: Option<i64>,
    /// The team the session is scoped to.
    pub team_id: Option<i64>,
}

impl CurrentResponse {
    /// Build the response for a user.
    #[must_use]
    pub fn new(user: &users::Model) -> Self {
        Self {
            pid: user.pid.to_string(),
            name: user.name.clone(),
            email: user.email.clone(),
            user_id: user.id,
            tenant_id: None,
            team_id: None,
        }
    }

    /// Build the response with the active scope.
    #[must_use]
    pub fn with_scope(user: &users::Model, tenant_id: Option<i64>, team_id: Option<i64>) -> Self {
        Self {
            tenant_id,
            team_id,
            ..Self::new(user)
        }
    }
}
