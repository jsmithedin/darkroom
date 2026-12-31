//! Rolls in cameras and rolls waiting to be developed. A roll leaves stock when it is loaded;
//! developing it (`rolls::create`) puts a logged roll in its place.
//!
//! Writers lock the loaded rolls they touch first and the film second, as `stock` explains.

use chrono::NaiveDate;
use rust_decimal::Decimal;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgExecutor, PgPool};
use uuid::Uuid;

use super::{
    reference::{FilmType, ItemRef, RefKind},
    rolls::{Ei, Notes, RollFilm, Source, check_items},
    settings,
    stock::{self, Kind, Pair},
};
use crate::{
    auth::principal::Principal,
    domain::{
        input::{Day, Exact, Flag, Patch, Text, not_null},
        units::{format_stops, stops_vs_box},
    },
    error::{AppError, Result},
    extract::Check,
};

#[derive(Debug, Serialize, JsonSchema)]
pub struct LoadedRoll {
    pub id: Uuid,
    pub camera: ItemRef,
    pub film: RollFilm,
    pub format: ItemRef,
    #[schemars(with = "f64")]
    pub ei: Decimal,
    pub loaded_on: NaiveDate,
    /// Empty while it is in the camera.
    pub finished_on: Option<NaiveDate>,
    pub source: Source,
    pub counts_against_stock: bool,
    pub notes: Option<String>,
    pub stops_vs_box: String,
}

/// Loaded rolls with their gear; the text is the rest of the query.
macro_rules! loaded {
    ($rest:literal $(, $value:expr)* $(,)?) => {
        sqlx::query!(
            r#"SELECT r.id, r.ei, r.loaded_on, r.finished_on, r.source AS "source: Source",
                      r.counts_against_stock, r.notes, r.camera_id, c.name AS camera_name,
                      r.format_id, t.name AS format_name, r.film_id, f.name AS film_name,
                      f.type AS "film_type: FilmType", f.box_iso
               FROM loaded_rolls r
               JOIN cameras c ON c.id = r.camera_id
               JOIN formats t ON t.id = r.format_id
               JOIN films f ON f.id = r.film_id "# + $rest
            $(, $value)*
        )
        .map(|row| LoadedRoll {
            id: row.id,
            camera: ItemRef { id: row.camera_id, name: row.camera_name },
            film: RollFilm {
                id: row.film_id,
                name: row.film_name,
                r#type: row.film_type,
                box_iso: row.box_iso,
            },
            format: ItemRef { id: row.format_id, name: row.format_name },
            ei: row.ei,
            loaded_on: row.loaded_on,
            finished_on: row.finished_on,
            source: row.source,
            counts_against_stock: row.counts_against_stock,
            notes: row.notes,
            stops_vs_box: format_stops(stops_vs_box(row.ei, row.box_iso)),
        })
    };
}

/// Rolls in cameras by the camera's name, then those waiting, the longest wait first.
pub async fn list(pool: &PgPool) -> Result<Vec<LoadedRoll>> {
    let rolls =
        loaded!("ORDER BY r.finished_on NULLS FIRST, c.name, r.loaded_on, r.created_at, r.id");
    Ok(rolls.fetch_all(pool).await?)
}

fn missing() -> AppError {
    let message = "That roll is no longer loaded or waiting. It may already have been logged.";
    AppError::NotFound(message.into())
}

pub async fn get(db: impl PgExecutor<'_>, id: Uuid) -> Result<LoadedRoll> {
    loaded!("WHERE r.id = $1", id).fetch_optional(db).await?.ok_or_else(missing)
}

