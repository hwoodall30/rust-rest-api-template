//! Shared infrastructure, never per-module services: adding a module does not touch this file.
//! Handlers take a single field with `State(db): State<Db>`, via the derived `FromRef`.

use std::sync::Arc;

use axum::extract::FromRef;

use crate::shared::{auth::TokenVerifier, database::Db};

#[derive(Clone, FromRef)]
pub struct AppState {
    pub db: Db,
    pub verifier: Arc<dyn TokenVerifier>,
}
