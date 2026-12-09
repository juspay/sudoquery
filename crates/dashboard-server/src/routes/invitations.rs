use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::Json,
};
use canonical_event::{OrgId, WorkspaceId};
use serde::{Deserialize, Serialize};
use std::str::FromStr;
use uuid::Uuid;

use crate::{
    AppState,
    authz::{AuthzError, CommitError, authorized, declare_resource, organization, workspace},
    db::{self, Invitation, InvitationStatus, InvitationType, OrgRole, WorkspaceRole},
    middleware::{AuthError, AuthUser, CurrentOrg, CurrentWorkspace},
};

declare_resource!(Organization);

// ============ Create Invitation ============

#[derive(Deserialize)]
pub struct CreateInvitationRequest {
    pub email: String,
    /// `org_*` for an organization invitation, `workspace_*` for a workspace one.
    pub role: String,
}

#[derive(Serialize)]
pub struct InvitationResponse {
    pub id: String,
    pub email: String,
    pub invitation_type: String,
    pub target_id: String,
    pub role: String,
    pub status: String,
    pub created_at: String,
    pub expires_at: String,
}

impl From<Invitation> for InvitationResponse {
    fn from(inv: Invitation) -> Self {
        InvitationResponse {
            id: inv.id.to_string(),
            email: inv.email,
            invitation_type: match inv.invitation_type {
                InvitationType::Organization => "organization".to_string(),
                InvitationType::Workspace => "workspace".to_string(),
            },
            target_id: inv.target_id.to_string(),
            role: inv.role,
            status: match inv.status {
                InvitationStatus::Pending => "pending".to_string(),
                InvitationStatus::Accepted => "accepted".to_string(),
                InvitationStatus::Revoked => "revoked".to_string(),
                InvitationStatus::Expired => "expired".to_string(),
            },
            created_at: inv.created_at.to_rfc3339(),
            expires_at: inv.expires_at.to_rfc3339(),
        }
    }
}

// ============ Create Organization Invitation ============

#[authorized(CanManageMembers)]
pub async fn create_organization_invitation(
    State(state): State<AppState>,
    CurrentOrg(organization): CurrentOrg,
    auth_user: AuthUser,
    Json(req): Json<CreateInvitationRequest>,
) -> Result<(StatusCode, Json<InvitationResponse>), InvitationError> {
    // Prevent self-invite
    if req.email == auth_user.user.email {
        return Err(InvitationError::CannotInviteSelf);
    }

    let role = OrgRole::parse(&req.role).ok_or(InvitationError::InvalidRole)?;
    if role == OrgRole::OrgOwner {
        organization::require_owner(&state.authz, &auth_user, &organization.id).await?;
    }
    let role = role.as_str();

    let invitation = db::create_invitation(
        &state.db_pool,
        &req.email,
        InvitationType::Organization,
        organization.id.as_ref(),
        role,
        auth_user.user.id,
    )
    .await
    .map_err(|e| InvitationError::Database(e.to_string()))?;

    Ok((StatusCode::CREATED, Json(invitation.into())))
}

// ============ Create Workspace Invitation ============

#[authorized(workspace::CanManageMembers)]
pub async fn create_workspace_invitation(
    State(state): State<AppState>,
    CurrentWorkspace(workspace): CurrentWorkspace,
    auth_user: AuthUser,
    Json(req): Json<CreateInvitationRequest>,
) -> Result<(StatusCode, Json<InvitationResponse>), InvitationError> {
    // Prevent self-invite
    if req.email == auth_user.user.email {
        return Err(InvitationError::CannotInviteSelf);
    }

    let role = WorkspaceRole::parse(&req.role)
        .ok_or(InvitationError::InvalidRole)?
        .as_str();

    let invitation = db::create_invitation(
        &state.db_pool,
        &req.email,
        InvitationType::Workspace,
        workspace.id.as_ref(),
        role,
        auth_user.user.id,
    )
    .await
    .map_err(|e| InvitationError::Database(e.to_string()))?;

    Ok((StatusCode::CREATED, Json(invitation.into())))
}

// ============ List My Pending Invitations ============

pub async fn list_my_invitations(
    State(state): State<AppState>,
    AuthUser { user, .. }: AuthUser,
) -> Result<Json<Vec<InvitationResponse>>, InvitationError> {
    let invitations = db::list_invitations_for_user(&state.db_pool, &user.email)
        .await
        .map_err(|e| InvitationError::Database(e.to_string()))?;

    let response: Vec<InvitationResponse> = invitations.into_iter().map(Into::into).collect();
    Ok(Json(response))
}

// ============ List Invitations I Sent ============

