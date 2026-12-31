//! The connection pool and the migrations.

use std::time::Duration;

use secrecy::ExposeSecret;
use sqlx::{
    PgPool,
    migrate::{Migrate, Migrator},
    postgres::PgPoolOptions,
};

use crate::config::Settings;

pub static MIGRATOR: Migrator = sqlx::migrate!("backend/migrations");

/// The schema both backends share: the last Alembic revision, and our first migration.
const BASELINE: i64 = 14;
const ALEMBIC_BASELINE: &str = "0014";
/// `Migrator`'s own table name.
const VERSIONS: &str = "_sqlx_migrations";

#[derive(Debug, thiserror::Error)]
pub enum MigrateError {
    #[error(
        "the database is at Python revision {0}, but this release can only take over at 0014: \
         start the last Python release once, then try again"
    )]
    Revision(String),
    #[error("the schema cannot go below version 14: undoing the baseline would drop everything")]
    BelowBaseline,
    #[error(transparent)]
    Migrate(#[from] sqlx::migrate::MigrateError),
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

/// A pool that connects when first used, so the app can start (and say it is unhealthy) before
/// the database is up.
pub fn connect(settings: &Settings) -> Result<PgPool, sqlx::Error> {
    PgPoolOptions::new()
        .max_connections(10)
        .acquire_timeout(Duration::from_secs(10))
        .connect_lazy(settings.database_url.expose_secret())
}

/// Bring the schema up to date. Safe to run on every start.
pub async fn migrate(pool: &PgPool) -> Result<(), MigrateError> {
    adopt(pool).await?;
    MIGRATOR.run(pool).await?;
    Ok(())
}

/// Undo migrations above `version`, newest first.
pub async fn downgrade_to(pool: &PgPool, version: i64) -> Result<(), MigrateError> {
    if version < BASELINE {
        return Err(MigrateError::BelowBaseline);
    }
    MIGRATOR.undo(pool, version).await?;
    Ok(())
}

/// A database the Python app has been using already has the baseline schema: record that instead
/// of running it. `alembic_version` stays, so the last Python release can start after a rollback.
async fn adopt(pool: &PgPool) -> Result<(), MigrateError> {
    let mut tx = pool.begin().await?;
    let python: bool =
        sqlx::query_scalar("SELECT to_regclass('public.alembic_version') IS NOT NULL")
            .fetch_one(&mut *tx)
            .await?;
    if !python {
        return Ok(());
    }
    let revision: Option<String> = sqlx::query_scalar("SELECT version_num FROM alembic_version")
        .fetch_optional(&mut *tx)
        .await?;
    let revision = revision.unwrap_or_else(|| "(none)".into());
    if revision != ALEMBIC_BASELINE {
        return Err(MigrateError::Revision(revision));
    }
    tx.ensure_migrations_table(VERSIONS).await?;
    for baseline in MIGRATOR.iter().filter(|m| m.version == BASELINE) {
        sqlx::query(
            "INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time) \
             VALUES ($1, $2, true, $3, 0) ON CONFLICT (version) DO NOTHING",
        )
        .bind(baseline.version)
        .bind(&*baseline.description)
        .bind(&*baseline.checksum)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}
