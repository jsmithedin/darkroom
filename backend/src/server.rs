//! Puts the app together.

use std::sync::Arc;

use axum::{Router, middleware};
use sqlx::PgPool;

use crate::{api, auth::google::OidcProvider, config::Settings, mcp, security};

/// What every handler can reach.
#[derive(Debug, Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub settings: Arc<Settings>,
    pub oidc: Arc<dyn OidcProvider>,
}

pub fn app(state: AppState) -> Router {
    let headers = middleware::map_response_with_state(state.settings.is_https(), security::headers);
    api::routes().router.merge(mcp::router(&state)).with_state(state).layer(headers)
}
