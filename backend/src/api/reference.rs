//! Cameras, lenses, developers, filters, films and formats, all with the same five routes, and
//! the gear inventory.

use axum::{Json, extract::State};
use schemars::JsonSchema;
use serde::Deserialize;

use super::route::{Api, Created};
use crate::{
    auth::{
        caller::{Reader, Writer},
        principal::Principal,
    },
    domain::input::Flag,
    error::Result,
    extract::{Body, Id, Query},
    server::AppState,
    services::{
        audit,
        reference::{
            self, Camera, Developer, Film, Filter, Format, Inventory, InventoryStatus, Item, Lens,
        },
    },
};

macro_rules! kind {
    ($api:ident, $item:ty, $kind:literal, $singular:literal) => {
        $api.tag($kind)
            .get(concat!("/api/", $kind), concat!("List ", $kind), list::<$item>)
            .post(concat!("/api/", $kind), concat!("Add a ", $singular), create::<$item>)
            .patch(
                concat!("/api/", $kind, "/{item_id}"),
                concat!("Change a ", $singular),
                update::<$item>,
            )
            .post(
                concat!("/api/", $kind, "/{item_id}/archive"),
                concat!("Archive a ", $singular),
                archive::<$item>,
            )
            .post(
                concat!("/api/", $kind, "/{item_id}/unarchive"),
                concat!("Bring back a ", $singular),
                unarchive::<$item>,
            )
    };
}

pub fn routes(api: Api) -> Api {
    let api = kind!(api, Camera, "cameras", "camera");
    let api = kind!(api, Lens, "lenses", "lens");
    let api = kind!(api, Developer, "developers", "developer");
    let api = kind!(api, Filter, "filters", "filter");
    let api = kind!(api, Film, "films", "film");
    let api = kind!(api, Format, "formats", "format");
    api.tag("inventory").get("/api/inventory", "Cameras and lenses by status", inventory)
}

#[derive(Debug, Deserialize, JsonSchema)]
struct Which {
    #[serde(default)]
    include_archived: Flag,
}

async fn list<T: Item>(
    Reader(_): Reader,
    State(state): State<AppState>,
    Query(which): Query<Which>,
) -> Result<Json<Vec<T>>> {
    Ok(Json(T::list(&state.pool, which.include_archived.0).await?))
}

async fn create<T: Item>(
    Writer(who): Writer,
    State(state): State<AppState>,
    Body(new): Body<T::New>,
) -> Result<Created<T>> {
    let item = reference::create(&state.pool, &who, new).await?;
    written(&state, &who, "add_reference_item", item).await.map(Created)
}

async fn update<T: Item>(
    Writer(who): Writer,
    State(state): State<AppState>,
    Id(id): Id,
    Body(change): Body<T::Change>,
) -> Result<Json<T>> {
    let item = reference::update(&state.pool, &who, id, change).await?;
    written(&state, &who, "update_reference_item", item).await.map(Json)
}

async fn archive<T: Item>(
    Writer(who): Writer,
    State(state): State<AppState>,
    Id(id): Id,
) -> Result<Json<T>> {
    let item = reference::set_archived(&state.pool, &who, id, true).await?;
    written(&state, &who, "archive_reference_item", item).await.map(Json)
}

async fn unarchive<T: Item>(
    Writer(who): Writer,
    State(state): State<AppState>,
    Id(id): Id,
) -> Result<Json<T>> {
    let item = reference::set_archived(&state.pool, &who, id, false).await?;
    written(&state, &who, "unarchive_reference_item", item).await.map(Json)
}

async fn written<T: Item>(state: &AppState, who: &Principal, action: &str, item: T) -> Result<T> {
    audit::rest_write(&state.pool, who, action, T::KIND.as_str(), item).await
}

#[derive(Debug, Deserialize, JsonSchema)]
struct WithStatus {
    #[serde(default)]
    status: InventoryStatus,
}

async fn inventory(
    Reader(_): Reader,
    State(state): State<AppState>,
    Query(with): Query<WithStatus>,
) -> Result<Json<Inventory>> {
    reference::inventory(&state.pool, with.status).await.map(Json)
}
