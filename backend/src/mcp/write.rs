//! Tools that change something. There is none that deletes, on purpose: that stays in the app.
//! The doc comments are what Claude is told, as in `read`.
#![allow(
    clippy::doc_link_with_quotes,
    clippy::doc_markdown,
    reason = "Claude reads these as plain text"
)]

use chrono::NaiveDate;
use schemars::JsonSchema;
use serde::Deserialize;
use uuid::Uuid;

use super::{
    arguments::{Format, Which, changed, find, list, need, not_empty, patch, set},
    read::{Fields, fields},
    tools::{Call, Tools, Wrote},
};
use crate::{
    domain::input::{Exact, Flag, Int, Name, Text},
    error::{AppError, Result},
    services::{
        bulk::{self, BulkRoll, BulkRollChange, NewBulkRoll},
        devtimes::{self, NewReference, Reference, ReferenceChange},
        loaded::{self, LoadedChange, LoadedRoll, NewLoad},
        reference::{
            self, Camera, CameraChange, Developer, Film, FilmType, Item, Lens, LensChange,
            NewCamera, NewFilm, NewLens, NewNamed, RefKind, Status,
        },
        rolls::{self, DevTime, Ei, Lenses, NewRoll, Roll, RollChange, Source},
        stock::{self, BulkLoad, GivenAway, Movement, NewMovement, Purchase, Recount},
    },
};

type Label = Name<100>;
type Notes = Text<2000>;
type Focal = Int<1, 10_000>;

const MOVEMENT: &str = "stock_movement";

pub(super) fn add(tools: Tools) -> Tools {
    tools
        .write("log_roll", log_roll)
        .write("load_camera", load_camera)
        .write("update_loaded_roll", update_loaded_roll)
        .write("update_roll", update_roll)
        .write("add_dev_time_ref", add_dev_time_ref)
        .write("update_dev_time_ref", update_dev_time_ref)
        .write("record_purchase", record_purchase)
        .write("record_bulk_load", record_bulk_load)
        .write("record_given_away", record_given_away)
        .write("record_stock_adjustment", record_stock_adjustment)
        .write("create_bulk_roll", create_bulk_roll)
        .write("update_bulk_roll", update_bulk_roll)
        .write("add_reference_item", add_reference_item)
        .write("update_gear", update_gear)
}

/// Log a developed roll. Uses one roll of stock, and fails if none is recorded.
///
/// Check list_loaded_rolls first. A roll that was loaded has already left stock: pass its id as
/// loaded_roll, which also brings its notes, and it leaves the loaded list.
///
/// If it fails for stock, tell the user and offer record_purchase or record_stock_adjustment rather
/// than guessing.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct LogRoll {
    /// Date the roll was developed.
    dev_date: NaiveDate,
    camera: Which,
    film: Which,
    /// Exposure index it was shot at.
    ei: Ei,
    developer: Which,
    #[serde(default)]
    format: Format,
    /// Lens names or ids in the order used (main lens first; several if the lens was changed
    /// mid-roll). [] or ['none'] for a fixed-lens camera.
    #[serde(default, deserialize_with = "list")]
    #[schemars(length(max = 10))]
    lenses: Option<Vec<String>>,
    /// Minutes.
    dev_time_min: Option<DevTime>,
    /// Filter name or id.
    filter: Option<String>,
    subject: Option<rolls::Notes>,
    notes: Option<rolls::Notes>,
    /// 'bulk' if hand-rolled. Defaults to the loaded roll's, or factory.
    source: Option<Source>,
    /// False for an old roll that must not be taken from stock. A loaded roll keeps the choice made
    /// when it was loaded.
    #[serde(default = "Flag::yes")]
    counts_against_stock: Flag,
    /// Id from list_loaded_rolls when this roll was loaded in Darkroom, or 'none' for a different
    /// roll that happens to match one.
    loaded_roll: Option<String>,
}

