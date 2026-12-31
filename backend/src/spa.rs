//! Serves the built web app, and answers every address that nothing else does.
//!
//! The web app picks the screen from the address itself, so any address that is not a file gets its
//! start page.

use std::{io::ErrorKind, path::Path};

use axum::{
    Json,
    extract::State,
    http::{HeaderMap, Method, StatusCode, Uri, header},
    response::{IntoResponse, Response},
};
use percent_encoding::percent_decode_str;
use serde_json::json;
use sha2::{Digest, Sha256};
use tokio::fs;

use crate::{error::AppError, server::AppState};

/// Addresses that programs use: a wrong one must not be answered with a page.
const NOT_PAGES: [&str; 4] = ["/api", "/oauth", "/mcp", "/.well-known"];
/// Vite names these files after their content, so they never change.
const ASSETS: &str = "/assets";
const START: &str = "index.html";

struct File {
    content: Vec<u8>,
    kind: &'static str,
    keep: &'static str,
}

pub async fn serve(
    State(state): State<AppState>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    let readable = matches!(method, Method::GET | Method::HEAD);
    let found = if readable { find(&state.settings.frontend_dist, uri.path()).await } else { None };
    found.map_or_else(
        || AppError::NotFound("Not Found".into()).into_response(),
        |file| send(file, &headers),
    )
}

pub async fn method_not_allowed() -> Response {
    let body = Json(json!({ "detail": "Method Not Allowed" }));
    (StatusCode::METHOD_NOT_ALLOWED, body).into_response()
}

async fn find(dist: &str, path: &str) -> Option<File> {
    let path = percent_decode_str(path).decode_utf8().ok()?;
    if NOT_PAGES.iter().any(|&part| is_under(&path, part)) {
        return None;
    }
    let wanted = path.trim_start_matches('/');
    if wanted.split('/').any(|part| part == "..") {
        return None;
    }
    let dist = fs::canonicalize(dist).await.ok()?;
    let asset = is_under(&path, ASSETS);
    match fs::canonicalize(dist.join(wanted)).await {
        // A link may point anywhere.
        Ok(file) if !file.starts_with(&dist) => None,
        Ok(file) if fs::metadata(&file).await.ok()?.is_file() => {
            let keep = if asset { "public, max-age=31536000, immutable" } else { "no-cache" };
            read(&file, keep).await
        }
        Err(e) if !matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => None,
        _ if asset => None,
        _ => read(&dist.join(START), "no-cache").await,
    }
}

fn is_under(path: &str, folder: &str) -> bool {
    path.strip_prefix(folder).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

async fn read(file: &Path, keep: &'static str) -> Option<File> {
    let content = fs::read(file).await.ok()?;
    Some(File { content, kind: kind(file), keep })
}

fn kind(file: &Path) -> &'static str {
    match file.extension().and_then(|extension| extension.to_str()).unwrap_or_default() {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "txt" => "text/plain; charset=utf-8",
        "json" | "map" => "application/json",
        "webmanifest" => "application/manifest+json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    }
}

/// The tag comes from the content. A date would not do: going back to an earlier release brings
/// back older files, and a browser would keep the newer ones.
fn send(file: File, headers: &HeaderMap) -> Response {
    let hash = Sha256::digest(&file.content);
    let tag = format!("\"{:x}\"", u128::from_be_bytes(first_half(&hash)));
    let known = headers.get_all(header::IF_NONE_MATCH).iter().filter_map(|list| list.to_str().ok());
    let mut known = known.flat_map(|list| list.split(',')).map(str::trim);
    let unchanged = known.any(|known| known == "*" || known.trim_start_matches("W/") == tag);
    let about = [(header::ETAG, tag), (header::CACHE_CONTROL, file.keep.to_owned())];
    if unchanged {
        return (StatusCode::NOT_MODIFIED, about).into_response();
    }
    (about, [(header::CONTENT_TYPE, file.kind)], file.content).into_response()
}

fn first_half(hash: &[u8]) -> [u8; 16] {
    let mut half = [0; 16];
    half.iter_mut().zip(hash).for_each(|(to, from)| *to = *from);
    half
}
