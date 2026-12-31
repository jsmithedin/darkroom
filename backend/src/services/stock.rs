//! Film in the freezer. Stock is never stored: it is what the movements add, less the rolls shot,
//! as the `stock_levels` view works out.
//!
//! Any write that can lower stock follows one order, all in one transaction: lock the pairs with
//! [`lock_pairs`], write, check with [`assert_non_negative`], commit. If it also locks a row of
//! `loaded_rolls` or `stock_movements`, that comes first, or two writers could wait for each other
//! for ever.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, NaiveDate, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize, de, de::DeserializeOwned};
use serde_json::{Map, Value};
use sqlx::{PgConnection, PgPool, Postgres, Transaction, error::DatabaseError};
use uuid::Uuid;

use super::{
    reference::{FilmRef, FilmType, ItemRef},
    settings,
};
use crate::{
    auth::principal::Principal,
    domain::{
        input::{Int, Patch, Text, not_null},
        page::{Page, Slice},
        units::cassette_mm,
    },
    error::{AppError, ChangedRow, Result, Shortfall},
    extract::Check,
};

/// A film and a format.
pub type Pair = (Uuid, Uuid);
type Notes = Text<2000>;
type Supplier = Text<200>;
type Pence = Int<0, 100_000_000>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "varchar", rename_all = "snake_case")]
pub enum Kind {
    Purchase,
    BulkLoad,
    GivenAway,
    Adjustment,
    Opening,
}

impl Kind {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Purchase => "purchase",
            Self::BulkLoad => "bulk_load",
            Self::GivenAway => "given_away",
            Self::Adjustment => "adjustment",
            Self::Opening => "opening",
        }
    }

    /// What can be changed afterwards. A recount's difference was worked out from the stock at the
    /// time, so only its date and notes can.
    fn editable(self) -> &'static [&'static str] {
        match self {
            Self::Purchase => {
                &["cost_pence", "film_id", "format_id", "notes", "occurred_on", "rolls", "supplier"]
            }
            Self::BulkLoad => &["exposures_per_cassette", "notes", "occurred_on", "rolls"],
            Self::GivenAway | Self::Opening => {
                &["film_id", "format_id", "notes", "occurred_on", "rolls"]
            }
            Self::Adjustment => &["notes", "occurred_on"],
        }
    }
}

// Stock.

#[derive(Debug, Serialize, JsonSchema)]
pub struct StockRow {
    pub film: FilmRef,
    pub format: ItemRef,
    pub rolls: i32,
}