async fn log_roll(call: Call, ask: LogRoll) -> Result<Wrote<Roll>> {
    let mut roll = NewRoll {
        dev_date: ask.dev_date,
        camera_id: need(&call, RefKind::Cameras, &ask.camera.0).await?,
        lens_ids: lenses(&call, &ask.lenses.unwrap_or_default()).await?,
        format_id: need(&call, RefKind::Formats, &ask.format.0).await?,
        film_id: need(&call, RefKind::Films, &ask.film.0).await?,
        ei: ask.ei,
        developer_id: need(&call, RefKind::Developers, &ask.developer.0).await?,
        dev_time_min: ask.dev_time_min,
        filter_id: find(&call, RefKind::Filters, ask.filter.as_deref()).await?,
        subject: ask.subject,
        notes: ask.notes,
        source: ask.source.unwrap_or_default(),
        counts_against_stock: ask.counts_against_stock,
        loaded_roll_id: None,
    };
    if let Some(loaded) = loaded_roll(&call, ask.loaded_roll.as_deref(), &roll).await? {
        roll.loaded_roll_id = Some(loaded.id);
        roll.source = ask.source.unwrap_or(loaded.source);
        if let (None, Some(notes)) = (&roll.notes, loaded.notes) {
            roll.notes = Some(notes.try_into().map_err(AppError::internal)?);
        }
    }
    Ok(Wrote("roll", rolls::create(&call.pool, &call.who, roll).await?))
}

async fn lenses(call: &Call, names: &[String]) -> Result<Lenses> {
    let mut ids = Vec::new();
    for name in names {
        if !["none", "n/a", "na"].contains(&name.trim().to_lowercase().as_str()) {
            ids.push(need(call, RefKind::Lenses, name).await?);
        }
    }
    ids.try_into().map_err(|wrong| AppError::field(&["lenses"], wrong))
}

/// The loaded roll being logged. A likely one must be confirmed or ruled out, so that a roll which
/// left stock when it was loaded is not taken from stock again.
async fn loaded_roll(
    call: &Call,
    wanted: Option<&str>,
    roll: &NewRoll,
) -> Result<Option<LoadedRoll>> {
    let Some(wanted) = wanted.map(str::trim) else {
        let (camera, film, format) = (roll.camera_id, roll.film_id, roll.format_id);
        return match loaded::find_match(&call.pool, camera, film, format).await? {
            None => Ok(None),
            Some(LoadedRoll { id, film, camera, loaded_on, .. }) => {
                Err(AppError::Rejected(format!(
                    "This looks like the {} loaded in the {} on {loaded_on} (id {id}). Pass \
                     loaded_roll with that id, or loaded_roll='none' if it is a different roll.",
                    film.name, camera.name
                )))
            }
        };
    };
    if wanted.eq_ignore_ascii_case("none") {
        return Ok(None);
    }
    let not_an_id = "loaded_roll must be an id from list_loaded_rolls, or 'none'.";
    let id = wanted.parse().map_err(|_| AppError::Rejected(not_an_id.into()))?;
    loaded::get(&call.pool, id).await.map(Some)
}

/// Record a roll of film going into a camera. Takes one roll from stock, and fails if none is
/// recorded.
///
/// Any roll already in that camera is marked finished and waits to be developed, unless
/// keep_current is true. This is not for winding cassettes from a bulk spool: use record_bulk_load
/// for that.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct LoadCamera {
    camera: Which,
    film: Which,
    /// Exposure index it will be shot at.
    ei: Ei,
    /// Date it went into the camera.
    loaded_on: NaiveDate,
    #[serde(default)]
    format: Format,
    /// 'bulk' if hand-rolled.
    #[serde(default)]
    source: Source,
    /// False for film that was already out of the recorded stock.
    #[serde(default = "Flag::yes")]
    counts_against_stock: Flag,
    /// True to keep the roll already in the camera in use (a second back).
    #[serde(default)]
    keep_current: Flag,
    notes: Option<rolls::Notes>,
}

async fn load_camera(call: Call, ask: LoadCamera) -> Result<Wrote<LoadedRoll>> {
    let load = NewLoad {
        camera_id: need(&call, RefKind::Cameras, &ask.camera.0).await?,
        film_id: need(&call, RefKind::Films, &ask.film.0).await?,
        format_id: need(&call, RefKind::Formats, &ask.format.0).await?,
        ei: ask.ei,
        loaded_on: ask.loaded_on,
        source: ask.source,
        counts_against_stock: ask.counts_against_stock,
        notes: ask.notes,
        keep_current: ask.keep_current,
    };
    Ok(Wrote("loaded_roll", loaded::create(&call.pool, &call.who, load).await?))
}

#[derive(PartialEq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum LoadedField {
    FinishedOn,
    Notes,
}

