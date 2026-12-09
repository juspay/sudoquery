use std::{sync::Arc, time::Duration};

use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use openfga_client::{
    client::{
        BasicAuthLayer, BasicOpenFgaServiceClient, CheckRequestTupleKey, ConsistencyPreference,
        OpenFgaClient, OpenFgaServiceClient, ReadRequestTupleKey, StreamedListObjectsRequest,
        TupleKey, TupleKeyWithoutCondition, WriteOptions,
    },
    migration::{AuthorizationModelVersion, MigrationFn, TupleModelManager},
    tonic::codegen::StdError,
};
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use super::{
    Permission, Resource, organization::Organization, registry, sync, workspace::Workspace,
};
use crate::middleware::{AuthError, AuthUser};

/// Generated from `model.fga` with `fga model transform`; never edit by hand.
pub(crate) const MODEL_JSON: &str = include_str!("model.json");
/// The model manager finds the models it applied by this prefix, so it must
/// never change.
const MODEL_PREFIX: &str = "sudoquery";
/// Bump the minor version for a compatible model change, the major version
/// for one whose tuples need a migration hook.
const MODEL_VERSION: (u32, u32) = (1, 0);
const CONNECT_ATTEMPTS: u32 = 30;
const CONNECT_RETRY_EVERY: Duration = Duration::from_secs(2);
/// OpenFGA's limit on tuples per write request.
pub(super) const MAX_TUPLES_PER_WRITE: usize = 100;
const READ_PAGE_SIZE: i32 = 100;

pub(super) type FgaClient = OpenFgaClient<BasicAuthLayer>;

#[derive(Clone)]
pub enum Authorizer {
    OpenFga(Arc<FgaClient>),
    /// `AUTHZ_PROVIDER=disabled`: every check passes and nothing is written.
    Disabled,
}

#[derive(Debug, thiserror::Error)]
#[error("OpenFGA request failed: {0}")]
pub struct AuthzError(#[from] openfga_client::error::Error);

impl From<openfga_client::tonic::Status> for AuthzError {
    fn from(status: openfga_client::tonic::Status) -> Self {
        AuthzError(openfga_client::error::Error::RequestFailed(Box::new(
            status,
        )))
    }
}

impl IntoResponse for AuthzError {
    fn into_response(self) -> Response {
        tracing::error!("{self}");
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({ "error": "Authorization service unavailable" })),
        )
            .into_response()
    }
}

impl From<AuthzError> for AuthError {
    fn from(error: AuthzError) -> Self {
        tracing::error!("{error}");
        AuthError::AuthzUnavailable
    }
}