/// Rolls of each film and format, by type of film and then name.
pub async fn list(pool: &PgPool, include_zero: bool) -> Result<Vec<StockRow>> {
    let rows = sqlx::query!(
        r#"SELECT f.id AS film_id, f.name AS film_name, f.type AS "film_type: FilmType",
                  t.id AS format_id, t.name AS format_name, s.rolls AS "rolls!"
           FROM stock_levels s JOIN films f ON f.id = s.film_id JOIN formats t ON t.id = s.format_id
           WHERE $1 OR s.rolls <> 0
           ORDER BY f.type, f.name, t.name"#,
        include_zero,
    )
    .map(|row| StockRow {
        film: FilmRef { id: row.film_id, name: row.film_name, r#type: row.film_type },
        format: ItemRef { id: row.format_id, name: row.format_name },
        rolls: row.rolls,
    });
    Ok(rows.fetch_all(pool).await?)
}

async fn level(db: &mut PgConnection, (film_id, format_id): Pair) -> Result<i64> {
    let level = sqlx::query_scalar!(
        "SELECT rolls FROM stock_levels WHERE film_id = $1 AND format_id = $2",
        film_id,
        format_id,
    );
    Ok(level.fetch_optional(db).await?.flatten().map_or(0, i64::from))
}

/// Makes other writers of these pairs wait until this transaction ends, and returns the stock of
/// each before this write. A `BTreeSet` is in order, so two writers cannot wait for each other.
pub async fn lock_pairs(
    tx: &mut Transaction<'_, Postgres>,
    pairs: &BTreeSet<Pair>,
) -> Result<BTreeMap<Pair, i64>> {
    let mut before = BTreeMap::new();
    for &(film_id, format_id) in pairs {
        lock(tx, &format!("stock:{film_id}:{format_id}")).await?;
        before.insert((film_id, format_id), level(tx, (film_id, format_id)).await?);
    }
    Ok(before)
}

async fn lock(tx: &mut Transaction<'_, Postgres>, key: &str) -> Result<()> {
    sqlx::query!("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))", key)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// Refuses the write if it has left any of `pairs` below zero. `before` is what [`lock_pairs`]
/// returned.
pub async fn assert_non_negative(
    tx: &mut Transaction<'_, Postgres>,
    pairs: &BTreeSet<Pair>,
    before: &BTreeMap<Pair, i64>,
) -> Result<()> {
    for &pair in pairs {
        if level(tx, pair).await? >= 0 {
            continue;
        }
        let (film, format) = names(tx, pair).await?;
        let available = before.get(&pair).copied().unwrap_or_default().max(0);
        let short = if available > 0 {
            format!("Only {available} {film} {format} in stock, not enough for this.")
        } else {
            format!("No {film} {format} in stock.")
        };
        let (film_id, format_id) = pair;
        return Err(AppError::InsufficientStock {
            message: format!("{short} Record a purchase or a recount first."),
            shortfall: Box::new(Shortfall { film_id, format_id, film, format, available }),
        });
    }
    Ok(())
}

/// What a roll that used one of `was` and now uses one of `now` newly takes from stock.
pub(super) fn taken(was: Option<Pair>, now: Option<Pair>) -> BTreeSet<Pair> {
    now.filter(|_| now != was).into_iter().collect()
}

async fn names(db: &mut PgConnection, (film_id, format_id): Pair) -> Result<(String, String)> {
    let names = sqlx::query!(
        "SELECT f.name AS film, t.name AS format FROM films f, formats t
         WHERE f.id = $1 AND t.id = $2",
        film_id,
        format_id,
    );
    let names = names.fetch_one(db).await?;
    Ok((names.film, names.format))
}

// Movements.

/// A change to stock. `rolls` is the change itself, so it is negative for film given away.
#[derive(Debug, Serialize, JsonSchema)]
pub struct Movement {
    pub id: Uuid,
    pub kind: Kind,
    pub film: FilmRef,
    pub format: ItemRef,
    pub occurred_on: NaiveDate,
    pub rolls: i32,
    pub notes: Option<String>,
    pub cost_pence: Option<i32>,
    pub supplier: Option<String>,
    pub bulk_roll_id: Option<Uuid>,
    pub exposures_per_cassette: Option<i32>,
    pub metres_mm: Option<i32>,
    pub counted_to: Option<i32>,
    pub created_at: DateTime<Utc>,
}

/// Movements with their film and format; the text is the rest of the query.
macro_rules! movements {
    ($rest:literal $(, $value:expr)* $(,)?) => {
        sqlx::query!(
            r#"SELECT m.id, m.kind AS "kind: Kind", m.film_id, f.name AS film_name,
                      f.type AS "film_type: FilmType", m.format_id, t.name AS format_name,
                      m.occurred_on, m.rolls, m.notes, m.cost_pence, m.supplier, m.bulk_roll_id,
                      m.exposures_per_cassette, m.metres_mm, m.counted_to, m.created_at
               FROM stock_movements m
               JOIN films f ON f.id = m.film_id
               JOIN formats t ON t.id = m.format_id "# + $rest
            $(, $value)*
        )
        .map(|row| Movement {
            id: row.id,
            kind: row.kind,
            film: FilmRef { id: row.film_id, name: row.film_name, r#type: row.film_type },
            format: ItemRef { id: row.format_id, name: row.format_name },
            occurred_on: row.occurred_on,
            rolls: row.rolls,
            notes: row.notes,
            cost_pence: row.cost_pence,
            supplier: row.supplier,
            bulk_roll_id: row.bulk_roll_id,
            exposures_per_cassette: row.exposures_per_cassette,
            metres_mm: row.metres_mm,
            counted_to: row.counted_to,
            created_at: row.created_at,
        })
    };
}

/// The rolls, the money and so on of one movement, as they are stored.
#[derive(Debug)]
pub(super) struct Row {
    pub kind: Kind,
    pub film_id: Uuid,
    pub format_id: Uuid,
    pub occurred_on: NaiveDate,
    pub rolls: i32,
    pub notes: Option<String>,
    pub cost_pence: Option<i32>,
    pub supplier: Option<String>,
    pub bulk_roll_id: Option<Uuid>,
    pub exposures_per_cassette: Option<i32>,
    pub metres_mm: Option<i32>,
    pub counted_to: Option<i32>,
    pub count_batch_id: Option<Uuid>,
}

impl Row {
    /// A movement with nothing but what every kind has.
    pub(super) fn new(
        kind: Kind,
        (film_id, format_id): Pair,
        occurred_on: NaiveDate,
        rolls: i32,
        notes: Option<Notes>,
    ) -> Self {
        Self {
            kind,
            film_id,
            format_id,
            occurred_on,
            rolls,
            notes: notes.map(Text::into_string),
            cost_pence: None,
            supplier: None,
            bulk_roll_id: None,
            exposures_per_cassette: None,
            metres_mm: None,
            counted_to: None,
            count_batch_id: None,
        }
    }

    fn pair(&self) -> Pair {
        (self.film_id, self.format_id)
    }
}

pub(super) async fn insert(db: &mut PgConnection, who: &Principal, row: &Row) -> Result<Movement> {
    let id = sqlx::query_scalar!(
        "INSERT INTO stock_movements (kind, film_id, format_id, occurred_on, rolls, notes,
             cost_pence, supplier, bulk_roll_id, exposures_per_cassette, metres_mm, counted_to,
             count_batch_id, created_by, updated_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $14) RETURNING id",
        row.kind as Kind,
        row.film_id,
        row.format_id,
        row.occurred_on,
        row.rolls,
        row.notes,
        row.cost_pence,
        row.supplier,
        row.bulk_roll_id,
        row.exposures_per_cassette,
        row.metres_mm,
        row.counted_to,
        row.count_batch_id,
        who.user_id,
    )
    .fetch_one(&mut *db)
    .await?;
    Ok(movements!("WHERE m.id = $1", id).fetch_one(db).await?)
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Purchase {
    pub film_id: Uuid,
    pub format_id: Uuid,
    pub occurred_on: NaiveDate,
    pub rolls: Int<1, 10_000>,
    /// The total on the receipt.
    pub cost_pence: Pence,
    #[serde(default)]
    pub supplier: Option<Supplier>,
    #[serde(default)]
    pub notes: Option<Notes>,
}

/// Cassettes loaded from a bulk spool, which decides the film. They are always 35mm.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BulkLoad {
    pub bulk_roll_id: Uuid,
    pub occurred_on: NaiveDate,
    pub rolls: Int<1, 1_000>,
    pub exposures_per_cassette: Int<1, 100>,
    #[serde(default)]
    pub notes: Option<Notes>,
}

/// `rolls` is negative: the change to stock.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GivenAway {
    pub film_id: Uuid,
    pub format_id: Uuid,
    pub occurred_on: NaiveDate,
    pub rolls: Int<-10_000, -1>,
    #[serde(default)]
    pub notes: Option<Notes>,
}

/// Film already there when tracking began.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Opening {
    pub film_id: Uuid,
    pub format_id: Uuid,
    pub occurred_on: NaiveDate,
    pub rolls: Int<1, 10_000>,
    #[serde(default)]
    pub notes: Option<Notes>,
}

