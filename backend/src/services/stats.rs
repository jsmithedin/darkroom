//! Tallies of developed rolls. One person logs tens of rolls a year, so the rolls of a period are
//! read in one query and counted here; every figure then comes from the same moment.
//!
//! `today` is always passed in: it depends on the time zone in the settings.

use std::{
    cmp::{Ordering, Reverse},
    collections::BTreeMap,
    iter::successors,
};

use chrono::{Datelike, Days, NaiveDate};
use rust_decimal::Decimal;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;

use super::reference::{FilmRef, FilmType, ItemRef};
use crate::{
    domain::units::{format_stops, stops_vs_box},
    error::Result,
};

/// The id and the name of what a roll is counted by. Types of film, sources and exposures have no
/// id.
type Item = (Option<Uuid>, String);

/// One thing for each way of dividing up the rolls.
#[derive(Debug, Serialize, JsonSchema)]
pub struct Breakdowns<T> {
    pub camera: T,
    pub film: T,
    pub developer: T,
    pub format: T,
    pub r#type: T,
    pub source: T,
    /// Only rolls with a lens recorded; a roll with two counts for both.
    pub lens: T,
    /// `pushed`, `box` or `pulled`: the EI against the film's box speed.
    pub exposure: T,
}

/// What a roll has of one thing: several lenses or none, and one of everything else.
type Pick = fn(&Breakdowns<Vec<Item>>) -> &[Item];

impl<T> Breakdowns<T> {
    fn each(count: impl Fn(Pick) -> T) -> Self {
        Self {
            camera: count(|roll| &roll.camera),
            film: count(|roll| &roll.film),
            developer: count(|roll| &roll.developer),
            format: count(|roll| &roll.format),
            r#type: count(|roll| &roll.r#type),
            source: count(|roll| &roll.source),
            lens: count(|roll| &roll.lens),
            exposure: count(|roll| &roll.exposure),
        }
    }
}

struct Roll {
    day: NaiveDate,
    film_id: Uuid,
    ei: Decimal,
    stops: Decimal,
    by: Breakdowns<Vec<Item>>,
}

fn exposure(stops: Decimal) -> &'static str {
    match stops.cmp(&Decimal::ZERO) {
        Ordering::Greater => "pushed",
        Ordering::Equal => "box",
        Ordering::Less => "pulled",
    }
}

/// The rolls developed from one day to another, both included.
async fn rolls(pool: &PgPool, from: NaiveDate, to: NaiveDate) -> Result<Vec<Roll>> {
    let rolls = sqlx::query!(
        r#"SELECT r.dev_date, r.ei, r.camera_id, c.name AS camera, r.film_id, f.name AS film,
                  f.type AS film_type, f.box_iso, r.developer_id, d.name AS developer, r.format_id,
                  t.name AS format, r.source,
                  ARRAY(SELECT l.id FROM roll_lenses rl JOIN lenses l ON l.id = rl.lens_id
                        WHERE rl.roll_id = r.id ORDER BY rl.position) AS "lens_ids!",
                  ARRAY(SELECT l.name::text FROM roll_lenses rl JOIN lenses l ON l.id = rl.lens_id
                        WHERE rl.roll_id = r.id ORDER BY rl.position) AS "lens_names!"
           FROM rolls r
           JOIN cameras c ON c.id = r.camera_id
           JOIN films f ON f.id = r.film_id
           JOIN developers d ON d.id = r.developer_id
           JOIN formats t ON t.id = r.format_id
           WHERE r.dev_date BETWEEN $1 AND $2"#,
        from,
        to,
    )
    .map(|row| {
        let stops = stops_vs_box(row.ei, row.box_iso);
        Roll {
            day: row.dev_date,
            film_id: row.film_id,
            ei: row.ei,
            stops,
            by: Breakdowns {
                camera: vec![(Some(row.camera_id), row.camera)],
                film: vec![(Some(row.film_id), row.film)],
                developer: vec![(Some(row.developer_id), row.developer)],
                format: vec![(Some(row.format_id), row.format)],
                r#type: vec![(None, row.film_type)],
                source: vec![(None, row.source)],
                lens: row.lens_ids.into_iter().map(Some).zip(row.lens_names).collect(),
                exposure: vec![(None, exposure(stops).to_owned())],
            },
        }
    });
    Ok(rolls.fetch_all(pool).await?)
}

