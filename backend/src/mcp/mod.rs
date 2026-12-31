//! The MCP server at `/mcp`: the same services as the REST API, as tools for Claude.
//!
//! It keeps no sessions, for old and new protocol versions alike. Nothing here sends messages to a
//! client on its own, and this way a deploy does not disconnect anyone.

mod arguments;
mod read;
mod tools;
mod write;

use std::{future::ready, sync::Arc};

use axum::{
    Json, Router,
    extract::{Request, State},
    http::{HeaderMap, HeaderValue, StatusCode, header, request::Parts},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::any_service,
};
use rmcp::{
    ErrorData, RoleServer, ServerHandler,
    handler::server::common::reject_cursor,
    model::{
        CacheScope, CallToolRequestParams, CallToolResponse, Implementation, ListToolsResult,
        PaginatedRequestParams, ProtocolVersion, ServerCapabilities, ServerConfig, Tool,
    },
    service::RequestContext,
    transport::streamable_http_server::{
        StreamableHttpServerConfig, StreamableHttpService, session::never::NeverSessionManager,
    },
};
use serde_json::json;
use sqlx::PgPool;

use tools::{Call, TOOLS};

use crate::{
    auth::{
        bearer,
        principal::{Principal, Scope},
    },
    config::Settings,
    error::AppError,
    server::AppState,
};

#[derive(Debug, Clone)]
struct Darkroom {
    pool: PgPool,
}

impl ServerHandler for Darkroom {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("darkroom", env!("CARGO_PKG_VERSION")))
    }

    fn list_tools(
        &self,
        request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> impl Future<Output = Result<ListToolsResult, ErrorData>> {
        let mut list = ListToolsResult::with_all_items(TOOLS.list());
        if context.protocol_version() >= Some(ProtocolVersion::V_2026_07_28) {
            list.ttl_ms = Some(0);
            list.cache_scope = Some(CacheScope::Public);
        }
        ready(reject_cursor(request.as_ref()).map(|()| list))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let parts = context.extensions.get::<Parts>();
        let Some(who) = parts.and_then(|parts| parts.extensions.get::<Principal>()) else {
            return Err(ErrorData::internal_error("Not authenticated.", None)); // `guard` was skipped
        };
        let call = Call { pool: self.pool.clone(), who: who.clone() };
        let arguments = request.arguments.unwrap_or_default();
        match TOOLS.call(&request.name, call, arguments).await {
            Some(result) => Ok(result.into()),
            None => Err(ErrorData::invalid_params(format!("Unknown tool: {}", request.name), None)),
        }
    }

    fn get_tool(&self, name: &str) -> Option<Tool> {
        TOOLS.get(name).cloned()
    }
}

/// The routes to merge into the app.
pub fn router(state: &AppState) -> Router<AppState> {
    let config = StreamableHttpServerConfig::default()
        .with_legacy_session_mode(false)
        .with_json_response(true)
        .disable_allowed_hosts() // `guard` checks both, and answers 421 for a wrong Host
        .disable_allowed_origins();
    let handler = Darkroom { pool: state.pool.clone() };
    let service = StreamableHttpService::new(
        move || Ok(handler.clone()),
        Arc::new(NeverSessionManager::default()),
        config,
    );
    Router::new()
        .route("/mcp", any_service(service.clone()))
        .route("/mcp/", any_service(service))
        .route_layer(middleware::from_fn_with_state(state.clone(), guard))
}

/// The URL that OAuth tokens for this server are issued for.
#[must_use]
pub fn resource(settings: &Settings) -> String {
    format!("{}/mcp", settings.base())
}

/// Only our own host and pages, and only with a live token.
async fn guard(State(state): State<AppState>, mut request: Request, next: Next) -> Response {
    if !host_is_ours(request.headers(), &state.settings) {
        return (StatusCode::MISDIRECTED_REQUEST, "Invalid Host header").into_response();
    }
    if !origin_is_ours(request.headers(), &state.settings) {
        return (StatusCode::FORBIDDEN, "Invalid Origin header").into_response();
    }
    let Some(token) = bearer::token(request.headers()) else {
        return challenge(&state.settings, StatusCode::UNAUTHORIZED, None);
    };
    match bearer::verify(&state.pool, token, Some(&resource(&state.settings))).await {
        Ok(Some(principal)) if principal.has(Scope::Read) => {
            request.extensions_mut().insert(principal);
            next.run(request).await
        }
        Ok(Some(_)) => {
            let refusal = ("insufficient_scope", "Required scope: films:read");
            challenge(&state.settings, StatusCode::FORBIDDEN, Some(refusal))
        }
        Ok(None) => {
            let refusal = ("invalid_token", "Authentication required");
            challenge(&state.settings, StatusCode::UNAUTHORIZED, Some(refusal))
        }
        Err(error) => AppError::into_response(error),
    }
}

/// Protects a server on a local network from pages that point their own name at it.
fn host_is_ours(headers: &HeaderMap, settings: &Settings) -> bool {
    let Some(host) = only(headers, header::HOST) else { return false };
    let name = match host.rsplit_once(':') {
        Some((name, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => name,
        _ => host,
    };
    settings.public_base_url.host_str().is_some_and(|ours| ours.eq_ignore_ascii_case(name))
}

/// A browser always says which page is calling; other clients send no Origin.
fn origin_is_ours(headers: &HeaderMap, settings: &Settings) -> bool {
    !headers.contains_key(header::ORIGIN)
        || only(headers, header::ORIGIN)
            .is_some_and(|origin| origin.eq_ignore_ascii_case(&settings.origin()))
}

fn only(headers: &HeaderMap, name: header::HeaderName) -> Option<&str> {
    let mut values = headers.get_all(name).iter();
    let first = values.next()?.to_str().ok()?;
    values.next().is_none().then_some(first)
}

/// A refusal that tells the client where to sign in (RFC 9728). With no token there is no error to
/// report (RFC 6750, section 3.1).
fn challenge(settings: &Settings, status: StatusCode, refusal: Option<(&str, &str)>) -> Response {
    let metadata = format!(
        r#"resource_metadata="{}/.well-known/oauth-protected-resource/mcp""#,
        settings.base()
    );
    let value = match refusal {
        Some((error, description)) => {
            format!(r#"Bearer error="{error}", error_description="{description}", {metadata}"#)
        }
        None => format!("Bearer {metadata}"),
    };
    let (error, description) = refusal.unwrap_or(("invalid_token", "Authentication required"));
    let body = Json(json!({ "error": error, "error_description": description }));
    let mut response = (status, body).into_response();
    if let Ok(value) = HeaderValue::from_str(&value) {
        response.headers_mut().insert(header::WWW_AUTHENTICATE, value);
    }
    response
}
