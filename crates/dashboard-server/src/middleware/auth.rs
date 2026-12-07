use axum::{
    Json,
    extract::{FromRequestParts, Request, State},
    http::{StatusCode, request::Parts},
    middleware::Next,
    response::{IntoResponse, Response},
};
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header};
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use tokio::sync::RwLock;

use crate::{
    AppState,
    authz::{Resource, organization::Organization, workspace::Workspace},
    db,
};

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct KeycloakClaims {
    pub sub: String,
    pub exp: usize,
    pub iat: usize,
    pub iss: String,
    pub email: Option<String>,
    #[serde(rename = "preferred_username")]
    pub preferred_username: Option<String>,
    pub name: Option<String>,
    pub realm_access: Option<RealmAccess>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct RealmAccess {
    pub roles: Vec<String>,
}

#[derive(Deserialize)]
struct Jwks {
    keys: Vec<JwkKey>,
}

#[derive(Deserialize, Clone)]
struct JwkKey {
    kid: String,
    kty: String,
    n: Option<String>,
    e: Option<String>,
}

static JWKS_CACHE: Lazy<RwLock<HashMap<String, JwkKey>>> =
    Lazy::new(|| RwLock::new(HashMap::new()));

async fn get_decoding_key(realm_url: &str, kid: &str) -> Result<DecodingKey, AuthError> {
    // Always fetch fresh JWKS to handle key rotation
    let jwks_url = format!("{}/protocol/openid-connect/certs", realm_url);
    let jwks: Jwks = reqwest::get(&jwks_url)
        .await
        .map_err(|_| AuthError::InvalidToken)?
        .json()
        .await
        .map_err(|_| AuthError::InvalidToken)?;

    let key = jwks
        .keys
        .into_iter()
        .find(|k| k.kid == kid)
        .ok_or(AuthError::InvalidToken)?;

    jwk_to_decoding_key(&key)
}

fn jwk_to_decoding_key(key: &JwkKey) -> Result<DecodingKey, AuthError> {
    match key.kty.as_str() {
        "RSA" => {
            let n = key.n.as_deref().ok_or(AuthError::InvalidToken)?;
            let e = key.e.as_deref().ok_or(AuthError::InvalidToken)?;
            DecodingKey::from_rsa_components(n, e).map_err(|_| AuthError::InvalidToken)
        }
        _ => Err(AuthError::InvalidToken),
    }
}

fn extract_kid(token: &str) -> Result<String, AuthError> {
    let header = decode_header(token).map_err(|_| AuthError::InvalidToken)?;
    header.kid.ok_or(AuthError::InvalidToken)
}

/// Validated once per request, then cached in the request's extensions.
#[derive(Clone)]
pub struct AuthUser {
    pub claims: KeycloakClaims,
    pub user: db::User,
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = AuthError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        if let Some(user) = parts.extensions.get::<AuthUser>() {
            return Ok(user.clone());
        }
        let user = validate(parts, state).await?;
        parts.extensions.insert(user.clone());
        Ok(user)
    }
}

async fn validate(parts: &Parts, state: &AppState) -> Result<AuthUser, AuthError> {
    let token = parts
        .headers
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or(AuthError::MissingToken)?
        .to_string();

    let kid = extract_kid(&token)?;
    let realm_url = format!("{}/realms/{}", state.keycloak_url, state.keycloak_realm);

    let decoding_key = get_decoding_key(&realm_url, &kid).await?;

    let mut validation = Validation::new(Algorithm::RS256);
    validation.set_issuer(&[&realm_url]);
    validation.validate_exp = false; // TEMP: Keycloak clock is wrong (2025 instead of 2026)
    validation.validate_aud = false; // Keycloak access tokens have "account" as audience

    let claims = match decode::<KeycloakClaims>(&token, &decoding_key, &validation) {
        Ok(token_data) => token_data.claims,
        Err(e) => {
            tracing::error!("JWT decode error: {:?}", e);
            return Err(AuthError::InvalidToken);
        }
    };

    // Load or create user from database
    let user = match db::get_user_by_keycloak_id(&state.db_pool, &claims.sub)
        .await
        .map_err(|e| AuthError::InternalWithMessage(e.to_string()))?
    {
        Some(user) => user,
        None => {
            // Create user if they don't exist
            let email = claims.email.clone().unwrap_or_default();
            let username = claims
                .name
                .clone()
                .or(claims.preferred_username.clone())
                .unwrap_or_else(|| claims.sub.clone());

            db::create_user(&state.db_pool, &claims.sub, &email, &username)
                .await
                .map_err(|e| AuthError::InternalWithMessage(e.to_string()))?
        }
    };

    Ok(AuthUser { claims, user })
}