/// The loaded roll most likely to be one just developed: the longest wait, then the first loaded.
pub async fn find_match(
    pool: &PgPool,
    camera_id: Uuid,
    film_id: Uuid,
    format_id: Uuid,
) -> Result<Option<LoadedRoll>> {
    let likeliest = loaded!(
        "WHERE r.camera_id = $1 AND r.film_id = $2 AND r.format_id = $3
         ORDER BY r.finished_on NULLS LAST, r.loaded_on, r.created_at, r.id LIMIT 1",
        camera_id,
        film_id,
        format_id,
    );
    Ok(likeliest.fetch_optional(pool).await?)
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NewLoad {
    pub camera_id: Uuid,
    pub film_id: Uuid,
    pub format_id: Uuid,
    pub ei: Ei,
    pub loaded_on: Day,
    #[serde(default)]
    pub source: Source,
    #[serde(default = "Flag::yes")]
    pub counts_against_stock: Flag,
    #[serde(default)]
    pub notes: Option<Notes>,
    /// Leave the roll already in the camera there, as with a second film back. It is finished
    /// otherwise.
    #[serde(default)]
    pub keep_current: Flag,
}

/// Only the fields sent change. A `finished_on` of `null` puts the roll back in the camera.
#[derive(Debug, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LoadedChange {
    #[serde(default, deserialize_with = "not_null")]
    pub camera_id: Option<Uuid>,
    #[serde(default, deserialize_with = "not_null")]
    pub film_id: Option<Uuid>,
    #[serde(default, deserialize_with = "not_null")]
    pub format_id: Option<Uuid>,
    #[serde(default, deserialize_with = "not_null")]
    pub ei: Option<Ei>,
    #[serde(default, deserialize_with = "not_null")]
    pub loaded_on: Option<Day>,
    #[serde(default)]
    pub finished_on: Patch<Day>,
    #[serde(default, deserialize_with = "not_null")]
    pub source: Option<Source>,
    #[serde(default, deserialize_with = "not_null")]
    pub counts_against_stock: Option<Flag>,
    #[serde(default)]
    pub notes: Patch<Notes>,
}

impl Check for NewLoad {}
impl Check for LoadedChange {}

/// A loaded roll as it is stored.
pub(super) struct Row {
    pub id: Uuid,
    camera_id: Uuid,
    film_id: Uuid,
    format_id: Uuid,
    ei: Decimal,
    pub loaded_on: NaiveDate,
    finished_on: Option<NaiveDate>,
    source: Source,
    pub counts_against_stock: bool,
    notes: Option<String>,
}

impl Row {
    /// What it takes from stock.
    pub(super) fn uses(&self) -> Option<Pair> {
        self.counts_against_stock.then_some((self.film_id, self.format_id))
    }

    pub(super) fn items(&self) -> Vec<(RefKind, Uuid)> {
        vec![
            (RefKind::Cameras, self.camera_id),
            (RefKind::Formats, self.format_id),
            (RefKind::Films, self.film_id),
        ]
    }
}

/// The loaded roll, locked until the transaction ends. Take it before any film is locked.
pub(super) async fn load(db: &mut PgConnection, id: Uuid) -> Result<Row> {
    let row = sqlx::query_as!(
        Row,
        r#"SELECT id, camera_id, film_id, format_id, ei, loaded_on, finished_on,
                  source AS "source: _", counts_against_stock, notes
           FROM loaded_rolls WHERE id = $1 FOR UPDATE"#,
        id,
    );
    row.fetch_optional(db).await?.ok_or_else(missing)
}

pub(super) async fn remove_row(db: &mut PgConnection, id: Uuid) -> Result<()> {
    sqlx::query!("DELETE FROM loaded_rolls WHERE id = $1", id).execute(db).await?;
    Ok(())
}

