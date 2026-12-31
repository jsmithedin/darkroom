//! The film log: rolls that have been developed. The year, the film's speed and the stops pushed
//! are worked out on the way out, never stored.

use std::collections::BTreeSet;

use chrono::{Datelike, NaiveDate};
use rust_decimal::Decimal;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgExecutor, PgPool};
use uuid::Uuid;

use super::{
    loaded,
    reference::{self, FilmType, ItemRef, RefKind},
    stock::{self, Pair},
};
use crate::{
    auth::principal::Principal,
    domain::{
        input::{Day, Exact, Flag, Patch, Text, not_null},
        page::{Page, Slice},
        units::{format_stops, stops_vs_box},
    },
    error::{AppError, Result},
    extract::Check,
};

pub type Ei = Exact<7, 2>;
pub type Notes = Text<5000>;
pub type DevTime = Exact<5, 2>;

/// Where the cassette came from.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, sqlx::Type,
)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "varchar", rename_all = "snake_case")]
pub enum Source {
    #[default]
    Factory,
    Bulk,
}

/// A film and its speed.
#[derive(Debug, Serialize, JsonSchema)]
pub struct RollFilm {
    pub id: Uuid,
    pub name: String,
    pub r#type: FilmType,
    pub box_iso: i32,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Roll {
    pub id: Uuid,
    pub dev_date: NaiveDate,
    pub camera: ItemRef,
    /// In order, the main one first.
    pub lenses: Vec<ItemRef>,
    pub format: ItemRef,
    pub film: RollFilm,
    #[schemars(with = "f64")]
    pub ei: Decimal,
    pub developer: ItemRef,
    #[schemars(with = "Option<f64>")]
    pub dev_time_min: Option<Decimal>,
    pub filter: Option<ItemRef>,
    pub subject: Option<String>,
    pub notes: Option<String>,
    pub source: Source,
    pub counts_against_stock: bool,
    /// When it went into the camera, if that was recorded.
    pub loaded_on: Option<NaiveDate>,
    pub year: i32,
    pub month: u32,
    pub film_type: FilmType,
    pub box_iso: i32,
    pub stops_vs_box: String,
}

/// Rolls with their gear and lenses, in one query; the text is the rest of it.
macro_rules! rolls {
    ($rest:literal $(, $value:expr)* $(,)?) => {
        sqlx::query!(
            r#"SELECT r.id, r.dev_date, r.ei, r.dev_time_min, r.subject, r.notes,
                      r.source AS "source: Source", r.counts_against_stock, r.loaded_on,
                      r.camera_id, c.name AS camera_name, r.format_id, t.name AS format_name,
                      r.film_id, f.name AS film_name, f.type AS "film_type: FilmType", f.box_iso,
                      r.developer_id, d.name AS developer_name,
                      r.filter_id, x.name AS "filter_name?",
                      ARRAY(SELECT l.id FROM roll_lenses rl JOIN lenses l ON l.id = rl.lens_id
                            WHERE rl.roll_id = r.id ORDER BY rl.position) AS "lens_ids!",
                      ARRAY(SELECT l.name::text FROM roll_lenses rl JOIN lenses l ON l.id = rl.lens_id
                            WHERE rl.roll_id = r.id ORDER BY rl.position) AS "lens_names!"
               FROM rolls r
               JOIN cameras c ON c.id = r.camera_id
               JOIN formats t ON t.id = r.format_id
               JOIN films f ON f.id = r.film_id
               JOIN developers d ON d.id = r.developer_id
               LEFT JOIN filters x ON x.id = r.filter_id "# + $rest
            $(, $value)*
        )
        .map(|row| {
            let item = |(id, name)| ItemRef { id, name };
            Roll {
                id: row.id,
                dev_date: row.dev_date,
                camera: item((row.camera_id, row.camera_name)),
                lenses: row.lens_ids.into_iter().zip(row.lens_names).map(item).collect(),
                format: item((row.format_id, row.format_name)),
                film: RollFilm {
                    id: row.film_id,
                    name: row.film_name,
                    r#type: row.film_type,
                    box_iso: row.box_iso,
                },
                ei: row.ei,
                developer: item((row.developer_id, row.developer_name)),
                dev_time_min: row.dev_time_min,
                filter: row.filter_id.zip(row.filter_name).map(item),
                subject: row.subject,
                notes: row.notes,
                source: row.source,
                counts_against_stock: row.counts_against_stock,
                loaded_on: row.loaded_on,
                year: row.dev_date.year(),
                month: row.dev_date.month(),
                film_type: row.film_type,
                box_iso: row.box_iso,
                stops_vs_box: format_stops(stops_vs_box(row.ei, row.box_iso)),
            }
        })
    };
}

fn missing() -> AppError {
    AppError::NotFound("No such roll.".into())
}

pub async fn get(db: impl PgExecutor<'_>, id: Uuid) -> Result<Roll> {
    rolls!("WHERE r.id = $1", id).fetch_optional(db).await?.ok_or_else(missing)
}

#[derive(Debug, Default)]
pub struct Filter {
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub film_id: Option<Uuid>,
    pub camera_id: Option<Uuid>,
    pub developer_id: Option<Uuid>,
    pub source: Option<Source>,
    /// Text in the subject or the notes.
    pub text: Option<String>,
}

/// Newest first.
pub async fn list(pool: &PgPool, filter: &Filter, slice: &Slice) -> Result<Page<Roll>> {
    let (limit, offset) = (slice.limit.get(), slice.offset.get());
    let text = filter.text.as_deref().map(str::trim).filter(|text| !text.is_empty()).map(like);
    let total = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM rolls
           WHERE ($1::date IS NULL OR dev_date >= $1) AND ($2::date IS NULL OR dev_date <= $2)
             AND ($3::uuid IS NULL OR film_id = $3) AND ($4::uuid IS NULL OR camera_id = $4)
             AND ($5::uuid IS NULL OR developer_id = $5) AND ($6::varchar IS NULL OR source = $6)
             AND ($7::text IS NULL OR subject ILIKE $7 OR notes ILIKE $7)"#,
        filter.from,
        filter.to,
        filter.film_id,
        filter.camera_id,
        filter.developer_id,
        filter.source as Option<Source>,
        text,
    )
    .fetch_one(pool)
    .await?;
    let items = rolls!(
        "WHERE ($1::date IS NULL OR r.dev_date >= $1) AND ($2::date IS NULL OR r.dev_date <= $2)
           AND ($3::uuid IS NULL OR r.film_id = $3) AND ($4::uuid IS NULL OR r.camera_id = $4)
           AND ($5::uuid IS NULL OR r.developer_id = $5) AND ($6::varchar IS NULL OR r.source = $6)
           AND ($7::text IS NULL OR r.subject ILIKE $7 OR r.notes ILIKE $7)
         ORDER BY r.dev_date DESC, r.created_at DESC, r.id
         LIMIT $8 OFFSET $9",
        filter.from,
        filter.to,
        filter.film_id,
        filter.camera_id,
        filter.developer_id,
        filter.source as Option<Source>,
        text,
        i64::from(limit),
        i64::from(offset),
    )
    .fetch_all(pool)
    .await?;
    Ok(Page { items, total, limit, offset })
}