fn tally<'a>(rolls: &[&'a Roll], pick: Pick) -> BTreeMap<&'a Item, i64> {
    let mut counts = BTreeMap::new();
    for item in rolls.iter().flat_map(|roll| pick(&roll.by)) {
        *counts.entry(item).or_default() += 1;
    }
    counts
}

/// How many rolls used one camera, film and so on.
#[derive(Debug, Serialize, JsonSchema)]
pub struct Count {
    pub id: Option<Uuid>,
    pub name: String,
    pub count: i64,
}

/// The most used first.
fn ranking(rolls: &[&Roll], pick: Pick) -> Vec<Count> {
    let counts = tally(rolls, pick).into_iter();
    let mut counts: Vec<_> =
        counts.map(|((id, name), count)| Count { id: *id, name: name.clone(), count }).collect();
    counts.sort_by_cached_key(|row| (Reverse(row.count), row.name.to_lowercase()));
    counts
}

fn ranked(rolls: &[&Roll]) -> Breakdowns<Vec<Count>> {
    Breakdowns::each(|pick| ranking(rolls, pick))
}

/// A film shot at another speed than the one on its box.
#[derive(Debug, Serialize, JsonSchema)]
pub struct OffBox {
    pub film_id: Uuid,
    pub name: String,
    #[schemars(with = "f64")]
    pub ei: Decimal,
    /// `+2` is pushed two stops, `-1` pulled one.
    pub stops: String,
    pub count: i64,
}

/// The most rolls first, then by film and the fastest.
fn off_box(rolls: &[&Roll]) -> Vec<OffBox> {
    let mut counts = BTreeMap::new();
    for roll in rolls.iter().filter(|roll| !roll.stops.is_zero()) {
        for (_, name) in &roll.by.film {
            *counts.entry((roll.film_id, name, roll.ei, roll.stops)).or_default() += 1;
        }
    }
    let mut films: Vec<_> = counts
        .into_iter()
        .map(|((film_id, name, ei, stops), count)| OffBox {
            film_id,
            name: name.clone(),
            ei,
            stops: format_stops(stops),
            count,
        })
        .collect();
    films.sort_by_cached_key(|film| {
        (Reverse(film.count), film.name.to_lowercase(), Reverse(film.ei))
    });
    films
}

// Dates.

fn first_day(year: i32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, 1, 1).unwrap_or_default()
}

fn last_day(year: i32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, 12, 31).unwrap_or_default()
}

/// The same date in another year; 29 February becomes the 28th in a year without one.
fn same_day(day: NaiveDate, year: i32) -> NaiveDate {
    day.with_year(year).or_else(|| (day - Days::new(1)).with_year(year)).unwrap_or(day)
}

/// The rolls of one month, and of the period up to its end.
#[derive(Debug, Serialize, JsonSchema)]
pub struct PeriodPoint {
    pub year: i32,
    pub month: u32,
    pub count: i64,
    /// Empty for months still to come.
    pub cumulative: Option<i64>,
    /// The month's rolls by format, the most used first.
    pub formats: Vec<Count>,
    /// The month's rolls by type of film, the most used first.
    pub types: Vec<Count>,
}

