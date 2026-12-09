use canonical_event::{OrgId, WorkspaceId};
use uuid::Uuid;

use super::{Resource, Tuple, organization::Organization, permissions};
use crate::{db::WorkspaceRole, middleware::AuthError};

pub struct Workspace;

impl Resource for Workspace {
    const TYPE: &'static str = "workspace";
    const HEADER: &'static str = "X-Workspace-Id";
    type Id = WorkspaceId;

    fn missing() -> AuthError {
        AuthError::MissingWorkspaceId
    }

    fn invalid() -> AuthError {
        AuthError::InvalidWorkspaceId
    }
}

permissions!(Workspace {
    CanDelete = "can_delete",
    CanManageMembers = "can_manage_members",
    CanEdit = "can_edit",
    CanUpdate = "can_update",
    CanView = "can_view",
});

pub fn role_relation(role: &WorkspaceRole) -> &'static str {
    match role {
        WorkspaceRole::WorkspaceAdmin => "admin",
        WorkspaceRole::WorkspaceWriter => "writer",
        WorkspaceRole::WorkspaceUser => "viewer",
    }
}

pub fn member(user: Uuid, role: &WorkspaceRole, workspace: &WorkspaceId) -> Tuple {
    Tuple::new(
        format!("user:{user}"),
        role_relation(role),
        Workspace::object(workspace),
    )
}

pub fn parent(workspace: &WorkspaceId, org: &OrgId) -> Tuple {
    Tuple::new(
        Organization::object(org),
        "parent",
        Workspace::object(workspace),
    )
}

#[cfg(test)]
pub(crate) const ROLES: &[&str] = &["admin", "writer", "viewer", "parent"];
