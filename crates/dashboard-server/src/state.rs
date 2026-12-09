use reqwest::Client;
use sea_orm::DatabaseConnection;
use sqlx::PgPool;

use crate::authz::Authorizer;
use crate::keycloak::KeycloakAdmin;
use crate::opensearch::OpenSearch;
use crate::provisioning::ProvisioningConfig;

#[derive(Clone)]
pub struct AppState {
    pub http: Client,
    pub litellm_url: String,
    pub litellm_key: String,
    pub db_pool: PgPool,
    pub db_conn: DatabaseConnection,
    pub keycloak: KeycloakAdmin,
    pub keycloak_url: String,
    pub keycloak_realm: String,
    pub clickhouse_url: String,
    pub clickhouse_admin_url: String,
    pub clickhouse_admin_user: String,
    pub clickhouse_admin_password: String,
    pub clickhouse_workspace_password: String,
    pub opensearch: OpenSearch,
    pub provisioning: ProvisioningConfig,
    /// Token the admin API requires (`ADMIN_API_TOKEN`); `None` disables it.
    pub admin_api_token: Option<String>,
    pub authz: Authorizer,
}
