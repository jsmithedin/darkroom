//! Personal access tokens. The plain text is shown once and never stored.

use std::collections::BTreeSet;

use chrono::{DateTime, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize, de::Error};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    auth::{bearer::PAT_PREFIX, principal::Scope, secret},
    domain::input::Name,
    error::{AppError, Result},
    extract::Check,
};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct NewToken {
    pub name: Name<100>,
    #[serde(deserialize_with = "at_least_one")]
    #[schemars(length(min = 1))]
    pub scopes: BTreeSet<Scope>,
    #[serde(default, deserialize_with = "in_the_future")]
    pub expires_at: Option<DateTime<Utc>>,
}

impl Check for NewToken {}

fn at_least_one<'de, D: Deserializer<'de>>(input: D) -> Result<BTreeSet<Scope>, D::Error> {
    let scopes = BTreeSet::deserialize(input)?;
    if scopes.is_empty() { Err(D::Error::custom("Choose at least one scope")) } else { Ok(scopes) }
}

fn in_the_future<'de, D: Deserializer<'de>>(input: D) -> Result<Option<DateTime<Utc>>, D::Error> {
    let time = Option::<DateTime<Utc>>::deserialize(input)?;
    if time.is_some_and(|time| time <= Utc::now()) {
        return Err(D::Error::custom("expires_at must be in the future"));
    }
    Ok(time)
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Token {
    pub id: Uuid,
    pub name: String,
    /// The first characters, to tell tokens apart.
    pub prefix: String,
    pub scopes: Vec<String>,
    pub created_at: DateTime<Utc>,
    pub expires_at: Option<DateTime<Utc>>,
    pub last_used_at: Option<DateTime<Utc>>,
    pub revoked_at: Option<DateTime<Utc>>,
}

/// Not `Debug`: it holds the secret.
#[derive(Serialize, JsonSchema)]
#[allow(missing_debug_implementations)]
pub struct TokenCreated {
    #[serde(flatten)]
    pub details: Token,
    /// The token. Shown once; it cannot be retrieved later.
    pub token: String,
}

pub async fn create(pool: &PgPool, user_id: Uuid, new: NewToken) -> Result<TokenCreated> {
    let token = format!("{PAT_PREFIX}{}", secret::random());
    let scopes: Vec<String> = new.scopes.iter().map(ToString::to_string).collect();
    let details = sqlx::query_as!(
        Token,
        "INSERT INTO personal_access_tokens (user_id, name, prefix, token_hash, scopes, expires_at)
         VALUES ($1, $2, left($3, 8), $4, $5, $6)
         RETURNING id, name, prefix, scopes, created_at, expires_at, last_used_at, revoked_at",
        user_id,
        new.name.as_str(),
        token,
        secret::hash(&token),
        &scopes,
        new.expires_at,
    )
    .fetch_one(pool)
    .await?;
    Ok(TokenCreated { details, token })
}

/// Newest first, revoked ones included.
pub async fn list(pool: &PgPool, user_id: Uuid) -> Result<Vec<Token>> {
    let tokens = sqlx::query_as!(
        Token,
        "SELECT id, name, prefix, scopes, created_at, expires_at, last_used_at, revoked_at
         FROM personal_access_tokens WHERE user_id = $1 ORDER BY created_at DESC",
        user_id,
    );
    Ok(tokens.fetch_all(pool).await?)
}

/// Revoking a token again changes nothing.
pub async fn revoke(pool: &PgPool, user_id: Uuid, id: Uuid) -> Result<()> {
    let found = sqlx::query!(
        "UPDATE personal_access_tokens SET revoked_at = coalesce(revoked_at, now())
         WHERE id = $1 AND user_id = $2",
        id,
        user_id,
    )
    .execute(pool)
    .await?;
    if found.rows_affected() == 0 {
        return Err(AppError::NotFound("Token not found".into()));
    }
    Ok(())
}
