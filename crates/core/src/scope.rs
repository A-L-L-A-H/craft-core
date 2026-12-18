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
    /// The role the caller holds within the active team.
    ///
    /// Mirrors the `role` column on `team_members` ("owner", "admin",
    /// "member", "viewer"). `None` means the scope carries no role
    /// information yet — callers keep the historical behaviour until a role
    /// is attached.
    pub role: Option<String>,
    /// When true, the scope names a tenant but not a team.
    ///
    /// A team-scoped collection normally needs a team to be readable. A scope
    /// built by [`Scope::tenant_only`] reaches every team of its tenant, which
    /// is what the lookups about the tenant rather than the team need.
    pub tenant_only: bool,
}

impl Scope {
    /// A scope restricted to a single tenant.
    pub const fn tenant(tenant_id: i64) -> Self {
        Self {
            tenant_id: Some(tenant_id),
            team_id: None,
            unrestricted: false,
            tenant_only: false,
            role: None,
        }
    }

    /// A scope restricted to a tenant and one of its teams.
    pub const fn team(tenant_id: i64, team_id: i64) -> Self {
        Self {
            tenant_id: Some(tenant_id),
            team_id: Some(team_id),
            unrestricted: false,
            tenant_only: false,
            role: None,
        }
    }

    /// A scope with no tenant. Only used for explicitly public collections.
    pub const fn global() -> Self {
        Self {
            tenant_id: None,
            team_id: None,
            unrestricted: false,
            tenant_only: false,
            role: None,
        }
    }

    /// A scope restricted to a tenant but not to a team.
    ///
    /// A team-scoped collection needs a team to be readable, so a scope with
    /// only a tenant cannot reach one. This scope is for the lookups that ask
    /// about the tenant rather than about the team: the people of a tenant,
    /// for instance, which live across all of its teams.
    #[must_use]
    pub const fn tenant_only(tenant_id: i64) -> Self {
        Self {
            tenant_id: Some(tenant_id),
            team_id: None,
            unrestricted: false,
            tenant_only: true,
            role: None,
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
            tenant_only: false,
            role: None,
        }
    }

    /// A copy of this scope carrying the given role.
    ///
    /// The role is the caller's membership role in the active team
    /// ("owner", "admin", "member", "viewer").
    #[must_use]
    pub fn role(&self, role: &str) -> Self {
        Self {
            role: Some(role.to_owned()),
            ..self.clone()
        }
    }

    /// Whether this scope is allowed to write.
    ///
    /// An unrestricted scope always may. A scope with the "owner" or "admin"
    /// role may. A scope without a role keeps the historical behaviour and is
    /// permitted, so attaching roles never removes access by accident.
    #[must_use]
    pub fn can_write(&self) -> bool {
        self.unrestricted
            || self
                .role
                .as_deref()
                .is_none_or(|role| matches!(role, "owner" | "admin"))
    }

    /// The tenant id, or an error when the scope is not tenant-bound.
    pub fn require_tenant(&self) -> CoreResult<i64> {
        self.tenant_id.ok_or(CoreError::Unscoped)
    }
}
