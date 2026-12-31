use axum::{body::Body, http::Request};
use serde_json::{Value, json};

use crate::support::{Reply, TestApp};

const RESOURCE: &str = "https://film.jamielab.uk/mcp";

fn initialize() -> Value {
    json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
        "protocolVersion": "2025-06-18", "capabilities": {},
        "clientInfo": {"name": "test", "version": "0"},
    }})
}

fn ping() -> Value {
    let params = json!({"name": "ping", "arguments": {}});
    json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": params})
}

fn post(uri: &str, headers: &[(&str, &str)], message: &Value) -> Request<Body> {
    let mut request = Request::post(uri)
        .header("Accept", "application/json, text/event-stream")
        .header("Content-Type", "application/json");
    if !headers.iter().any(|(name, _)| *name == "Host") {
        request = request.header("Host", "film.jamielab.uk");
    }
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    request.body(Body::from(message.to_string())).unwrap()
}

/// One request of the protocol, and the answer to it.
pub(crate) async fn rpc(app: &TestApp, token: &str, method: &str, params: Value) -> Value {
    let message = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
    let bearer = format!("Bearer {token}");
    let headers = [("Authorization", bearer.as_str()), ("MCP-Protocol-Version", "2025-06-18")];
    let reply = app.send(post("/mcp", &headers, &message)).await;
    assert_eq!(reply.status, 200, "{}", reply.text);
    reply.json()
}

pub(crate) async fn connect(app: &TestApp, token: &str) -> Reply {
    let bearer = format!("Bearer {token}");
    app.send(post("/mcp", &[("Authorization", &bearer)], &initialize())).await
}

#[tokio::test]
async fn no_token_is_a_401_that_says_where_to_sign_in() {
    let app = TestApp::new().await;
    let metadata =
        "resource_metadata=\"https://film.jamielab.uk/.well-known/oauth-protected-resource/mcp\"";
    let reply = app.send(post("/mcp", &[], &initialize())).await;
    assert_eq!(reply.status, 401);
    assert_eq!(reply.header("www-authenticate"), format!("Bearer {metadata}"));
    assert_eq!(reply.json()["error"], "invalid_token");

    let reply = connect(&app, "drk_unknown").await;
    let error = r#"error="invalid_token", error_description="Authentication required""#;
    assert_eq!(reply.header("www-authenticate"), format!("Bearer {error}, {metadata}"));
}

#[tokio::test]
async fn a_token_in_the_address_is_not_a_token() {
    let app = TestApp::new().await;
    let token = app.pat("films:read").await;
    let uri = format!("/mcp?access_token={token}");
    assert_eq!(app.send(post(&uri, &[], &initialize())).await.status, 401);
}

#[tokio::test]
async fn live_tokens_connect_and_dead_ones_do_not() {
    let app = TestApp::new().await;
    for scope in ["films:read", "films:write"] {
        assert_eq!(connect(&app, &app.pat(scope).await).await.status, 200, "{scope}");
    }
    assert_eq!(connect(&app, &app.oauth_token(RESOURCE).await).await.status, 200);

    let elsewhere = app.oauth_token("https://other.example/mcp").await;
    for token in [&elsewhere, "drk_unknown", "dro_unknown", "junk", ""] {
        assert_eq!(connect(&app, token).await.status, 401, "{token}");
    }
    let earlier = "now() - interval '1 second'";
    for (table, change) in [
        ("personal_access_tokens", format!("revoked_at = {earlier}")),
        ("personal_access_tokens", format!("expires_at = {earlier}")),
        ("oauth_tokens", format!("revoked_at = {earlier}")),
        ("oauth_tokens", format!("access_expires_at = {earlier}")),
        ("users", "is_active = false".into()),
    ] {
        app.db.exec("UPDATE users SET is_active = true").await;
        let (pat, oauth) = (app.pat("films:read").await, app.oauth_token(RESOURCE).await);
        app.db.exec(&format!("UPDATE {table} SET {change}")).await;
        let (pat, oauth) = (connect(&app, &pat).await.status, connect(&app, &oauth).await.status);
        let expected = match table {
            "users" => (401, 401),
            "oauth_tokens" => (200, 401),
            _ => (401, 200),
        };
        assert_eq!((pat, oauth), expected, "{table} {change}");
    }
}

