//! Development times.

use axum::{Json, extract::State, response::NoContent};
use schemars::JsonSchema;
use serde::Deserialize;
use uuid::Uuid;

use super::route::{Api, Created};
use crate::{
    auth::caller::{BrowserSession, Reader, Writer},
    error::Result,
    extract::{Body, Id, Query},
    server::AppState,
    services::{
        audit,
        devtimes::{self, Filter, Group, NewReference, Reference, ReferenceChange},
        rolls::Ei,
    },
};

pub fn routes(api: Api) -> Api {
    api.tag("dev-times")
        .get("/api/dev-times", "Times by film, EI and developer", grouped)
        .get("/api/dev-time-refs", "Reference times", list)
        .post("/api/dev-time-refs", "Add a reference time", create)
        .patch("/api/dev-time-refs/{ref_id}", "Change a reference time", update)
        .delete("/api/dev-time-refs/{ref_id}", "Delete a reference time", delete)
}

#[derive(Debug, Deserialize, JsonSchema)]
struct Wanted {
    film: Option<Uuid>,
    ei: Option<Ei>,
    developer: Option<Uuid>,
}

async fn grouped(
    Reader(_): Reader,
    State(state): State<AppState>,
    Query(wanted): Query<Wanted>,
) -> Result<Json<Vec<Group>>> {
    let filter = Filter { film_id: wanted.film, ei: wanted.ei, developer_id: wanted.developer };
    devtimes::grouped(&state.pool, &filter).await.map(Json)
}

async fn list(Reader(_): Reader, State(state): State<AppState>) -> Result<Json<Vec<Reference>>> {
    devtimes::list(&state.pool).await.map(Json)
}

async fn create(
    Writer(who): Writer,
    State(state): State<AppState>,
    Body(new): Body<NewReference>,
) -> Result<Created<Reference>> {
    let item = devtimes::create(&state.pool, &who, new).await?;
    audit::rest_write(&state.pool, &who, "add_dev_time_ref", "dev_time_ref", item)
        .await
        .map(Created)
}

async fn update(
    Writer(who): Writer,
    State(state): State<AppState>,
    Id(id): Id,
    Body(change): Body<ReferenceChange>,
) -> Result<Json<Reference>> {
    let item = devtimes::update(&state.pool, &who, id, change).await?;
    audit::rest_write(&state.pool, &who, "update_dev_time_ref", "dev_time_ref", item)
        .await
        .map(Json)
}

async fn delete(
    BrowserSession(_): BrowserSession,
    State(state): State<AppState>,
    Id(id): Id,
) -> Result<NoContent> {
    devtimes::delete(&state.pool, id).await?;
    Ok(NoContent)
}
