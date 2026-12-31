//! Signing in and out.

use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode, header},
    response::{AppendHeaders, IntoResponse, NoContent, Response},
};
use chrono::TimeDelta;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{
    html::{escape, page},
    route::Api,
};
use crate::{
    auth::{
        caller::BrowserSession,
        cookies,
        google::{Identity, LoginError},
        secret, sessions, signed,
    },
    error::{AppError, Result},
    extract::{Check, Query},
    server::AppState,
    services::access,
};

pub const AUTHORIZE_PATH: &str = "/oauth/authorize";
const LOGIN_PATH: &str = "/api/auth/login";

/// Holds a `SignIn` while the person is at Google.
const COOKIE: &str = "darkroom_oidc";
const COOKIE_PATH: &str = "/api/auth";
const LIFETIME: TimeDelta = TimeDelta::minutes(10);

pub fn routes(api: Api) -> Api {
    api.tag("auth")
        .get(LOGIN_PATH, "Sign in with Google", login)
        .get("/api/auth/callback", "Where Google sends the browser back to", callback)
        .post("/api/auth/logout", "Sign out", logout)
        .get("/api/me", "Who is signed in, and the CSRF token for writes", me)
}

/// A sign-in under way.
#[derive(Debug, Serialize, Deserialize)]
struct SignIn {
    state: String,
    nonce: String,
    verifier: String,
    /// The app connection to go back to afterwards.
    oauth_query: Option<String>,
}

impl SignIn {
    /// Where to go to try again, or to carry on.
    fn oauth_url(&self) -> Option<String> {
        self.oauth_query.as_ref().map(|query| format!("{AUTHORIZE_PATH}?{query}"))
    }
}

async fn login(State(state): State<AppState>) -> Result<Response> {
    start(&state, None).await
}

/// Sends the browser to Google. `oauth_query` brings it back to connecting an app.
pub async fn start(state: &AppState, oauth_query: Option<String>) -> Result<Response> {
    let sign_in = SignIn {
        state: secret::random(),
        nonce: secret::random(),
        verifier: secret::random(),
        oauth_query,
    };
    let url = state.oidc.authorization_url(&sign_in.state, &sign_in.nonce, &sign_in.verifier);
    match url.await {
        Ok(url) => {
            let sealed = signed::seal(state.settings.signing_key(), COOKIE, &sign_in, LIFETIME)?;
            let cookie = cookies::set(COOKIE, &sealed, COOKIE_PATH, LIFETIME);
            Ok(redirect(url.as_str(), [cookie]))
        }
        Err(error) => {
            log(&error);
            // 503, not 502: Cloudflare replaces an origin's 502 with its own page.
            let status = StatusCode::SERVICE_UNAVAILABLE;
            let message = "Google sign-in is unavailable. Please try again.";
            Ok(failed(status, message, sign_in.oauth_url().as_deref()))
        }
    }
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(default)]
struct Callback {
    code: String,
    state: String,
    error: String,
}

impl Check for Callback {}

async fn callback(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<Callback>,
) -> Result<Response> {
    const CANCELLED: &str = "Sign-in was cancelled or failed.";
    const UNVERIFIABLE: &str = "Sign-in could not be verified. Please try again.";
    let bad = StatusCode::BAD_REQUEST;

    let sealed = cookies::get(&headers, COOKIE).unwrap_or_default();
    let key = state.settings.signing_key();
    let Some(sign_in) = signed::open::<SignIn>(key, COOKIE, sealed) else {
        let expired = "Sign-in session expired. Please try again.";
        let message = if query.error.is_empty() { expired } else { CANCELLED };
        return Ok(failed(bad, message, None));
    };
    if !secret::same(&query.state, &sign_in.state) {
        return Ok(failed(bad, UNVERIFIABLE, None));
    }
    let next = sign_in.oauth_url();
    let next = next.as_deref();
    if !query.error.is_empty() {
        return Ok(failed(bad, CANCELLED, next));
    }
    if query.code.is_empty() {
        return Ok(failed(bad, UNVERIFIABLE, next));
    }

    let identity = state.oidc.exchange(&query.code, &sign_in.verifier, &sign_in.nonce).await;
    let identity = match identity {
        Ok(identity) => identity,
        Err(error) => {
            log(&error);
            return Ok(failed(bad, UNVERIFIABLE, next));
        }
    };
    if let Some(refusal) = refusal(&state, &identity) {
        return Ok(failed(StatusCode::FORBIDDEN, refusal, next));
    }
    let raw = access::sign_in(&state.pool, &identity).await?;
    let session = cookies::set(sessions::COOKIE, &raw, "/", sessions::LONGEST);
    Ok(redirect(next.unwrap_or("/"), [cookies::forget(COOKIE, COOKIE_PATH), session]))
}

fn refusal(state: &AppState, identity: &Identity) -> Option<&'static str> {
    if !identity.email_verified {
        return Some("Your Google email address is not verified.");
    }
    let allowed = access::is_allowed(&state.settings.allowed_emails, &identity.email);
    (!allowed).then_some("This Google account is not authorised to use Darkroom.")
}

fn log(error: &LoginError) {
    tracing::warn!(?error, "sign-in failed: {error}");
}

fn redirect(to: &str, cookies: impl IntoIterator<Item = String>) -> Response {
    let cookies = AppendHeaders(cookies.into_iter().map(|cookie| (header::SET_COOKIE, cookie)));
    let headers = [(header::CACHE_CONTROL, "no-store"), (header::LOCATION, to)];
    (StatusCode::FOUND, headers, cookies).into_response()
}

/// A page that says what went wrong, with a link to try again.
fn failed(status: StatusCode, message: &str, retry: Option<&str>) -> Response {
    let (message, retry) = (escape(message), escape(retry.unwrap_or(LOGIN_PATH)));
    let main = format!("<h1>Darkroom</h1><p>{message}</p><p><a href='{retry}'>Try again</a></p>");
    page(status, &main)
}

async fn logout(
    BrowserSession(session): BrowserSession,
    State(state): State<AppState>,
) -> Result<Response> {
    sessions::delete(&state.pool, session.id).await?;
    let cookie = [(header::SET_COOKIE, cookies::forget(sessions::COOKIE, "/"))];
    Ok((AppendHeaders(cookie), NoContent).into_response())
}

#[derive(Debug, Serialize, JsonSchema)]
struct Me {
    email: String,
    name: String,
    csrf_token: String,
}

async fn me(
    BrowserSession(session): BrowserSession,
    State(state): State<AppState>,
) -> Result<Json<Me>> {
    let user =
        access::user(&state.pool, session.user_id).await?.ok_or(AppError::Unauthenticated)?;
    Ok(Json(Me { email: user.email, name: user.name, csrf_token: session.csrf_token }))
}
