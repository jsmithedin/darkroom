//! The OAuth 2.1 server that lets Claude and other apps connect: registering an app, codes, and
//! tokens that are replaced each time they are refreshed.

use std::collections::BTreeSet;

use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use schemars::JsonSchema;
use serde::Serialize;
use sqlx::{PgConnection, PgPool};
use url::Url;
use uuid::Uuid;

use crate::{
    auth::{bearer::OAUTH_ACCESS_PREFIX, google::pkce_challenge, principal::Scope, secret},
    error::{AppError, Result},
};

const REFRESH_PREFIX: &str = "drr_";
const ACCESS_SECONDS: i32 = 3600;
const REGISTRATIONS_A_MINUTE: i64 = 20;
/// Anyone may register, so apps that never signed in are kept to this many.
const UNUSED_CLIENTS: i64 = 200;

/// An error answer as RFC 6749 describes it.
#[derive(Debug, thiserror::Error)]
pub enum OAuthError {
    #[error("{error}: {description}")]
    Refused { error: &'static str, description: &'static str, status: StatusCode },
    #[error(transparent)]
    App(#[from] AppError),
}

impl OAuthError {
    #[must_use]
    pub fn refused(error: &'static str, description: &'static str) -> Self {
        Self::Refused { error, description, status: StatusCode::BAD_REQUEST }
    }
}

impl From<sqlx::Error> for OAuthError {
    fn from(error: sqlx::Error) -> Self {
        Self::App(error.into())
    }
}

/// A registered app.
#[derive(Debug)]
pub struct Client {
    pub id: String,
    pub name: String,
    pub redirect_uris: Vec<String>,
    pub created_at: DateTime<Utc>,
}

/// What a person has agreed to, once they have.
#[derive(Debug)]
pub struct Grant<'a> {
    pub client_id: &'a str,
    pub redirect_uri: &'a str,
    pub code_challenge: &'a str,
    pub resource: &'a str,
    pub scopes: &'a BTreeSet<Scope>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Tokens {
    pub access_token: String,
    pub token_type: &'static str,
    pub expires_in: i32,
    pub refresh_token: String,
    pub scope: String,
}

/// The scopes in a space-separated list, or `None` if it is empty or names one we do not have.
#[must_use]
pub fn scopes(list: &str) -> Option<BTreeSet<Scope>> {
    let scopes: Option<BTreeSet<Scope>> = list.split_whitespace().map(Scope::parse).collect();
    scopes.filter(|scopes| !scopes.is_empty())
}

/// Whether an app may ask for people to be sent to `uri`: HTTPS, or HTTP on their own computer.
#[must_use]
pub fn valid_redirect_uri(uri: &str) -> bool {
    /// We add these ourselves, so an address that already has one could be mistaken for an answer.
    const OURS: [&str; 6] = ["code", "error", "error_description", "error_uri", "state", "iss"];

    let Some((_, rest)) = uri.split_once("://") else { return false };
    let authority = rest.split(['/', '?']).next().unwrap_or_default();
    if !uri.bytes().all(|b| b.is_ascii_graphic())
        || uri.contains(['\\', '#'])
        || authority.is_empty() // which `Url` would fill in from the path
        || authority.contains('@')
    {
        return false;
    }
    let Ok(url) = Url::parse(uri) else { return false };
    let local = matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    (url.scheme() == "https" || (url.scheme() == "http" && local))
        && url.port() != Some(0)
        && !url.query_pairs().any(|(key, _)| OURS.contains(&key.as_ref()))
}

/// Records a new app, or `None` if there have been too many in the last minute.
pub async fn register(
    pool: &PgPool,
    name: &str,
    redirect_uris: &[String],
) -> Result<Option<Client>> {
    let mut tx = pool.begin().await?;
    // One at a time, so that two at once cannot both take the last place.
    sqlx::query!("SELECT pg_advisory_xact_lock(hashtext('darkroom:oauth:register'))")
        .execute(&mut *tx)
        .await?;
    let recent = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM oauth_clients
           WHERE created_at > now() - interval '1 minute'"#
    )
    .fetch_one(&mut *tx)
    .await?;
    if recent >= REGISTRATIONS_A_MINUTE {
        return Ok(None);
    }
    // Make room by dropping the oldest unused ones. Refusing instead would let anyone who fills
    // the table lock the real app out.
    sqlx::query!(
        "DELETE FROM oauth_clients WHERE id IN (
             SELECT c.id FROM oauth_clients c
             WHERE NOT EXISTS (SELECT 1 FROM oauth_tokens t WHERE t.client_id = c.id)
               AND NOT EXISTS (SELECT 1 FROM oauth_codes o WHERE o.client_id = c.id)
               AND NOT EXISTS (SELECT 1 FROM audit_events e WHERE e.client_id = c.id)
             ORDER BY c.created_at DESC, c.id
             OFFSET $1)",
        UNUSED_CLIENTS - 1,
    )
    .execute(&mut *tx)
    .await?;
    let name = if name.trim().is_empty() { "Unnamed client" } else { name.trim() };
    let client = sqlx::query_as!(
        Client,
        "INSERT INTO oauth_clients (id, name, redirect_uris) VALUES ($1, $2, $3)
         RETURNING id, name, redirect_uris, created_at",
        secret::random(),
        name,
        redirect_uris,
    )
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Some(client))
}