pub async fn list_sent_invitations(
    State(state): State<AppState>,
    AuthUser { user, .. }: AuthUser,
) -> Result<Json<Vec<InvitationResponse>>, InvitationError> {
    let invitations = db::list_invitations_by_inviter(&state.db_pool, user.id)
        .await
        .map_err(|e| InvitationError::Database(e.to_string()))?;

    let response: Vec<InvitationResponse> = invitations.into_iter().map(Into::into).collect();
    Ok(Json(response))
}

// ============ List Organization Invitations ============

#[authorized(CanView)]
pub async fn list_organization_invitations(
    State(state): State<AppState>,
    CurrentOrg(organization): CurrentOrg,
) -> Result<Json<Vec<InvitationResponse>>, InvitationError> {
    let invitations = db::list_invitations_for_target(
        &state.db_pool,
        organization.id.as_ref(),
        InvitationType::Organization,
    )
    .await
    .map_err(|e| InvitationError::Database(e.to_string()))?;

    let response: Vec<InvitationResponse> = invitations.into_iter().map(Into::into).collect();
    Ok(Json(response))
}

// ============ List Workspace Invitations ============

#[authorized(workspace::CanView)]
pub async fn list_workspace_invitations(
    State(state): State<AppState>,
    CurrentWorkspace(workspace): CurrentWorkspace,
) -> Result<Json<Vec<InvitationResponse>>, InvitationError> {
    let invitations = db::list_invitations_for_target(
        &state.db_pool,
        workspace.id.as_ref(),
        InvitationType::Workspace,
    )
    .await
    .map_err(|e| InvitationError::Database(e.to_string()))?;

    let response: Vec<InvitationResponse> = invitations.into_iter().map(Into::into).collect();
    Ok(Json(response))
}

// ============ Accept Invitation ============

#[derive(Serialize)]
pub struct AcceptInvitationResponse {
    pub message: String,
    pub invitation_id: String,
}

pub async fn accept_invitation(
    State(state): State<AppState>,
    AuthUser { user, .. }: AuthUser,
    Path(invitation_id): Path<String>,
) -> Result<(StatusCode, Json<AcceptInvitationResponse>), InvitationError> {
    let invitation_uuid =
        Uuid::parse_str(&invitation_id).map_err(|_| InvitationError::InvalidInvitationId)?;

    // Get invitation details first
    let invitation = db::get_invitation_by_id(&state.db_pool, invitation_uuid)
        .await
        .map_err(|e| InvitationError::Database(e.to_string()))?
        .ok_or(InvitationError::NotFound)?;

    // Verify the invitation is for this user
    if invitation.email != user.email {
        return Err(InvitationError::Forbidden);
    }

    // Check if already processed
    match invitation.status {
        InvitationStatus::Accepted => return Err(InvitationError::AlreadyAccepted),
        InvitationStatus::Revoked => return Err(InvitationError::Revoked),
        InvitationStatus::Expired => return Err(InvitationError::Expired),
        InvitationStatus::Pending => {}
    }

    // Accept the invitation
    let mut tx = state.db_pool.begin().await.map_err(CommitError::from)?;
    let invitation = db::accept_invitation(&mut *tx, invitation_uuid)
        .await
        .map_err(|e| InvitationError::Database(e.to_string()))?;

    // Add user to organization or workspace based on invitation type
    let grant = match invitation.invitation_type {
        InvitationType::Organization => {
            let role = OrgRole::parse(&invitation.role).ok_or(InvitationError::InvalidRole)?;
            let org_id = OrgId::from_str(&invitation.target_id)
                .map_err(|_| InvitationError::InvalidTargetId)?;
            db::add_user_to_organization(&mut *tx, user.id, &org_id, &role)
                .await
                .map_err(|e| InvitationError::Database(e.to_string()))?;
            organization::member(user.id, &role, &org_id)
        }
        InvitationType::Workspace => {
            let role =
                WorkspaceRole::parse(&invitation.role).ok_or(InvitationError::InvalidRole)?;
            let workspace_id = WorkspaceId::from_str(&invitation.target_id)
                .map_err(|_| InvitationError::InvalidTargetId)?;
            db::add_user_to_workspace(&mut *tx, user.id, &workspace_id, &role)
                .await
                .map_err(|e| InvitationError::Database(e.to_string()))?;
            workspace::member(user.id, &role, &workspace_id)
        }
    };
    state.authz.commit_with(tx, vec![grant], vec![]).await?;

    Ok((
        StatusCode::OK,
        Json(AcceptInvitationResponse {
            message: "Invitation accepted successfully".to_string(),
            invitation_id: invitation.id.to_string(),
        }),
    ))
}

// ============ Revoke Invitation ============

#[derive(Serialize)]
pub struct RevokeInvitationResponse {
    pub message: String,
}

