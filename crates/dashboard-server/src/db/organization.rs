use canonical_event::OrgId;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{Connection, PgConnection, PgPool};
use uuid::Uuid;

use super::{MAX_SLUG_INSERT_ATTEMPTS, is_unique_violation};
use crate::ids;

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Organization {
    pub id: OrgId,
    pub name: String,
    pub deleted_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

pub async fn create_organization(
    conn: &mut PgConnection,
    name: &str,
) -> Result<Organization, sqlx::Error> {
    let mut attempt = 0;
    loop {
        let id = ids::generate_org_id(name);
        attempt += 1;
        let mut insert = conn.begin().await?;
        match sqlx::query_as::<_, Organization>(
            r#"
            INSERT INTO organizations (id, name)
            VALUES ($1, $2)
            RETURNING id, name, deleted_at, created_at, updated_at
            "#,
        )
        .bind(&id)
        .bind(name)
        .fetch_one(&mut *insert)
        .await
        {
            Ok(organization) => {
                insert.commit().await?;
                return Ok(organization);
            }
            // A unique violation means the random slug suffix collided with
            // an existing organization; dropping `insert` rolls the attempt
            // back and the loop retries with a fresh suffix.
            Err(err) if attempt < MAX_SLUG_INSERT_ATTEMPTS && is_unique_violation(&err) => {
                tracing::warn!(
                    "generated organization slug '{}' collided (attempt {}/{}); regenerating suffix",
                    id,
                    attempt,
                    MAX_SLUG_INSERT_ATTEMPTS
                );
            }
            Err(err) => return Err(err),
        }
    }
}

pub async fn get_organization_by_id(
    pool: &PgPool,
    id: &OrgId,
) -> Result<Option<Organization>, sqlx::Error> {
    sqlx::query_as::<_, Organization>(
        r#"
        SELECT id, name, deleted_at, created_at, updated_at
        FROM organizations
        WHERE id = $1 AND deleted_at IS NULL
        "#,
    )
    .bind(id)
    .fetch_optional(pool)
    .await
}

pub async fn soft_delete_organization(pool: &PgPool, id: &OrgId) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        UPDATE organizations
        SET deleted_at = NOW(), updated_at = NOW()
        WHERE id = $1 AND deleted_at IS NULL
        "#,
    )
    .bind(id)
    .execute(pool)
    .await?;

    Ok(())
}

pub async fn list_active_organizations(pool: &PgPool) -> Result<Vec<Organization>, sqlx::Error> {
    sqlx::query_as::<_, Organization>(
        r#"
        SELECT id, name, deleted_at, created_at, updated_at
        FROM organizations
        WHERE deleted_at IS NULL
        ORDER BY created_at DESC
        "#,
    )
    .fetch_all(pool)
    .await
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct OrganizationWithAccess {
    #[sqlx(flatten)]
    pub organization: Organization,
    pub access_level: String,
}

pub async fn list_user_organizations(
    pool: &PgPool,
    user_id: Uuid,
) -> Result<Vec<OrganizationWithAccess>, sqlx::Error> {
    sqlx::query_as::<_, OrganizationWithAccess>(
        r#"
        SELECT DISTINCT ON (o.id)
            o.id,
            o.name,
            o.deleted_at,
            o.created_at,
            o.updated_at,
            CASE
                WHEN om.role IS NOT NULL THEN om.role::text
                WHEN pm.role IS NOT NULL THEN 'workspace_' || pm.role
                ELSE 'none'
            END AS access_level
        FROM organizations o
        LEFT JOIN organization_memberships om ON o.id = om.organization_id AND om.user_id = $1
        LEFT JOIN workspaces p ON o.id = p.organization_id AND p.deleted_at IS NULL
        LEFT JOIN workspace_memberships pm ON p.id = pm.workspace_id AND pm.user_id = $1
        WHERE o.deleted_at IS NULL
          AND (om.user_id IS NOT NULL OR pm.user_id IS NOT NULL)
        ORDER BY o.id, o.created_at DESC
        "#,
    )
    .bind(user_id)
    .fetch_all(pool)
    .await
}
