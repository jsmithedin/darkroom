//! The one row of settings: what a cassette uses, and the time zone that decides what day it is.

use chrono::{DateTime, NaiveDate, Utc};
use chrono_tz::Tz;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::{PgExecutor, PgPool};

use crate::{
    auth::principal::Principal,
    domain::input::{Int, Name, Patch},
    error::{AppError, Result},
    extract::Check,
};

#[derive(Debug, Serialize, JsonSchema)]
pub struct AppSettings {
    pub leader_mm: i32,
    pub frame_pitch_mm: i32,
    pub timezone: String,
    pub updated_at: DateTime<Utc>,
}

/// Only the fields sent change. Lengths are whole millimetres.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SettingsChange {
    #[serde(default)]
    leader_mm: Patch<Int<1, 10_000>>,
    #[serde(default)]
    frame_pitch_mm: Patch<Int<1, 1_000>>,
    #[serde(default)]
    timezone: Patch<Name<100>>,
}

impl Check for SettingsChange {}

pub async fn get(db: impl PgExecutor<'_>) -> Result<AppSettings> {
    let settings = sqlx::query_as!(
        AppSettings,
        "SELECT leader_mm, frame_pitch_mm, timezone, updated_at FROM settings"
    );
    Ok(settings.fetch_one(db).await?)
}

/// Today where the person is.
pub async fn today(db: impl PgExecutor<'_>) -> Result<NaiveDate> {
    date_in(&get(db).await?.timezone, Utc::now())
}

fn date_in(timezone: &str, now: DateTime<Utc>) -> Result<NaiveDate> {
    let timezone: Tz = timezone.parse().map_err(AppError::internal)?;
    Ok(now.with_timezone(&timezone).date_naive())
}

pub async fn update(pool: &PgPool, who: &Principal, change: SettingsChange) -> Result<AppSettings> {
    let timezone = value(change.timezone)?.map(Name::into_string);
    if let Some(unknown) = timezone.as_ref().filter(|name| name.parse::<Tz>().is_err()) {
        return Err(AppError::Rejected(format!("Unknown timezone '{unknown}'.")));
    }
    let settings = sqlx::query_as!(
        AppSettings,
        "UPDATE settings SET leader_mm = coalesce($1, leader_mm),
                             frame_pitch_mm = coalesce($2, frame_pitch_mm),
                             timezone = coalesce($3, timezone),
                             updated_by = $4, updated_at = now()
         RETURNING leader_mm, frame_pitch_mm, timezone, updated_at",
        value(change.leader_mm)?.map(Int::get),
        value(change.frame_pitch_mm)?.map(Int::get),
        timezone,
        who.user_id,
    );
    Ok(settings.fetch_one(pool).await?)
}

fn value<T>(patch: Patch<T>) -> Result<Option<T>> {
    match patch {
        Patch::Missing => Ok(None),
        Patch::Value(value) => Ok(Some(value)),
        Patch::Null => Err(AppError::Rejected("Settings values cannot be null.".into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hour_after_midnight_in_summer_is_already_the_next_day() {
        for (timezone, now, date) in [
            ("Europe/London", "2026-07-01T23:30:00Z", "2026-07-02"),
            ("Europe/London", "2026-12-01T23:30:00Z", "2026-12-01"),
            ("UTC", "2026-07-01T23:30:00Z", "2026-07-01"),
            ("Europe/Paris", "2025-12-31T23:30:00Z", "2026-01-01"),
        ] {
            let found = date_in(timezone, now.parse().unwrap()).unwrap();
            assert_eq!(found, date.parse().unwrap(), "{timezone} {now}");
        }
    }
}