/// Change a loaded roll, or mark it finished. Only the fields you pass change.
///
/// To record its development use log_roll with loaded_roll. Removing one is done in the app.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct UpdateLoadedRoll {
    /// From list_loaded_rolls.
    loaded_roll_id: Uuid,
    camera: Option<Which>,
    film: Option<Which>,
    format: Option<String>,
    ei: Option<Ei>,
    loaded_on: Option<NaiveDate>,
    /// Date it came out of the camera, shot.
    finished_on: Option<NaiveDate>,
    source: Option<Source>,
    /// Whether this roll is taken from stock.
    counts_against_stock: Option<Flag>,
    notes: Option<rolls::Notes>,
    /// Fields to empty. Clearing finished_on puts it back in the camera.
    #[serde(default, deserialize_with = "list")]
    clear: Option<Vec<LoadedField>>,
}

async fn update_loaded_roll(call: Call, ask: UpdateLoadedRoll) -> Result<Wrote<LoadedRoll>> {
    let clear = ask.clear.unwrap_or_default();
    let finished = clear.contains(&LoadedField::FinishedOn);
    let change = LoadedChange {
        camera_id: changed(&call, RefKind::Cameras, name(ask.camera.as_ref())).await?,
        film_id: changed(&call, RefKind::Films, name(ask.film.as_ref())).await?,
        format_id: changed(&call, RefKind::Formats, ask.format.as_deref()).await?,
        ei: ask.ei,
        loaded_on: ask.loaded_on,
        finished_on: patch(ask.finished_on, finished, "finished_on")?,
        source: ask.source,
        counts_against_stock: ask.counts_against_stock,
        notes: patch(ask.notes, clear.contains(&LoadedField::Notes), "notes")?,
    };
    let (id, change) = (ask.loaded_roll_id, not_empty(change)?);
    Ok(Wrote("loaded_roll", loaded::update(&call.pool, &call.who, id, change).await?))
}

fn name(which: Option<&Which>) -> Option<&str> {
    which.map(|which| which.0.as_str())
}

#[derive(PartialEq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum RollField {
    Filter,
    Subject,
    Notes,
    DevTimeMin,
}

/// Change fields of a logged roll. Only the fields you pass change.
///
/// A field left out (or null) is unchanged; to empty one, name it in `clear`.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct UpdateRoll {
    roll_id: Uuid,
    dev_date: Option<NaiveDate>,
    camera: Option<Which>,
    film: Option<Which>,
    ei: Option<Ei>,
    developer: Option<Which>,
    format: Option<String>,
    /// Lens names or ids in the order used (main lens first; several if the lens was changed
    /// mid-roll). [] or ['none'] for a fixed-lens camera.
    #[serde(default, deserialize_with = "list")]
    #[schemars(length(max = 10))]
    lenses: Option<Vec<String>>,
    dev_time_min: Option<DevTime>,
    filter: Option<String>,
    subject: Option<rolls::Notes>,
    notes: Option<rolls::Notes>,
    source: Option<Source>,
    /// Whether this roll is taken from stock.
    counts_against_stock: Option<Flag>,
    /// Fields to empty. Lenses are cleared with lenses: [].
    #[serde(default, deserialize_with = "list")]
    clear: Option<Vec<RollField>>,
}

async fn update_roll(call: Call, ask: UpdateRoll) -> Result<Wrote<Roll>> {
    let clear = ask.clear.unwrap_or_default();
    let clears = |field| clear.contains(&field);
    let filter = changed(&call, RefKind::Filters, ask.filter.as_deref()).await?;
    let change = RollChange {
        dev_date: ask.dev_date,
        camera_id: changed(&call, RefKind::Cameras, name(ask.camera.as_ref())).await?,
        lens_ids: match ask.lenses {
            Some(names) => Some(lenses(&call, &names).await?),
            None => None,
        },
        format_id: changed(&call, RefKind::Formats, ask.format.as_deref()).await?,
        film_id: changed(&call, RefKind::Films, name(ask.film.as_ref())).await?,
        ei: ask.ei,
        developer_id: changed(&call, RefKind::Developers, name(ask.developer.as_ref())).await?,
        dev_time_min: patch(ask.dev_time_min, clears(RollField::DevTimeMin), "dev_time_min")?,
        filter_id: patch(filter, clears(RollField::Filter), "filter")?,
        subject: patch(ask.subject, clears(RollField::Subject), "subject")?,
        notes: patch(ask.notes, clears(RollField::Notes), "notes")?,
        source: ask.source,
        counts_against_stock: ask.counts_against_stock,
    };
    let change = not_empty(change)?;
    Ok(Wrote("roll", rolls::update(&call.pool, &call.who, ask.roll_id, change).await?))
}

