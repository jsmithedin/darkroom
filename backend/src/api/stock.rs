//! Stock, the movements behind it, recounts and stocktakes.

use axum::{Json, extract::State, response::NoContent};
use schemars::JsonSchema;
use serde::Deserialize;
use uuid::Uuid;

use super::route::{Api, Created};
use crate::{
    auth::caller::{BrowserSession, Reader, Writer},
    domain::{
        input::{Day, Flag},
        page::{Limit, Offset, Page, Slice},
    },
    error::Result,
    extract::{Body, Id, Query},
    server::AppState,
    services::{
        audit,
        stock::{
            self, Filter, Kind, Movement, MovementChange, NewMovement, Recount, StockRow,
            Stocktake, StocktakeDone,
        },
    },
};

pub fn routes(api: Api) -> Api {
    api.tag("stock")
        .get("/api/stock", "Rolls of each film and format", list)
        .get("/api/stock-movements", "What came in and went out", movements)
        .post("/api/stock-movements", "Record a movement", record)
        .patch("/api/stock-movements/{movement_id}", "Change a movement", change)
        .delete("/api/stock-movements/{movement_id}", "Delete a movement", delete)
        .post("/api/stock-adjustments", "Set stock to a counted figure", recount)
        .post("/api/stocktakes", "Apply several counts at once", stocktake)
}

#[derive(Debug, Deserialize, JsonSchema)]
struct Which {
    #[serde(default)]
    include_zero: Flag,
}

async fn list(
    Reader(_): Reader,
    State(state): State<AppState>,
    Query(which): Query<Which>,
) -> Result<Json<Vec<StockRow>>> {
    stock::list(&state.pool, which.include_zero.0).await.map(Json)
}

#[derive(Debug, Deserialize, JsonSchema)]
struct Wanted {
    film: Option<Uuid>,
    format: Option<Uuid>,
    kind: Option<Kind>,
    from: Option<Day>,
    to: Option<Day>,
    #[serde(default)]
    limit: Limit,
    #[serde(default)]
    offset: Offset,
}

async fn movements(
    Reader(_): Reader,
    State(state): State<AppState>,
    Query(wanted): Query<Wanted>,
) -> Result<Json<Page<Movement>>> {
    let Wanted { film: film_id, format: format_id, kind, from, to, limit, offset } = wanted;
    let (from, to) = (from.map(Day::get), to.map(Day::get));
    let filter = Filter { film_id, format_id, kind, from, to };
    stock::movements(&state.pool, &filter, &Slice { limit, offset }).await.map(Json)
}

async fn record(
    Writer(who): Writer,
    State(state): State<AppState>,
    Body(new): Body<NewMovement>,
) -> Result<Created<Movement>> {
    let movement = stock::record(&state.pool, &who, new).await?;
    let action = format!("record_{}", movement.kind.as_str());
    audit::rest_write(&state.pool, &who, &action, "stock_movement", movement).await.map(Created)
}

async fn change(
    Writer(who): Writer,
    State(state): State<AppState>,
    Id(id): Id,
    Body(change): Body<MovementChange>,
) -> Result<Json<Movement>> {
    let movement = stock::update(&state.pool, &who, id, change).await?;
    let action = "update_stock_movement";
    audit::rest_write(&state.pool, &who, action, "stock_movement", movement).await.map(Json)
}

async fn delete(
    BrowserSession(_): BrowserSession,
    State(state): State<AppState>,
    Id(id): Id,
) -> Result<NoContent> {
    stock::delete(&state.pool, id).await?;
    Ok(NoContent)
}

async fn recount(
    Writer(who): Writer,
    State(state): State<AppState>,
    Body(new): Body<Recount>,
) -> Result<Created<Movement>> {
    let movement = stock::recount(&state.pool, &who, new).await?;
    let action = "record_stock_adjustment";
    audit::rest_write(&state.pool, &who, action, "stock_movement", movement).await.map(Created)
}

async fn stocktake(
    Writer(who): Writer,
    State(state): State<AppState>,
    Body(new): Body<Stocktake>,
) -> Result<Created<StocktakeDone>> {
    let done = stock::stocktake(&state.pool, &who, new).await?;
    if done.replayed {
        return Ok(Created(done)); // nothing was written, so there is nothing to list in Activity
    }
    audit::rest_write(&state.pool, &who, "record_stocktake", "stocktake", done).await.map(Created)
}