#[tokio::test]
async fn using_a_token_is_noted() {
    let app = TestApp::new().await;
    let used = "SELECT count(*) FROM personal_access_tokens WHERE last_used_at IS NOT NULL";
    let token = app.pat("films:read").await;
    assert_eq!(app.db.count(used).await, 0);
    connect(&app, &token).await;
    assert_eq!(app.db.count(used).await, 1);
}

#[tokio::test]
async fn only_our_own_host_and_pages_may_call() {
    let app = TestApp::new().await;
    let bearer = format!("Bearer {}", app.pat("films:read").await);
    for (name, value, status) in [
        ("Host", "evil.example", 421),
        ("Host", "film.jamielab.uk.evil.example", 421),
        ("Host", "FILM.jamielab.uk:443", 200),
        ("Origin", "https://evil.example", 403),
        ("Origin", "http://film.jamielab.uk", 403),
        ("Origin", "null", 403),
        ("Origin", "https://film.jamielab.uk", 200),
    ] {
        let headers = [("Authorization", bearer.as_str()), (name, value)];
        let reply = app.send(post("/mcp", &headers, &initialize())).await;
        assert_eq!(reply.status, status, "{name}: {value}");
    }
}

#[tokio::test]
async fn a_client_of_the_older_protocol_can_call_ping() {
    let app = TestApp::new().await;
    let token = app.pat("films:read").await;
    let reply = connect(&app, &token).await;
    let result = &reply.json()["result"];
    assert_eq!(result["protocolVersion"], "2025-06-18");
    assert_eq!(result["serverInfo"]["name"], "darkroom");
    assert!(result["capabilities"]["tools"].is_object());

    let bearer = format!("Bearer {token}");
    let headers = [("Authorization", bearer.as_str()), ("MCP-Protocol-Version", "2025-06-18")];
    let started = json!({"jsonrpc": "2.0", "method": "notifications/initialized"});
    assert_eq!(app.send(post("/mcp", &headers, &started)).await.status, 202);
    assert_pong(&app.send(post("/mcp", &headers, &ping())).await);
}

#[tokio::test]
async fn a_client_of_the_2026_protocol_can_call_ping() {
    let app = TestApp::new().await;
    let bearer = format!("Bearer {}", app.pat("films:read").await);
    let headers = [
        ("Authorization", bearer.as_str()),
        ("MCP-Protocol-Version", "2026-07-28"),
        ("Mcp-Method", "tools/call"),
        ("Mcp-Name", "ping"),
    ];
    let mut message = ping();
    message["params"]["_meta"] = json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientInfo": {"name": "test", "version": "0"},
        "io.modelcontextprotocol/clientCapabilities": {},
    });
    assert_pong(&app.send(post("/mcp", &headers, &message)).await);
}

/// The app keeps no MCP sessions, so a deploy does not disconnect anyone.
#[tokio::test]
async fn a_session_id_from_before_a_deploy_still_works() {
    let app = TestApp::new().await;
    let bearer = format!("Bearer {}", app.pat("films:read").await);
    let old = "f3ae8fa0c7b5455f82111d2b5a5a0f57";
    let headers = [("Authorization", bearer.as_str()), ("Mcp-Session-Id", old)];
    assert_pong(&app.send(post("/mcp", &headers, &ping())).await);
}

#[track_caller]
fn assert_pong(reply: &Reply) {
    assert_eq!(reply.status, 200, "{}", reply.text);
    let result = &reply.json()["result"];
    assert_eq!(result["content"][0]["text"], "pong", "{result}");
    assert_ne!(result["isError"], true);
}