pub async fn revoke_invitation(
    State(state): State<AppState>,
    auth_user: AuthUser,
    Path(invitation_id): Path<String>,
) -> Result<(StatusCode, Json<RevokeInvitationResponse>), InvitationError> {
    let invitation_uuid =
        Uuid::parse_str(&invitation_id).map_err(|_| InvitationError::InvalidInvitationId)?;

    // Get invitation details
    let invitation = db::get_invitation_by_id(&state.db_pool, invitation_uuid)
        .await
        .map_err(|e| InvitationError::Database(e.to_string()))?
        .ok_or(InvitationError::NotFound)?;

    // The inviter, or anyone who manages the target's members
    if invitation.invited_by != auth_user.user.id {
        match invitation.invitation_type {
            InvitationType::Organization => {
                let org_id = OrgId::from_str(&invitation.target_id)
                    .map_err(|_| InvitationError::InvalidTargetId)?;
                state
                    .authz
                    .require::<organization::CanManageMembers>(&auth_user, &org_id)
                    .await?;
            }
            InvitationType::Workspace => {
                let workspace_id = WorkspaceId::from_str(&invitation.target_id)
                    .map_err(|_| InvitationError::InvalidTargetId)?;
                state
                    .authz
                    .require::<workspace::CanManageMembers>(&auth_user, &workspace_id)
                    .await?;
            }
        }
    }

    // Check if already processed
    match invitation.status {
        InvitationStatus::Accepted => return Err(InvitationError::AlreadyAccepted),
        InvitationStatus::Revoked => return Err(InvitationError::AlreadyRevoked),
        InvitationStatus::Expired => return Err(InvitationError::Expired),
        InvitationStatus::Pending => {}
    }

    db::revoke_invitation(&state.db_pool, invitation_uuid)
        .await
        .map_err(|e| InvitationError::Database(e.to_string()))?;

    Ok((
        StatusCode::OK,
        Json(RevokeInvitationResponse {
            message: "Invitation revoked successfully".to_string(),
        }),
    ))
}

// ============ Error Types ============

#[derive(Debug, thiserror::Error)]
pub enum InvitationError {
    #[error("Invalid role")]
    InvalidRole,
    #[error("Cannot invite yourself")]
    CannotInviteSelf,
    #[error("Invalid invitation ID")]
    InvalidInvitationId,
    #[error("Invalid invitation target ID")]
    InvalidTargetId,
    #[error("Invitation not found")]
    NotFound,
    #[error("Invitation already accepted")]
    AlreadyAccepted,
    #[error("Invitation already revoked")]
    AlreadyRevoked,
    #[error("Invitation expired")]
    Expired,
    #[error("Invitation revoked")]
    Revoked,
    #[error("Forbidden")]
    Forbidden,
    #[error("Database error: {0}")]
    Database(String),
    #[error(transparent)]
    Auth(#[from] AuthError),
    #[error(transparent)]
    Authz(#[from] AuthzError),
}

impl From<CommitError> for InvitationError {
    fn from(error: CommitError) -> Self {
        match error {
            CommitError::Authz(e) => InvitationError::Authz(e),
            CommitError::Database(e) => InvitationError::Database(e.to_string()),
        }
    }
}

impl axum::response::IntoResponse for InvitationError {
    fn into_response(self) -> axum::response::Response {
        use axum::http::StatusCode;

        let (status, message): (StatusCode, String) = match self {
            InvitationError::InvalidRole => (StatusCode::BAD_REQUEST, "Invalid role".to_string()),
            InvitationError::CannotInviteSelf => (
                StatusCode::BAD_REQUEST,
                "Cannot invite yourself".to_string(),
            ),
            InvitationError::InvalidInvitationId => {
                (StatusCode::BAD_REQUEST, "Invalid invitation ID".to_string())
            }
            InvitationError::InvalidTargetId => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "Invalid invitation target ID".to_string(),
            ),
            InvitationError::NotFound => {
                (StatusCode::NOT_FOUND, "Invitation not found".to_string())
            }
            InvitationError::AlreadyAccepted => (
                StatusCode::CONFLICT,
                "Invitation already accepted".to_string(),
            ),
            InvitationError::AlreadyRevoked => (
                StatusCode::CONFLICT,
                "Invitation already revoked".to_string(),
            ),
            InvitationError::Expired => (StatusCode::GONE, "Invitation expired".to_string()),
            InvitationError::Revoked => (StatusCode::GONE, "Invitation revoked".to_string()),
            InvitationError::Forbidden => (
                StatusCode::FORBIDDEN,
                "You do not have permission to perform this action".to_string(),
            ),
            InvitationError::Database(e) => {
                tracing::error!("Database error: {}", e);
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Internal server error".to_string(),
                )
            }
            InvitationError::Auth(e) => return e.into_response(),
            InvitationError::Authz(e) => return e.into_response(),
        };
        (status, Json(serde_json::json!({ "error": message }))).into_response()
    }
}
