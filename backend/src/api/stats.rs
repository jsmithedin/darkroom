//! Statistics for today, wherever the settings say the person is.

use axum::{Json, extract::State};
use chrono::Datelike;
use schemars::JsonSchema;
use serde::Deserialize;

use super::route::Api;
use crate::{
    auth::caller::Reader,
    domain::input::{Flag, Int},
    error::Result,
    extract::Query,
    server::AppState,
    services::{
        settings,
        stats::{
            self, Comparison, IdleCamera, IdleLens, LowStock, Period, PeriodStats, SpendYear,
            StockCover, Year,
        },
    },
};

pub fn routes(api: Api) -> Api {
    api.tag("stats")
        .get("/api/stats", "A calendar year", year)
        .get("/api/stats/period", "This year or the last 12 months", period)
        .get("/api/stats/compare", "Up to five years side by side", compare)
        .get("/api/stats/camera-idle", "When each camera was last used", idle)
        .get("/api/stats/lens-idle", "When each lens was last used", idle_lenses)
        .get("/api/stats/spend", "Spend by year", spend)
        .get("/api/stats/low-stock", "Film running low", low_stock)
        .get("/api/stats/stock-cover", "How long the stock lasts", stock_cover)
}

#[derive(Debug, Deserialize, JsonSchema)]
struct Which {
    /// This year if left out.
    year: Option<Int<1900, 2200>>,
}

async fn year(
    Reader(_): Reader,
    State(state): State<AppState>,
    Query(which): Query<Which>,
) -> Result<Json<Year>> {
    let today = settings::today(&state.pool).await?;
    let year = which.year.map_or(today.year(), Int::get);
    stats::year(&state.pool, year, today).await.map(Json)
}

#[derive(Debug, Deserialize, JsonSchema)]
struct Wanted {
    #[serde(default)]
    period: Period,
}

async fn period(
    Reader(_): Reader,
    State(state): State<AppState>,
    Query(wanted): Query<Wanted>,
) -> Result<Json<PeriodStats>> {
    let today = settings::today(&state.pool).await?;
    stats::period(&state.pool, wanted.period, today).await.map(Json)
}

#[derive(Debug, Deserialize, JsonSchema)]
struct Extent {
    /// Count finished years in full, not only up to today's date.
    #[serde(default)]
    whole_years: Flag,
}

async fn compare(
    Reader(_): Reader,
    State(state): State<AppState>,
    Query(extent): Query<Extent>,
) -> Result<Json<Comparison>> {
    let today = settings::today(&state.pool).await?;
    stats::compare(&state.pool, today, extent.whole_years.0).await.map(Json)
}

async fn idle(Reader(_): Reader, State(state): State<AppState>) -> Result<Json<Vec<IdleCamera>>> {
    stats::idle(&state.pool, settings::today(&state.pool).await?).await.map(Json)
}

async fn spend(Reader(_): Reader, State(state): State<AppState>) -> Result<Json<Vec<SpendYear>>> {
    stats::spend(&state.pool, settings::today(&state.pool).await?).await.map(Json)
}

async fn low_stock(
    Reader(_): Reader,
    State(state): State<AppState>,
) -> Result<Json<Vec<LowStock>>> {
    stats::low_stock(&state.pool, settings::today(&state.pool).await?).await.map(Json)
}

async fn idle_lenses(
    Reader(_): Reader,
    State(state): State<AppState>,
) -> Result<Json<Vec<IdleLens>>> {
    stats::idle_lenses(&state.pool, settings::today(&state.pool).await?).await.map(Json)
}

async fn stock_cover(
    Reader(_): Reader,
    State(state): State<AppState>,
) -> Result<Json<Vec<StockCover>>> {
    stats::stock_cover(&state.pool, settings::today(&state.pool).await?).await.map(Json)
}