#[derive(Debug, JsonSchema)]
#[schemars(tag = "kind", rename_all = "snake_case")]
pub enum NewMovement {
    Purchase(Purchase),
    BulkLoad(BulkLoad),
    GivenAway(GivenAway),
    Opening(Opening),
}

impl Check for NewMovement {}

/// By hand, because serde's own way of choosing by `kind` forgets which field was wrong.
impl<'de> Deserialize<'de> for NewMovement {
    fn deserialize<D: Deserializer<'de>>(input: D) -> Result<Self, D::Error> {
        fn read<T: DeserializeOwned, E: de::Error>(fields: Map<String, Value>) -> Result<T, E> {
            serde_path_to_error::deserialize(Value::Object(fields)).map_err(|error| {
                let field = error.path().to_string();
                let field = if field == "." { String::new() } else { format!("{field}: ") };
                E::custom(format!("{field}{}", error.inner()))
            })
        }
        let mut fields = Map::deserialize(input)?;
        let kind = fields.remove("kind").unwrap_or_default();
        match kind.as_str() {
            Some("purchase") => read(fields).map(Self::Purchase),
            Some("bulk_load") => read(fields).map(Self::BulkLoad),
            Some("given_away") => read(fields).map(Self::GivenAway),
            Some("opening") => read(fields).map(Self::Opening),
            _ => Err(de::Error::custom(
                "kind: Input should be purchase, bulk_load, given_away or opening",
            )),
        }
    }
}

