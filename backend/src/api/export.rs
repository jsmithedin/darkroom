//! Downloads for a spreadsheet.

use axum::{
    Json,
    extract::{Path, State},
};

use super::route::{Api, Csv};
use crate::{
    auth::caller::Reader,
    error::{AppError, Result},
    server::AppState,
    services::export,
};

pub fn routes(api: Api) -> Api {
    api.tag("export").get("/api/export", "Tables that can be exported", list).get(
        "/api/export/{file}",
        "One table, as `<table>.csv`",
        download,
    )
}

async fn list(Reader(_): Reader) -> Result<Json<Vec<&'static str>>> {
    Ok(Json(export::tables()))
}

async fn download(
    Reader(_): Reader,
    State(state): State<AppState>,
    Path(file): Path<String>,
) -> Result<Csv> {
    let missing = || AppError::NotFound("No such table.".into());
    let table = file.strip_suffix(".csv").ok_or_else(missing)?;
    let text = export::csv(&state.pool, table).await?;
    Ok(Csv { name: format!("darkroom-{table}"), text })
}