/// Save a reference development time (from a datasheet or a chart) for a film, EI and developer.
/// One per combination: use update_dev_time_ref to change it.
///
/// Times from logged rolls are kept automatically; do not add those here.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct AddDevTimeRef {
    film: Which,
    /// Exposure index it applies to.
    ei: Ei,
    developer: Which,
    /// Development time in minutes.
    minutes: DevTime,
    notes: Option<rolls::Notes>,
}

async fn add_dev_time_ref(call: Call, ask: AddDevTimeRef) -> Result<Wrote<Reference>> {
    let new = NewReference {
        film_id: need(&call, RefKind::Films, &ask.film.0).await?,
        ei: ask.ei,
        developer_id: need(&call, RefKind::Developers, &ask.developer.0).await?,
        minutes: ask.minutes,
        notes: ask.notes,
    };
    Ok(Wrote("dev_time_ref", devtimes::create(&call.pool, &call.who, new).await?))
}

/// Change the minutes or notes of a saved reference time.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct UpdateDevTimeRef {
    /// reference.id from get_dev_times.
    ref_id: Uuid,
    minutes: Option<DevTime>,
    notes: Option<rolls::Notes>,
}

async fn update_dev_time_ref(call: Call, ask: UpdateDevTimeRef) -> Result<Wrote<Reference>> {
    if ask.minutes.is_none() && ask.notes.is_none() {
        return Err(AppError::Rejected("Nothing to change: pass minutes or notes.".into()));
    }
    let change =
        ReferenceChange { minutes: ask.minutes, notes: set(ask.notes), ..Default::default() };
    let changed = devtimes::update(&call.pool, &call.who, ask.ref_id, change).await?;
    Ok(Wrote("dev_time_ref", changed))
}

/// Record film bought: adds rolls to stock. Money is whole pence (£12.50 is 1250).
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct RecordPurchase {
    film: Which,
    occurred_on: NaiveDate,
    rolls: Int<1, 10_000>,
    /// Receipt total in pence.
    cost_pence: Int<0, 100_000_000>,
    #[serde(default)]
    format: Format,
    supplier: Option<Text<200>>,
    notes: Option<Notes>,
}

async fn record_purchase(call: Call, ask: RecordPurchase) -> Result<Wrote<Movement>> {
    let bought = NewMovement::Purchase(Purchase {
        film_id: need(&call, RefKind::Films, &ask.film.0).await?,
        format_id: need(&call, RefKind::Formats, &ask.format.0).await?,
        occurred_on: ask.occurred_on,
        rolls: ask.rolls,
        cost_pence: ask.cost_pence,
        supplier: ask.supplier,
        notes: ask.notes,
    });
    Ok(Wrote(MOVEMENT, stock::record(&call.pool, &call.who, bought).await?))
}

/// Record cassettes loaded from a bulk spool: uses spool length and adds 35mm stock.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct RecordBulkLoad {
    /// Spool label or id; see get_bulk_rolls.
    bulk_roll: String,
    occurred_on: NaiveDate,
    /// Cassettes loaded.
    rolls: Int<1, 1_000>,
    #[serde(default = "thirty_six")]
    exposures_per_cassette: Int<1, 100>,
    notes: Option<Notes>,
}

fn thirty_six() -> Int<1, 100> {
    Int::fixed::<36>()
}

async fn record_bulk_load(call: Call, ask: RecordBulkLoad) -> Result<Wrote<Movement>> {
    let load = NewMovement::BulkLoad(BulkLoad {
        bulk_roll_id: spool(&call, &ask.bulk_roll).await?,
        occurred_on: ask.occurred_on,
        rolls: ask.rolls,
        exposures_per_cassette: ask.exposures_per_cassette,
        notes: ask.notes,
    });
    Ok(Wrote(MOVEMENT, stock::record(&call.pool, &call.who, load).await?))
}

async fn spool(call: &Call, wanted: &str) -> Result<Uuid> {
    let label = wanted.trim();
    if let Ok(id) = label.parse() {
        return Ok(id);
    }
    let unknown =
        || AppError::Rejected(format!("No bulk spool labelled '{label}'. Use get_bulk_rolls."));
    bulk::id_of(&call.pool, label).await?.ok_or_else(unknown)
}

/// Record rolls given away or lost: removes them from stock. Fails if there are too few.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct RecordGivenAway {
    film: Which,
    occurred_on: NaiveDate,
    /// How many rolls, positive.
    rolls: Int<1, 10_000>,
    #[serde(default)]
    format: Format,
    notes: Option<Notes>,
}

