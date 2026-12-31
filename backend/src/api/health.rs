use std::time::Duration;

use axum::{
    Json,
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde_json::json;
use tokio::time::timeout;

use super::route::Api;
use crate::{error::Result, server::AppState};

pub fn routes(api: Api) -> Api {
    api.tag("health").get("/api/health", "Is the app up, and can it reach its database?", health)
}

async fn health(State(state): State<AppState>) -> Result<Response> {
    let query = sqlx::query("SELECT 1").execute(&state.pool);
    let up = matches!(timeout(Duration::from_secs(5), query).await, Ok(Ok(_)));
    let (status, word) =
        if up { (StatusCode::OK, "ok") } else { (StatusCode::SERVICE_UNAVAILABLE, "error") };
    Ok((status, Json(json!({ "status": word, "db": up }))).into_response())
}
