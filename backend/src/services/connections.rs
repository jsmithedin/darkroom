//! The apps a person has let in through OAuth.

use chrono::{DateTime, Utc};
use schemars::JsonSchema;
use serde::Serialize;
use sqlx::PgPool;
use uuid::Uuid;

use crate::error::{AppError, Result};

#[derive(Debug, Serialize, JsonSchema)]
pub struct Connection {
    pub client_id: String,
    pub name: String,
    pub scopes: Vec<String>,
    pub connected_at: DateTime<Utc>,
    pub last_refreshed_at: DateTime<Utc>,
    /// Unless it refreshes again before then.
    pub expires_at: DateTime<Utc>,
}

/// One entry per app that still holds a usable refresh token, the last to refresh first.
///
/// A refresh replaces the token with another in the same family, so an app has been connected since
/// the family's first token.
pub async fn list(pool: &PgPool, user_id: Uuid) -> Result<Vec<Connection>> {
    let connections = sqlx::query_as!(
        Connection,
        r#"WITH families AS (
               SELECT family_id, min(created_at) AS since
               FROM oauth_tokens WHERE user_id = $1 GROUP BY family_id
           )
           SELECT t.client_id, c.name,
                  array_agg(DISTINCT scope ORDER BY scope) AS "scopes!",
                  min(f.since) AS "connected_at!",
                  max(t.created_at) AS "last_refreshed_at!",
                  max(t.refresh_expires_at) AS "expires_at!"
           FROM oauth_tokens t
           JOIN families f USING (family_id)
           JOIN oauth_clients c ON c.id = t.client_id
           CROSS JOIN unnest(t.scopes) AS scope
           WHERE t.user_id = $1 AND t.revoked_at IS NULL AND t.rotated_at IS NULL
             AND t.refresh_expires_at > now()
           GROUP BY t.client_id, c.name
           ORDER BY max(t.created_at) DESC"#,
        user_id,
    );
    Ok(connections.fetch_all(pool).await?)
}

/// Revokes everything the app holds.
pub async fn revoke(pool: &PgPool, user_id: Uuid, client_id: &str) -> Result<()> {
    let mut tx = pool.begin().await?;
    let usable = sqlx::query_scalar!(
        r#"UPDATE oauth_tokens SET revoked_at = now()
           WHERE user_id = $1 AND client_id = $2 AND revoked_at IS NULL
           RETURNING rotated_at IS NULL AND refresh_expires_at > now() AS "usable!""#,
        user_id,
        client_id,
    )
    .fetch_all(&mut *tx)
    .await?;
    if !usable.contains(&true) {
        return Err(AppError::NotFound("That app is not connected.".into()));
    }
    // A code already handed out but not yet exchanged would start a new connection.
    sqlx::query!(
        "DELETE FROM oauth_codes WHERE user_id = $1 AND client_id = $2 AND consumed_at IS NULL",
        user_id,
        client_id,
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}