pub async fn client(pool: &PgPool, id: &str) -> Result<Option<Client>> {
    let ours = |b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'_';
    if !(1..=64).contains(&id.len()) || !id.bytes().all(ours) {
        return Ok(None);
    }
    let client = sqlx::query_as!(
        Client,
        "SELECT id, name, redirect_uris, created_at FROM oauth_clients WHERE id = $1",
        id,
    );
    Ok(client.fetch_optional(pool).await?)
}

/// A new code, good for one minute and one use. `None` if this consent, `id`, already gave one.
pub async fn issue_code(
    pool: &PgPool,
    id: Uuid,
    user_id: Uuid,
    grant: &Grant<'_>,
) -> Result<Option<String>> {
    let code = secret::random();
    let scopes: Vec<String> = grant.scopes.iter().map(ToString::to_string).collect();
    let issued = sqlx::query!(
        "INSERT INTO oauth_codes (id, user_id, client_id, code_hash, code_challenge, redirect_uri,
                                  resource, scopes, created_at, expires_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, now(), now() + interval '60 seconds')
         ON CONFLICT (id) DO NOTHING",
        id,
        user_id,
        grant.client_id,
        secret::hash(&code),
        grant.code_challenge,
        grant.redirect_uri,
        grant.resource,
        &scopes,
    )
    .execute(pool)
    .await?;
    Ok((issued.rows_affected() == 1).then_some(code))
}

/// What an app sends to trade its code for tokens.
#[derive(Debug)]
pub struct Exchange<'a> {
    pub client_id: &'a str,
    pub code: &'a str,
    pub verifier: &'a str,
    pub redirect_uri: &'a str,
    pub resource: Option<&'a str>,
}

/// Trades a code for tokens.
pub async fn exchange(pool: &PgPool, sent: &Exchange<'_>) -> Result<Tokens, OAuthError> {
    let invalid =
        || OAuthError::refused("invalid_grant", "The authorization code is invalid or expired.");
    // On its own, not in a transaction: whatever happens next, the code is spent, so a wrong guess
    // cannot be tried again. Of two requests at once, only one gets the row.
    let code = sqlx::query!(
        r#"UPDATE oauth_codes c SET consumed_at = now()
           FROM users u
           WHERE c.code_hash = $1 AND c.client_id = $2 AND c.consumed_at IS NULL
             AND u.id = c.user_id
           RETURNING c.user_id, c.redirect_uri, c.resource, c.scopes, c.code_challenge,
                     c.expires_at > now() AND u.is_active AS "usable!""#,
        secret::hash(sent.code),
        sent.client_id,
    )
    .fetch_optional(pool)
    .await?
    .filter(|code| code.usable)
    .ok_or_else(invalid)?;
    if sent.redirect_uri != code.redirect_uri {
        let description = "The redirect URI does not match the request.";
        return Err(OAuthError::refused("invalid_grant", description));
    }
    if sent.resource.is_some_and(|resource| resource != code.resource) {
        let description = "The resource does not match the request.";
        return Err(OAuthError::refused("invalid_target", description));
    }
    if !valid_verifier(sent.verifier)
        || !secret::same(&pkce_challenge(sent.verifier), &code.code_challenge)
    {
        let description = "The code verifier does not match the challenge.";
        return Err(OAuthError::refused("invalid_grant", description));
    }
    let mut conn = pool.acquire().await?;
    let family = Family {
        id: Uuid::new_v4(),
        client_id: sent.client_id,
        user_id: code.user_id,
        resource: &code.resource,
    };
    issue_tokens(&mut conn, &family, &code.scopes).await
}

/// RFC 7636, section 4.1.
fn valid_verifier(verifier: &str) -> bool {
    (43..=128).contains(&verifier.len())
        && verifier.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._~".contains(&b))
}

/// The tokens that descend from one sign-in.
struct Family<'a> {
    id: Uuid,
    client_id: &'a str,
    user_id: Uuid,
    resource: &'a str,
}

async fn issue_tokens(
    db: &mut PgConnection,
    family: &Family<'_>,
    scopes: &[String],
) -> Result<Tokens, OAuthError> {
    let access_token = format!("{OAUTH_ACCESS_PREFIX}{}", secret::random());
    let refresh_token = format!("{REFRESH_PREFIX}{}", secret::random());
    sqlx::query!(
        "INSERT INTO oauth_tokens (client_id, user_id, family_id, access_token_hash,
                                   refresh_token_hash, resource, scopes, created_at,
                                   access_expires_at, refresh_expires_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, now(), now() + make_interval(secs => $8),
                 now() + interval '30 days')",
        family.client_id,
        family.user_id,
        family.id,
        secret::hash(&access_token),
        secret::hash(&refresh_token),
        family.resource,
        scopes,
        f64::from(ACCESS_SECONDS),
    )
    .execute(db)
    .await?;
    let scope = scopes.join(" ");
    Ok(Tokens {
        access_token,
        token_type: "Bearer",
        expires_in: ACCESS_SECONDS,
        refresh_token,
        scope,
    })
}

