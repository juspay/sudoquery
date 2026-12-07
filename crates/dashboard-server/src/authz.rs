//! Authorization through OpenFGA. A handler names the permission it needs
//! with `#[authorized(...)]`, which checks it against the object named by
//! the request's `X-Organization-Id` or `X-Workspace-Id` header.
//!
//! Postgres stays the record of who holds which role, and OpenFGA holds the
//! same grants as tuples. A grant commits to both or neither
//! ([`Authorizer::commit_with`]); a revocation reaches OpenFGA before
//! Postgres, so a failure half-way leaves less access, never more.

mod client;
pub mod organization;
mod registry;
pub mod sync;
pub mod workspace;

use std::{fmt::Display, marker::PhantomData, str::FromStr};

use axum::{extract::FromRequestParts, http::request::Parts};

pub use authz_macros::{authorized, declare_resource};
pub use client::{Authorizer, AuthzError, CommitError, Tuple};
pub use registry::ActionRegistry;

use crate::{
    AppState,
    middleware::{AuthError, AuthUser},
};

pub trait Resource: Send + Sync + 'static {
    const TYPE: &'static str;
    const HEADER: &'static str;
    type Id: FromStr + Display + Send + Sync;

    fn missing() -> AuthError;
    fn invalid() -> AuthError;

    fn object(id: &Self::Id) -> String {
        format!("{}:{id}", Self::TYPE)
    }

    fn id_from_parts(parts: &Parts) -> Result<Self::Id, AuthError> {
        parts
            .headers
            .get(Self::HEADER)
            .ok_or_else(Self::missing)?
            .to_str()
            .ok()
            .and_then(|id| id.parse().ok())
            .ok_or_else(Self::invalid)
    }
}

pub trait Permission: Send + Sync + 'static {
    type Resource: Resource;
    const RELATION: &'static str;
    const OBJECT_TYPE: &'static str = <Self::Resource as Resource>::TYPE;
}

/// `permissions!(Workspace { CanEdit = "can_edit" })` defines `CanEdit` as
/// `workspace#can_edit`.
macro_rules! permissions {
    ($resource:ty { $($name:ident = $relation:literal),+ $(,)? }) => {
        $(
            // A permission no handler requires yet is still part of the model.
            #[allow(dead_code)]
            pub struct $name;

            impl $crate::authz::Permission for $name {
                type Resource = $resource;
                const RELATION: &'static str = $relation;
            }
        )+

        #[cfg(test)]
        pub(crate) const PERMISSIONS: &[&str] = &[$($relation),+];
    };
}
pub(crate) use permissions;

/// Injected by `#[authorized(P)]`. A user without `P` gets 403, also on an
/// object that does not exist, so existence does not leak.
pub struct AuthZ<P: Permission>(PhantomData<P>);

impl<P: Permission> FromRequestParts<AppState> for AuthZ<P> {
    type Rejection = AuthError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let user = AuthUser::from_request_parts(parts, state).await?;
        let id = P::Resource::id_from_parts(parts)?;
        state.authz.require::<P>(&user, &id).await?;
        Ok(Self(PhantomData))
    }
}
