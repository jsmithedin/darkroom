//! `Authorization: Bearer` credentials.

use axum::http::{HeaderMap, header};
use sqlx::PgPool;

use super::{
    principal::{Principal, Via, scopes},
    secret,
};
use crate::error::Result;

pub const PAT_PREFIX: &str = "drk_";
pub const OAUTH_ACCESS_PREFIX: &str = "dro_";

/// The bearer token of a request, if it sent one.
#[must_use]
pub fn token(headers: &HeaderMap) -> Option<&str> {
    let (scheme, token) = headers.get(header::AUTHORIZATION)?.to_str().ok()?.split_once(' ')?;
    scheme.eq_ignore_ascii_case("bearer").then_some(token)
}

/// Who holds `raw`, or `None` if it is unknown, revoked or expired, or its user is switched off.
///
/// Personal access tokens work anywhere. OAuth access tokens are bound to the MCP endpoint
/// (RFC 8707), so they only count when `audience` is that endpoint's URL.
pub async fn verify(pool: &PgPool, raw: &str, audience: Option<&str>) -> Result<Option<Principal>> {
    if raw.starts_with(PAT_PREFIX) {
        return pat(pool, raw).await;
    }
    match audience {
        Some(audience) if raw.starts_with(OAUTH_ACCESS_PREFIX) => oauth(pool, raw, audience).await,
        _ => Ok(None),
    }
}

async fn pat(pool: &PgPool, raw: &str) -> Result<Option<Principal>> {
    let row = sqlx::query!(
        "UPDATE personal_access_tokens t SET last_used_at = now()
         FROM users u
         WHERE t.token_hash = $1 AND u.id = t.user_id AND u.is_active AND t.revoked_at IS NULL
           AND (t.expires_at IS NULL OR t.expires_at > now())
         RETURNING t.id, t.user_id, t.scopes",
        secret::hash(raw),
    )
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|token| Principal {
        user_id: token.user_id,
        scopes: scopes(&token.scopes),
        via: Via::Pat,
        token_id: Some(token.id),
        client_id: None,
    }))
}

async fn oauth(pool: &PgPool, raw: &str, audience: &str) -> Result<Option<Principal>> {
    let row = sqlx::query!(
        "SELECT t.id, t.user_id, t.scopes, t.client_id
         FROM oauth_tokens t JOIN users u ON u.id = t.user_id
         WHERE t.access_token_hash = $1 AND u.is_active AND t.revoked_at IS NULL
           AND t.access_expires_at > now() AND rtrim(t.resource, '/') = $2",
        secret::hash(raw),
        audience,
    )
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|token| Principal {
        user_id: token.user_id,
        scopes: scopes(&token.scopes),
        via: Via::OAuth,
        token_id: Some(token.id),
        client_id: Some(token.client_id),
    }))
}
