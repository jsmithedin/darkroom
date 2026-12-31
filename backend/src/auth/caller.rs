//! What a route asks for: `Reader`, `Writer` or `BrowserSession`. A handler that takes one cannot
//! run without it, and cannot forget the CSRF check, which happens here.

use axum::{
    extract::FromRequestParts,
    http::{HeaderMap, header, request::Parts},
};

use super::{
    bearer, cookies,
    principal::{Principal, Scope},
    secret,
    sessions::{self, Session},
};
use crate::{
    config::Settings,
    error::{AppError, Result},
    server::AppState,
};

pub const CSRF_HEADER: &str = "x-csrf-token";

/// Someone who may read.
#[derive(Debug)]
pub struct Reader(pub Principal);

/// Someone who may change things.
#[derive(Debug)]
pub struct Writer(pub Principal);

/// The person themselves, in the web app. A token is refused, whatever its scopes.
#[derive(Debug)]
pub struct BrowserSession(pub Session);

/// Whoever opened the page, signed in or not. A handler that writes must call `check_csrf` itself.
#[derive(Debug)]
pub struct Visitor(pub Option<Session>);

impl FromRequestParts<AppState> for Visitor {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self> {
        signed_in(&parts.headers, state).await.map(Self)
    }
}

async fn signed_in(headers: &HeaderMap, state: &AppState) -> Result<Option<Session>> {
    match cookies::get(headers, sessions::COOKIE) {
        Some(raw) => sessions::find(&state.pool, raw).await,
        None => Ok(None),
    }
}

impl FromRequestParts<AppState> for Reader {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self> {
        with_scope(parts, state, Scope::Read).await.map(Self)
    }
}

impl FromRequestParts<AppState> for Writer {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self> {
        with_scope(parts, state, Scope::Write).await.map(Self)
    }
}

impl FromRequestParts<AppState> for BrowserSession {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self> {
        match Caller::of(parts, state).await? {
            Caller::Browser(session) => Ok(Self(session)),
            Caller::Token(_) => {
                Err(AppError::Forbidden("This action needs a browser session".into()))
            }
        }
    }
}

async fn with_scope(parts: &Parts, state: &AppState, wanted: Scope) -> Result<Principal> {
    let principal = match Caller::of(parts, state).await? {
        Caller::Browser(session) => session.principal(),
        Caller::Token(principal) => principal,
    };
    if principal.has(wanted) { Ok(principal) } else { Err(AppError::Scope(wanted.as_str())) }
}

enum Caller {
    Browser(Session),
    Token(Principal),
}

impl Caller {
    /// A request with an `Authorization` header stands or falls by it: a bad token never falls
    /// back to the cookie.
    async fn of(parts: &Parts, state: &AppState) -> Result<Self> {
        if parts.headers.contains_key(header::AUTHORIZATION) {
            let token = bearer::token(&parts.headers).ok_or(AppError::Unauthenticated)?;
            let principal = bearer::verify(&state.pool, token, None).await?;
            return principal.map(Self::Token).ok_or(AppError::Unauthenticated);
        }
        let session = signed_in(&parts.headers, state).await?.ok_or(AppError::Unauthenticated)?;
        if !parts.method.is_safe() {
            let sent = parts.headers.get(CSRF_HEADER).and_then(|value| value.to_str().ok());
            check_csrf(&parts.headers, &state.settings, &session, sent.unwrap_or_default())?;
        }
        Ok(Self::Browser(session))
    }
}

/// Another site can make a browser send our cookie, but not our `Origin` or the session's token.
pub fn check_csrf(
    headers: &HeaderMap,
    settings: &Settings,
    session: &Session,
    sent: &str,
) -> Result<()> {
    let origin = headers.get(header::ORIGIN).and_then(|value| value.to_str().ok());
    if origin != Some(settings.origin().as_str()) {
        return Err(AppError::Forbidden("Bad origin".into()));
    }
    if !secret::same(sent, &session.csrf_token) {
        return Err(AppError::Forbidden("Missing or invalid CSRF token".into()));
    }
    Ok(())
}
