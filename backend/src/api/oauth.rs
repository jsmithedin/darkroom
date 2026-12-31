//! How an app connects: discovery, registration, the consent page and tokens (OAuth 2.1).

use std::collections::BTreeSet;

use axum::{
    Json,
    body::to_bytes,
    extract::{RawQuery, Request, State},
    http::{HeaderMap, HeaderName, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::options,
};
use chrono::TimeDelta;
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value, json};
use url::Url;
use uuid::Uuid;

use super::{
    auth::{self, AUTHORIZE_PATH},
    html::{escape, send},
    route::Api,
};
use crate::{
    auth::{
        caller::{Visitor, check_csrf},
        principal::Scope,
        signed,
    },
    domain::input::Text,
    error::{AppError, Result},
    extract::Form,
    mcp,
    server::AppState,
    services::oauth::{self, Client, Exchange, Grant, OAuthError, Tokens},
};

const CONSENT: &str = "oauth-consent";
const CONSENT_PATH: &str = "/oauth/authorize/consent";
const CONSENT_LIFETIME: TimeDelta = TimeDelta::minutes(10);
const REGISTRATION_BYTES: usize = 16 * 1024;
/// While the person is at Google the request waits in a cookie, which holds 4 KB at most.
const QUERY_BYTES: usize = 2_400;
const NO_STORE: (HeaderName, &str) = (header::CACHE_CONTROL, "no-store");
const ANY_ORIGIN: (HeaderName, &str) = (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*");

pub fn routes(api: Api) -> Api {
    let mut api = api
        .tag("oauth")
        .get(SERVER_METADATA, "How to connect an app", server_metadata)
        .get(RESOURCE_METADATA, "Where the MCP server's tokens come from", resource_metadata)
        .post("/oauth/register", "Register an app", register)
        .get(AUTHORIZE_PATH, "Ask the person whether an app may connect", authorize)
        .post(CONSENT_PATH, "The person's answer", consent)
        .post("/oauth/token", "Trade a code or a refresh token for tokens", token)
        .post("/oauth/revoke", "Give up a token", revoke);
    // What browsers ask before they let another site's page call these.
    for path in [SERVER_METADATA, RESOURCE_METADATA] {
        api.router = api.router.route(path, options(async || preflight(StatusCode::OK, "GET")));
    }
    for path in ["/oauth/register", "/oauth/token", "/oauth/revoke"] {
        let answer = async || preflight(StatusCode::NO_CONTENT, "POST");
        api.router = api.router.route(path, options(answer));
    }
    api
}

fn preflight(status: StatusCode, method: &'static str) -> impl IntoResponse {
    let headers = [
        ANY_ORIGIN,
        (header::ACCESS_CONTROL_ALLOW_METHODS, method),
        (header::ACCESS_CONTROL_ALLOW_HEADERS, "Content-Type, MCP-Protocol-Version"),
    ];
    (status, headers)
}

// Discovery.

const SERVER_METADATA: &str = "/.well-known/oauth-authorization-server";
const RESOURCE_METADATA: &str = "/.well-known/oauth-protected-resource/mcp";
const SCOPES: [&str; 2] = [Scope::Read.as_str(), Scope::Write.as_str()];

fn metadata(document: Value) -> Response {
    let headers = [ANY_ORIGIN, (header::CACHE_CONTROL, "public, max-age=3600")];
    (headers, Json(document)).into_response()
}

async fn server_metadata(State(state): State<AppState>) -> Result<Response> {
    let issuer = state.settings.base();
    Ok(metadata(json!({
        "issuer": issuer,
        "authorization_endpoint": format!("{issuer}{AUTHORIZE_PATH}"),
        "token_endpoint": format!("{issuer}/oauth/token"),
        "registration_endpoint": format!("{issuer}/oauth/register"),
        "revocation_endpoint": format!("{issuer}/oauth/revoke"),
        "scopes_supported": SCOPES,
        "code_challenge_methods_supported": ["S256"],
        "authorization_response_iss_parameter_supported": true,
        "response_types_supported": ["code"],
        "grant_types_supported": ["authorization_code", "refresh_token"],
        "token_endpoint_auth_methods_supported": ["none"],
        "revocation_endpoint_auth_methods_supported": ["none"],
    })))
}

async fn resource_metadata(State(state): State<AppState>) -> Result<Response> {
    Ok(metadata(json!({
        "resource": mcp::resource(&state.settings),
        "authorization_servers": [state.settings.base()],
        "scopes_supported": SCOPES,
        "bearer_methods_supported": ["header"],
    })))
}

// Registration.

/// Everything the server supports has one value, so reading the others is only a check.
#[derive(Debug, Deserialize)]
struct Registration {
    client_name: Option<Text<100>>,
    redirect_uris: Vec<Text<2048>>,
    #[serde(default, rename = "token_endpoint_auth_method")]
    _auth_method: AuthMethod,
    #[serde(default = "code_grant")]
    grant_types: Vec<GrantType>,
    #[serde(default, rename = "response_types")]
    _response_types: [ResponseType; 1],
    software_statement: Option<Value>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum AuthMethod {
    #[default]
    None,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ResponseType {
    #[default]
    Code,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum GrantType {
    AuthorizationCode,
    RefreshToken,
}

fn code_grant() -> Vec<GrantType> {
    vec![GrantType::AuthorizationCode]
}

impl Registration {
    fn is_valid(&self) -> bool {
        let named = self.client_name.as_ref().is_none_or(|name| {
            !name.as_str().is_empty() && !name.as_str().contains(|c: char| c.is_ascii_control())
        });
        named
            && (1..=10).contains(&self.redirect_uris.len())
            && self.grant_types.contains(&GrantType::AuthorizationCode)
    }
}

async fn register(State(state): State<AppState>, request: Request) -> Result<Response> {
    let answer = new_client(&state, request).await.map(|client| {
        let body = json!({
            "client_id": client.id,
            "client_id_issued_at": client.created_at.timestamp(),
            "client_name": client.name,
            "redirect_uris": client.redirect_uris,
            "token_endpoint_auth_method": "none",
            "grant_types": ["authorization_code", "refresh_token"],
            "response_types": ["code"],
        });
        (StatusCode::CREATED, [NO_STORE], Json(body))
    });
    let headers = [ANY_ORIGIN, (header::ACCESS_CONTROL_EXPOSE_HEADERS, "Retry-After")];
    Ok((headers, answer).into_response())
}

async fn new_client(state: &AppState, request: Request) -> Result<Client, OAuthError> {
    const INVALID: &str = "invalid_client_metadata";
    let refused =
        |status, description| Err(OAuthError::Refused { error: INVALID, description, status });
    let kind = request.headers().get(header::CONTENT_TYPE).and_then(|kind| kind.to_str().ok());
    let kind = kind.unwrap_or_default().split(';').next().unwrap_or_default().trim();
    if !kind.eq_ignore_ascii_case("application/json") {
        let status = StatusCode::UNSUPPORTED_MEDIA_TYPE;
        return refused(status, "Send a JSON registration document.");
    }
    let Ok(body) = to_bytes(request.into_body(), REGISTRATION_BYTES).await else {
        return refused(StatusCode::PAYLOAD_TOO_LARGE, "Registration document is too large.");
    };
    let invalid = "The client metadata is invalid.";
    let Ok(new) = serde_json::from_slice::<Registration>(&body) else {
        return refused(StatusCode::BAD_REQUEST, invalid);
    };
    if new.software_statement.is_some() {
        let description = "Software statements are unsupported.";
        return Err(OAuthError::refused("unapproved_software_statement", description));
    }
    if !new.is_valid() {
        return refused(StatusCode::BAD_REQUEST, invalid);
    }
    let uris: Vec<String> = new.redirect_uris.into_iter().map(Text::into_string).collect();
    if !uris.iter().all(|uri| oauth::valid_redirect_uri(uri)) {
        let description = "Use a valid HTTPS or HTTP loopback redirect URI.";
        return Err(OAuthError::refused("invalid_redirect_uri", description));
    }
    let name = new.client_name.map(Text::into_string).unwrap_or_default();
    let client = oauth::register(&state.pool, &name, &uris).await?;
    client.ok_or(OAuthError::Refused {
        error: "temporarily_unavailable",
        description: "Too many registrations. Try again later.",
        status: StatusCode::TOO_MANY_REQUESTS,
    })
}

impl IntoResponse for OAuthError {
    fn into_response(self) -> Response {
        match self {
            Self::App(error) => error.into_response(),
            Self::Refused { error, description, status } => {
                let body = Json(json!({ "error": error, "error_description": description }));
                let mut response = (status, [NO_STORE], body).into_response();
                if status == StatusCode::TOO_MANY_REQUESTS {
                    response.headers_mut().insert(header::RETRY_AFTER, HeaderValue::from(60));
                }
                response
            }
        }
    }
}

// Asking the person.

#[derive(Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
struct Authorization {
    client_id: String,
    redirect_uri: String,
    response_type: String,
    code_challenge: String,
    code_challenge_method: String,
    resource: String,
    scope: Option<String>,
    state: Option<String>,
}

impl Authorization {
    fn scopes(&self) -> Option<BTreeSet<Scope>> {
        self.scope.as_deref().map_or_else(|| Some(BTreeSet::from([Scope::Read])), oauth::scopes)
    }

    /// The scopes asked for, or the error to send back to the app.
    fn check(&self, resource: &str) -> Result<BTreeSet<Scope>, (&'static str, &'static str)> {
        let challenge = self.code_challenge.as_bytes();
        let url_safe = |b: &u8| b.is_ascii_alphanumeric() || b"-_".contains(b);
        if self.response_type != "code" {
            return Err(("unsupported_response_type", "Darkroom supports the code response type."));
        }
        if self.code_challenge_method != "S256"
            || challenge.len() != 43
            || !challenge.iter().all(url_safe)
        {
            return Err(("invalid_request", "A valid S256 PKCE challenge is required."));
        }
        if self.resource != resource {
            let description = "The resource must identify Darkroom's MCP endpoint.";
            return Err(("invalid_target", description));
        }
        self.scopes().ok_or(("invalid_scope", "Darkroom supports films:read and films:write."))
    }

    /// The app, if the person can safely be sent back to where this request says.
    async fn client(&self, state: &AppState) -> Result<Client, OAuthError> {
        let client = oauth::client(&state.pool, &self.client_id).await?;
        client
            .filter(|client| {
                client.redirect_uris.contains(&self.redirect_uri)
                    && oauth::valid_redirect_uri(&self.redirect_uri)
            })
            .ok_or(OAuthError::refused("invalid_request", "Unknown client or redirect URI."))
    }

    /// Sends the person back to the app with an answer.
    fn answer(&self, state: &AppState, status: StatusCode, answer: &[(&str, &str)]) -> Response {
        let mut query = url::form_urlencoded::Serializer::new(String::new());
        query.extend_pairs(answer);
        if let Some(state) = &self.state {
            query.append_pair("state", state);
        }
        query.append_pair("iss", state.settings.base());
        // Added by hand, so that the app gets its own address back exactly as it registered it.
        let uri = &self.redirect_uri;
        let join = match uri.split_once('?') {
            None => "?",
            Some((_, "")) => "",
            Some(_) => "&",
        };
        let location = format!("{uri}{join}{}", query.finish());
        (status, [NO_STORE, (header::LOCATION, &location)]).into_response()
    }
}

async fn authorize(
    Visitor(session): Visitor,
    State(state): State<AppState>,
    RawQuery(query): RawQuery,
) -> Result<Response, OAuthError> {
    let invalid = |description| OAuthError::refused("invalid_request", description);
    let query = query.unwrap_or_default();
    let authorization = Some(&query)
        .filter(|query| query.len() <= QUERY_BYTES)
        // A parameter sent twice is an error here, as the standard asks.
        .and_then(|query| serde_urlencoded::from_str::<Authorization>(query).ok())
        .ok_or(invalid("The authorization request is invalid."))?;
    if authorization.client_id.is_empty() || authorization.redirect_uri.is_empty() {
        return Err(invalid("The client and redirect URI are required."));
    }
    let client = authorization.client(&state).await?;
    let scopes = match authorization.check(&mcp::resource(&state.settings)) {
        Ok(scopes) => scopes,
        Err((error, description)) => {
            let answer = [("error", error), ("error_description", description)];
            return Ok(authorization.answer(&state, StatusCode::FOUND, &answer));
        }
    };
    let Some(session) = session else {
        let query = serde_urlencoded::to_string(&authorization).map_err(AppError::internal)?;
        if query.len() > QUERY_BYTES {
            return Err(invalid("The authorization request is too large."));
        }
        return Ok(auth::start(&state, Some(query)).await?);
    };
    let consent = Consent { id: Uuid::new_v4(), csrf_token: session.csrf_token, authorization };
    let key = state.settings.signing_key();
    let transaction = signed::seal(key, CONSENT, &consent, CONSENT_LIFETIME)?;
    let page = consent_page(&client, &consent.authorization.redirect_uri, &scopes, &transaction);
    Ok(send(StatusCode::OK, page))
}

/// What the page asks the person to agree to, signed so that it cannot be changed on the way back.
#[derive(Debug, Serialize, Deserialize)]
struct Consent {
    /// Becomes the code's id, so that one page gives at most one code.
    id: Uuid,
    csrf_token: String,
    authorization: Authorization,
}

fn consent_page(
    client: &Client,
    redirect_uri: &str,
    scopes: &BTreeSet<Scope>,
    transaction: &str,
) -> String {
    let scopes = scopes.iter().map(|scope| {
        let meaning = match scope {
            Scope::Read => "Read your film records and stock",
            Scope::Write => "Record and edit your film data, including read access",
        };
        format!("<li>{meaning} (<code>{scope}</code>)</li>")
    });
    let scopes = scopes.collect::<String>();
    let url = Url::parse(redirect_uri).ok();
    let host = url.as_ref().and_then(Url::host_str).unwrap_or_default();
    let host = host.trim_matches(['[', ']']); // around an IPv6 address
    format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width">
<title>Authorize Darkroom access</title>
<style>
body{{font:1rem/1.6 system-ui;color-scheme:light dark}}
main{{max-width:36rem;margin:3rem auto;padding:0 1rem}}
code{{overflow-wrap:anywhere}}
button{{font:inherit;min-height:44px;padding:.25rem 1rem}}
form{{display:flex;flex-wrap:wrap;gap:.75rem}}
</style>
</head>
<body><main>
<h1>Authorize Darkroom access</h1>
<p><strong>{name}</strong> requests access to Darkroom.</p>
<p><strong>Redirect host</strong> {host}<br>
<strong>Redirect URI</strong> <code>{uri}</code></p>
<h2>Permissions</h2>
<ul>{scopes}</ul>
<form method="post" action="{CONSENT_PATH}">
<input type="hidden" name="transaction" value="{transaction}">
<button type="submit" name="decision" value="approve">Allow access</button>
<button type="submit" name="decision" value="deny">Deny</button>
</form>
</main></body>
</html>
"#,
        name = escape(&client.name),
        host = escape(host),
        uri = escape(redirect_uri),
    )
}

#[derive(Debug, Deserialize, JsonSchema)]
struct Decided {
    transaction: Text<4096>,
    decision: Decision,
}

#[derive(Debug, PartialEq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum Decision {
    Approve,
    Deny,
}

async fn consent(
    Visitor(session): Visitor,
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<Decided>,
) -> Result<Response, OAuthError> {
    let session = session.ok_or(OAuthError::Refused {
        error: "login_required",
        description: "Sign in before approving access.",
        status: StatusCode::UNAUTHORIZED,
    })?;
    let invalid = |description| OAuthError::refused("invalid_request", description);
    let key = state.settings.signing_key();
    let consent: Consent = signed::open(key, CONSENT, form.transaction.as_str())
        .ok_or(invalid("The consent request is invalid or expired."))?;
    check_csrf(&headers, &state.settings, &session, &consent.csrf_token)?;

    let asked = &consent.authorization;
    asked.client(&state).await?; // it may have been removed since
    let resource = mcp::resource(&state.settings);
    let scopes = match asked.check(&resource) {
        Ok(scopes) if form.decision == Decision::Approve => scopes,
        Ok(_) => {
            let answer = [("error", "access_denied")];
            return Ok(asked.answer(&state, StatusCode::SEE_OTHER, &answer));
        }
        Err((error, description)) => {
            let answer = [("error", error), ("error_description", description)];
            return Ok(asked.answer(&state, StatusCode::SEE_OTHER, &answer));
        }
    };
    let grant = Grant {
        client_id: &asked.client_id,
        redirect_uri: &asked.redirect_uri,
        code_challenge: &asked.code_challenge,
        resource: &resource,
        scopes: &scopes,
    };
    let code = oauth::issue_code(&state.pool, consent.id, session.user_id, &grant).await?;
    let code = code.ok_or(invalid("This request has already been approved."))?;
    Ok(asked.answer(&state, StatusCode::SEE_OTHER, &[("code", &code)]))
}

// Tokens.

#[derive(Debug, Deserialize, JsonSchema)]
struct TokenRequest {
    grant_type: Text<64>,
    client_id: Text<256>,
    #[serde(default, deserialize_with = "filled")]
    code: Option<Text<512>>,
    #[serde(default, deserialize_with = "filled")]
    code_verifier: Option<Text<512>>,
    #[serde(default, deserialize_with = "filled")]
    redirect_uri: Option<Text<2048>>,
    #[serde(default, deserialize_with = "filled")]
    resource: Option<Text<2048>>,
    #[serde(default, deserialize_with = "filled")]
    refresh_token: Option<Text<512>>,
    #[serde(default, deserialize_with = "filled")]
    scope: Option<Text<256>>,
}

/// An empty field in a form is the same as none.
fn filled<'de, D, const MAX: usize>(input: D) -> Result<Option<Text<MAX>>, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(Some(Text::deserialize(input)?).filter(|text| !text.as_str().is_empty()))
}

const TOKEN_HEADERS: [(HeaderName, &str); 3] = [NO_STORE, (header::PRAGMA, "no-cache"), ANY_ORIGIN];

async fn token(State(state): State<AppState>, Form(form): Form<TokenRequest>) -> Result<Response> {
    let answer = new_tokens(&state, &form).await.map(Json);
    Ok((TOKEN_HEADERS, answer).into_response())
}

async fn known_client(state: &AppState, id: &str) -> Result<(), OAuthError> {
    let client = oauth::client(&state.pool, id).await?;
    client.map(|_| ()).ok_or(OAuthError::Refused {
        error: "invalid_client",
        description: "Unknown client.",
        status: StatusCode::UNAUTHORIZED,
    })
}

async fn new_tokens(state: &AppState, form: &TokenRequest) -> Result<Tokens, OAuthError> {
    let client_id = form.client_id.as_str();
    known_client(state, client_id).await?;
    match form.grant_type.as_str() {
        "authorization_code" => {
            let (Some(code), Some(verifier), Some(redirect_uri)) =
                (&form.code, &form.code_verifier, &form.redirect_uri)
            else {
                let description = "code, code_verifier and redirect_uri are required.";
                return Err(OAuthError::refused("invalid_request", description));
            };
            let sent = Exchange {
                client_id,
                code: code.as_str(),
                verifier: verifier.as_str(),
                redirect_uri: redirect_uri.as_str(),
                resource: form.resource.as_ref().map(Text::as_str),
            };
            oauth::exchange(&state.pool, &sent).await
        }
        "refresh_token" => {
            let Some(refresh_token) = &form.refresh_token else {
                return Err(OAuthError::refused("invalid_request", "refresh_token is required."));
            };
            let scope = form.scope.as_ref().map(Text::as_str);
            oauth::refresh(&state.pool, client_id, refresh_token.as_str(), scope).await
        }
        _ => {
            let description = "Use authorization_code or refresh_token.";
            Err(OAuthError::refused("unsupported_grant_type", description))
        }
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
struct Revocation {
    token: Text<512>,
    client_id: Text<256>,
}

async fn revoke(State(state): State<AppState>, Form(form): Form<Revocation>) -> Result<Response> {
    let client_id = form.client_id.as_str();
    let answer = match known_client(&state, client_id).await {
        Ok(()) => oauth::revoke(&state.pool, client_id, form.token.as_str()).await?.into_response(),
        Err(error) => error.into_response(),
    };
    Ok((TOKEN_HEADERS, answer).into_response())
}
