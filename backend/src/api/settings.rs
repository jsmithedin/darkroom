//! Settings of the app itself.

use axum::{Json, extract::State};

use super::route::Api;
use crate::{
    auth::caller::{Reader, Writer},
    error::Result,
    extract::Body,
    server::AppState,
    services::{
        audit,
        settings::{self, AppSettings, SettingsChange},
    },
};

pub fn routes(api: Api) -> Api {
    api.tag("settings").get("/api/settings", "Read the settings", read).patch(
        "/api/settings",
        "Change the settings",
        change,
    )
}

async fn read(Reader(_): Reader, State(state): State<AppState>) -> Result<Json<AppSettings>> {
    settings::get(&state.pool).await.map(Json)
}

async fn change(
    Writer(who): Writer,
    State(state): State<AppState>,
    Body(change): Body<SettingsChange>,
) -> Result<Json<AppSettings>> {
    let settings = settings::update(&state.pool, &who, change).await?;
    audit::rest_write(&state.pool, &who, "update_settings", "settings", settings).await.map(Json)
}
