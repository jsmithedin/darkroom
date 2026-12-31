//! Bulk film: a long spool that cassettes are loaded from. What is left of it is worked out from
//! the loads, never stored.

use chrono::{DateTime, NaiveDate, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool, error::DatabaseError};
use uuid::Uuid;

use super::reference::{FilmRef, FilmType};
use crate::{
    auth::principal::Principal,
    domain::{
        input::{Flag, Int, Name, Patch, Text, not_null},
        units::{Spool, bulk_derived},
    },
    error::{AppError, Result},
    extract::Check,
};

type Label = Name<100>;
type Length = Int<1, 1_000_000>;
type Used = Int<0, 1_000_000>;
type Pence = Int<0, 100_000_000>;

#[derive(Debug, Serialize, JsonSchema)]
pub struct BulkRoll {
    pub id: Uuid,
    pub label: String,
    pub film: FilmRef,
    pub length_mm: i32,
    pub cost_pence: Option<i32>,
    pub supplier: Option<String>,
    pub bought_on: Option<NaiveDate>,
    pub used_before_mm: i32,
    pub finished: bool,
    pub notes: Option<String>,
    pub created_at: DateTime<Utc>,
    pub cassettes_loaded: i64,
    pub used_mm: i64,
    pub left_mm: i64,
    pub exposures_left: i64,
    pub cost_per_36_pence: Option<i64>,
}

/// Spools with their figures; the text is the rest of the query.
macro_rules! spools {
    ($rest:literal $(, $value:expr)* $(,)?) => {
        sqlx::query!(
            r#"SELECT b.id, b.label, b.film_id, f.name AS film_name,
                      f.type AS "film_type: FilmType", b.length_mm, b.cost_pence, b.supplier,
                      b.bought_on, b.used_before_mm, b.finished, b.notes, b.created_at,
                      s.leader_mm, s.frame_pitch_mm,
                      loads.rolls AS "cassettes_loaded!", loads.metres_mm AS "loaded_mm!"
               FROM bulk_rolls b
               JOIN films f ON f.id = b.film_id
               CROSS JOIN settings s
               CROSS JOIN LATERAL (
                   SELECT coalesce(sum(m.rolls), 0) AS rolls,
                          coalesce(sum(m.metres_mm), 0) AS metres_mm
                   FROM stock_movements m WHERE m.kind = 'bulk_load' AND m.bulk_roll_id = b.id
               ) loads "# + $rest
            $(, $value)*
        )
        .map(|row| {
            let spool = Spool {
                length_mm: row.length_mm,
                cost_pence: row.cost_pence,
                used_before_mm: row.used_before_mm,
            };
            let now = bulk_derived(spool, row.loaded_mm, row.leader_mm, row.frame_pitch_mm);
            BulkRoll {
                id: row.id,
                label: row.label,
                film: FilmRef { id: row.film_id, name: row.film_name, r#type: row.film_type },
                length_mm: row.length_mm,
                cost_pence: row.cost_pence,
                supplier: row.supplier,
                bought_on: row.bought_on,
                used_before_mm: row.used_before_mm,
                finished: row.finished,
                notes: row.notes,
                created_at: row.created_at,
                cassettes_loaded: row.cassettes_loaded,
                used_mm: now.used_mm,
                left_mm: now.left_mm,
                exposures_left: now.exposures_left,
                cost_per_36_pence: now.cost_per_36_pence,
            }
        })
    };
}

/// Every spool, the unfinished ones first.
pub async fn list(pool: &PgPool, include_finished: bool) -> Result<Vec<BulkRoll>> {
    let spools =
        spools!("WHERE $1 OR NOT b.finished ORDER BY b.finished, b.label", include_finished);
    Ok(spools.fetch_all(pool).await?)
}

pub async fn get(pool: &PgPool, id: Uuid) -> Result<BulkRoll> {
    spools!("WHERE b.id = $1", id).fetch_optional(pool).await?.ok_or_else(missing)
}

fn missing() -> AppError {
    AppError::NotFound("No such bulk roll.".into())
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NewBulkRoll {
    pub label: Label,
    pub film_id: Uuid,
    pub length_mm: Length,
    #[serde(default)]
    pub cost_pence: Option<Pence>,
    #[serde(default)]
    pub supplier: Option<Text<2000>>,
    #[serde(default)]
    pub bought_on: Option<NaiveDate>,
    /// Film used before tracking began.
    #[serde(default)]
    pub used_before_mm: Used,
    #[serde(default)]
    pub finished: Flag,
    #[serde(default)]
    pub notes: Option<Text<2000>>,
}

/// Only the fields sent change; `null` clears those that can be empty.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BulkRollChange {
    #[serde(default, deserialize_with = "not_null")]
    label: Option<Label>,
    #[serde(default, deserialize_with = "not_null")]
    film_id: Option<Uuid>,
    #[serde(default, deserialize_with = "not_null")]
    length_mm: Option<Length>,
    #[serde(default)]
    cost_pence: Patch<Pence>,
    #[serde(default)]
    supplier: Patch<Text<2000>>,
    #[serde(default)]
    bought_on: Patch<NaiveDate>,
    #[serde(default, deserialize_with = "not_null")]
    used_before_mm: Option<Used>,
    #[serde(default, deserialize_with = "not_null")]
    finished: Option<Flag>,
    #[serde(default)]
    notes: Patch<Text<2000>>,
}

impl Check for NewBulkRoll {}
impl Check for BulkRollChange {}

/// A spool as it is stored.
struct Row {
    id: Uuid,
    label: String,
    film_id: Uuid,
    length_mm: i32,
    cost_pence: Option<i32>,
    supplier: Option<String>,
    bought_on: Option<NaiveDate>,
    used_before_mm: i32,
    finished: bool,
    notes: Option<String>,
}

/// The spool, locked until the transaction ends, so that nothing is loaded from it meanwhile.
async fn load(db: &mut PgConnection, id: Uuid) -> Result<Row> {
    let row = sqlx::query_as!(
        Row,
        "SELECT id, label, film_id, length_mm, cost_pence, supplier, bought_on, used_before_mm,
                finished, notes
         FROM bulk_rolls WHERE id = $1 FOR UPDATE",
        id,
    );
    row.fetch_optional(db).await?.ok_or_else(missing)
}

async fn loads(db: &mut PgConnection, id: Uuid) -> Result<i64> {
    let loads = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM stock_movements
           WHERE kind = 'bulk_load' AND bulk_roll_id = $1"#,
        id,
    );
    Ok(loads.fetch_one(db).await?)
}

