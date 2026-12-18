//! Deriving the tenancy scope from an authenticated request.
//!
//! The tenant id lives in the JWT claims, issued at login or during onboarding.
//! It is never read from the request body or a query parameter, so a client
//! cannot widen its own visibility.

use craft_zero_core::Scope;
use loco_rs::auth::jwt::UserClaims;
use loco_rs::prelude::*;

/// The JWT claim carrying the active tenant id.
pub const TENANT_CLAIM: &str = "tenant_id";
/// The JWT claim carrying the active team id.
pub const TEAM_CLAIM: &str = "team_id";
/// The JWT claim carrying the numeric id of the signed-in user.
///
/// The memberships, the assignments and the comments are all keyed by the
/// numeric id, so the server needs it to answer "what is mine?" without
/// another lookup.
pub const USER_CLAIM: &str = "user_id";

/// The numeric id of the signed-in user.
#[must_use]
pub fn user_id(claims: &UserClaims) -> Option<i64> {
    claims
        .claims
        .get(USER_CLAIM)
        .and_then(serde_json::Value::as_i64)
}

/// Build a [`Scope`] from the JWT claims.
///
/// A user without a tenant claim still gets a scope; it simply cannot reach
/// tenant-owned collections, which the query layer rejects with `unscoped`.
#[must_use]
pub fn from_claims(claims: &UserClaims) -> Scope {
    Scope {
        tenant_id: claims
            .claims
            .get(TENANT_CLAIM)
            .and_then(serde_json::Value::as_i64),
        team_id: claims
            .claims
            .get(TEAM_CLAIM)
            .and_then(serde_json::Value::as_i64),
        unrestricted: false,
        tenant_only: false,
        role: None,
    }
}

/// Build the custom claims map for a user in a tenant.
#[must_use]
pub fn claims_for(
    user_id: i64,
    tenant_id: Option<i64>,
    team_id: Option<i64>,
) -> serde_json::Map<String, serde_json::Value> {
    let mut claims = serde_json::Map::new();
    claims.insert(USER_CLAIM.to_owned(), serde_json::Value::from(user_id));
    if let Some(tenant_id) = tenant_id {
        claims.insert(TENANT_CLAIM.to_owned(), serde_json::Value::from(tenant_id));
    }
    if let Some(team_id) = team_id {
        claims.insert(TEAM_CLAIM.to_owned(), serde_json::Value::from(team_id));
    }
    claims
}

/// The tenant id of a scope, or a 401 when the account has no tenant.
pub fn require_tenant(scope: &Scope) -> Result<i64> {
    scope
        .require_tenant()
        .map_err(|_| Error::Unauthorized("this account is not attached to a tenant".to_owned()))
}