/// A pattern that finds `text` anywhere, with `%` and `_` meaning themselves.
fn like(text: &str) -> String {
    let text = text.replace('\\', r"\\").replace('%', r"\%").replace('_', r"\_");
    format!("%{text}%")
}

/// The camera's latest roll, which the log form starts from.
pub async fn last_of(pool: &PgPool, camera_id: Uuid) -> Result<Roll> {
    let missing = |message: &str| AppError::NotFound(message.into());
    let camera = sqlx::query_scalar!("SELECT id FROM cameras WHERE id = $1", camera_id);
    camera.fetch_optional(pool).await?.ok_or_else(|| missing("No such camera."))?;
    rolls!(
        "WHERE r.camera_id = $1 ORDER BY r.dev_date DESC, r.created_at DESC, r.id LIMIT 1",
        camera_id
    )
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| missing("No rolls logged for this camera yet."))
}

/// Lenses in order, the main one first; none if there is nothing to say.
#[derive(Debug, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(try_from = "Vec<Uuid>")]
#[schemars(extend("maxItems" = 10, "uniqueItems" = true))]
pub struct Lenses(Vec<Uuid>);

impl TryFrom<Vec<Uuid>> for Lenses {
    type Error = &'static str;

    fn try_from(ids: Vec<Uuid>) -> Result<Self, Self::Error> {
        if ids.len() > 10 {
            return Err("List should have at most 10 items");
        }
        if ids.iter().collect::<BTreeSet<_>>().len() != ids.len() {
            return Err("a lens is listed twice");
        }
        Ok(Self(ids))
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NewRoll {
    pub dev_date: Day,
    pub camera_id: Uuid,
    #[serde(default)]
    pub lens_ids: Lenses,
    pub format_id: Uuid,
    pub film_id: Uuid,
    pub ei: Ei,
    pub developer_id: Uuid,
    #[serde(default)]
    pub dev_time_min: Option<DevTime>,
    #[serde(default)]
    pub filter_id: Option<Uuid>,
    #[serde(default)]
    pub subject: Option<Notes>,
    #[serde(default)]
    pub notes: Option<Notes>,
    #[serde(default)]
    pub source: Source,
    #[serde(default = "Flag::yes")]
    pub counts_against_stock: Flag,
    /// The loaded roll this was. It decides `loaded_on` and `counts_against_stock`.
    #[serde(default)]
    pub loaded_roll_id: Option<Uuid>,
}

/// Only the fields sent change; `null` clears those that can be empty. `lens_ids` replaces the
/// whole list.
#[derive(Debug, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RollChange {
    #[serde(default, deserialize_with = "not_null")]
    pub dev_date: Option<Day>,
    #[serde(default, deserialize_with = "not_null")]
    pub camera_id: Option<Uuid>,
    #[serde(default, deserialize_with = "not_null")]
    pub lens_ids: Option<Lenses>,
    #[serde(default, deserialize_with = "not_null")]
    pub format_id: Option<Uuid>,
    #[serde(default, deserialize_with = "not_null")]
    pub film_id: Option<Uuid>,
    #[serde(default, deserialize_with = "not_null")]
    pub ei: Option<Ei>,
    #[serde(default, deserialize_with = "not_null")]
    pub developer_id: Option<Uuid>,
    #[serde(default)]
    pub dev_time_min: Patch<DevTime>,
    #[serde(default)]
    pub filter_id: Patch<Uuid>,
    #[serde(default)]
    pub subject: Patch<Notes>,
    #[serde(default)]
    pub notes: Patch<Notes>,
    #[serde(default, deserialize_with = "not_null")]
    pub source: Option<Source>,
    #[serde(default, deserialize_with = "not_null")]
    pub counts_against_stock: Option<Flag>,
}

impl Check for NewRoll {}
impl Check for RollChange {}

/// A roll as it is stored.
struct Row {
    id: Uuid,
    dev_date: NaiveDate,
    camera_id: Uuid,
    lens_ids: Vec<Uuid>,
    format_id: Uuid,
    film_id: Uuid,
    ei: Decimal,
    developer_id: Uuid,
    dev_time_min: Option<Decimal>,
    filter_id: Option<Uuid>,
    subject: Option<String>,
    notes: Option<String>,
    source: Source,
    counts_against_stock: bool,
    loaded_on: Option<NaiveDate>,
}

impl Row {
    /// What it takes from stock.
    fn uses(&self) -> Option<Pair> {
        self.counts_against_stock.then_some((self.film_id, self.format_id))
    }