pub async fn record(pool: &PgPool, who: &Principal, new: NewMovement) -> Result<Movement> {
    let mut tx = pool.begin().await?;
    let row = match new {
        NewMovement::Purchase(new) => Row {
            cost_pence: Some(new.cost_pence.get()),
            supplier: new.supplier.map(Text::into_string),
            ..Row::new(
                Kind::Purchase,
                (new.film_id, new.format_id),
                new.occurred_on,
                new.rolls.get(),
                new.notes,
            )
        },
        NewMovement::Opening(new) => Row::new(
            Kind::Opening,
            (new.film_id, new.format_id),
            new.occurred_on,
            new.rolls.get(),
            new.notes,
        ),
        NewMovement::GivenAway(new) => Row::new(
            Kind::GivenAway,
            (new.film_id, new.format_id),
            new.occurred_on,
            new.rolls.get(),
            new.notes,
        ),
        NewMovement::BulkLoad(new) => bulk_load(&mut tx, new).await?,
    };
    require(&mut tx, row.pair()).await?;
    let movement = if row.rolls < 0 {
        let pairs = BTreeSet::from([row.pair()]);
        let before = lock_pairs(&mut tx, &pairs).await?;
        let movement = insert(&mut tx, who, &row).await?;
        assert_non_negative(&mut tx, &pairs, &before).await?;
        movement
    } else {
        insert(&mut tx, who, &row).await?
    };
    tx.commit().await?;
    Ok(movement)
}

/// The film and the format must exist.
async fn require(db: &mut PgConnection, (film_id, format_id): Pair) -> Result<()> {
    let known = sqlx::query!(
        r#"SELECT EXISTS (SELECT 1 FROM films WHERE id = $1) AS "film!",
                  EXISTS (SELECT 1 FROM formats WHERE id = $2) AS "format!""#,
        film_id,
        format_id,
    );
    let known = known.fetch_one(db).await?;
    let unknown = |what| Err(AppError::Rejected(format!("Unknown {what}.")));
    match (known.film, known.format) {
        (false, _) => unknown("film"),
        (_, false) => unknown("format"),
        _ => Ok(()),
    }
}

/// Loading more than the spool holds is allowed: its length is an estimate.
async fn bulk_load(db: &mut PgConnection, new: BulkLoad) -> Result<Row> {
    // The lock keeps the spool's film from changing until the load is saved.
    let film_id = sqlx::query_scalar!(
        "SELECT film_id FROM bulk_rolls WHERE id = $1 FOR SHARE",
        new.bulk_roll_id
    )
    .fetch_optional(&mut *db)
    .await?
    .ok_or(AppError::Rejected("Unknown bulk roll.".into()))?;
    let missing = "There is no 35mm format; bulk film is loaded as 35mm.";
    let format_id = sqlx::query_scalar!("SELECT id FROM formats WHERE name = '35mm'")
        .fetch_optional(&mut *db)
        .await?
        .ok_or(AppError::Rejected(missing.into()))?;
    let (rolls, exposures) = (new.rolls.get(), new.exposures_per_cassette.get());
    let pair = (film_id, format_id);
    Ok(Row {
        bulk_roll_id: Some(new.bulk_roll_id),
        exposures_per_cassette: Some(exposures),
        metres_mm: Some(metres(db, rolls, exposures).await?),
        ..Row::new(Kind::BulkLoad, pair, new.occurred_on, rolls, new.notes)
    })
}

/// Film used by `rolls` cassettes with the settings of this moment. It is stored, so changing the
/// settings later never rewrites it.
async fn metres(db: &mut PgConnection, rolls: i32, exposures: i32) -> Result<i32> {
    let settings = settings::get(db).await?;
    let cassette = cassette_mm(settings.leader_mm, settings.frame_pitch_mm, exposures);
    i32::try_from(i64::from(rolls) * cassette).map_err(AppError::internal)
}