async fn record_given_away(call: Call, ask: RecordGivenAway) -> Result<Wrote<Movement>> {
    let given = NewMovement::GivenAway(GivenAway {
        film_id: need(&call, RefKind::Films, &ask.film.0).await?,
        format_id: need(&call, RefKind::Formats, &ask.format.0).await?,
        occurred_on: ask.occurred_on,
        rolls: ask.rolls.negated(),
        notes: ask.notes,
    });
    Ok(Wrote(MOVEMENT, stock::record(&call.pool, &call.who, given).await?))
}

/// Set stock for one film and format to a counted figure (a recount).
///
/// The server works out the difference. Refused if the count equals the recorded stock.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct RecordStockAdjustment {
    film: Which,
    /// Rolls actually counted.
    counted: Int<0, 100_000>,
    occurred_on: NaiveDate,
    #[serde(default)]
    format: Format,
    notes: Option<Notes>,
}

async fn record_stock_adjustment(
    call: Call,
    ask: RecordStockAdjustment,
) -> Result<Wrote<Movement>> {
    let count = Recount {
        film_id: need(&call, RefKind::Films, &ask.film.0).await?,
        format_id: need(&call, RefKind::Formats, &ask.format.0).await?,
        counted: ask.counted,
        occurred_on: ask.occurred_on,
        notes: ask.notes,
    };
    Ok(Wrote(MOVEMENT, stock::recount(&call.pool, &call.who, count).await?))
}

/// Add a bulk film spool. Lengths are millimetres (30.5 m is 30500), money is pence.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct CreateBulkRoll {
    label: Label,
    film: Which,
    /// Millimetres.
    length_mm: Int<1, 1_000_000>,
    cost_pence: Option<Int<0, 100_000_000>>,
    supplier: Option<Notes>,
    bought_on: Option<NaiveDate>,
    /// Used before tracking.
    #[serde(default)]
    used_before_mm: Int<0, 1_000_000>,
    notes: Option<Notes>,
}

async fn create_bulk_roll(call: Call, ask: CreateBulkRoll) -> Result<Wrote<BulkRoll>> {
    let new = NewBulkRoll {
        label: ask.label,
        film_id: need(&call, RefKind::Films, &ask.film.0).await?,
        length_mm: ask.length_mm,
        cost_pence: ask.cost_pence,
        supplier: ask.supplier,
        bought_on: ask.bought_on,
        used_before_mm: ask.used_before_mm,
        finished: Flag(false),
        notes: ask.notes,
    };
    Ok(Wrote("bulk_roll", bulk::create(&call.pool, &call.who, new).await?))
}

/// Change a bulk spool. Only the fields you pass change.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct UpdateBulkRoll {
    /// Spool label or id.
    bulk_roll: String,
    label: Option<Label>,
    length_mm: Option<Int<1, 1_000_000>>,
    cost_pence: Option<Int<0, 100_000_000>>,
    supplier: Option<Notes>,
    bought_on: Option<NaiveDate>,
    used_before_mm: Option<Int<0, 1_000_000>>,
    /// Mark the spool used up.
    finished: Option<Flag>,
    notes: Option<Notes>,
}

async fn update_bulk_roll(call: Call, ask: UpdateBulkRoll) -> Result<Wrote<BulkRoll>> {
    let change = not_empty(BulkRollChange {
        label: ask.label,
        film_id: None,
        length_mm: ask.length_mm,
        cost_pence: set(ask.cost_pence),
        supplier: set(ask.supplier),
        bought_on: set(ask.bought_on),
        used_before_mm: ask.used_before_mm,
        finished: ask.finished,
        notes: set(ask.notes),
    })?;
    let id = spool(&call, &ask.bulk_roll).await?;
    Ok(Wrote("bulk_roll", bulk::update(&call.pool, &call.who, id, change).await?))
}

/// Add a camera, lens, developer, filter, film or format to the lists.
///
/// Films need film_type and box_iso. Cameras and lenses are added as owned; a lens can have its
/// focal length (a zoom gives both ends) and maximum aperture. Items can be archived in the app but
/// never deleted.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct AddReferenceItem {
    /// What to add.
    kind: RefKind,
    name: Label,
    /// Films only.
    film_type: Option<FilmType>,
    /// Films only.
    box_iso: Option<Int<1, 102_400>>,
    /// Cameras only.
    #[serde(default)]
    fixed_lens: Flag,
    /// Cameras and lenses: the lens mount.
    mount: Option<Label>,
    /// Cameras and lenses only.
    notes: Option<Notes>,
    /// Lenses only, in mm.
    focal_min_mm: Option<Focal>,
    /// Lenses only: the long end of a zoom, in mm.
    focal_max_mm: Option<Focal>,
    /// Lenses only: f-number, e.g. 1.4.
    max_aperture: Option<Exact<4, 1>>,
}

