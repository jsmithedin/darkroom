//! Rolls in cameras, and rolls waiting to be developed.

use axum::{Json, extract::State, response::NoContent};
use schemars::JsonSchema;
use serde::Deserialize;

use super::route::{Api, Created};
use crate::{
    auth::caller::{BrowserSession, Reader, Writer},
    error::Result,
    extract::{Body, Id, Query},
    server::AppState,
    services::{
        audit,
        loaded::{self, LoadedChange, LoadedRoll, NewLoad, Outcome},
    },
};

pub fn routes(api: Api) -> Api {
    api.tag("loaded rolls")
        .get("/api/loaded-rolls", "Rolls in cameras or waiting", list)
        .post("/api/loaded-rolls", "Load a camera", create)
        .patch("/api/loaded-rolls/{loaded_id}", "Change a loaded roll", update)
        .delete("/api/loaded-rolls/{loaded_id}", "Remove a roll without developing it", remove)
}

async fn list(Reader(_): Reader, State(state): State<AppState>) -> Result<Json<Vec<LoadedRoll>>> {
    loaded::list(&state.pool).await.map(Json)
}

async fn create(
    Writer(who): Writer,
    State(state): State<AppState>,
    Body(new): Body<NewLoad>,
) -> Result<Created<LoadedRoll>> {
    let roll = loaded::create(&state.pool, &who, new).await?;
    audit::rest_write(&state.pool, &who, "load_camera", "loaded_roll", roll).await.map(Created)
}

async fn update(
    Writer(who): Writer,
    State(state): State<AppState>,
    Id(id): Id,
    Body(change): Body<LoadedChange>,
) -> Result<Json<LoadedRoll>> {
    let roll = loaded::update(&state.pool, &who, id, change).await?;
    audit::rest_write(&state.pool, &who, "update_loaded_roll", "loaded_roll", roll).await.map(Json)
}

#[derive(Debug, Deserialize, JsonSchema)]
struct Fate {
    outcome: Outcome,
}

async fn remove(
    BrowserSession(session): BrowserSession,
    State(state): State<AppState>,
    Id(id): Id,
    Query(fate): Query<Fate>,
) -> Result<NoContent> {
    loaded::remove(&state.pool, &session.principal(), id, fate.outcome).await?;
    Ok(NoContent)
}