/// Sets stock to a counted figure; the difference is worked out here.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Recount {
    pub film_id: Uuid,
    pub format_id: Uuid,
    pub counted: Int<0, 100_000>,
    pub occurred_on: NaiveDate,
    #[serde(default)]
    pub notes: Option<Notes>,
}

impl Check for Recount {}

pub async fn recount(pool: &PgPool, who: &Principal, new: Recount) -> Result<Movement> {
    let mut tx = pool.begin().await?;
    let pair = (new.film_id, new.format_id);
    require(&mut tx, pair).await?;
    // Locked first, so that the difference is from stock that nobody else is changing.
    let before = lock_pairs(&mut tx, &BTreeSet::from([pair])).await?;
    let counted = new.counted.get();
    let rolls = difference(counted, before.get(&pair))?;
    if rolls == 0 {
        let message = format!("Stock already shows {counted}; nothing to adjust.");
        return Err(AppError::Rejected(message));
    }
    let row = Row::new(Kind::Adjustment, pair, new.occurred_on, rolls, new.notes);
    let movement = insert(&mut tx, who, &Row { counted_to: Some(counted), ..row }).await?;
    tx.commit().await?;
    Ok(movement)
}

fn difference(counted: i32, stock: Option<&i64>) -> Result<i32> {
    let stock = stock.copied().unwrap_or_default();
    i32::try_from(i64::from(counted) - stock).map_err(AppError::internal)
}

// Stocktakes.

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Count {
    film_id: Uuid,
    format_id: Uuid,
    counted: Int<0, 100_000>,
    /// The stock the person saw when they checked this count.
    expected: Int<-100_000, 100_000>,
}

/// Several counts checked together. The client chooses `batch_id` once, so sending the same
/// stocktake again changes nothing.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Stocktake {
    batch_id: Uuid,
    occurred_on: NaiveDate,
    #[serde(default)]
    notes: Option<Notes>,
    #[schemars(length(min = 1, max = 500))]
    counts: Vec<Count>,
}

impl Stocktake {
    fn pairs(&self) -> BTreeSet<Pair> {
        self.counts.iter().map(|count| (count.film_id, count.format_id)).collect()
    }
}

impl Check for Stocktake {
    fn check(&self) -> Result<(), String> {
        if !(1..=500).contains(&self.counts.len()) {
            return Err("counts should have 1 to 500 items".into());
        }
        if self.pairs().len() != self.counts.len() {
            return Err("each film and format can be counted once".into());
        }
        Ok(())
    }
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct StocktakeDone {
    /// This stocktake had been sent before, so nothing was written this time.
    pub replayed: bool,
    pub adjustments: Vec<Movement>,
}

/// Records what differs, all or nothing. If stock has moved since the person looked, it writes
/// nothing and says which rows to check again.
pub async fn stocktake(pool: &PgPool, who: &Principal, new: Stocktake) -> Result<StocktakeDone> {
    let mut tx = pool.begin().await?;
    lock(&mut tx, &format!("stocktake:{}", new.batch_id)).await?;
    let done = async |tx: &mut Transaction<'_, Postgres>| {
        let batch = Some(new.batch_id);
        movements!("WHERE m.count_batch_id = $1 ORDER BY m.film_id, m.format_id", batch)
            .fetch_all(&mut **tx)
            .await
    };
    let adjustments = done(&mut tx).await?;
    if !adjustments.is_empty() {
        return Ok(StocktakeDone { replayed: true, adjustments });
    }
    for pair in new.pairs() {
        require(&mut tx, pair).await?;
    }
    let before = lock_pairs(&mut tx, &new.pairs()).await?;
    let mut rows = Vec::new();
    for count in &new.counts {
        let pair = (count.film_id, count.format_id);
        let expected = i64::from(count.expected.get());
        let current = before.get(&pair).copied().unwrap_or_default();
        if current != expected {
            let (film, format) = names(&mut tx, pair).await?;
            let (film_id, format_id) = pair;
            rows.push(ChangedRow { film_id, format_id, film, format, expected, current });
        }
    }
    if !rows.is_empty() {
        let message = "Stock changed since you reviewed it. Check the flagged rows.".into();
        return Err(AppError::StockChanged { message, rows });
    }
    for count in &new.counts {
        let pair = (count.film_id, count.format_id);
        let counted = count.counted.get();
        let rolls = difference(counted, before.get(&pair))?;
        if rolls != 0 {
            let row = Row::new(Kind::Adjustment, pair, new.occurred_on, rolls, new.notes.clone());
            let (counted_to, count_batch_id) = (Some(counted), Some(new.batch_id));
            insert(&mut tx, who, &Row { counted_to, count_batch_id, ..row }).await?;
        }
    }
    let adjustments = done(&mut tx).await?;
    tx.commit().await?;
    Ok(StocktakeDone { replayed: false, adjustments })
}