/// A membership change that failed in OpenFGA or in Postgres, leaving
/// neither changed.
#[derive(Debug, thiserror::Error)]
pub enum CommitError {
    #[error(transparent)]
    Authz(#[from] AuthzError),
    #[error("Database error: {0}")]
    Database(#[from] sqlx::Error),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Tuple {
    pub user: String,
    pub relation: String,
    pub object: String,
}

impl Tuple {
    pub fn new(user: String, relation: &str, object: String) -> Self {
        Self {
            user,
            relation: relation.to_owned(),
            object,
        }
    }
}

impl From<Tuple> for TupleKey {
    fn from(t: Tuple) -> Self {
        TupleKey {
            user: t.user,
            relation: t.relation,
            object: t.object,
            condition: None,
        }
    }
}

impl From<Tuple> for TupleKeyWithoutCondition {
    fn from(t: Tuple) -> Self {
        TupleKeyWithoutCondition {
            user: t.user,
            relation: t.relation,
            object: t.object,
        }
    }
}

impl From<TupleKey> for Tuple {
    fn from(k: TupleKey) -> Self {
        Tuple {
            user: k.user,
            relation: k.relation,
            object: k.object,
        }
    }
}

struct OpenFgaConfig {
    url: openfga_client::url::Url,
    store: String,
    api_token: Option<String>,
}

impl OpenFgaConfig {
    fn from_env() -> Self {
        let url = std::env::var("OPENFGA_URL")
            .expect("OPENFGA_URL must be set unless AUTHZ_PROVIDER=disabled");
        Self {
            url: url
                .parse()
                .unwrap_or_else(|e| panic!("OPENFGA_URL {url:?} is not a URL: {e}")),
            store: std::env::var("OPENFGA_STORE").unwrap_or_else(|_| "sudoquery".to_owned()),
            api_token: std::env::var("OPENFGA_API_TOKEN")
                .ok()
                .filter(|t| !t.is_empty()),
        }
    }
}

#[derive(Clone)]
struct BackfillState {
    pool: PgPool,
    store: String,
}

impl Authorizer {
    /// Applies the model to the store, backfilling a new store from
    /// Postgres. Panics when misconfigured, or when a handler requires a
    /// relation the model lacks.
    pub async fn from_env(pool: &PgPool) -> Self {
        let missing = registry::missing_from_model(MODEL_JSON);
        assert!(
            missing.is_empty(),
            "handlers require relations the OpenFGA model lacks: {missing:?}"
        );

        match std::env::var("AUTHZ_PROVIDER")
            .as_deref()
            .unwrap_or("openfga")
        {
            "openfga" => {
                let config = OpenFgaConfig::from_env();
                Self::connect(&config, pool).await.unwrap_or_else(|e| {
                    panic!("could not set up OpenFGA store {:?}: {e}", config.store)
                })
            }
            "disabled" => {
                tracing::warn!("AUTHZ_PROVIDER=disabled: every signed-in user may do anything");
                Authorizer::Disabled
            }
            other => panic!("AUTHZ_PROVIDER={other:?}: expected `openfga` or `disabled`"),
        }
    }

    async fn connect(
        config: &OpenFgaConfig,
        pool: &PgPool,
    ) -> Result<Self, openfga_client::error::Error> {
        let service = match &config.api_token {
            Some(token) => {
                BasicOpenFgaServiceClient::new_with_basic_auth(config.url.clone(), token)?
            }
            None => BasicOpenFgaServiceClient::new_unauthenticated(config.url.clone())?,
        };
        let version = AuthorizationModelVersion::new(MODEL_VERSION.0, MODEL_VERSION.1);
        let mut manager = TupleModelManager::new(service.clone(), &config.store, MODEL_PREFIX)
            .add_model(
                serde_json::from_str(MODEL_JSON).expect("model.json is a valid model"),
                version,
                None::<MigrationFn<_, _>>,
                Some(backfill),
            );
        let state = BackfillState {
            pool: pool.clone(),
            store: config.store.clone(),
        };

        let mut attempt = 1;
        while let Err(e) = manager.migrate(state.clone()).await {
            if attempt == CONNECT_ATTEMPTS {
                return Err(e);
            }
            tracing::warn!("OpenFGA not ready (attempt {attempt}/{CONNECT_ATTEMPTS}): {e}");
            attempt += 1;
            tokio::time::sleep(CONNECT_RETRY_EVERY).await;
        }

        let store = service
            .clone()
            .get_store_by_name(&config.store)
            .await?
            .expect("the model manager created the store");
        let model_id = manager
            .get_authorization_model_id(version)
            .await?
            .expect("the model manager applied the model");
        tracing::info!(
            store = config.store,
            store_id = store.id,
            model_id,
            "OpenFGA authorization ready"
        );
        let client = service
            .into_client(&store.id, &model_id)
            .set_consistency(ConsistencyPreference::HigherConsistency);
        Ok(Authorizer::OpenFga(Arc::new(client)))
    }

    pub async fn check(
        &self,
        user: Uuid,
        relation: &str,
        object: &str,
    ) -> Result<bool, AuthzError> {
        match self {
            Authorizer::Disabled => Ok(true),
            Authorizer::OpenFga(client) => Ok(client
                .check_simple(CheckRequestTupleKey {
                    user: format!("user:{user}"),
                    relation: relation.to_owned(),
                    object: object.to_owned(),
                })
                .await?),
        }
    }

    pub async fn require<P: Permission>(
        &self,
        user: &AuthUser,
        id: &<P::Resource as Resource>::Id,
    ) -> Result<(), AuthError> {
        let object = <P::Resource as Resource>::object(id);
        if self.check(user.user.id, P::RELATION, &object).await? {
            Ok(())
        } else {
            Err(AuthError::Forbidden)
        }
    }

    /// Every `R` on which `user` holds `relation`, or `None` when
    /// authorization is disabled. Streamed, so OpenFGA's cap on
    /// `ListObjects` results does not apply.
    pub async fn list_objects<R: Resource>(
        &self,
        user: Uuid,
        relation: &str,
    ) -> Result<Option<Vec<R::Id>>, AuthzError> {
        let client = match self {
            Authorizer::Disabled => return Ok(None),
            Authorizer::OpenFga(client) => client,
        };
        let mut objects = client
            .client()
            .streamed_list_objects(StreamedListObjectsRequest {
                store_id: client.store_id().to_owned(),
                authorization_model_id: client.authorization_model_id().to_owned(),
                r#type: R::TYPE.to_owned(),
                relation: relation.to_owned(),
                user: format!("user:{user}"),
                consistency: client.consistency().into(),
                ..Default::default()
            })
            .await?
            .into_inner();

        let prefix = format!("{}:", R::TYPE);
        let mut ids = Vec::new();
        while let Some(found) = objects.message().await? {
            let id = found
                .object
                .strip_prefix(&prefix)
                .and_then(|id| id.parse().ok());
            match id {
                Some(id) => ids.push(id),
                None => tracing::error!("OpenFGA listed {:?}, not a {}", found.object, R::TYPE),
            }
        }
        Ok(Some(ids))
    }

    /// One OpenFGA transaction. A grant that already exists, or a
    /// revocation already gone, is not an error.
    pub async fn write(
        &self,
        grants: Vec<Tuple>,
        revocations: Vec<Tuple>,
    ) -> Result<(), AuthzError> {
        let Authorizer::OpenFga(client) = self else {
            return Ok(());
        };
        client
            .write_with_options(
                grants.into_iter().map(TupleKey::from).collect::<Vec<_>>(),
                revocations
                    .into_iter()
                    .map(TupleKeyWithoutCondition::from)
                    .collect::<Vec<_>>(),
                WriteOptions::new_idempotent(),
            )
            .await?;
        Ok(())
    }

    pub async fn revoke(&self, tuple: Tuple) -> Result<(), AuthzError> {
        self.write(vec![], vec![tuple]).await
    }

    /// Commits `tx` and the OpenFGA write that matches it, or neither.
    ///
    /// OpenFGA is written first, so a failed write rolls `tx` back. A failed
    /// commit undoes the write; should that fail too, OpenFGA holds tuples
    /// Postgres does not record until `POST /admin/authz/sync`.
    pub async fn commit_with(
        &self,
        tx: Transaction<'_, Postgres>,
        grants: Vec<Tuple>,
        revocations: Vec<Tuple>,
    ) -> Result<(), CommitError> {
        self.write(grants.clone(), revocations.clone()).await?;
        if let Err(commit) = tx.commit().await {
            if let Err(undo) = self.write(revocations, grants).await {
                tracing::error!(
                    "Postgres commit failed ({commit}) and undoing its OpenFGA write failed \
                     too ({undo}); run POST /admin/authz/sync"
                );
            }
            return Err(commit.into());
        }
        Ok(())
    }

    /// Deletes every tuple whose object is `object`.
    pub async fn forget(&self, object: &str) -> Result<(), AuthzError> {
        let Authorizer::OpenFga(client) = self else {
            return Ok(());
        };
        client.delete_relations_to_object(object).await?;
        Ok(())
    }

    pub async fn forget_user(&self, user: Uuid) -> Result<(), AuthzError> {
        let Authorizer::OpenFga(client) = self else {
            return Ok(());
        };
        for object_type in [Organization::TYPE, Workspace::TYPE] {
            let tuples = client
                .read_all_pages(
                    Some(ReadRequestTupleKey {
                        user: format!("user:{user}"),
                        relation: String::new(),
                        object: format!("{object_type}:"),
                    }),
                    READ_PAGE_SIZE,
                    u32::MAX,
                )
                .await?;
            let keys: Vec<TupleKeyWithoutCondition> = tuples
                .into_iter()
                .filter_map(|t| t.key)
                .map(|k| Tuple::from(k).into())
                .collect();
            for chunk in keys.chunks(MAX_TUPLES_PER_WRITE) {
                client
                    .write_with_options(
                        None::<Vec<TupleKey>>,
                        chunk.to_vec(),
                        WriteOptions::new_idempotent(),
                    )
                    .await?;
            }
        }
        Ok(())
    }

    /// `None` when authorization is disabled.
    pub async fn reconcile(
        &self,
        pool: &PgPool,
    ) -> Result<Option<sync::SyncReport>, sync::SyncError> {
        match self {
            Authorizer::Disabled => Ok(None),
            Authorizer::OpenFga(client) => sync::reconcile(pool, client).await.map(Some),
        }
    }
}

/// The model manager runs this once, right after it first applies the model
/// to a store.
async fn backfill(
    mut service: OpenFgaServiceClient<BasicAuthLayer>,
    _previous_model_id: Option<String>,
    active_model_id: Option<String>,
    state: BackfillState,
) -> Result<(), StdError> {
    let store = service
        .get_store_by_name(&state.store)
        .await?
        .ok_or("the store being migrated does not exist")?;
    let model_id = active_model_id.ok_or("no model was applied")?;
    let client = service.into_client(&store.id, &model_id);
    let report = sync::reconcile(&state.pool, &client).await?;
    tracing::info!(
        written = report.written,
        deleted = report.deleted,
        "backfilled the new OpenFGA store from Postgres"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bundled_model_is_an_openfga_model() {
        let model: openfga_client::client::AuthorizationModel =
            serde_json::from_str(MODEL_JSON).expect("model.json parses");
        assert_eq!(model.schema_version, "1.1");
    }
}
