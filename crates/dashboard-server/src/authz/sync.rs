use std::collections::HashSet;

use canonical_event::{OrgId, WorkspaceId};
use openfga_client::client::{
    ReadRequestTupleKey, TupleKey, TupleKeyWithoutCondition, WriteOptions,
};
use serde::Serialize;
use sqlx::PgPool;
use uuid::Uuid;

use super::{
    Resource, Tuple,
    client::{FgaClient, MAX_TUPLES_PER_WRITE},
    organization::{self, Organization},
    workspace::{self, Workspace},
};
use crate::db::{OrgRole, WorkspaceRole};

const READ_PAGE_SIZE: i32 = 100;

#[derive(Debug, Serialize)]
pub struct SyncReport {
    pub written: usize,
    pub deleted: usize,
}

#[derive(Debug, thiserror::Error)]
pub enum SyncError {
    #[error("reading memberships failed: {0}")]
    Database(#[from] sqlx::Error),
    #[error("OpenFGA request failed: {0}")]
    OpenFga(#[from] openfga_client::error::Error),
}

/// Makes the store's organization and workspace tuples exactly what
/// Postgres implies, leaving the model manager's own tuples alone.
pub(super) async fn reconcile(pool: &PgPool, client: &FgaClient) -> Result<SyncReport, SyncError> {
    let expected = expected_tuples(pool).await?;
    let actual = stored_tuples(client).await?;

    let grants: Vec<TupleKey> = expected
        .difference(&actual)
        .cloned()
        .map(TupleKey::from)
        .collect();
    let revocations: Vec<TupleKeyWithoutCondition> = actual
        .difference(&expected)
        .cloned()
        .map(TupleKeyWithoutCondition::from)
        .collect();

    for chunk in revocations.chunks(MAX_TUPLES_PER_WRITE) {
        client
            .write_with_options(
                None::<Vec<TupleKey>>,
                chunk.to_vec(),
                WriteOptions::new_idempotent(),
            )
            .await?;
    }
    for chunk in grants.chunks(MAX_TUPLES_PER_WRITE) {
        client
            .write_with_options(
                chunk.to_vec(),
                None::<Vec<TupleKeyWithoutCondition>>,
                WriteOptions::new_idempotent(),
            )
            .await?;
    }

    Ok(SyncReport {
        written: grants.len(),
        deleted: revocations.len(),
    })
}

async fn expected_tuples(pool: &PgPool) -> Result<HashSet<Tuple>, sqlx::Error> {
    let org_members: Vec<(Uuid, OrgId, OrgRole)> = sqlx::query_as(
        r#"
        SELECT om.user_id, om.organization_id, om.role
        FROM organization_memberships om
        JOIN organizations o ON o.id = om.organization_id AND o.deleted_at IS NULL
        JOIN users u ON u.id = om.user_id AND u.deleted_at IS NULL
        "#,
    )
    .fetch_all(pool)
    .await?;

    let workspace_members: Vec<(Uuid, WorkspaceId, WorkspaceRole)> = sqlx::query_as(
        r#"
        SELECT wm.user_id, wm.workspace_id, wm.role
        FROM workspace_memberships wm
        JOIN workspaces w ON w.id = wm.workspace_id AND w.deleted_at IS NULL
        JOIN users u ON u.id = wm.user_id AND u.deleted_at IS NULL
        "#,
    )
    .fetch_all(pool)
    .await?;

    let parents: Vec<(WorkspaceId, OrgId)> = sqlx::query_as(
        r#"
        SELECT id, organization_id
        FROM workspaces
        WHERE deleted_at IS NULL AND organization_id IS NOT NULL
        "#,
    )
    .fetch_all(pool)
    .await?;

    Ok(org_members
        .iter()
        .map(|(user, org, role)| organization::member(*user, role, org))
        .chain(
            workspace_members
                .iter()
                .map(|(user, ws, role)| workspace::member(*user, role, ws)),
        )
        .chain(parents.iter().map(|(ws, org)| workspace::parent(ws, org)))
        .collect())
}

async fn stored_tuples(client: &FgaClient) -> Result<HashSet<Tuple>, openfga_client::error::Error> {
    let tuples = client
        .read_all_pages(None::<ReadRequestTupleKey>, READ_PAGE_SIZE, u32::MAX)
        .await?;
    let ours = [
        format!("{}:", Organization::TYPE),
        format!("{}:", Workspace::TYPE),
    ];
    Ok(tuples
        .into_iter()
        .filter_map(|t| t.key)
        .map(Tuple::from)
        .filter(|t| ours.iter().any(|prefix| t.object.starts_with(prefix)))
        .collect())
}
