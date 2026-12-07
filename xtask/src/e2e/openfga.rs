//! OpenFGA for the dashboard suite: each run's store is created by
//! dashboard-server, and deleted here afterwards.

use anyhow::{Context, bail, ensure};
use serde_json::{Value, json};

/// Defaults match the compose `openfga` service.
const DEFAULT_GRPC_URL: &str = "http://localhost:18081";
const DEFAULT_HTTP_URL: &str = "http://localhost:18080";

pub(crate) struct OpenFga {
    client: reqwest::Client,
    /// The suite uses the HTTP API, dashboard-server the gRPC one.
    http_url: String,
    grpc_url: String,
}

impl OpenFga {
    /// Checks `OPENFGA_HTTP_URL` answers; the server gets `OPENFGA_URL`.
    pub(crate) async fn connect() -> anyhow::Result<Self> {
        let env = |name: &str, default: &str| {
            std::env::var(name)
                .ok()
                .filter(|value| !value.trim().is_empty())
                .unwrap_or_else(|| default.to_owned())
                .trim_end_matches('/')
                .to_owned()
        };
        let openfga = Self {
            client: reqwest::Client::new(),
            http_url: env("OPENFGA_HTTP_URL", DEFAULT_HTTP_URL),
            grpc_url: env("OPENFGA_URL", DEFAULT_GRPC_URL),
        };
        let status = openfga
            .client
            .get(format!("{}/stores", openfga.http_url))
            .send()
            .await
            .map(|response| response.status())
            .with_context(|| {
                format!(
                    "OpenFGA at {} is unreachable (hint: `cargo xtask setup openfga`)",
                    openfga.http_url
                )
            })?;
        ensure!(
            status.is_success(),
            "OpenFGA at {} answered {status} to GET /stores",
            openfga.http_url
        );
        println!(
            "e2e openfga: {} (gRPC {})",
            openfga.http_url, openfga.grpc_url
        );
        Ok(openfga)
    }

    pub(crate) fn grpc_url(&self) -> &str {
        &self.grpc_url
    }

    async fn store_id(&self, name: &str) -> anyhow::Result<Option<String>> {
        let mut continuation = String::new();
        loop {
            let page: Value = self
                .client
                .get(format!("{}/stores", self.http_url))
                .query(&[("page_size", "100"), ("continuation_token", &continuation)])
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            let stores = page["stores"].as_array().cloned().unwrap_or_default();
            if let Some(store) = stores.iter().find(|store| store["name"] == name) {
                return Ok(store["id"].as_str().map(str::to_owned));
            }
            match page["continuation_token"].as_str() {
                Some(token) if !token.is_empty() => continuation = token.to_owned(),
                _ => return Ok(None),
            }
        }
    }

    pub(crate) async fn delete_tuple(
        &self,
        store: &str,
        user: &str,
        relation: &str,
        object: &str,
    ) -> anyhow::Result<()> {
        let Some(id) = self.store_id(store).await? else {
            bail!("OpenFGA has no store {store:?}");
        };
        self.client
            .post(format!("{}/stores/{id}/write", self.http_url))
            .json(&json!({
                "deletes": { "tuple_keys": [{ "user": user, "relation": relation, "object": object }] }
            }))
            .send()
            .await?
            .error_for_status()
            .with_context(|| format!("deleting {user} {relation} {object}"))?;
        Ok(())
    }

    pub(crate) async fn delete_store(&self, name: &str) -> anyhow::Result<()> {
        if let Some(id) = self.store_id(name).await? {
            self.client
                .delete(format!("{}/stores/{id}", self.http_url))
                .send()
                .await?
                .error_for_status()
                .with_context(|| format!("deleting OpenFGA store {name:?}"))?;
        }
        Ok(())
    }
}
