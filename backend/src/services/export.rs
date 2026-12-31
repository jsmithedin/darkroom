//! Tables as CSV, for a spreadsheet. Only what is listed here can be exported: a new table, or a
//! new column of one of these, stays private until it is added.

use std::fmt::Write;

use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use sqlx::{
    AssertSqlSafe, Column, PgPool, Postgres, Row, TypeInfo,
    postgres::{PgColumn, PgRow},
};
use unicode_normalization::UnicodeNormalization;
use uuid::Uuid;

use crate::error::{AppError, Result};

struct Table {
    name: &'static str,
    columns: &'static str,
    /// What the rows are sorted by.
    key: &'static str,
}

/// The columns nearly every table ends with.
macro_rules! table {
    ($name:literal, $columns:literal) => {
        Table {
            name: $name,
            columns: concat!($columns, ", id, created_at, updated_at, created_by, updated_by"),
            key: "id",
        }
    };
}

const TABLES: [Table; 13] = [
    table!(
        "bulk_rolls",
        "label, film_id, length_mm, cost_pence, supplier, bought_on, used_before_mm, finished, notes"
    ),
    table!("cameras", "fixed_lens, status, mount, notes, name, archived_at"),
    table!("dev_time_refs", "film_id, ei, developer_id, minutes, notes"),
    table!("developers", "name, archived_at"),
    table!("filters", "name, archived_at"),
    table!("films", "type, box_iso, name, archived_at"),
    table!("formats", "name, archived_at"),
    table!(
        "lenses",
        "focal_min_mm, focal_max_mm, max_aperture, status, mount, notes, name, archived_at"
    ),
    table!(
        "loaded_rolls",
        "camera_id, film_id, format_id, ei, loaded_on, finished_on, source, counts_against_stock, \
         notes"
    ),
    Table { name: "roll_lenses", columns: "roll_id, lens_id, position", key: "roll_id, lens_id" },
    table!(
        "rolls",
        "dev_date, camera_id, format_id, film_id, ei, developer_id, dev_time_min, filter_id, \
         subject, notes, source, counts_against_stock, loaded_on"
    ),
    table!("settings", "singleton, leader_mm, frame_pitch_mm, timezone"),
    table!(
        "stock_movements",
        "film_id, format_id, kind, occurred_on, rolls, notes, cost_pence, supplier, bulk_roll_id, \
         exposures_per_cassette, metres_mm, counted_to, count_batch_id"
    ),
];

#[must_use]
pub fn tables() -> Vec<&'static str> {
    TABLES.iter().map(|table| table.name).collect()
}

/// The table as CSV with a header, as a spreadsheet writes it. The data is one person's film log,
/// so it is read whole.
pub async fn csv(pool: &PgPool, name: &str) -> Result<String> {
    let missing = || AppError::NotFound("No such table.".into());
    let table = TABLES.iter().find(|table| table.name == name).ok_or_else(missing)?;
    // Safe: every part of it is written above.
    let sql = format!("SELECT {} FROM {} ORDER BY {}", table.columns, table.name, table.key);
    let rows = sqlx::query(AssertSqlSafe(sql)).fetch_all(pool).await?;
    let mut csv = table.columns.replace(' ', "") + "\r\n";
    for row in &rows {
        for (n, column) in row.columns().iter().enumerate() {
            let comma = if n == 0 { "" } else { "," };
            write!(csv, "{comma}{}", quoted(&cell(row, column)?)).map_err(AppError::internal)?;
        }
        csv += "\r\n";
    }
    Ok(csv)
}

fn cell(row: &PgRow, column: &PgColumn) -> sqlx::Result<String> {
    fn show<'r, T: sqlx::Decode<'r, Postgres> + sqlx::Type<Postgres>>(
        row: &'r PgRow,
        column: &PgColumn,
        write: fn(T) -> String,
    ) -> sqlx::Result<String> {
        Ok(row.try_get::<Option<T>, _>(column.ordinal())?.map(write).unwrap_or_default())
    }
    match column.type_info().name() {
        "BOOL" => show::<bool>(row, column, |value| value.to_string()),
        "INT4" => show::<i32>(row, column, |value| value.to_string()),
        "NUMERIC" => show::<Decimal>(row, column, |value| value.to_string()),
        "UUID" => show::<Uuid>(row, column, |value| value.to_string()),
        "DATE" => show::<NaiveDate>(row, column, |value| value.to_string()),
        "TIMESTAMPTZ" => show::<DateTime<Utc>>(row, column, |time| {
            let fraction = if time.timestamp_subsec_micros() == 0 { "" } else { "%.6f" };
            time.format(&format!("%Y-%m-%dT%H:%M:%S{fraction}+00:00")).to_string()
        }),
        _ => show::<String>(row, column, inert),
    }
}

/// A spreadsheet runs text that starts like this as a formula. An apostrophe, which it hides,
/// stops that. Some take the full-width forms too, which NFKC turns into the plain ones.
fn inert(text: String) -> String {
    let formula = text.nfkc().next().is_some_and(|first| "=+-@\t\r".contains(first));
    if formula { format!("'{text}") } else { text }
}

fn quoted(cell: &str) -> String {
    let plain = !cell.contains([',', '"', '\r', '\n']);
    if plain { cell.into() } else { format!("\"{}\"", cell.replace('"', "\"\"")) }
}
