//! Activity: what Claude, other apps and tokens have changed. The browser's own writes are not
//! listed.

use chrono::{DateTime, Utc};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    auth::principal::{Principal, Via},
    domain::page::{Page, Slice},
    error::{AppError, Result},
};

/// Records a write and what it answered. Call it only after the write itself has committed.
pub async fn record(
    pool: &PgPool,
    who: &Principal,
    tool: &str,
    entity_type: &str,
    summary: &Value,
) -> Result<()> {
    let id = summary.get("id").and_then(Value::as_str);
    let entity_id: Option<Uuid> = id.and_then(|id| id.parse().ok());
    sqlx::query!(
        "INSERT INTO audit_events
             (user_id, via, token_id, client_id, tool, entity_type, entity_id, summary)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        who.user_id,
        who.via.as_str(),
        who.token_id,
        who.client_id,
        tool,
        entity_type,
        entity_id,
        summary,
    )
    .execute(pool)
    .await?;
    Ok(())
}

/// Records a REST write, if a token made it, and hands back `result`, so a route can end with it.
pub async fn rest_write<T: Serialize + Sync>(
    pool: &PgPool,
    who: &Principal,
    action: &str,
    entity_type: &str,
    result: T,
) -> Result<T> {
    if who.via != Via::Session {
        let summary = serde_json::to_value(&result).map_err(AppError::internal)?;
        record(pool, who, action, entity_type, &summary).await?;
    }
    Ok(result)
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Event {
    pub id: Uuid,
    pub occurred_at: DateTime<Utc>,
    pub tool: String,
    pub entity_type: String,
    pub entity_id: Option<Uuid>,
    pub summary: Value,
    pub via: String,
    pub token_id: Option<Uuid>,
    pub client_id: Option<String>,
    /// The name of the token or the app, if it still exists.
    pub actor: Option<String>,
}

pub async fn list(pool: &PgPool, slice: &Slice) -> Result<Page<Event>> {
    let (limit, offset) = (slice.limit.get(), slice.offset.get());
    let total = sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM audit_events"#);
    let total = total.fetch_one(pool).await?;
    let items = sqlx::query_as!(
        Event,
        r#"SELECT e.id, e.occurred_at, e.tool, e.entity_type, e.entity_id, e.summary, e.via,
                  e.token_id, e.client_id, coalesce(t.name, c.name) AS actor
           FROM audit_events e
           LEFT JOIN personal_access_tokens t ON e.via = 'pat' AND t.id = e.token_id
           LEFT JOIN oauth_clients c ON c.id = e.client_id
           ORDER BY e.occurred_at DESC, e.id
           LIMIT $1 OFFSET $2"#,
        i64::from(limit),
        i64::from(offset),
    )
    .fetch_all(pool)
    .await?;
    Ok(Page { items, total, limit, offset })
}
