//! Puts the app together.

use std::{sync::Arc, time::Duration};

use axum::{Json, Router, extract::State, http::StatusCode, routing::get};
use serde_json::{Value, json};
use sqlx::PgPool;
use tokio::time::timeout;

use crate::{config::Settings, mcp};

/// What every handler can reach.
#[derive(Debug, Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub settings: Arc<Settings>,
}

pub fn app(settings: Settings, pool: PgPool) -> Router {
    let state = AppState { pool, settings: Arc::new(settings) };
    Router::new().route("/api/health", get(health)).merge(mcp::router(&state)).with_state(state)
}

async fn health(State(state): State<AppState>) -> (StatusCode, Json<Value>) {
    let query = sqlx::query("SELECT 1").execute(&state.pool);
    if matches!(timeout(Duration::from_secs(5), query).await, Ok(Ok(_))) {
        (StatusCode::OK, Json(json!({ "status": "ok", "db": true })))
    } else {
        (StatusCode::SERVICE_UNAVAILABLE, Json(json!({ "status": "error", "db": false })))
    }
}
