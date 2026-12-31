//! Who may use the app: `ALLOWED_EMAILS`, applied at every sign-in and at start-up.

use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    auth::{google::Identity, sessions},
    error::Result,
};

#[derive(Debug)]
pub struct User {
    pub email: String,
    pub name: String,
}

#[must_use]
pub fn is_allowed(allowed: &[String], email: &str) -> bool {
    allowed.iter().any(|entry| entry.to_lowercase() == email.to_lowercase())
}

/// Switches each user on or off to match the list.
///
/// Every session, personal access token and OAuth check refuses an inactive user, so this one flag
/// covers them all. Nothing is deleted: putting an address back restores access.
pub async fn sync_allowed_users(pool: &PgPool, allowed: &[String]) -> Result<()> {
    let allowed: Vec<String> = allowed.iter().map(|email| email.to_lowercase()).collect();
    sqlx::query!("UPDATE users SET is_active = lower(email::text) = ANY($1)", &allowed)
        .execute(pool)
        .await?;
    Ok(())
}

/// Records someone who has just passed the list, and starts their session.
/// Returns the cookie's value.
pub async fn sign_in(pool: &PgPool, identity: &Identity) -> Result<String> {
    let mut tx = pool.begin().await?;
    let user = sqlx::query_scalar!(
        "INSERT INTO users (email, name, google_sub) VALUES ($1::text::citext, $2, $3)
         ON CONFLICT (google_sub) DO UPDATE
         SET email = excluded.email, name = excluded.name, is_active = true, updated_at = now()
         RETURNING id",
        identity.email,
        identity.name,
        identity.sub,
    )
    .fetch_one(&mut *tx)
    .await?;
    let raw = sessions::create(&mut *tx, user).await?;
    tx.commit().await?;
    Ok(raw)
}

pub async fn user(pool: &PgPool, id: Uuid) -> Result<Option<User>> {
    let user = sqlx::query_as!(
        User,
        r#"SELECT email::text AS "email!", name FROM users WHERE id = $1"#,
        id
    );
    Ok(user.fetch_optional(pool).await?)
}
