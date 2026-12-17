//! Tenancy scope.
//!
//! Every request that touches tenant-owned data carries a [`Scope`]. The scope
//! is derived from the authenticated session (JWT claims) and never from the
//! request body, so a client cannot widen its own visibility by sending a
//! `tenant_id` field.

use crate::error::{CoreError, CoreResult};

/// The tenant (and optionally team) a request operates within.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scope {
    /// The tenant id. `None` only for platform-level operations.
    pub tenant_id: Option<i64>,
    /// The active team, when the request is scoped to one.
    pub team_id: Option<i64>,
    /// When true, the tenant predicate is not applied at all.
    ///
    /// This is only used for the lookups that *decide* which tenant a caller
    /// belongs to — asking "which memberships does this user have?" cannot
    /// itself be scoped to a tenant.
    pub unrestricted: bool,
}

impl Scope {
    /// A scope restricted to a single tenant.
    pub const fn tenant(tenant_id: i64) -> Self {
        Self {
            tenant_id: Some(tenant_id),
            team_id: None,
            unrestricted: false,
        }
    }

    /// A scope restricted to a tenant and one of its teams.
    pub const fn team(tenant_id: i64, team_id: i64) -> Self {
        Self {
            tenant_id: Some(tenant_id),
            team_id: Some(team_id),
            unrestricted: false,
        }
    }

    /// A scope with no tenant. Only used for explicitly public collections.
    pub const fn global() -> Self {
        Self {
            tenant_id: None,
            team_id: None,
            unrestricted: false,
        }
    }

    /// A scope that ignores tenancy entirely.
    ///
    /// Reserved for internal lookups such as "which tenants does this user
    /// belong to?"; never derive one from a request.
    pub const fn unrestricted() -> Self {
        Self {
            tenant_id: None,
            team_id: None,
            unrestricted: true,
        }
    }

    /// The tenant id, or an error when the scope is not tenant-bound.
    pub fn require_tenant(&self) -> CoreResult<i64> {
        self.tenant_id.ok_or(CoreError::Unscoped)
    }
}