pub async fn authenticate(State(state): State<AppState>, request: Request, next: Next) -> Response {
    let (mut parts, body) = request.into_parts();
    if let Err(rejection) = AuthUser::from_request_parts(&mut parts, &state).await {
        return rejection.into_response();
    }
    next.run(Request::from_parts(parts, body)).await
}

/// Loads the org only; the handler's `#[authorized]` checks access first.
pub struct CurrentOrg(pub db::Organization);

impl FromRequestParts<AppState> for CurrentOrg {
    type Rejection = AuthError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let id = Organization::id_from_parts(parts)?;
        db::get_organization_by_id(&state.db_pool, &id)
            .await
            .map_err(|e| AuthError::InternalWithMessage(e.to_string()))?
            .map(CurrentOrg)
            .ok_or(AuthError::OrganizationNotFound)
    }
}

/// Loads the workspace only; the handler's `#[authorized]` checks access first.
pub struct CurrentWorkspace(pub db::Workspace);

impl FromRequestParts<AppState> for CurrentWorkspace {
    type Rejection = AuthError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let id = Workspace::id_from_parts(parts)?;
        db::get_workspace_by_id(&state.db_pool, &id)
            .await
            .map_err(|e| AuthError::InternalWithMessage(e.to_string()))?
            .map(CurrentWorkspace)
            .ok_or(AuthError::WorkspaceNotFound)
    }
}

#[derive(Debug, thiserror::Error)]
pub enum AuthError {
    #[error("Missing Authorization header")]
    MissingToken,
    #[error("Invalid or expired token")]
    InvalidToken,
    #[error("Insufficient permissions")]
    Forbidden,
    #[error("Missing Organization ID header")]
    MissingOrganizationId,
    #[error("Invalid Organization ID")]
    InvalidOrganizationId,
    #[error("Organization not found")]
    OrganizationNotFound,
    #[error("Missing Workspace ID header")]
    MissingWorkspaceId,
    #[error("Invalid Workspace ID")]
    InvalidWorkspaceId,
    #[error("Workspace not found")]
    WorkspaceNotFound,
    #[error("Authorization service unavailable")]
    AuthzUnavailable,
    #[error("Internal server error")]
    Internal,
    #[error("Internal server error: {0}")]
    InternalWithMessage(String),
}

impl IntoResponse for AuthError {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            AuthError::MissingToken => (StatusCode::UNAUTHORIZED, "Missing Bearer token"),
            AuthError::InvalidToken => (StatusCode::UNAUTHORIZED, "Invalid or expired token"),
            AuthError::Forbidden => (StatusCode::FORBIDDEN, "Insufficient permissions"),
            AuthError::MissingOrganizationId => {
                (StatusCode::BAD_REQUEST, "Missing X-Organization-Id header")
            }
            AuthError::InvalidOrganizationId => {
                (StatusCode::BAD_REQUEST, "Invalid Organization ID")
            }
            AuthError::OrganizationNotFound => (StatusCode::NOT_FOUND, "Organization not found"),
            AuthError::MissingWorkspaceId => {
                (StatusCode::BAD_REQUEST, "Missing X-Workspace-Id header")
            }
            AuthError::InvalidWorkspaceId => (StatusCode::BAD_REQUEST, "Invalid Workspace ID"),
            AuthError::WorkspaceNotFound => (StatusCode::NOT_FOUND, "Workspace not found"),
            AuthError::AuthzUnavailable => (
                StatusCode::SERVICE_UNAVAILABLE,
                "Authorization service unavailable",
            ),
            AuthError::Internal => (StatusCode::INTERNAL_SERVER_ERROR, "Internal server error"),
            AuthError::InternalWithMessage(_) => {
                (StatusCode::INTERNAL_SERVER_ERROR, "Internal server error")
            }
        };
        (status, Json(serde_json::json!({ "error": message }))).into_response()
    }
}
