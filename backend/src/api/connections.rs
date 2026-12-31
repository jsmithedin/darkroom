//! Connected apps, managed from the web app only: an app cannot manage other apps.

use axum::{
    Json,
    extract::{Path, State},
    response::NoContent,
};

use super::route::Api;
use crate::{
    auth::caller::BrowserSession,
    error::Result,
    server::AppState,
    services::connections::{self, Connection},
};

pub fn routes(api: Api) -> Api {
    api.tag("connections").get("/api/connections", "List the apps you have connected", list).delete(
        "/api/connections/{client_id}",
        "Disconnect an app",
        revoke,
    )
}

async fn list(
    BrowserSession(who): BrowserSession,
    State(state): State<AppState>,
) -> Result<Json<Vec<Connection>>> {
    connections::list(&state.pool, who.user_id).await.map(Json)
}

async fn revoke(
    BrowserSession(who): BrowserSession,
    State(state): State<AppState>,
    Path(client_id): Path<String>,
) -> Result<NoContent> {
    connections::revoke(&state.pool, who.user_id, &client_id).await?;
    Ok(NoContent)
}
