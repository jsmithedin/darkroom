//! Browser sessions. The cookie holds a random value; only its hash is stored.

use chrono::TimeDelta;
use sqlx::{PgExecutor, PgPool};
use uuid::Uuid;

use super::{
    principal::{Principal, Scope, Via},
    secret,
};
use crate::error::Result;

pub const COOKIE: &str = "darkroom_session";
/// However often it is used, a session ends this long after signing in. The queries below, and
/// the one in `services::purge`, say the same in SQL.
pub const LONGEST: TimeDelta = TimeDelta::days(90);

/// A signed-in browser.
#[derive(Debug, Clone)]
pub struct Session {
    pub id: Uuid,
    pub user_id: Uuid,
    /// What the browser must repeat in a header on every write.
    pub csrf_token: String,
}

impl Session {
    /// A browser may do everything.
    #[must_use]
    pub fn principal(&self) -> Principal {
        Principal {
            user_id: self.user_id,
            scopes: vec![Scope::Write],
            via: Via::Session,
            token_id: None,
            client_id: None,
        }
    }
}

/// Starts a session and returns the cookie's value.
pub async fn create(db: impl PgExecutor<'_>, user_id: Uuid) -> Result<String> {
    let raw = secret::random();
    sqlx::query!(
        "INSERT INTO sessions (user_id, token_hash, csrf_token, created_at, last_seen_at, expires_at)
         VALUES ($1, $2, $3, now(), now(), now() + interval '30 days')",
        user_id,
        secret::hash(&raw),
        secret::random(),
    )
    .execute(db)
    .await?;
    Ok(raw)
}

/// A live session of an active user. Using it keeps it alive for another 30 days.
pub async fn find(pool: &PgPool, raw: &str) -> Result<Option<Session>> {
    let Some(row) = sqlx::query!(
        r#"SELECT s.id, s.user_id, s.csrf_token,
                  s.last_seen_at < now() - interval '10 minutes' AS "stale!"
           FROM sessions s JOIN users u ON u.id = s.user_id
           WHERE s.token_hash = $1 AND u.is_active AND s.expires_at > now()
             AND s.created_at > now() - interval '90 days'"#,
        secret::hash(raw),
    )
    .fetch_optional(pool)
    .await?
    else {
        return Ok(None);
    };
    // Not on every request, to save the write.
    if row.stale {
        sqlx::query!(
            "UPDATE sessions SET last_seen_at = now(),
                 expires_at = least(now() + interval '30 days', created_at + interval '90 days')
             WHERE id = $1",
            row.id,
        )
        .execute(pool)
        .await?;
    }
    Ok(Some(Session { id: row.id, user_id: row.user_id, csrf_token: row.csrf_token }))
}

pub async fn delete(pool: &PgPool, id: Uuid) -> Result<()> {
    sqlx::query!("DELETE FROM sessions WHERE id = $1", id).execute(pool).await?;
    Ok(())
}
