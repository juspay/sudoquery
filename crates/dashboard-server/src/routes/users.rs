use axum::{extract::State, http::StatusCode, response::Json};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    AppState,
    authz::{AuthzError, CommitError, authorized, declare_resource, organization, workspace},
    db::{self, OrgRole, WorkspaceRole},
    keycloak::KeycloakError,
    middleware::{AuthError, AuthUser, CurrentOrg, CurrentWorkspace},
};

declare_resource!(Workspace);

// ============ Create User (Organization Admin) ============

#[derive(Deserialize)]
pub struct CreateUserRequest {
    pub username: String,
    pub email: String,
}

#[derive(Serialize)]
pub struct CreateUserResponse {
    pub user_id: String,
    pub keycloak_user_id: String,
    pub username: String,
    pub email: String,
}

#[authorized(organization::CanManageMembers)]
pub async fn create_user(
    State(state): State<AppState>,
    Json(req): Json<CreateUserRequest>,
) -> Result<(StatusCode, Json<CreateUserResponse>), ApiError> {
    // Create user in Keycloak
    let keycloak_user_id = state
        .keycloak
        .create_user(&req.username, &req.email)
        .await
        .map_err(ApiError::Keycloak)?;

    // Create user in database
    let user = db::create_user(&state.db_pool, &keycloak_user_id, &req.email, &req.username)
        .await
        .map_err(|e| ApiError::Database(e.to_string()))?;

    Ok((
        StatusCode::CREATED,
        Json(CreateUserResponse {
            user_id: user.id.to_string(),
            keycloak_user_id: user.keycloak_user_id,
            username: user.username,
            email: user.email,
        }),
    ))
}

// ============ Delete User (Organization Admin) ============

#[authorized(organization::CanManageMembers)]
pub async fn delete_user(
    State(state): State<AppState>,
    CurrentOrg(organization): CurrentOrg,
    auth_user: AuthUser,
    axum::extract::Path(user_id): axum::extract::Path<String>,
) -> Result<StatusCode, ApiError> {
    let user_uuid = Uuid::parse_str(&user_id).map_err(|_| ApiError::InvalidUserId)?;

    // Prevent users from deleting themselves
    if user_uuid == auth_user.user.id {
        return Err(ApiError::CannotRemoveSelf);
    }

    // Get user from database
    db::get_user_by_id(&state.db_pool, user_uuid)
        .await
        .map_err(|e| ApiError::Database(e.to_string()))?
        .ok_or(ApiError::UserNotFound)?;

    // Check if user is a member of the organization
    let membership = db::get_organization_membership(&state.db_pool, user_uuid, &organization.id)
        .await
        .map_err(|e| ApiError::Database(e.to_string()))?;

    let Some(membership) = membership else {
        return Err(ApiError::UserNotFound);
    };
    if membership.role == OrgRole::OrgOwner {
        organization::require_owner(&state.authz, &auth_user, &organization.id).await?;
    }

    state.authz.forget_user(user_uuid).await?;

    // Soft delete user from database (Keycloak account is intentionally left untouched)
    db::soft_delete_user(&state.db_pool, user_uuid)
        .await
        .map_err(|e| ApiError::Database(e.to_string()))?;

    Ok(StatusCode::NO_CONTENT)
}

// ============ Get Current User Info ============

#[derive(Serialize)]
pub struct MeResponse {
    pub user_id: String,
    pub keycloak_user_id: String,
    pub email: String,
    pub username: String,
}

pub async fn me(AuthUser { user, .. }: AuthUser) -> Json<MeResponse> {
    Json(MeResponse {
        user_id: user.id.to_string(),
        keycloak_user_id: user.keycloak_user_id,
        email: user.email,
        username: user.username,
    })
}

// ============ Add User to Workspace ============

#[derive(Deserialize)]
pub struct AddWorkspaceMemberRequest {
    pub user_id: Option<String>,
    pub email: Option<String>,
    pub role: String,
}

#[derive(Serialize)]
pub struct WorkspaceMemberResponse {
    pub user_id: String,
    pub workspace_id: String,
    pub role: String,
}

