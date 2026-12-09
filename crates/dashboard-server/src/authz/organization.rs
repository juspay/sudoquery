use canonical_event::OrgId;
use uuid::Uuid;

use super::{Authorizer, Resource, Tuple, permissions};
use crate::{
    db::OrgRole,
    middleware::{AuthError, AuthUser},
};

pub struct Organization;

impl Resource for Organization {
    const TYPE: &'static str = "organization";
    const HEADER: &'static str = "X-Organization-Id";
    type Id = OrgId;

    fn missing() -> AuthError {
        AuthError::MissingOrganizationId
    }

    fn invalid() -> AuthError {
        AuthError::InvalidOrganizationId
    }
}

permissions!(Organization {
    CanDeleteOrg = "can_delete_org",
    CanManageBilling = "can_manage_billing",
    CanManageMembers = "can_manage_members",
    CanCreateWorkspace = "can_create_workspace",
    CanUpdate = "can_update",
    CanView = "can_view",
});

pub fn role_relation(role: &OrgRole) -> &'static str {
    match role {
        OrgRole::OrgOwner => "owner",
        OrgRole::OrgAdmin => "admin",
        OrgRole::OrgWriter => "writer",
        OrgRole::OrgUser => "viewer",
    }
}

pub fn member(user: Uuid, role: &OrgRole, org: &OrgId) -> Tuple {
    Tuple::new(
        format!("user:{user}"),
        role_relation(role),
        Organization::object(org),
    )
}

/// Only an owner may make or unmake owners: `can_manage_members` (admin)
/// must not reach above admin.
pub async fn require_owner(
    authz: &Authorizer,
    user: &AuthUser,
    org: &OrgId,
) -> Result<(), AuthError> {
    let owner = role_relation(&OrgRole::OrgOwner);
    if authz
        .check(user.user.id, owner, &Organization::object(org))
        .await?
    {
        Ok(())
    } else {
        Err(AuthError::Forbidden)
    }
}

#[cfg(test)]
pub(crate) const ROLES: &[&str] = &["owner", "admin", "writer", "viewer"];
