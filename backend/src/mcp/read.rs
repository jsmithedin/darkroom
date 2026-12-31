//! Tools that answer questions. The doc comments are what Claude is told, so they are written for
//! it: each struct's is the tool's description, each field's the argument's.
#![allow(clippy::doc_markdown, reason = "Claude reads these as plain text")]

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::{
    arguments::find,
    tools::{Call, Tools},
};
use crate::{
    domain::{
        input::{Day, Flag, Int, Text},
        page::{Limit, Offset, Page, Slice},
    },
    error::{AppError, Result},
    services::{
        bulk::{self, BulkRoll},
        devtimes,
        loaded::{self, LoadedRoll},
        reference::{
            self, Camera, Developer, Film, Inventory, InventoryStatus, Item, Lens, RefKind,
        },
        rolls::{self, Ei, Roll, Source},
        settings, stats,
        stock::{self, Kind, Movement, StockRow},
    },
};

pub(super) fn add(tools: Tools) -> Tools {
    tools
        .read("list_rolls", list_rolls)
        .read("list_loaded_rolls", list_loaded_rolls)
        .read("list_stock_movements", list_stock_movements)
        .read("get_stock", get_stock)
        .read("get_bulk_rolls", get_bulk_rolls)
        .read("get_stats", get_stats)
        .read("get_period_stats", get_period_stats)
        .read("compare_years", compare_years)
        .read("get_dev_times", get_dev_times)
        .read("list_reference_data", list_reference_data)
        .read("get_inventory", get_inventory)
        .read("get_low_stock", get_low_stock)
        .read("get_stock_cover", get_stock_cover)
        .read("get_camera_idle", get_camera_idle)
        .read("get_lens_idle", get_lens_idle)
        .read("get_spend", get_spend)
        .read("ping", ping)
}

/// List developed rolls, newest development date first, with optional filters.
///
/// Each roll includes camera, lens, film, developer, EI, development time and the stops over or
/// under the film's box ISO. `total` counts all matches, not just this page.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ListRolls {
    /// Earliest development date.
    date_from: Option<Day>,
    /// Latest development date.
    date_to: Option<Day>,
    /// Film name or id.
    film: Option<String>,
    /// Camera name or id.
    camera: Option<String>,
    /// Developer name or id.
    developer: Option<String>,
    /// 'bulk' for hand-rolled cassettes, 'factory' for boxed film.
    source: Option<Source>,
    /// Text to find in subject or notes.
    q: Option<Text<200>>,
    /// Page size.
    #[serde(default)]
    limit: Limit,
    /// Matches to skip, for later pages.
    #[serde(default)]
    offset: Offset,
}

async fn list_rolls(call: Call, ask: ListRolls) -> Result<Page<Roll>> {
    let filter = rolls::Filter {
        from: ask.date_from.map(Day::get),
        to: ask.date_to.map(Day::get),
        film_id: find(&call, RefKind::Films, ask.film.as_deref()).await?,
        camera_id: find(&call, RefKind::Cameras, ask.camera.as_deref()).await?,
        developer_id: find(&call, RefKind::Developers, ask.developer.as_deref()).await?,
        source: ask.source,
        text: ask.q.map(Text::into_string),
    };
    rolls::list(&call.pool, &filter, &Slice { limit: ask.limit, offset: ask.offset }).await
}

/// Film in the cameras now, and rolls shot and waiting to be developed.
///
/// `finished_on` is null while the roll is still in the camera. These rolls have already left stock
/// and are not in list_rolls until they are developed.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ListLoadedRolls {}

async fn list_loaded_rolls(call: Call, _: ListLoadedRolls) -> Result<Vec<LoadedRoll>> {
    loaded::list(&call.pool).await
}

/// Stock history, newest first: purchases (with cost in pence and supplier), cassettes loaded from
/// bulk, film given away, recounts and opening stock.
///
/// Rolls used by development are not here; see list_rolls. `rolls` is negative when stock went
/// down. `total` counts all matches, not just this page.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ListStockMovements {
    /// Film name or id.
    film: Option<String>,
    /// Format name or id.
    format: Option<String>,
    /// One kind of entry; 'purchase' for what was bought.
    kind: Option<Kind>,
    /// Earliest date.
    date_from: Option<Day>,
    /// Latest date.
    date_to: Option<Day>,
    /// Page size.
    #[serde(default)]
    limit: Limit,
    /// Matches to skip, for later pages.
    #[serde(default)]
    offset: Offset,
}

