//! Deletes sign-in data that can no longer be used.

use std::time::Duration;

use sqlx::PgPool;

use crate::error::Result;

const DAY: Duration = Duration::from_hours(24);

/// How many of each were deleted.
#[derive(Debug, PartialEq, Eq)]
pub struct Purged {
    pub sessions: u64,
    pub codes: u64,
    pub tokens: u64,
    pub clients: u64,
}

pub async fn expired(pool: &PgPool) -> Result<Purged> {
    let mut tx = pool.begin().await?;
    let sessions = sqlx::query!(
        "DELETE FROM sessions
         WHERE expires_at <= now() OR created_at <= now() - interval '90 days'"
    )
    .execute(&mut *tx)
    .await?;
    // Kept for a day: a code's id is what stops one consent form being approved twice.
    let codes =
        sqlx::query!("DELETE FROM oauth_codes WHERE expires_at <= now() - interval '1 day'")
            .execute(&mut *tx)
            .await?;
    // Whole families only: a replaced token must stay for its reuse to be noticed.
    let tokens = sqlx::query!(
        "DELETE FROM oauth_tokens WHERE family_id IN (
             SELECT family_id FROM oauth_tokens
             GROUP BY family_id HAVING max(refresh_expires_at) <= now())"
    )
    .execute(&mut *tx)
    .await?;
    // An app that registered but holds nothing may still come back to sign in, for a while.
    let clients = sqlx::query!(
        "DELETE FROM oauth_clients c
         WHERE c.created_at <= now() - interval '30 days'
           AND NOT EXISTS (SELECT 1 FROM oauth_tokens t WHERE t.client_id = c.id)
           AND NOT EXISTS (SELECT 1 FROM oauth_codes o WHERE o.client_id = c.id)
           AND NOT EXISTS (SELECT 1 FROM audit_events e WHERE e.client_id = c.id)"
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Purged {
        sessions: sessions.rows_affected(),
        codes: codes.rows_affected(),
        tokens: tokens.rows_affected(),
        clients: clients.rows_affected(),
    })
}

/// Purges now and then once a day. A failure is logged and never stops the app.
pub async fn daily(pool: PgPool) {
    let mut days = tokio::time::interval(DAY);
    loop {
        days.tick().await;
        match expired(&pool).await {
            Ok(purged) => tracing::info!(?purged, "purged expired sign-in data"),
            Err(error) => tracing::error!(?error, "could not purge expired sign-in data"),
        }
    }
}
