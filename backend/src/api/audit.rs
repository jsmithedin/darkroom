use axum::{Json, extract::State};

use super::route::Api;
use crate::{
    auth::caller::Reader,
    domain::page::{Page, Slice},
    error::Result,
    extract::Query,
    server::AppState,
    services::audit::{self, Event},
};

pub fn routes(api: Api) -> Api {
    let summary = "What Claude, other apps and tokens have changed, newest first";
    api.tag("audit").get("/api/audit-events", summary, list)
}

async fn list(
    _: Reader,
    State(state): State<AppState>,
    Query(slice): Query<Slice>,
) -> Result<Json<Page<Event>>> {
    audit::list(&state.pool, &slice).await.map(Json)
}