async fn require_film(db: &mut PgConnection, id: Uuid) -> Result<()> {
    let film = sqlx::query_scalar!("SELECT id FROM films WHERE id = $1", id);
    let film = film.fetch_optional(db).await?;
    film.map(|_| ()).ok_or(AppError::Rejected("Unknown film.".into()))
}

/// Adds or replaces the spool.
async fn store(db: &mut PgConnection, who: &Principal, row: &Row) -> Result<()> {
    sqlx::query!(
        "INSERT INTO bulk_rolls (id, label, film_id, length_mm, cost_pence, supplier, bought_on,
                                 used_before_mm, finished, notes, created_by, updated_by)
         VALUES ($1, $2::citext, $3, $4, $5, $6, $7, $8, $9, $10, $11, $11)
         ON CONFLICT (id) DO UPDATE SET
             label = excluded.label, film_id = excluded.film_id, length_mm = excluded.length_mm,
             cost_pence = excluded.cost_pence, supplier = excluded.supplier,
             bought_on = excluded.bought_on, used_before_mm = excluded.used_before_mm,
             finished = excluded.finished, notes = excluded.notes,
             updated_by = excluded.updated_by, updated_at = now()",
        row.id,
        &row.label as _,
        row.film_id,
        row.length_mm,
        row.cost_pence,
        row.supplier,
        row.bought_on,
        row.used_before_mm,
        row.finished,
        row.notes,
        who.user_id,
    )
    .execute(db)
    .await
    .map_err(|error| {
        if error.as_database_error().is_some_and(DatabaseError::is_unique_violation) {
            let message = format!("A bulk roll labelled '{}' already exists.", row.label);
            return AppError::Conflict(message);
        }
        error.into()
    })?;
    Ok(())
}

pub async fn create(pool: &PgPool, who: &Principal, new: NewBulkRoll) -> Result<BulkRoll> {
    let row = Row {
        id: Uuid::new_v4(),
        label: new.label.into_string(),
        film_id: new.film_id,
        length_mm: new.length_mm.get(),
        cost_pence: new.cost_pence.map(Int::get),
        supplier: new.supplier.map(Text::into_string),
        bought_on: new.bought_on,
        used_before_mm: new.used_before_mm.get(),
        finished: new.finished.0,
        notes: new.notes.map(Text::into_string),
    };
    let mut tx = pool.begin().await?;
    require_film(&mut tx, row.film_id).await?;
    store(&mut tx, who, &row).await?;
    tx.commit().await?;
    get(pool, row.id).await
}

pub async fn update(
    pool: &PgPool,
    who: &Principal,
    id: Uuid,
    change: BulkRollChange,
) -> Result<BulkRoll> {
    let mut tx = pool.begin().await?;
    let mut row = load(&mut tx, id).await?;
    if let Some(film_id) = change.film_id.filter(|film_id| *film_id != row.film_id) {
        require_film(&mut tx, film_id).await?;
        if loads(&mut tx, id).await? > 0 {
            let message = "The film cannot change once cassettes have been loaded from this spool.";
            return Err(AppError::Conflict(message.into()));
        }
        row.film_id = film_id;
    }
    row.label = change.label.map_or(row.label, Name::into_string);
    row.length_mm = change.length_mm.map_or(row.length_mm, Int::get);
    row.used_before_mm = change.used_before_mm.map_or(row.used_before_mm, Int::get);
    row.finished = change.finished.map_or(row.finished, |flag| flag.0);
    change.cost_pence.map(Int::get).apply(&mut row.cost_pence);
    change.supplier.map(Text::into_string).apply(&mut row.supplier);
    change.bought_on.apply(&mut row.bought_on);
    change.notes.map(Text::into_string).apply(&mut row.notes);
    store(&mut tx, who, &row).await?;
    tx.commit().await?;
    get(pool, id).await
}

pub async fn delete(pool: &PgPool, id: Uuid) -> Result<()> {
    let mut tx = pool.begin().await?;
    let row = load(&mut tx, id).await?;
    let loads = loads(&mut tx, id).await?;
    if loads > 0 {
        return Err(AppError::Conflict(format!(
            "'{}' has {loads} cassette load(s) recorded against it. \
             Mark it finished instead, or delete those loads first.",
            row.label
        )));
    }
    sqlx::query!("DELETE FROM bulk_rolls WHERE id = $1", id).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(())
}