async fn list_stock_movements(call: Call, ask: ListStockMovements) -> Result<Page<Movement>> {
    let filter = stock::Filter {
        film_id: find(&call, RefKind::Films, ask.film.as_deref()).await?,
        format_id: find(&call, RefKind::Formats, ask.format.as_deref()).await?,
        kind: ask.kind,
        from: ask.date_from.map(Day::get),
        to: ask.date_to.map(Day::get),
    };
    stock::movements(&call.pool, &filter, &Slice { limit: ask.limit, offset: ask.offset }).await
}

/// Unexposed film in the freezer: rolls on hand per film and format.
///
/// Only counts cassettes and boxes, not bulk film still on a spool (see get_bulk_rolls) or rolls
/// already in a camera (see list_loaded_rolls). Rows with zero rolls are left out.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct GetStock {}

async fn get_stock(call: Call, _: GetStock) -> Result<Vec<StockRow>> {
    stock::list(&call.pool, false).await
}

/// Bulk film spools with length used and left, cassettes loaded, exposures left and cost.
///
/// Lengths are millimetres and money is pence, as exact integers.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct GetBulkRolls {}

async fn get_bulk_rolls(call: Call, _: GetBulkRolls) -> Result<Vec<BulkRoll>> {
    bulk::list(&call.pool, true).await
}

/// Roll counts by month, year-to-date comparison and breakdowns for one year.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct GetStats {
    /// Defaults to the current year.
    year: Option<Int<1900, 2200>>,
}

async fn get_stats(call: Call, ask: GetStats) -> Result<stats::Year> {
    let today = settings::today(&call.pool).await?;
    let year = ask.year.map_or_else(|| chrono::Datelike::year(&today), Int::get);
    stats::year(&call.pool, year, today).await
}

/// Rolls developed this year or in the last 12 months, by month, with breakdowns.
///
/// `previous_total` is the period before: the same dates last year, or the 12 months before.
/// `off_box` lists the films shot at another speed than their box says, with the EI and the stops.
/// A roll with two lenses counts for both, and one with no lens recorded for none.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct GetPeriodStats {
    /// 'year' for this year so far, 'last12' for 12 months.
    #[serde(default)]
    period: stats::Period,
}

async fn get_period_stats(call: Call, ask: GetPeriodStats) -> Result<stats::PeriodStats> {
    stats::period(&call.pool, ask.period, settings::today(&call.pool).await?).await
}

/// Compare this year with up to four before it, newest first.
///
/// Rolls, films and cameras used, months, and counts per film, camera, lens, developer, format,
/// type, source and exposure (pushed, box or pulled). `counts` follows the order of `years`; `change` is this year less last. By default every
/// year is counted to today's date; whole_years counts finished years in full.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct CompareYears {
    /// Count finished years in full, not to today's date.
    #[serde(default)]
    whole_years: Flag,
}

async fn compare_years(call: Call, ask: CompareYears) -> Result<stats::Comparison> {
    let today = settings::today(&call.pool).await?;
    stats::compare(&call.pool, today, ask.whole_years.0).await
}

/// Development times used before, grouped by film, EI and developer, newest first.
///
/// Use it to choose a time for a roll. A hand-entered reference time may be attached.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct GetDevTimes {
    /// Film name or id.
    film: Option<String>,
    /// Exposure index the film was shot at.
    ei: Option<Ei>,
    /// Developer name or id.
    developer: Option<String>,
}

async fn get_dev_times(call: Call, ask: GetDevTimes) -> Result<Vec<devtimes::Group>> {
    let filter = devtimes::Filter {
        film_id: find(&call, RefKind::Films, ask.film.as_deref()).await?,
        ei: ask.ei,
        developer_id: find(&call, RefKind::Developers, ask.developer.as_deref()).await?,
    };
    devtimes::grouped(&call.pool, &filter).await
}

