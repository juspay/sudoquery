//! Validation of user-chosen org and workspace ids.
//!
//! An org's or workspace's id is exactly what its creator typed: there is no
//! slugifying, no random suffix and no separate display name. An id is
//! accepted when it is a valid slug ([`canonical_event::is_valid_slug`]), is
//! not reserved, and no org (or workspace) has ever used it. The first two are
//! checked here; the last needs the database, so callers check it there.

use axum::http::StatusCode;
use canonical_event::{OrgId, WorkspaceId};
use serde::Serialize;

/// Ids no org or workspace may take. A workspace's ClickHouse database and
/// ClickHouse user are both named after its id, and deleting the workspace
/// drops them, so a workspace called `default` or `system` would take over
/// (and later drop) ClickHouse's own. Orgs share the list so that one id is
/// either usable everywhere or nowhere.
const RESERVED_IDS: &[&str] = &["default", "system"];

/// Why an id cannot be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Unavailable {
    /// Not a valid slug.
    Invalid,
    /// Collides with infrastructure the platform owns.
    Reserved,
    /// Another org (or workspace) has it, possibly a deleted one.
    Taken,
}

/// What is being created, for messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Organization,
    Workspace,
}

impl Kind {
    fn noun(self) -> &'static str {
        match self {
            Self::Organization => "organization",
            Self::Workspace => "workspace",
        }
    }
}

impl Unavailable {
    /// A message for the person who typed `id`. It says "name" because the
    /// dashboard asks people for a name, which becomes the id.
    pub fn message(self, kind: Kind, id: &str) -> String {
        let noun = kind.noun();
        match self {
            Self::Invalid => format!(
                "{} names must be 3-30 characters of lowercase letters, digits and hyphens, \
                 starting with a letter and ending with a letter or digit",
                capitalize(noun)
            ),
            Self::Reserved => format!("\"{id}\" is reserved; choose another {noun} name"),
            Self::Taken => format!("The {noun} name \"{id}\" is already taken"),
        }
    }

    /// 409 when someone else has the id, 400 when nobody can have it.
    pub fn status(self) -> StatusCode {
        match self {
            Self::Taken => StatusCode::CONFLICT,
            Self::Invalid | Self::Reserved => StatusCode::BAD_REQUEST,
        }
    }
}

/// Checks `id` for a new organization.
pub fn parse_org_id(id: &str) -> Result<OrgId, Unavailable> {
    let parsed: OrgId = id.parse().map_err(|_| Unavailable::Invalid)?;
    if is_reserved(id, None) {
        return Err(Unavailable::Reserved);
    }
    Ok(parsed)
}

/// Checks `id` for a new workspace. `clickhouse_admin_user` is the account
/// dashboard-server runs DDL as; a workspace user with that name would be
/// the admin itself.
pub fn parse_workspace_id(
    id: &str,
    clickhouse_admin_user: &str,
) -> Result<WorkspaceId, Unavailable> {
    let parsed: WorkspaceId = id.parse().map_err(|_| Unavailable::Invalid)?;
    if is_reserved(id, Some(clickhouse_admin_user)) {
        return Err(Unavailable::Reserved);
    }
    Ok(parsed)
}

fn is_reserved(id: &str, also: Option<&str>) -> bool {
    RESERVED_IDS.contains(&id) || also == Some(id)
}

fn capitalize(word: &str) -> String {
    let mut chars = word.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

/// The `?id=` query of the availability endpoints.
#[derive(Debug, serde::Deserialize)]
pub struct IdQuery {
    pub id: String,
}

/// The answer to "can I use this id?", as the availability endpoints
/// return it.
#[derive(Debug, Serialize)]
pub struct Availability {
    pub id: String,
    pub available: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<Unavailable>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

impl Availability {
    pub fn available(id: String) -> Self {
        Self {
            id,
            available: true,
            reason: None,
            message: None,
        }
    }

    pub fn unavailable(kind: Kind, id: String, reason: Unavailable) -> Self {
        let message = reason.message(kind, &id);
        Self {
            id,
            available: false,
            reason: Some(reason),
            message: Some(message),
        }
    }
}

#[cfg(test)]
mod tests;
