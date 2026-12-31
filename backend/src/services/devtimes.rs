//! How long each film was developed for, by film, EI and developer, beside a reference time typed
//! in by hand.

use std::collections::BTreeMap;

use chrono::NaiveDate;
use rust_decimal::Decimal;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgExecutor, PgPool};
use uuid::Uuid;

use super::{
    reference::{self, FilmRef, FilmType, ItemRef, RefKind},
    rolls::{DevTime, Ei, Notes},
};
use crate::{
    auth::principal::Principal,
    domain::input::{Exact, Patch, Text, not_null},
    error::{AppError, Result},
    extract::Check,
};

#[derive(Debug, Serialize, JsonSchema)]
pub struct Reference {
    pub id: Uuid,
    pub film: FilmRef,
    #[schemars(with = "f64")]
    pub ei: Decimal,
    pub developer: ItemRef,
    #[schemars(with = "f64")]
    pub minutes: Decimal,
    pub notes: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Entry {
    pub roll_id: Uuid,
    pub dev_date: NaiveDate,
    #[schemars(with = "f64")]
    pub minutes: Decimal,
}

/// Everything known about one film at one EI in one developer.
#[derive(Debug, Serialize, JsonSchema)]
pub struct Group {
    pub film: FilmRef,
    #[schemars(with = "f64")]
    pub ei: Decimal,
    pub developer: ItemRef,
    /// What was logged, newest first.
    pub entries: Vec<Entry>,
    pub reference: Option<Reference>,
}

#[derive(Debug, Default)]
pub struct Filter {
    pub film_id: Option<Uuid>,
    pub ei: Option<Ei>,
    pub developer_id: Option<Uuid>,
}

/// References with their film and developer; the text is the rest of the query.
macro_rules! references {
    ($rest:literal $(, $value:expr)* $(,)?) => {
        sqlx::query!(
            r#"SELECT r.id, r.film_id, f.name AS film_name, f.type AS "film_type: FilmType", r.ei,
                      r.developer_id, d.name AS developer_name, r.minutes, r.notes
               FROM dev_time_refs r
               JOIN films f ON f.id = r.film_id
               JOIN developers d ON d.id = r.developer_id "# + $rest
            $(, $value)*
        )
        .map(|row| Reference {
            id: row.id,
            film: FilmRef { id: row.film_id, name: row.film_name, r#type: row.film_type },
            ei: row.ei,
            developer: ItemRef { id: row.developer_id, name: row.developer_name },
            minutes: row.minutes,
            notes: row.notes,
        })
    };
}

/// By film, EI and developer. The name as it is written tells apart what differs only in case.
type Key = (String, String, Decimal, String);

fn key(film: &FilmRef, ei: Decimal, developer: &ItemRef) -> Key {
    (film.name.to_lowercase(), film.name.clone(), ei, developer.name.clone())
}

fn group(
    groups: &mut BTreeMap<Key, Group>,
    film: FilmRef,
    ei: Decimal,
    developer: ItemRef,
) -> &mut Group {
    let key = key(&film, ei, &developer);
    let new = || Group { film, ei, developer, entries: Vec::new(), reference: None };
    groups.entry(key).or_insert_with(new)
}

/// Rolls without a time are left out; a reference without rolls is not.
pub async fn grouped(pool: &PgPool, filter: &Filter) -> Result<Vec<Group>> {
    let ei = filter.ei.map(Exact::get);
    let rolls = sqlx::query!(
        r#"SELECT r.id, r.dev_date, r.dev_time_min AS "minutes!", r.film_id, f.name AS film_name,
                  f.type AS "film_type: FilmType", r.ei, r.developer_id, d.name AS developer_name
           FROM rolls r
           JOIN films f ON f.id = r.film_id
           JOIN developers d ON d.id = r.developer_id
           WHERE r.dev_time_min IS NOT NULL AND ($1::uuid IS NULL OR r.film_id = $1)
             AND ($2::numeric IS NULL OR r.ei = $2) AND ($3::uuid IS NULL OR r.developer_id = $3)
           ORDER BY r.dev_date DESC, r.created_at DESC, r.id"#,
        filter.film_id,
        ei,
        filter.developer_id,
    );
    let references = references!(
        "WHERE ($1::uuid IS NULL OR r.film_id = $1) AND ($2::numeric IS NULL OR r.ei = $2)
           AND ($3::uuid IS NULL OR r.developer_id = $3)",
        filter.film_id,
        ei,
        filter.developer_id,
    );
    let mut groups: BTreeMap<Key, Group> = BTreeMap::new();
    for row in rolls.fetch_all(pool).await? {
        let film = FilmRef { id: row.film_id, name: row.film_name, r#type: row.film_type };
        let developer = ItemRef { id: row.developer_id, name: row.developer_name };
        let entry = Entry { roll_id: row.id, dev_date: row.dev_date, minutes: row.minutes };
        group(&mut groups, film, row.ei, developer).entries.push(entry);
    }
    for reference in references.fetch_all(pool).await? {
        let (film, developer) = (reference.film.clone(), reference.developer.clone());
        let group = group(&mut groups, film, reference.ei, developer);
        group.reference = Some(reference);
    }
    Ok(groups.into_values().collect())
}

pub async fn list(pool: &PgPool) -> Result<Vec<Reference>> {
    let mut references = references!("").fetch_all(pool).await?;
    references.sort_by_cached_key(|r| key(&r.film, r.ei, &r.developer));
    Ok(references)
}

fn missing() -> AppError {
    AppError::NotFound("No such reference time.".into())
}

async fn get(db: impl PgExecutor<'_>, id: Uuid) -> Result<Reference> {
    references!("WHERE r.id = $1", id).fetch_optional(db).await?.ok_or_else(missing)
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NewReference {
    pub film_id: Uuid,
    pub ei: Ei,
    pub developer_id: Uuid,
    pub minutes: DevTime,
    #[serde(default)]
    pub notes: Option<Notes>,
}

/// Only the fields sent change; `null` clears the notes.
#[derive(Debug, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReferenceChange {
    #[serde(default, deserialize_with = "not_null")]
    pub film_id: Option<Uuid>,
    #[serde(default, deserialize_with = "not_null")]
    pub ei: Option<Ei>,
    #[serde(default, deserialize_with = "not_null")]
    pub developer_id: Option<Uuid>,
    #[serde(default, deserialize_with = "not_null")]
    pub minutes: Option<DevTime>,
    #[serde(default)]
    pub notes: Patch<Notes>,
}

impl Check for NewReference {}
impl Check for ReferenceChange {}

/// A reference as it is stored.
struct Row {
    id: Uuid,
    film_id: Uuid,
    ei: Decimal,
    developer_id: Uuid,
    minutes: Decimal,
    notes: Option<String>,
}

/// Adds or replaces the reference.
async fn store(db: &mut PgConnection, who: &Principal, row: &Row) -> Result<Reference> {
    reference::require(db, RefKind::Films, row.film_id).await?;
    reference::require(db, RefKind::Developers, row.developer_id).await?;
    sqlx::query!(
        "INSERT INTO dev_time_refs (id, film_id, ei, developer_id, minutes, notes, created_by,
                                    updated_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $7)
         ON CONFLICT (id) DO UPDATE SET
             film_id = excluded.film_id, ei = excluded.ei, developer_id = excluded.developer_id,
             minutes = excluded.minutes, notes = excluded.notes, updated_by = excluded.updated_by,
             updated_at = now()",
        row.id,
        row.film_id,
        row.ei,
        row.developer_id,
        row.minutes,
        row.notes,
        who.user_id,
    )
    .execute(&mut *db)
    .await
    .map_err(|error| {
        let taken = "A reference time for that film, EI and developer already exists.";
        AppError::conflict_if_taken(error, || taken.into())
    })?;
    get(db, row.id).await
}

pub async fn create(pool: &PgPool, who: &Principal, new: NewReference) -> Result<Reference> {
    let row = Row {
        id: Uuid::new_v4(),
        film_id: new.film_id,
        ei: new.ei.get(),
        developer_id: new.developer_id,
        minutes: new.minutes.get(),
        notes: new.notes.map(Text::into_string),
    };
    let mut tx = pool.begin().await?;
    let saved = store(&mut tx, who, &row).await?;
    tx.commit().await?;
    Ok(saved)
}

pub async fn update(
    pool: &PgPool,
    who: &Principal,
    id: Uuid,
    change: ReferenceChange,
) -> Result<Reference> {
    let mut tx = pool.begin().await?;
    let row = sqlx::query_as!(
        Row,
        "SELECT id, film_id, ei, developer_id, minutes, notes FROM dev_time_refs
         WHERE id = $1 FOR UPDATE",
        id,
    );
    let mut row = row.fetch_optional(&mut *tx).await?.ok_or_else(missing)?;
    row.film_id = change.film_id.unwrap_or(row.film_id);
    row.ei = change.ei.map_or(row.ei, Exact::get);
    row.developer_id = change.developer_id.unwrap_or(row.developer_id);
    row.minutes = change.minutes.map_or(row.minutes, Exact::get);
    change.notes.map(Text::into_string).apply(&mut row.notes);
    let saved = store(&mut tx, who, &row).await?;
    tx.commit().await?;
    Ok(saved)
}

pub async fn delete(pool: &PgPool, id: Uuid) -> Result<()> {
    let deleted = sqlx::query!("DELETE FROM dev_time_refs WHERE id = $1", id).execute(pool).await?;
    if deleted.rows_affected() == 0 { Err(missing()) } else { Ok(()) }
}