// Changing and removing movements.

/// Only the fields sent change, and each kind of movement allows only some of them.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MovementChange {
    #[serde(default, deserialize_with = "not_null")]
    occurred_on: Option<NaiveDate>,
    #[serde(default)]
    notes: Patch<Notes>,
    #[serde(default, deserialize_with = "not_null")]
    film_id: Option<Uuid>,
    #[serde(default, deserialize_with = "not_null")]
    format_id: Option<Uuid>,
    #[serde(default, deserialize_with = "not_null")]
    rolls: Option<Int<-10_000, 10_000>>,
    #[serde(default, deserialize_with = "not_null")]
    cost_pence: Option<Pence>,
    #[serde(default)]
    supplier: Patch<Supplier>,
    #[serde(default, deserialize_with = "not_null")]
    exposures_per_cassette: Option<Int<1, 100>>,
}

impl Check for MovementChange {}

impl MovementChange {
    /// The fields that were sent, in alphabetical order.
    fn sent(&self) -> impl Iterator<Item = &'static str> {
        [
            ("cost_pence", self.cost_pence.is_some()),
            ("exposures_per_cassette", self.exposures_per_cassette.is_some()),
            ("film_id", self.film_id.is_some()),
            ("format_id", self.format_id.is_some()),
            ("notes", !self.notes.is_missing()),
            ("occurred_on", self.occurred_on.is_some()),
            ("rolls", self.rolls.is_some()),
            ("supplier", !self.supplier.is_missing()),
        ]
        .into_iter()
        .filter_map(|(field, sent)| sent.then_some(field))
    }
}

/// The movement, locked until the transaction ends.
async fn load(db: &mut PgConnection, id: Uuid) -> Result<Row> {
    let row = sqlx::query_as!(
        Row,
        r#"SELECT kind AS "kind: _", film_id, format_id, occurred_on, rolls, notes, cost_pence,
                  supplier, bulk_roll_id, exposures_per_cassette, metres_mm, counted_to,
                  count_batch_id
           FROM stock_movements WHERE id = $1 FOR UPDATE"#,
        id,
    );
    let missing = || AppError::NotFound("No such stock movement.".into());
    row.fetch_optional(db).await?.ok_or_else(missing)
}

