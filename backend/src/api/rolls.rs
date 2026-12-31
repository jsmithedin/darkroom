//! The film log.

use axum::{Json, extract::State, response::NoContent};
use schemars::JsonSchema;
use serde::Deserialize;
use uuid::Uuid;

use super::route::{Api, Created};
use crate::{
    auth::caller::{BrowserSession, Reader, Writer},
    domain::{
        input::{Day, Text},
        page::{Limit, Offset, Page, Slice},
    },
    error::Result,
    extract::{Body, Id, Query},
    server::AppState,
    services::{
        audit,
        rolls::{self, Filter, NewRoll, Roll, RollChange, Source},
    },
};

pub fn routes(api: Api) -> Api {
    api.tag("rolls")
        .get("/api/rolls", "Search the log", list)
        .post("/api/rolls", "Log a developed roll", create)
        .get("/api/rolls/{roll_id}", "One roll", get)
        .patch("/api/rolls/{roll_id}", "Change a roll", update)
        .delete("/api/rolls/{roll_id}", "Delete a roll", delete)
        .get("/api/cameras/{camera_id}/last-roll", "The camera's latest roll", last)
}

#[derive(Debug, Deserialize, JsonSchema)]
struct Wanted {
    from: Option<Day>,
    to: Option<Day>,
    film: Option<Uuid>,
    camera: Option<Uuid>,
    developer: Option<Uuid>,
    source: Option<Source>,
    /// Text in the subject or the notes.
    q: Option<Text<200>>,
    #[serde(default)]
    limit: Limit,
    #[serde(default)]
    offset: Offset,
}

async fn list(
    Reader(_): Reader,
    State(state): State<AppState>,
    Query(wanted): Query<Wanted>,
) -> Result<Json<Page<Roll>>> {
    let filter = Filter {
        from: wanted.from.map(Day::get),
        to: wanted.to.map(Day::get),
        film_id: wanted.film,
        camera_id: wanted.camera,
        developer_id: wanted.developer,
        source: wanted.source,
        text: wanted.q.map(Text::into_string),
    };
    let slice = Slice { limit: wanted.limit, offset: wanted.offset };
    rolls::list(&state.pool, &filter, &slice).await.map(Json)
}

async fn get(Reader(_): Reader, State(state): State<AppState>, Id(id): Id) -> Result<Json<Roll>> {
    rolls::get(&state.pool, id).await.map(Json)
}

async fn last(Reader(_): Reader, State(state): State<AppState>, Id(id): Id) -> Result<Json<Roll>> {
    rolls::last_of(&state.pool, id).await.map(Json)
}

async fn create(
    Writer(who): Writer,
    State(state): State<AppState>,
    Body(new): Body<NewRoll>,
) -> Result<Created<Roll>> {
    let roll = rolls::create(&state.pool, &who, new).await?;
    audit::rest_write(&state.pool, &who, "log_roll", "roll", roll).await.map(Created)
}

async fn update(
    Writer(who): Writer,
    State(state): State<AppState>,
    Id(id): Id,
    Body(change): Body<RollChange>,
) -> Result<Json<Roll>> {
    let roll = rolls::update(&state.pool, &who, id, change).await?;
    audit::rest_write(&state.pool, &who, "update_roll", "roll", roll).await.map(Json)
}

async fn delete(
    BrowserSession(_): BrowserSession,
    State(state): State<AppState>,
    Id(id): Id,
) -> Result<NoContent> {
    rolls::delete(&state.pool, id).await?;
    Ok(NoContent)
}