/// Every month from `from` to `to`, added up as far as the month of `today`.
fn points(rolls: &[&Roll], from: NaiveDate, to: NaiveDate, today: NaiveDate) -> Vec<PeriodPoint> {
    let month = |day: NaiveDate| (day.year(), day.month());
    let next = |&(year, month): &(i32, u32)| {
        Some(if month == 12 { (year + 1, 1) } else { (year, month + 1) })
    };
    let mut by_month: BTreeMap<_, Vec<&Roll>> = BTreeMap::new();
    for roll in rolls {
        by_month.entry(month(roll.day)).or_default().push(roll);
    }
    let mut total = 0;
    successors(Some(month(from)), next)
        .take_while(|at| *at <= month(to))
        .map(|at| {
            let rolls = by_month.remove(&at).unwrap_or_default();
            let count = i64::try_from(rolls.len()).unwrap_or(i64::MAX);
            total += count;
            let cumulative = (at <= month(today)).then_some(total);
            let formats = ranking(&rolls, |roll| &roll.format);
            let types = ranking(&rolls, |roll| &roll.r#type);
            PeriodPoint { year: at.0, month: at.1, count, cumulative, formats, types }
        })
        .collect()
}

/// A month of one year.
#[derive(Debug, Serialize, JsonSchema)]
pub struct MonthPoint {
    pub month: u32,
    pub count: i64,
    /// Empty for months still to come.
    pub cumulative: Option<i64>,
}

fn months(rolls: &[&Roll], year: i32, today: NaiveDate) -> Vec<MonthPoint> {
    let points = points(rolls, first_day(year), last_day(year), today).into_iter();
    points
        .map(|PeriodPoint { month, count, cumulative, .. }| MonthPoint { month, count, cumulative })
        .collect()
}

// A calendar year.

#[derive(Debug, Serialize, JsonSchema)]
pub struct YearToDate {
    pub this_year: usize,
    pub last_year_to_date: usize,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Year {
    pub year: i32,
    pub monthly: Vec<MonthPoint>,
    pub previous_monthly: Vec<MonthPoint>,
    pub ytd: YearToDate,
    pub breakdowns: Breakdowns<Vec<Count>>,
}

/// A whole year, rolls dated after today included, and its elapsed days beside the same days of
/// the year before.
pub async fn year(pool: &PgPool, year: i32, today: NaiveDate) -> Result<Year> {
    let rolls = rolls(pool, first_day(year - 1), last_day(year)).await?;
    let (this, previous): (Vec<_>, Vec<_>) = rolls.iter().partition(|roll| roll.day.year() == year);
    let until = |rolls: &[&Roll], end: NaiveDate| {
        let elapsed = year <= today.year();
        if elapsed { rolls.iter().filter(|roll| roll.day <= end).count() } else { 0 }
    };
    let end = today.min(last_day(year));
    Ok(Year {
        year,
        monthly: months(&this, year, today),
        previous_monthly: months(&previous, year - 1, today),
        ytd: YearToDate {
            this_year: until(&this, end),
            last_year_to_date: until(&previous, same_day(end, year - 1)),
        },
        breakdowns: ranked(&this),
    })
}

// This year or the last twelve months.

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Period {
    #[default]
    Year,
    Last12,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct PeriodStats {
    pub period: Period,
    pub start: NaiveDate,
    /// Today.
    pub end: NaiveDate,
    pub total: usize,
    /// The same dates last year, or the 365 days before.
    pub previous_total: usize,
    pub points: Vec<PeriodPoint>,
    pub breakdowns: Breakdowns<Vec<Count>>,
    /// Films shot at another speed than their box says.
    pub off_box: Vec<OffBox>,
}

pub async fn period(pool: &PgPool, period: Period, today: NaiveDate) -> Result<PeriodStats> {
    let year = today.year();
    let (start, last, previous_start, previous_end) = match period {
        Period::Year => {
            (first_day(year), last_day(year), first_day(year - 1), same_day(today, year - 1))
        }
        Period::Last12 => {
            let start = today - Days::new(364);
            (start, today, start - Days::new(365), start - Days::new(1))
        }
    };
    let rolls = rolls(pool, previous_start, today).await?;
    let current: Vec<_> = rolls.iter().filter(|roll| roll.day >= start).collect();
    Ok(PeriodStats {
        period,
        start,
        end: today,
        total: current.len(),
        previous_total: rolls.iter().filter(|roll| roll.day <= previous_end).count(),
        points: points(&current, start, last, today),
        breakdowns: ranked(&current),
        off_box: off_box(&current),
    })
}

// Year beside year.

/// This year and up to four before it.
const MAX_YEARS: i32 = 5;

#[derive(Debug, Serialize, JsonSchema)]
pub struct YearSummary {
    pub year: i32,
    /// The last day counted.
    pub end: NaiveDate,
    pub rolls: usize,
    /// Different films.
    pub films: usize,
    pub cameras: usize,
    pub monthly: Vec<MonthPoint>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Compared {
    pub id: Option<Uuid>,
    pub name: String,
    /// One for each of `years`, in that order.
    pub counts: Vec<i64>,
    /// This year less last year; empty with only one year.
    pub change: Option<i64>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Comparison {
    pub whole_years: bool,
    pub today: NaiveDate,
    /// The newest first.
    pub years: Vec<YearSummary>,
    pub breakdowns: Breakdowns<Vec<Compared>>,
}

/// This year beside the ones before it, each counted to today's date, or in full if
/// `whole_years`. Years before the first roll are left out; a later one without rolls is zero.
pub async fn compare(pool: &PgPool, today: NaiveDate, whole_years: bool) -> Result<Comparison> {
    let first = sqlx::query_scalar!("SELECT min(dev_date) FROM rolls WHERE dev_date <= $1", today);
    let first = first.fetch_one(pool).await?.unwrap_or(today).year();
    let oldest = first.max(today.year() - MAX_YEARS + 1);
    let rolls = rolls(pool, first_day(oldest), today).await?;

    let years: Vec<(NaiveDate, Vec<&Roll>)> = (oldest..=today.year())
        .rev()
        .map(|year| {
            let whole = whole_years && year < today.year();
            let end = if whole { last_day(year) } else { same_day(today, year) };
            let counted = |roll: &&Roll| roll.day.year() == year && roll.day <= end;
            (end, rolls.iter().filter(counted).collect())
        })
        .collect();
    Ok(Comparison {
        whole_years,
        today,
        breakdowns: compared(&years.iter().map(|(_, rolls)| rolls.as_slice()).collect::<Vec<_>>()),
        years: years
            .iter()
            .map(|(end, rolls)| YearSummary {
                year: end.year(),
                end: *end,
                rolls: rolls.len(),
                films: tally(rolls, |roll| &roll.film).len(),
                cameras: tally(rolls, |roll| &roll.camera).len(),
                monthly: months(rolls, end.year(), *end),
            })
            .collect(),
    })
}

/// Everything used in any of the years, the most used this year first.
fn compared(years: &[&[&Roll]]) -> Breakdowns<Vec<Compared>> {
    Breakdowns::each(|pick| {
        let mut rows: BTreeMap<&Item, Vec<i64>> = BTreeMap::new();
        for (n, rolls) in years.iter().enumerate() {
            for (item, count) in tally(rolls, pick) {
                let counts = rows.entry(item).or_insert_with(|| vec![0; years.len()]);
                counts.iter_mut().skip(n).take(1).for_each(|cell| *cell = count);
            }
        }
        let mut rows: Vec<_> = rows
            .into_iter()
            .map(|((id, name), counts)| Compared {
                id: *id,
                name: name.clone(),
                change: match counts.as_slice() {
                    [this, last, ..] => Some(this - last),
                    _ => None,
                },
                counts,
            })
            .collect();
        rows.sort_by_cached_key(|row| (Reverse(row.counts.clone()), row.name.to_lowercase()));
        rows
    })
}

// Gear, money and film.

#[derive(Debug, Serialize, JsonSchema)]
pub struct IdleCamera {
    pub camera_id: Uuid,
    pub name: String,
    /// When a roll from it was last developed.
    pub last_used: Option<NaiveDate>,
}

/// The longest unused first.
pub async fn idle(pool: &PgPool, today: NaiveDate) -> Result<Vec<IdleCamera>> {
    let cameras = sqlx::query_as!(
        IdleCamera,
        "SELECT c.id AS camera_id, c.name, max(r.dev_date) AS last_used
         FROM cameras c LEFT JOIN rolls r ON r.camera_id = c.id AND r.dev_date <= $1
         WHERE c.archived_at IS NULL
         GROUP BY c.id ORDER BY max(r.dev_date) NULLS FIRST, c.name",
        today,
    );
    Ok(cameras.fetch_all(pool).await?)
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct IdleLens {
    pub lens_id: Uuid,
    pub name: String,
    /// When a roll shot with it was last developed.
    pub last_used: Option<NaiveDate>,
}

/// The longest unused first.
pub async fn idle_lenses(pool: &PgPool, today: NaiveDate) -> Result<Vec<IdleLens>> {
    let lenses = sqlx::query_as!(
        IdleLens,
        "SELECT l.id AS lens_id, l.name, max(r.dev_date) AS last_used
         FROM lenses l
         LEFT JOIN roll_lenses rl ON rl.lens_id = l.id
         LEFT JOIN rolls r ON r.id = rl.roll_id AND r.dev_date <= $1
         WHERE l.archived_at IS NULL
         GROUP BY l.id ORDER BY max(r.dev_date) NULLS FIRST, l.name",
        today,
    );
    Ok(lenses.fetch_all(pool).await?)
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct SpendYear {
    pub year: i32,
    pub purchases_pence: i64,
    pub bulk_pence: i64,
    pub rolls: i64,
    /// What was spent that year over the rolls developed, to the nearest penny.
    pub cost_per_roll_pence: Option<i64>,
}

/// Bulk film without a price or a date is left out, and so are rolls dated after today.
pub async fn spend(pool: &PgPool, today: NaiveDate) -> Result<Vec<SpendYear>> {
    let years = sqlx::query!(
        r#"SELECT extract(year FROM day)::int AS "year!", sum(purchases)::bigint AS "purchases!",
                  sum(bulk)::bigint AS "bulk!", sum(rolls)::bigint AS "rolls!"
           FROM (SELECT occurred_on AS day, cost_pence AS purchases, 0 AS bulk, 0 AS rolls
                 FROM stock_movements WHERE kind = 'purchase'
                 UNION ALL SELECT bought_on, 0, cost_pence, 0
                 FROM bulk_rolls WHERE bought_on IS NOT NULL AND cost_pence IS NOT NULL
                 UNION ALL SELECT dev_date, 0, 0, 1 FROM rolls WHERE dev_date <= $1) activity
           GROUP BY 1 ORDER BY 1"#,
        today,
    )
    .map(|row| {
        let (total, rolls) = (row.purchases + row.bulk, row.rolls);
        SpendYear {
            year: row.year,
            purchases_pence: row.purchases,
            bulk_pence: row.bulk,
            rolls,
            cost_per_roll_pence: (rolls > 0).then(|| (2 * total + rolls) / (2 * rolls)),
        }
    });
    Ok(years.fetch_all(pool).await?)
}

/// Film is running low when at least `MIN_ROLLS` were developed in the last `WINDOW_DAYS` and
/// what is left lasts `COVER_DAYS` at most at that pace. A year catches film used slowly but
/// steadily. Buying and counting film is not using it.
const WINDOW_DAYS: i32 = 365;
const MIN_ROLLS: i64 = 3;
const COVER_DAYS: i64 = 90;

#[derive(Debug, Serialize, JsonSchema)]
pub struct LowStock {
    pub film: FilmRef,
    pub format: ItemRef,
    pub rolls_remaining: i32,
    pub rolls_developed: i64,
    pub window_days: i32,
    /// How long it lasts, rounded down.
    pub days_of_stock: i64,
    /// There is an unfinished spool of this film, so loading cassettes may be enough.
    pub on_bulk_spool: bool,
}

/// The soonest to run out first.
pub async fn low_stock(pool: &PgPool, today: NaiveDate) -> Result<Vec<LowStock>> {
    let low = sqlx::query!(
        r#"SELECT f.id AS film_id, f.name AS film_name, f.type AS "film_type: FilmType",
                  t.id AS format_id, t.name AS format_name, count(*) AS "developed!",
                  coalesce(s.rolls, 0) AS "remaining!",
                  t.name = '35mm' AND EXISTS (SELECT 1 FROM bulk_rolls b
                                              WHERE b.film_id = f.id AND NOT b.finished) AS "spool!"
           FROM rolls r
           JOIN films f ON f.id = r.film_id
           JOIN formats t ON t.id = r.format_id
           LEFT JOIN stock_levels s ON s.film_id = f.id AND s.format_id = t.id
           WHERE r.dev_date > $1::date - $2::int AND r.dev_date <= $1
             AND f.archived_at IS NULL AND t.archived_at IS NULL
           GROUP BY f.id, t.id, s.rolls
           HAVING count(*) >= $3 AND coalesce(s.rolls, 0) * $2::int::bigint <= $4 * count(*)"#,
        today,
        WINDOW_DAYS,
        MIN_ROLLS,
        COVER_DAYS,
    )
    .map(|row| LowStock {
        film: FilmRef { id: row.film_id, name: row.film_name, r#type: row.film_type },
        format: ItemRef { id: row.format_id, name: row.format_name },
        rolls_remaining: row.remaining,
        rolls_developed: row.developed,
        window_days: WINDOW_DAYS,
        days_of_stock: i64::from(row.remaining.max(0)) * i64::from(WINDOW_DAYS) / row.developed,
        on_bulk_spool: row.spool,
    });
    let mut low = low.fetch_all(pool).await?;
    low.sort_by_cached_key(|row| {
        (row.days_of_stock, row.film.name.to_lowercase(), row.format.name.to_lowercase())
    });
    Ok(low)
}

/// The rolls in stock of one type of film, and how long they last at the pace of the last year.
#[derive(Debug, Serialize, JsonSchema)]
pub struct StockCover {
    pub r#type: FilmType,
    /// Without film still on a bulk spool.
    pub rolls: i64,
    pub rolls_developed: i64,
    pub window_days: i32,
    /// Rounded down; empty when none was developed, so there is no pace to go by.
    pub days_of_stock: Option<i64>,
}

/// The most rolls first; types with nothing in stock are left out.
pub async fn stock_cover(pool: &PgPool, today: NaiveDate) -> Result<Vec<StockCover>> {
    let cover = sqlx::query!(
        r#"SELECT f.type AS "film_type: FilmType", sum(s.rolls)::bigint AS "rolls!",
                  (SELECT count(*) FROM rolls r JOIN films used ON used.id = r.film_id
                   WHERE used.type = f.type
                     AND r.dev_date > $1::date - $2::int AND r.dev_date <= $1) AS "developed!"
           FROM stock_levels s JOIN films f ON f.id = s.film_id
           GROUP BY f.type HAVING sum(s.rolls) > 0
           ORDER BY sum(s.rolls) DESC, f.type"#,
        today,
        WINDOW_DAYS,
    )
    .map(|row| StockCover {
        r#type: row.film_type,
        rolls: row.rolls,
        rolls_developed: row.developed,
        window_days: WINDOW_DAYS,
        days_of_stock: (row.rolls * i64::from(WINDOW_DAYS)).checked_div(row.developed),
    });
    Ok(cover.fetch_all(pool).await?)
}
