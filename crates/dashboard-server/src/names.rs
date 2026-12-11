//! Validation of user-chosen org and workspace names.
//!
//! An org's or workspace's id is exactly the name its creator typed: there is
//! no slugifying and no random suffix. A name is accepted when it is a valid
//! slug ([`canonical_event::is_valid_slug`]), is not reserved, and no org (or
//! workspace) has ever used it. The first two are checked here; the last
//! needs the database, so callers check it there.

use axum::http::StatusCode;
use canonical_event::{OrgId, WorkspaceId};
use serde::Serialize;

/// Names no org or workspace may take. A workspace's ClickHouse database and
/// ClickHouse user are both named after its id, and deleting the workspace
/// drops them, so a workspace called `default` or `system` would take over
/// (and later drop) ClickHouse's own. Orgs share the list so that one name is
/// either usable everywhere or nowhere.
const RESERVED_NAMES: &[&str] = &["default", "system"];

/// Why a name cannot be used.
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

/// What is being named, for messages.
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
    /// A message for the person who typed `name`.
    pub fn message(self, kind: Kind, name: &str) -> String {
        let noun = kind.noun();
        match self {
            Self::Invalid => format!(
                "{} names must be 3-30 characters of lowercase letters, digits and hyphens, \
                 starting with a letter and ending with a letter or digit",
                capitalize(noun)
            ),
            Self::Reserved => format!("\"{name}\" is reserved; choose another {noun} name"),
            Self::Taken => format!("The {noun} name \"{name}\" is already taken"),
        }
    }

    /// 409 when someone else has the name, 400 when nobody can have it.
    pub fn status(self) -> StatusCode {
        match self {
            Self::Taken => StatusCode::CONFLICT,
            Self::Invalid | Self::Reserved => StatusCode::BAD_REQUEST,
        }
    }
}

/// Checks `name` as a new organization's id.
pub fn parse_org_name(name: &str) -> Result<OrgId, Unavailable> {
    let id: OrgId = name.parse().map_err(|_| Unavailable::Invalid)?;
    if is_reserved(name, None) {
        return Err(Unavailable::Reserved);
    }
    Ok(id)
}

/// Checks `name` as a new workspace's id. `clickhouse_admin_user` is the
/// account dashboard-server runs DDL as; a workspace user with that name
/// would be the admin itself.
pub fn parse_workspace_name(
    name: &str,
    clickhouse_admin_user: &str,
) -> Result<WorkspaceId, Unavailable> {
    let id: WorkspaceId = name.parse().map_err(|_| Unavailable::Invalid)?;
    if is_reserved(name, Some(clickhouse_admin_user)) {
        return Err(Unavailable::Reserved);
    }
    Ok(id)
}

fn is_reserved(name: &str, also: Option<&str>) -> bool {
    RESERVED_NAMES.contains(&name) || also == Some(name)
}

fn capitalize(word: &str) -> String {
    let mut chars = word.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

/// The answer to "can I use this name?", as the availability endpoints
/// return it.
#[derive(Debug, Serialize)]
pub struct Availability {
    pub name: String,
    pub available: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<Unavailable>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

impl Availability {
    pub fn available(name: String) -> Self {
        Self {
            name,
            available: true,
            reason: None,
            message: None,
        }
    }

    pub fn unavailable(kind: Kind, name: String, reason: Unavailable) -> Self {
        let message = reason.message(kind, &name);
        Self {
            name,
            available: false,
            reason: Some(reason),
            message: Some(message),
        }
    }
}

#[cfg(test)]
mod tests;