/// Adds or replaces the loaded roll.
async fn store(db: &mut PgConnection, who: &Principal, row: &Row) -> Result<()> {
    sqlx::query!(
        "INSERT INTO loaded_rolls (id, camera_id, film_id, format_id, ei, loaded_on, finished_on,
                                   source, counts_against_stock, notes, created_by, updated_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $11)
         ON CONFLICT (id) DO UPDATE SET
             camera_id = excluded.camera_id, film_id = excluded.film_id,
             format_id = excluded.format_id, ei = excluded.ei, loaded_on = excluded.loaded_on,
             finished_on = excluded.finished_on, source = excluded.source,
             counts_against_stock = excluded.counts_against_stock, notes = excluded.notes,
             updated_by = excluded.updated_by, updated_at = now()",
        row.id,
        row.camera_id,
        row.film_id,
        row.format_id,
        row.ei,
        row.loaded_on,
        row.finished_on,
        row.source as Source,
        row.counts_against_stock,
        row.notes,
        who.user_id,
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Takes a roll from stock into a camera, finishing the roll already in it.
pub async fn create(pool: &PgPool, who: &Principal, new: NewLoad) -> Result<LoadedRoll> {
    let row = Row {
        id: Uuid::new_v4(),
        camera_id: new.camera_id,
        film_id: new.film_id,
        format_id: new.format_id,
        ei: new.ei.get(),
        loaded_on: new.loaded_on.get(),
        finished_on: None,
        source: new.source,
        counts_against_stock: new.counts_against_stock.0,
        notes: new.notes.map(Text::into_string),
    };
    let mut tx = pool.begin().await?;
    check_items(&mut tx, &row.items(), &[], None).await?;
    if !new.keep_current.0 {
        finish_current(&mut tx, who, &row).await?;
    }
    let pairs = row.uses().into_iter().collect();
    let before = stock::lock_pairs(&mut tx, &pairs).await?;
    store(&mut tx, who, &row).await?;
    stock::assert_non_negative(&mut tx, &pairs, &before).await?;
    let saved = get(&mut *tx, row.id).await?;
    tx.commit().await?;
    Ok(saved)
}

/// Finishes what is in the camera on the day the next roll goes in, or on the day it went in
/// itself if that was later. Rows are locked in order, so two loads cannot wait for each other.
async fn finish_current(db: &mut PgConnection, who: &Principal, next: &Row) -> Result<()> {
    sqlx::query!(
        "UPDATE loaded_rolls
         SET finished_on = greatest(loaded_on, $2), updated_by = $3, updated_at = now()
         WHERE id IN (SELECT id FROM loaded_rolls WHERE camera_id = $1 AND finished_on IS NULL
                      ORDER BY id FOR UPDATE)",
        next.camera_id,
        next.loaded_on,
        who.user_id,
    )
    .execute(db)
    .await?;
    Ok(())
}

pub async fn update(
    pool: &PgPool,
    who: &Principal,
    id: Uuid,
    change: LoadedChange,
) -> Result<LoadedRoll> {
    let mut tx = pool.begin().await?;
    let mut row = load(&mut tx, id).await?;
    let (kept, was) = (row.items(), row.uses());
    row.camera_id = change.camera_id.unwrap_or(row.camera_id);
    row.film_id = change.film_id.unwrap_or(row.film_id);
    row.format_id = change.format_id.unwrap_or(row.format_id);
    row.ei = change.ei.map_or(row.ei, Exact::get);
    row.loaded_on = change.loaded_on.map_or(row.loaded_on, Day::get);
    row.source = change.source.unwrap_or(row.source);
    row.counts_against_stock =
        change.counts_against_stock.map_or(row.counts_against_stock, |f| f.0);
    change.finished_on.map(Day::get).apply(&mut row.finished_on);
    change.notes.map(Text::into_string).apply(&mut row.notes);
    check_items(&mut tx, &row.items(), &kept, None).await?;
    if row.finished_on.is_some_and(|finished| finished < row.loaded_on) {
        let message = "A roll cannot be finished before it was loaded.";
        return Err(AppError::Rejected(message.into()));
    }

    let now = row.uses();
    let before = stock::lock_pairs(&mut tx, &was.into_iter().chain(now).collect()).await?;
    store(&mut tx, who, &row).await?;
    stock::assert_non_negative(&mut tx, &stock::taken(was, now), &before).await?;
    let saved = get(&mut *tx, id).await?;
    tx.commit().await?;
    Ok(saved)
}

/// What became of a roll that will not be developed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Restock,
    Wasted,
}

/// Forgets a loaded roll. Wasted film stays out of stock and shows in its history.
pub async fn remove(pool: &PgPool, who: &Principal, id: Uuid, outcome: Outcome) -> Result<()> {
    let mut tx = pool.begin().await?;
    let row = load(&mut tx, id).await?;
    if let (Outcome::Wasted, Some(pair)) = (outcome, row.uses()) {
        let camera = sqlx::query_scalar!("SELECT name FROM cameras WHERE id = $1", row.camera_id);
        let camera: String = camera.fetch_one(&mut *tx).await?;
        let today = settings::today(&mut *tx).await?;
        let wasted = stock::Row {
            notes: Some(format!("Wasted in {camera}")),
            ..stock::Row::new(Kind::GivenAway, pair, today, -1, None)
        };
        stock::insert(&mut tx, who, &wasted).await?;
    }
    remove_row(&mut tx, id).await?;
    tx.commit().await?;
    Ok(())
}