async fn add_reference_item(call: Call, ask: AddReferenceItem) -> Result<Wrote<Fields>> {
    async fn create<T: Item>(call: &Call, new: T::New) -> Result<Wrote<Fields>> {
        let item: T = reference::create(&call.pool, &call.who, new).await?;
        Ok(Wrote(T::KIND.as_str(), fields(&item)?))
    }
    let AddReferenceItem { name, mount, notes, fixed_lens, .. } = ask;
    match ask.kind {
        RefKind::Films => {
            let (Some(r#type), Some(box_iso)) = (ask.film_type, ask.box_iso) else {
                let lacks = "A film needs film_type (bw, colour, slide) and box_iso.";
                return Err(AppError::Rejected(lacks.into()));
            };
            create::<Film>(&call, NewFilm { name, r#type, box_iso }).await
        }
        RefKind::Cameras => {
            let status = Status::Owned;
            create::<Camera>(&call, NewCamera { name, status, mount, notes, fixed_lens }).await
        }
        RefKind::Lenses => {
            let new = NewLens {
                name,
                status: Status::Owned,
                mount,
                notes,
                focal_min_mm: ask.focal_min_mm,
                focal_max_mm: ask.focal_max_mm,
                max_aperture: ask.max_aperture,
            };
            create::<Lens>(&call, new).await
        }
        RefKind::Developers => create::<Developer>(&call, NewNamed { name }).await,
        RefKind::Filters => create::<reference::Filter>(&call, NewNamed { name }).await,
        RefKind::Formats => create::<reference::Format>(&call, NewNamed { name }).await,
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum Gear {
    Cameras,
    Lenses,
}

/// Change a camera or lens in the inventory: mark it sold, given away, broken or owned again, or
/// set its mount, notes or (lenses) focal length and maximum aperture.
///
/// Pass only what changes; a field left out (or null) is unchanged, so clearing a field is done in
/// the app. Marking an item anything but owned archives it, so it no longer appears when logging
/// rolls; old rolls keep it. Marking it owned again unarchives it.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct UpdateGear {
    /// cameras or lenses.
    kind: Gear,
    /// Name (any case) or id; see get_inventory.
    item: String,
    /// Ownership. Anything but owned also archives the item.
    status: Option<Status>,
    name: Option<Label>,
    mount: Option<Label>,
    notes: Option<Notes>,
    /// Lenses only, in mm.
    focal_min_mm: Option<Focal>,
    /// Lenses only: the long end of a zoom, in mm.
    focal_max_mm: Option<Focal>,
    /// Lenses only: f-number, e.g. 1.4.
    max_aperture: Option<Exact<4, 1>>,
}

async fn update_gear(call: Call, ask: UpdateGear) -> Result<Wrote<Fields>> {
    async fn update<T: Item>(call: &Call, item: &str, change: T::Change) -> Result<Wrote<Fields>> {
        let id = need(call, T::KIND, item).await?;
        let item: T = reference::update(&call.pool, &call.who, id, change).await?;
        Ok(Wrote(T::KIND.as_str(), fields(&item)?))
    }
    let UpdateGear { status, name, mount, notes, focal_min_mm, focal_max_mm, max_aperture, .. } =
        ask;
    let (mount, notes) = (set(mount), set(notes));
    match ask.kind {
        Gear::Cameras => {
            if focal_min_mm.is_some() || focal_max_mm.is_some() || max_aperture.is_some() {
                let wrong = "Focal length and aperture apply to lenses only.";
                return Err(AppError::Rejected(wrong.into()));
            }
            let change = CameraChange { name, status, mount, notes, fixed_lens: None };
            update::<Camera>(&call, &ask.item, not_empty(change)?).await
        }
        Gear::Lenses => {
            let change = LensChange {
                name,
                status,
                mount,
                notes,
                focal_min_mm: set(focal_min_mm),
                focal_max_mm: set(focal_max_mm),
                max_aperture: set(max_aperture),
            };
            update::<Lens>(&call, &ask.item, not_empty(change)?).await
        }
    }
}