#[authorized(CanManageMembers)]
pub async fn add_workspace_member(
    State(state): State<AppState>,
    CurrentWorkspace(workspace): CurrentWorkspace,
    Json(req): Json<AddWorkspaceMemberRequest>,
) -> Result<(StatusCode, Json<WorkspaceMemberResponse>), ApiError> {
    // Resolve user by ID or email
    let user_uuid = if let Some(user_id) = req.user_id {
        Uuid::parse_str(&user_id).map_err(|_| ApiError::InvalidUserId)?
    } else if let Some(email) = req.email {
        let user = db::get_user_by_email(&state.db_pool, &email)
            .await
            .map_err(|e| ApiError::Database(e.to_string()))?
            .ok_or(ApiError::UserNotFound)?;
        user.id
    } else {
        return Err(ApiError::InvalidUserId);
    };

    let role = WorkspaceRole::parse(&req.role).ok_or(ApiError::InvalidRole)?;

    let mut tx = state.db_pool.begin().await.map_err(CommitError::from)?;
    let membership = db::add_user_to_workspace(&mut *tx, user_uuid, &workspace.id, &role)
        .await
        .map_err(|e| ApiError::Database(e.to_string()))?;
    state
        .authz
        .commit_with(
            tx,
            vec![workspace::member(user_uuid, &role, &workspace.id)],
            vec![],
        )
        .await?;

    Ok((
        StatusCode::CREATED,
        Json(WorkspaceMemberResponse {
            user_id: membership.user_id.to_string(),
            workspace_id: membership.workspace_id.to_string(),
            role: membership.role.as_str().to_string(),
        }),
    ))
}

// ============ Remove User from Workspace ============

#[authorized(CanManageMembers)]
pub async fn remove_workspace_member(
    State(state): State<AppState>,
    CurrentWorkspace(workspace): CurrentWorkspace,
    auth_user: AuthUser,
    axum::extract::Path(user_id): axum::extract::Path<String>,
) -> Result<StatusCode, ApiError> {
    let user_uuid = Uuid::parse_str(&user_id).map_err(|_| ApiError::InvalidUserId)?;

    // Prevent users from removing themselves
    if user_uuid == auth_user.user.id {
        return Err(ApiError::CannotRemoveSelf);
    }

    let membership = db::get_workspace_membership(&state.db_pool, user_uuid, &workspace.id)
        .await
        .map_err(|e| ApiError::Database(e.to_string()))?;
    if let Some(membership) = membership {
        state
            .authz
            .revoke(workspace::member(
                user_uuid,
                &membership.role,
                &workspace.id,
            ))
            .await?;
    }

    db::remove_user_from_workspace(&state.db_pool, user_uuid, &workspace.id)
        .await
        .map_err(|e| ApiError::Database(e.to_string()))?;

    Ok(StatusCode::NO_CONTENT)
}

// ============ List Workspace Members ============

#[derive(Serialize)]
pub struct WorkspaceMemberListResponse {
    pub user_id: String,
    pub email: String,
    pub username: String,
    pub role: String,
}

#[authorized(CanView)]
pub async fn list_workspace_members(
    State(state): State<AppState>,
    CurrentWorkspace(workspace): CurrentWorkspace,
) -> Result<Json<Vec<WorkspaceMemberListResponse>>, ApiError> {
    let members = db::list_workspace_members(&state.db_pool, &workspace.id)
        .await
        .map_err(|e| ApiError::Database(e.to_string()))?;

    let response: Vec<WorkspaceMemberListResponse> = members
        .into_iter()
        .map(|(id, email, username, role)| WorkspaceMemberListResponse {
            user_id: id.to_string(),
            email,
            username,
            role: role.as_str().to_string(),
        })
        .collect();

    Ok(Json(response))
}

// ============ Error Types ============

#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    #[error(transparent)]
    Auth(#[from] AuthError),
    #[error(transparent)]
    Keycloak(#[from] KeycloakError),
    #[error(transparent)]
    Authz(#[from] AuthzError),
    #[error("Invalid user ID")]
    InvalidUserId,
    #[error("Invalid role")]
    InvalidRole,
    #[error("User not found")]
    UserNotFound,
    #[error("Cannot remove yourself")]
    CannotRemoveSelf,
    #[error("Database error: {0}")]
    Database(String),
}

impl From<CommitError> for ApiError {
    fn from(error: CommitError) -> Self {
        match error {
            CommitError::Authz(e) => ApiError::Authz(e),
            CommitError::Database(e) => ApiError::Database(e.to_string()),
        }
    }
}

impl axum::response::IntoResponse for ApiError {
    fn into_response(self) -> axum::response::Response {
        use axum::http::StatusCode;

        let (status, message): (StatusCode, String) = match self {
            ApiError::Auth(e) => return e.into_response(),
            ApiError::Keycloak(e) => return e.into_response(),
            ApiError::Authz(e) => return e.into_response(),
            ApiError::InvalidUserId => (StatusCode::BAD_REQUEST, "Invalid user ID".to_string()),
            ApiError::InvalidRole => (StatusCode::BAD_REQUEST, "Invalid role".to_string()),
            ApiError::UserNotFound => (StatusCode::NOT_FOUND, "User not found".to_string()),
            ApiError::CannotRemoveSelf => (
                StatusCode::BAD_REQUEST,
                "Cannot remove yourself".to_string(),
            ),
            ApiError::Database(e) => {
                tracing::error!("Database error: {}", e);
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Internal server error".to_string(),
                )
            }
        };
        (status, Json(serde_json::json!({ "error": message }))).into_response()
    }
}
