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
    let timezone: Tz = get(db).await?.timezone.parse().map_err(AppError::internal)?;
    Ok(Utc::now().with_timezone(&timezone).date_naive())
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