/// List the names and ids of cameras, lenses, developers, filters, films or formats.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ListReferenceData {
    /// cameras, lenses, developers, filters, films or formats.
    kind: RefKind,
    /// Include retired items.
    #[serde(default)]
    include_archived: Flag,
}

/// The fields of an item, which depend on its kind.
pub(super) type Fields = Map<String, Value>;

pub(super) fn fields(item: &impl Serialize) -> Result<Fields> {
    serde_json::from_value(serde_json::to_value(item).map_err(AppError::internal)?)
        .map_err(AppError::internal)
}

async fn list_reference_data(call: Call, ask: ListReferenceData) -> Result<Vec<Fields>> {
    async fn items<T: Item>(call: &Call, archived: bool) -> Result<Vec<Fields>> {
        T::list(&call.pool, archived).await?.iter().map(fields).collect()
    }
    let archived = ask.include_archived.0;
    match ask.kind {
        RefKind::Cameras => items::<Camera>(&call, archived).await,
        RefKind::Lenses => items::<Lens>(&call, archived).await,
        RefKind::Developers => items::<Developer>(&call, archived).await,
        RefKind::Filters => items::<reference::Filter>(&call, archived).await,
        RefKind::Films => items::<Film>(&call, archived).await,
        RefKind::Formats => items::<reference::Format>(&call, archived).await,
    }
}

/// The cameras and lenses owned (or sold, given away, broken), sorted by mount then name.
///
/// Each item has its mount and notes; lenses also have focal_min_mm, focal_max_mm (null for a
/// prime) and max_aperture (the f-number). Owned gear that is archived (not used for logging) is
/// still listed as owned.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct GetInventory {
    /// owned (default), sold, given_away, broken, or all.
    #[serde(default)]
    status: InventoryStatus,
}

async fn get_inventory(call: Call, ask: GetInventory) -> Result<Inventory> {
    reference::inventory(&call.pool, ask.status).await
}

/// Film that is developed regularly and close to running out, with the figures behind it.
///
/// A film appears when at least 3 rolls were developed in the last 365 days and the rolls left
/// would last 90 days or less at that pace. Shows rolls left, rolls developed and days of stock.
/// `on_bulk_spool` means a 35mm bulk spool of that film exists, so loading cassettes
/// (record_bulk_load) may be the fix rather than buying more.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct GetLowStock {}

async fn get_low_stock(call: Call, _: GetLowStock) -> Result<Vec<stats::LowStock>> {
    stats::low_stock(&call.pool, settings::today(&call.pool).await?).await
}

/// Each camera with the date it was last used (null if never), to spot idle cameras.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct GetCameraIdle {}

async fn get_camera_idle(call: Call, _: GetCameraIdle) -> Result<Vec<stats::IdleCamera>> {
    stats::idle(&call.pool, settings::today(&call.pool).await?).await
}

/// Each lens with the date it was last used (null if never), to spot idle lenses.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct GetLensIdle {}

async fn get_lens_idle(call: Call, _: GetLensIdle) -> Result<Vec<stats::IdleLens>> {
    stats::idle_lenses(&call.pool, settings::today(&call.pool).await?).await
}

/// How long the film in stock lasts, for each type: black and white, colour and slide.
///
/// `days_of_stock` is the rolls in stock at the pace of the last 365 days, and null when none of
/// that type was developed. Film still on a bulk spool is not counted (see get_bulk_rolls). For
/// single films that are running out, use get_low_stock.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct GetStockCover {}

async fn get_stock_cover(call: Call, _: GetStockCover) -> Result<Vec<stats::StockCover>> {
    stats::stock_cover(&call.pool, settings::today(&call.pool).await?).await
}

/// Film spend per year: purchases and bulk film in pence, rolls developed and cost per roll.
///
/// Cost per roll is that year's spend divided by that year's rolls developed.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct GetSpend {}

async fn get_spend(call: Call, _: GetSpend) -> Result<Vec<stats::SpendYear>> {
    stats::spend(&call.pool, settings::today(&call.pool).await?).await
}

/// Check that the Darkroom MCP server is reachable.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Ping {}

async fn ping(_: Call, _: Ping) -> Result<String> {
    Ok("pong".into())
}