    fn items(&self) -> Vec<(RefKind, Uuid)> {
        let mut items = vec![
            (RefKind::Cameras, self.camera_id),
            (RefKind::Formats, self.format_id),
            (RefKind::Films, self.film_id),
            (RefKind::Developers, self.developer_id),
        ];
        items.extend(self.filter_id.map(|id| (RefKind::Filters, id)));
        items.extend(self.lens_ids.iter().map(|&id| (RefKind::Lenses, id)));
        items
    }
}

/// Everything chosen must exist and not be archived, except what was there before (`kept`). A
/// lens archived since the roll was `loaded` may well have shot it.
pub(super) async fn check_items(
    db: &mut PgConnection,
    chosen: &[(RefKind, Uuid)],
    kept: &[(RefKind, Uuid)],
    loaded: Option<NaiveDate>,
) -> Result<()> {
    for &(kind, id) in chosen.iter().filter(|item| !kept.contains(item)) {
        let what = kind.singular();
        let Some((name, archived_at)) = reference::find(db, kind, id).await? else {
            return Err(AppError::Rejected(format!("Unknown {what}.")));
        };
        let Some(archived_at) = archived_at else { continue };
        let since = loaded.is_some_and(|day| archived_at.date_naive() >= day);
        if !(kind == RefKind::Lenses && since) {
            return Err(AppError::Rejected(format!("The {what} '{name}' is archived.")));
        }
    }
    Ok(())
}

/// The roll, locked until the transaction ends.
async fn load(db: &mut PgConnection, id: Uuid) -> Result<Row> {
    // Its lenses are read once the lock is held. In one query, they would be as they were before
    // it had to wait, and another edit's lenses would be lost.
    sqlx::query!("SELECT id FROM rolls WHERE id = $1 FOR UPDATE", id)
        .fetch_optional(&mut *db)
        .await?
        .ok_or_else(missing)?;
    let row = sqlx::query_as!(
        Row,
        r#"SELECT id, dev_date, camera_id, format_id, film_id, ei, developer_id, dev_time_min,
                  filter_id, subject, notes, source AS "source: _", counts_against_stock, loaded_on,
                  ARRAY(SELECT lens_id FROM roll_lenses WHERE roll_id = rolls.id ORDER BY position)
                      AS "lens_ids!"
           FROM rolls WHERE id = $1"#,
        id,
    );
    Ok(row.fetch_one(db).await?)
}

/// Adds or replaces the roll and its lenses.
async fn store(db: &mut PgConnection, who: &Principal, row: &Row) -> Result<()> {
    sqlx::query!(
        "INSERT INTO rolls (id, dev_date, camera_id, format_id, film_id, ei, developer_id,
                            dev_time_min, filter_id, subject, notes, source, counts_against_stock,
                            loaded_on, created_by, updated_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $15)
         ON CONFLICT (id) DO UPDATE SET
             dev_date = excluded.dev_date, camera_id = excluded.camera_id,
             format_id = excluded.format_id, film_id = excluded.film_id, ei = excluded.ei,
             developer_id = excluded.developer_id, dev_time_min = excluded.dev_time_min,
             filter_id = excluded.filter_id, subject = excluded.subject, notes = excluded.notes,
             source = excluded.source, counts_against_stock = excluded.counts_against_stock,
             updated_by = excluded.updated_by, updated_at = now()",
        row.id,
        row.dev_date,
        row.camera_id,
        row.format_id,
        row.film_id,
        row.ei,
        row.developer_id,
        row.dev_time_min,
        row.filter_id,
        row.subject,
        row.notes,
        row.source as Source,
        row.counts_against_stock,
        row.loaded_on,
        who.user_id,
    )
    .execute(&mut *db)
    .await?;
    sqlx::query!("DELETE FROM roll_lenses WHERE roll_id = $1", row.id).execute(&mut *db).await?;
    sqlx::query!(
        "INSERT INTO roll_lenses (roll_id, lens_id, position)
         SELECT $1, lens.id, lens.n - 1 FROM unnest($2::uuid[]) WITH ORDINALITY AS lens (id, n)",
        row.id,
        &row.lens_ids,
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Logs a developed roll. If it was loaded it has already left stock, so it takes the loaded
/// roll's place, all in one transaction.
pub async fn create(pool: &PgPool, who: &Principal, new: NewRoll) -> Result<Roll> {
    let mut tx = pool.begin().await?;
    let loaded = match new.loaded_roll_id {
        Some(id) => Some(loaded::load(&mut tx, id).await?),
        None => None,
    };
    let row = Row {
        id: Uuid::new_v4(),
        dev_date: new.dev_date.get(),
        camera_id: new.camera_id,
        lens_ids: new.lens_ids.0,
        format_id: new.format_id,
        film_id: new.film_id,
        ei: new.ei.get(),
        developer_id: new.developer_id,
        dev_time_min: new.dev_time_min.map(Exact::get),
        filter_id: new.filter_id,
        subject: new.subject.map(Text::into_string),
        notes: new.notes.map(Text::into_string),
        source: new.source,
        counts_against_stock: loaded
            .as_ref()
            .map_or(new.counts_against_stock.0, |loaded| loaded.counts_against_stock),
        loaded_on: loaded.as_ref().map(|loaded| loaded.loaded_on),
    };
    let kept = loaded.as_ref().map(loaded::Row::items).unwrap_or_default();
    check_items(&mut tx, &row.items(), &kept, row.loaded_on).await?;

    let (was, now) = (loaded.as_ref().and_then(loaded::Row::uses), row.uses());
    let before = stock::lock_pairs(&mut tx, &was.into_iter().chain(now).collect()).await?;
    if let Some(loaded) = &loaded {
        loaded::remove_row(&mut tx, loaded.id).await?;
    }
    store(&mut tx, who, &row).await?;
    stock::assert_non_negative(&mut tx, &stock::taken(was, now), &before).await?;
    let saved = get(&mut *tx, row.id).await?;
    tx.commit().await?;
    Ok(saved)
}

pub async fn update(pool: &PgPool, who: &Principal, id: Uuid, change: RollChange) -> Result<Roll> {
    let mut tx = pool.begin().await?;
    let mut row = load(&mut tx, id).await?;
    let (kept, was) = (row.items(), row.uses());
    row.dev_date = change.dev_date.map_or(row.dev_date, Day::get);
    row.camera_id = change.camera_id.unwrap_or(row.camera_id);
    row.lens_ids = change.lens_ids.map_or(row.lens_ids, |lenses| lenses.0);
    row.format_id = change.format_id.unwrap_or(row.format_id);
    row.film_id = change.film_id.unwrap_or(row.film_id);
    row.ei = change.ei.map_or(row.ei, Exact::get);
    row.developer_id = change.developer_id.unwrap_or(row.developer_id);
    row.source = change.source.unwrap_or(row.source);
    row.counts_against_stock =
        change.counts_against_stock.map_or(row.counts_against_stock, |f| f.0);
    change.dev_time_min.map(Exact::get).apply(&mut row.dev_time_min);
    change.filter_id.apply(&mut row.filter_id);
    change.subject.map(Text::into_string).apply(&mut row.subject);
    change.notes.map(Text::into_string).apply(&mut row.notes);
    check_items(&mut tx, &row.items(), &kept, None).await?;

    let now = row.uses();
    let before = stock::lock_pairs(&mut tx, &was.into_iter().chain(now).collect()).await?;
    store(&mut tx, who, &row).await?;
    stock::assert_non_negative(&mut tx, &stock::taken(was, now), &before).await?;
    let saved = get(&mut *tx, id).await?;
    tx.commit().await?;
    Ok(saved)
}

pub async fn delete(pool: &PgPool, id: Uuid) -> Result<()> {
    let deleted = sqlx::query!("DELETE FROM rolls WHERE id = $1", id).execute(pool).await?;
    if deleted.rows_affected() == 0 { Err(missing()) } else { Ok(()) }
}
