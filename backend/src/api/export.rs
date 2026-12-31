//! Downloads for a spreadsheet.

use axum::{
    Json,
    extract::{Path, State},
    http::header,
    response::{IntoResponse, Response},
};

use super::route::Api;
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
) -> Result<Response> {
    let missing = || AppError::NotFound("No such table.".into());
    let table = file.strip_suffix(".csv").ok_or_else(missing)?;
    let csv = export::csv(&state.pool, table).await?;
    let headers = [
        (header::CONTENT_TYPE, "text/csv; charset=utf-8".to_owned()),
        (header::CONTENT_DISPOSITION, format!(r#"attachment; filename="darkroom-{table}.csv""#)),
        // Cloudflare keeps .csv files by default, and would hand them out without asking us.
        (header::CACHE_CONTROL, "private, no-store".to_owned()),
    ];
    Ok((headers, csv).into_response())
}