/// Trades a refresh token for new tokens. `scope` may ask for less than before, never more.
pub async fn refresh(
    pool: &PgPool,
    client_id: &str,
    refresh_token: &str,
    scope: Option<&str>,
) -> Result<Tokens, OAuthError> {
    let invalid =
        || OAuthError::refused("invalid_grant", "The refresh token is invalid or expired.");
    let mut tx = pool.begin().await?;
    let stored = sqlx::query!(
        r#"SELECT t.id, t.user_id, t.family_id, t.resource, t.scopes,
                  t.rotated_at IS NOT NULL OR t.revoked_at IS NOT NULL AS "used!",
                  t.refresh_expires_at > now() AND u.is_active AS "usable!"
           FROM oauth_tokens t JOIN users u ON u.id = t.user_id
           WHERE t.refresh_token_hash = $1 AND t.client_id = $2
           FOR UPDATE OF t"#,
        secret::hash(refresh_token),
        client_id,
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(invalid)?;
    if stored.used {
        // One that has been replaced should never come back: someone may have copied it.
        revoke_family(&mut tx, stored.family_id).await?;
        tx.commit().await?;
        return Err(invalid());
    }
    if !stored.usable {
        return Err(invalid());
    }
    let scopes = match scope {
        None => stored.scopes,
        Some(scope) => {
            let asked: BTreeSet<&str> = scope.split_whitespace().collect();
            if asked.is_empty() || !asked.iter().all(|a| stored.scopes.iter().any(|s| s == a)) {
                let description = "Scopes cannot be widened when refreshing.";
                return Err(OAuthError::refused("invalid_scope", description));
            }
            asked.into_iter().map(str::to_owned).collect()
        }
    };
    sqlx::query!("UPDATE oauth_tokens SET rotated_at = now() WHERE id = $1", stored.id)
        .execute(&mut *tx)
        .await?;
    let family = Family {
        id: stored.family_id,
        client_id,
        user_id: stored.user_id,
        resource: &stored.resource,
    };
    let tokens = issue_tokens(&mut tx, &family, &scopes).await?;
    tx.commit().await?;
    Ok(tokens)
}

async fn revoke_family(db: &mut PgConnection, family_id: Uuid) -> Result<()> {
    sqlx::query!(
        "UPDATE oauth_tokens SET revoked_at = now() WHERE family_id = $1 AND revoked_at IS NULL",
        family_id,
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Revokes an access or refresh token and every other token from the same sign-in. A token we do
/// not know, or that belongs to another app, is ignored (RFC 7009).
pub async fn revoke(pool: &PgPool, client_id: &str, token: &str) -> Result<()> {
    let mut conn = pool.acquire().await?;
    let family = sqlx::query_scalar!(
        "SELECT family_id FROM oauth_tokens
         WHERE (access_token_hash = $1 OR refresh_token_hash = $1) AND client_id = $2",
        secret::hash(token),
        client_id,
    )
    .fetch_optional(&mut *conn)
    .await?;
    match family {
        Some(family) => revoke_family(&mut conn, family).await,
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redirect_addresses_are_https_or_this_computer() {
        for good in [
            "https://claude.ai/api/mcp/auth_callback",
            "https://client.example/callback?mode=mcp",
            "http://localhost:36419/callback",
            "http://127.0.0.1:1/cb",
            "http://[::1]:36419/callback",
        ] {
            assert!(valid_redirect_uri(good), "{good}");
        }
        for bad in [
            "",
            "client.example/callback",
            "https:client.example",
            "http://client.example/callback",
            "http://localhost.evil.example/",
            "darkroom://callback",
            "javascript://localhost/%0aalert(1)",
            "https://",
            "https:///callback",
            "https://client.example/#x",
            "https://client.example/#",
            "https://client.example\\@evil.example/",
            "https://user@client.example/",
            "https://@client.example/",
            "http://localhost@evil.example/",
            "https://client.example:0/",
            "https://client.example:99999/",
            "https://client.example/a b",
            "https://client.example/\n",
            "https://client.example/é",
            "https://client.example/?code=1",
            "https://client.example/?a=b&st%61te=1",
        ] {
            assert!(!valid_redirect_uri(bad), "{bad}");
        }
    }

    #[test]
    fn verifiers_follow_the_standard() {
        let long = |n| "a".repeat(n);
        assert!(valid_verifier(&long(43)) && valid_verifier(&long(128)));
        assert!(valid_verifier(&format!("{}-._~", long(40))));
        for bad in [long(42), long(129), format!("{}+", long(43)), format!("{}é", long(43))] {
            assert!(!valid_verifier(&bad), "{bad}");
        }
    }

    #[test]
    fn scope_lists_are_known_names_and_never_empty() {
        let both = BTreeSet::from([Scope::Read, Scope::Write]);
        assert_eq!(scopes("films:write films:read  films:read"), Some(both));
        for bad in ["", " ", "films:admin", "films:read films:admin"] {
            assert_eq!(scopes(bad), None, "{bad}");
        }
    }
}