pub async fn update(
    pool: &PgPool,
    who: &Principal,
    id: Uuid,
    change: MovementChange,
) -> Result<Movement> {
    let mut tx = pool.begin().await?;
    let mut row = load(&mut tx, id).await?;
    let refused: Vec<_> =
        change.sent().filter(|field| !row.kind.editable().contains(field)).collect();
    if !refused.is_empty() {
        let (kind, refused) = (row.kind.as_str().replace('_', " "), refused.join(", "));
        return Err(AppError::Rejected(format!("A {kind} cannot change: {refused}.")));
    }
    let was = (row.pair(), row.rolls);
    let recut = change.rolls.is_some() || change.exposures_per_cassette.is_some();
    row.occurred_on = change.occurred_on.unwrap_or(row.occurred_on);
    row.film_id = change.film_id.unwrap_or(row.film_id);
    row.format_id = change.format_id.unwrap_or(row.format_id);
    row.rolls = change.rolls.map_or(row.rolls, Int::get);
    row.cost_pence = change.cost_pence.map(Int::get).or(row.cost_pence);
    change.notes.map(Text::into_string).apply(&mut row.notes);
    change.supplier.map(Text::into_string).apply(&mut row.supplier);
    let exposures = change.exposures_per_cassette.map(Int::get);
    row.exposures_per_cassette = exposures.or(row.exposures_per_cassette);
    if let (Kind::BulkLoad, true, Some(exposures)) = (row.kind, recut, row.exposures_per_cassette) {
        row.metres_mm = Some(metres(&mut tx, row.rolls, exposures).await?);
    }
    let now = (row.pair(), row.rolls);

    require(&mut tx, now.0).await?;
    let before = lock_pairs(&mut tx, &BTreeSet::from([was.0, now.0])).await?;
    let saved = sqlx::query!(
        "UPDATE stock_movements
         SET occurred_on = $2, film_id = $3, format_id = $4, rolls = $5, notes = $6,
             cost_pence = $7, supplier = $8, exposures_per_cassette = $9, metres_mm = $10,
             updated_by = $11, updated_at = now()
         WHERE id = $1",
        id,
        row.occurred_on,
        row.film_id,
        row.format_id,
        row.rolls,
        row.notes,
        row.cost_pence,
        row.supplier,
        row.exposures_per_cassette,
        row.metres_mm,
        who.user_id,
    )
    .execute(&mut *tx)
    .await;
    if let Err(error) = saved {
        // The table itself knows what each kind may hold.
        let misfit = error.as_database_error().is_some_and(DatabaseError::is_check_violation);
        let message = "That change does not fit this kind of movement \
                       (for example, a purchase needs a positive number of rolls).";
        return Err(if misfit { AppError::Rejected(message.into()) } else { error.into() });
    }
    assert_non_negative(&mut tx, &lowered(was, now), &before).await?;
    let movement = movements!("WHERE m.id = $1", id).fetch_one(&mut *tx).await?;
    tx.commit().await?;
    Ok(movement)
}

/// The pairs whose stock an edit can lower. The others are not checked, so an edit that helps is
/// allowed while stock is short.
fn lowered((was, had): (Pair, i32), (now, has): (Pair, i32)) -> BTreeSet<Pair> {
    if was == now {
        return if has < had { BTreeSet::from([now]) } else { BTreeSet::new() };
    }
    let loses = (had > 0).then_some(was);
    let gives = (has < 0).then_some(now);
    loses.into_iter().chain(gives).collect()
}

pub async fn delete(pool: &PgPool, id: Uuid) -> Result<()> {
    let mut tx = pool.begin().await?;
    let row = load(&mut tx, id).await?;
    let pairs = BTreeSet::from([row.pair()]);
    let before = lock_pairs(&mut tx, &pairs).await?;
    sqlx::query!("DELETE FROM stock_movements WHERE id = $1", id).execute(&mut *tx).await?;
    if row.rolls > 0 {
        assert_non_negative(&mut tx, &pairs, &before).await?;
    }
    tx.commit().await?;
    Ok(())
}

#[derive(Debug, Default)]
pub struct Filter {
    pub film_id: Option<Uuid>,
    pub format_id: Option<Uuid>,
    pub kind: Option<Kind>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
}

/// Newest first.
pub async fn movements(pool: &PgPool, filter: &Filter, slice: &Slice) -> Result<Page<Movement>> {
    let (limit, offset) = (slice.limit.get(), slice.offset.get());
    let total = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM stock_movements
           WHERE ($1::uuid IS NULL OR film_id = $1) AND ($2::uuid IS NULL OR format_id = $2)
             AND ($3::varchar IS NULL OR kind = $3)
             AND ($4::date IS NULL OR occurred_on >= $4) AND ($5::date IS NULL OR occurred_on <= $5)"#,
        filter.film_id,
        filter.format_id,
        filter.kind as Option<Kind>,
        filter.from,
        filter.to,
    )
    .fetch_one(pool)
    .await?;
    let items = movements!(
        "WHERE ($1::uuid IS NULL OR m.film_id = $1) AND ($2::uuid IS NULL OR m.format_id = $2)
           AND ($3::varchar IS NULL OR m.kind = $3)
           AND ($4::date IS NULL OR m.occurred_on >= $4)
           AND ($5::date IS NULL OR m.occurred_on <= $5)
         ORDER BY m.occurred_on DESC, m.created_at DESC, m.id
         LIMIT $6 OFFSET $7",
        filter.film_id,
        filter.format_id,
        filter.kind as Option<Kind>,
        filter.from,
        filter.to,
        i64::from(limit),
        i64::from(offset),
    )
    .fetch_all(pool)
    .await?;
    Ok(Page { items, total, limit, offset })
}
