//! Puts the app together.

use std::sync::Arc;

use axum::{
    Router,
    extract::Request,
    http::HeaderValue,
    middleware::{self, Next},
    response::Response,
};
use sqlx::PgPool;
use tracing::Instrument;
use uuid::Uuid;

use crate::{api, auth::google::OidcProvider, config::Settings, mcp, security, spa};

/// What every handler can reach.
#[derive(Debug, Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub settings: Arc<Settings>,
    pub oidc: Arc<dyn OidcProvider>,
}

pub fn app(state: AppState) -> Router {
    let headers = middleware::map_response_with_state(state.settings.is_https(), security::headers);
    api::routes()
        .router
        .merge(mcp::router(&state))
        .fallback(spa::serve)
        .method_not_allowed_fallback(spa::method_not_allowed)
        .with_state(state)
        .layer(headers)
        .layer(middleware::from_fn(identify))
}

/// Whatever is logged while a request is answered says which one it was, and the answer carries the
/// same id. The query is left out, because it can hold a sign-in code.
async fn identify(request: Request, next: Next) -> Response {
    let id = Uuid::new_v4().to_string();
    let (method, path) = (request.method(), request.uri().path());
    let span = tracing::info_span!("request", %method, path, id);
    let mut response = next.run(request).instrument(span).await;
    if let Ok(id) = HeaderValue::from_str(&id) {
        response.headers_mut().insert("x-request-id", id);
    }
    response
}
