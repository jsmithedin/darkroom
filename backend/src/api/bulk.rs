//! Bulk film spools.

use axum::{Json, extract::State, response::NoContent};
use schemars::JsonSchema;
use serde::Deserialize;

use super::route::{Api, Created};
use crate::{
    auth::caller::{BrowserSession, Reader, Writer},
    domain::input::Flag,
    error::Result,
    extract::{Body, Id, Query},
    server::AppState,
    services::{
        audit,
        bulk::{self, BulkRoll, BulkRollChange, NewBulkRoll},
    },
};

pub fn routes(api: Api) -> Api {
    api.tag("bulk-rolls")
        .get("/api/bulk-rolls", "List spools", list)
        .post("/api/bulk-rolls", "Add a spool", create)
        .get("/api/bulk-rolls/{bulk_id}", "One spool", get)
        .patch("/api/bulk-rolls/{bulk_id}", "Change a spool", update)
        .delete("/api/bulk-rolls/{bulk_id}", "Delete an unused spool", delete)
}

#[derive(Debug, Deserialize, JsonSchema)]
struct Which {
    #[serde(default = "yes")]
    include_finished: Flag,
}

fn yes() -> Flag {
    Flag(true)
}

async fn list(
    Reader(_): Reader,
    State(state): State<AppState>,
    Query(which): Query<Which>,
) -> Result<Json<Vec<BulkRoll>>> {
    bulk::list(&state.pool, which.include_finished.0).await.map(Json)
}

async fn get(
    Reader(_): Reader,
    State(state): State<AppState>,
    Id(id): Id,
) -> Result<Json<BulkRoll>> {
    bulk::get(&state.pool, id).await.map(Json)
}

async fn create(
    Writer(who): Writer,
    State(state): State<AppState>,
    Body(new): Body<NewBulkRoll>,
) -> Result<Created<BulkRoll>> {
    let spool = bulk::create(&state.pool, &who, new).await?;
    audit::rest_write(&state.pool, &who, "create_bulk_roll", "bulk_roll", spool).await.map(Created)
}

async fn update(
    Writer(who): Writer,
    State(state): State<AppState>,
    Id(id): Id,
    Body(change): Body<BulkRollChange>,
) -> Result<Json<BulkRoll>> {
    let spool = bulk::update(&state.pool, &who, id, change).await?;
    audit::rest_write(&state.pool, &who, "update_bulk_roll", "bulk_roll", spool).await.map(Json)
}

async fn delete(
    BrowserSession(_): BrowserSession,
    State(state): State<AppState>,
    Id(id): Id,
) -> Result<NoContent> {
    bulk::delete(&state.pool, id).await?;
    Ok(NoContent)
}
