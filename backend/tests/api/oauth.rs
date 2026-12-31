//! Connecting an app: registration, consent, codes, tokens and refreshing them.

use std::{collections::HashMap, time::Duration};

use serde_json::{Value, json};
use url::{Url, form_urlencoded};

use crate::{
    mcp::connect,
    support::{ORIGIN, Reply, TestApp, Who},
};

const CALLBACK: &str = "https://client.example/callback?mode=mcp";
const RESOURCE: &str = "https://film.jamielab.uk/mcp";
/// The example from RFC 7636, appendix B.
const VERIFIER: &str = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
const CHALLENGE: &str = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";

/// Changes to a request: a new value for a field, or an extra one.
type Changes<'a> = &'a [(&'a str, &'a str)];

fn encode(fields: Changes<'_>, changes: Changes<'_>) -> String {
    let mut fields = fields.to_vec();
    for change in changes {
        fields.retain(|(name, _)| name != &change.0);
        fields.push(*change);
    }
    form_urlencoded::Serializer::new(String::new()).extend_pairs(fields).finish()
}

/// The parameters an answer sends back to the app.
fn answer(reply: &Reply) -> HashMap<String, String> {
    let url = Url::parse(reply.header("location")).unwrap();
    assert!(url.as_str().starts_with("https://client.example/callback?mode=mcp&"), "{url}");
    url.query_pairs().into_owned().collect()
}

/// The hidden field of a consent page.
fn transaction(page: &Reply) -> String {
    assert_eq!(page.status, 200, "{}", page.text);
    let (_, rest) = page.text.split_once(r#"name="transaction" value=""#).unwrap();
    rest.split('"').next().unwrap().to_owned()
}

#[track_caller]
fn assert_error(reply: &Reply, status: u16, error: &str) {
    assert_eq!((reply.status, &reply.json()["error"]), (status, &json!(error)), "{}", reply.text);
    assert_eq!(reply.header("cache-control"), "no-store");
}

impl TestApp {
    async fn register(&self, changes: Value) -> Reply {
        let mut body = json!({ "client_name": "Film Assistant", "redirect_uris": [CALLBACK] });
        for (name, value) in changes.as_object().unwrap() {
            body[name] = value.clone();
        }
        self.post(&Who::new(), "/oauth/register", body).await
    }

    async fn new_client(&self) -> String {
        let reply = self.register(json!({})).await;
        assert_eq!(reply.status, 201, "{}", reply.text);
        reply.json()["client_id"].as_str().unwrap().to_owned()
    }

    async fn authorize(&self, who: &Who, client: &str, changes: Changes<'_>) -> Reply {
        let fields = [
            ("client_id", client),
            ("response_type", "code"),
            ("redirect_uri", CALLBACK),
            ("scope", "films:write films:read"),
            ("state", "client state"),
            ("resource", RESOURCE),
            ("code_challenge", CHALLENGE),
            ("code_challenge_method", "S256"),
        ];
        self.get(who, &format!("/oauth/authorize?{}", encode(&fields, changes))).await
    }

    async fn form(&self, who: &Who, path: &str, fields: Changes<'_>) -> Reply {
        let mut who = who.clone();
        who.push(("content-type", "application/x-www-form-urlencoded".into()));
        let body = encode(fields, &[]);
        let mut request = axum::http::Request::post(path);
        for (name, value) in &who {
            request = request.header(*name, value);
        }
        self.send(request.body(body.into()).unwrap()).await
    }

    async fn decide(&self, who: &Who, transaction: &str, decision: &str) -> Reply {
        let fields = [("transaction", transaction), ("decision", decision)];
        self.form(who, "/oauth/authorize/consent", &fields).await
    }

    /// Asks, agrees and returns the code.
    async fn code(&self, client: &str, changes: Changes<'_>) -> String {
        let browser = self.browser().await;
        let page = self.authorize(&browser, client, changes).await;
        let reply = self.decide(&browser, &transaction(&page), "approve").await;
        assert_eq!(reply.status, 303, "{}", reply.text);
        answer(&reply)["code"].clone()
    }

    async fn exchange(&self, client: &str, code: &str, changes: Changes<'_>) -> Reply {
        let fields = [
            ("grant_type", "authorization_code"),
            ("client_id", client),
            ("code", code),
            ("code_verifier", VERIFIER),
            ("redirect_uri", CALLBACK),
            ("resource", RESOURCE),
        ];
        let body = encode(&fields, changes);
        let fields: Vec<_> = form_urlencoded::parse(body.as_bytes()).collect();
        let fields: Vec<_> = fields.iter().map(|(k, v)| (k.as_ref(), v.as_ref())).collect();
        self.form(&Who::new(), "/oauth/token", &fields).await
    }

    async fn refresh(&self, client: &str, token: &Value, scope: &str) -> Reply {
        let fields = [
            ("grant_type", "refresh_token"),
            ("client_id", client),
            ("refresh_token", token["refresh_token"].as_str().unwrap()),
            ("scope", scope),
        ];
        self.form(&Who::new(), "/oauth/token", &fields).await
    }

    /// An app and the tokens it was given.
    async fn connected(&self) -> (String, Value) {
        let client = self.new_client().await;
        let code = self.code(&client, &[]).await;
        let reply = self.exchange(&client, &code, &[]).await;
        assert_eq!(reply.status, 200, "{}", reply.text);
        (client, reply.json())
    }
}

#[tokio::test]
async fn discovery_names_this_server_whatever_the_host_header_says() {
    let app = TestApp::new().await;
    let who = vec![("host", "other.example".into()), ("x-forwarded-host", "proxy.example".into())];
    let server = "/.well-known/oauth-authorization-server";
    let resource = "/.well-known/oauth-protected-resource/mcp";
    let document = app.get(&who, server).await.json();
    let expected = json!({
        "issuer": ORIGIN,
        "authorization_endpoint": "https://film.jamielab.uk/oauth/authorize",
        "token_endpoint": "https://film.jamielab.uk/oauth/token",
        "registration_endpoint": "https://film.jamielab.uk/oauth/register",
        "revocation_endpoint": "https://film.jamielab.uk/oauth/revoke",
        "scopes_supported": ["films:read", "films:write"],
        "code_challenge_methods_supported": ["S256"],
        "authorization_response_iss_parameter_supported": true,
        "response_types_supported": ["code"],
        "grant_types_supported": ["authorization_code", "refresh_token"],
        "token_endpoint_auth_methods_supported": ["none"],
        "revocation_endpoint_auth_methods_supported": ["none"],
    });
    assert_eq!(document, expected);
    let expected = json!({
        "resource": RESOURCE,
        "authorization_servers": [ORIGIN],
        "scopes_supported": ["films:read", "films:write"],
        "bearer_methods_supported": ["header"],
    });
    assert_eq!(app.get(&who, resource).await.json(), expected);
}

#[tokio::test]
async fn web_pages_elsewhere_may_discover_register_and_get_tokens() {
    let app = TestApp::new().await;
    for (method, path) in [
        ("GET", "/.well-known/oauth-authorization-server"),
        ("GET", "/.well-known/oauth-protected-resource/mcp"),
        ("POST", "/oauth/register"),
        ("POST", "/oauth/token"),
        ("POST", "/oauth/revoke"),
    ] {
        let preflight = app.call(&Who::new(), "OPTIONS", path, "").await;
        assert!((200..300).contains(&preflight.status), "{path}");
        assert_eq!(preflight.header("access-control-allow-methods"), method, "{path}");
        let headers = preflight.header("access-control-allow-headers");
        assert_eq!(headers, "Content-Type, MCP-Protocol-Version", "{path}");
        let fields = [("token", "x"), ("client_id", "x"), ("grant_type", "x")];
        let reply = if method == "GET" {
            app.get(&Who::new(), path).await
        } else {
            app.form(&Who::new(), path, &fields).await
        };
        for reply in [preflight, reply] {
            assert_eq!(reply.header("access-control-allow-origin"), "*", "{path}");
        }
    }
}

#[tokio::test]
async fn an_app_can_register_itself() {
    let app = TestApp::new().await;
    let reply = app.register(json!({ "application_type": "native" })).await;
    assert_eq!((reply.status, reply.header("cache-control")), (201, "no-store"));
    let mut made = reply.json();
    let made = made.as_object_mut().unwrap();
    assert_eq!(made.remove("client_id").unwrap().as_str().unwrap().len(), 43);
    let issued = made.remove("client_id_issued_at").unwrap().as_i64().unwrap();
    assert!((chrono::Utc::now().timestamp() - issued).abs() < 30);
    let expected = json!({
        "client_name": "Film Assistant",
        "redirect_uris": [CALLBACK],
        "token_endpoint_auth_method": "none",
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
    });
    assert_eq!(json!(made), expected);
    let body = json!({ "redirect_uris": [CALLBACK] });
    let unnamed = app.post(&Who::new(), "/oauth/register", body).await;
    assert_eq!(unnamed.json()["client_name"], "Unnamed client");
}

#[tokio::test]
async fn a_bad_registration_says_what_is_wrong() {
    let app = TestApp::new().await;
    let many: Vec<_> = (0..11).map(|n| format!("https://c.example/{n}")).collect();
    for (changes, error) in [
        (json!({ "redirect_uris": [] }), "invalid_client_metadata"),
        (json!({ "redirect_uris": many }), "invalid_client_metadata"),
        (json!({ "client_name": "" }), "invalid_client_metadata"),
        (json!({ "client_name": "a\nb" }), "invalid_client_metadata"),
        (json!({ "client_name": "x".repeat(101) }), "invalid_client_metadata"),
        (json!({ "token_endpoint_auth_method": "client_secret_basic" }), "invalid_client_metadata"),
        (json!({ "grant_types": ["refresh_token"] }), "invalid_client_metadata"),
        (json!({ "response_types": ["token"] }), "invalid_client_metadata"),
        (json!({ "software_statement": "x" }), "unapproved_software_statement"),
        (json!({ "redirect_uris": [CALLBACK, "http://c.example/"] }), "invalid_redirect_uri"),
    ] {
        assert_error(&app.register(changes).await, 400, error);
    }
    let form = app.form(&Who::new(), "/oauth/register", &[("client_name", "x")]).await;
    assert_error(&form, 415, "invalid_client_metadata");
    let large = app.register(json!({ "padding": "x".repeat(17_000) })).await;
    assert_error(&large, 413, "invalid_client_metadata");
    assert_eq!(app.db.count("SELECT count(*) FROM oauth_clients").await, 0);
}

#[tokio::test]
async fn registration_is_limited_and_makes_room_for_newcomers() {
    let app = TestApp::new().await;
    let fill = |count: u32, age: &str| {
        format!(
            "INSERT INTO oauth_clients (id, name, redirect_uris, created_at) \
             SELECT 'c' || n, 'c', '{{}}', now() - interval '{age}' - n * interval '1 second' \
             FROM generate_series(1, {count}) AS n"
        )
    };
    app.db.exec(&fill(20, "10 seconds")).await;
    let reply = app.register(json!({})).await;
    assert_error(&reply, 429, "temporarily_unavailable");
    let retry = (reply.header("retry-after"), reply.header("access-control-expose-headers"));
    assert_eq!(retry, ("60", "Retry-After"));

    app.db.exec("DELETE FROM oauth_clients").await;
    app.db.exec(&fill(200, "1 hour")).await;
    app.db
        .exec(
            "INSERT INTO audit_events (user_id, via, client_id, tool, entity_type, summary) \
             SELECT id, 'oauth', 'c200', 't', 'e', '{}' FROM users",
        )
        .await;
    app.new_client().await;
    let kept = "SELECT count(*) FROM oauth_clients WHERE id";
    assert_eq!(app.db.count(&format!("{kept} = 'c200'")).await, 1, "the oldest, but in use");
    assert_eq!(app.db.count(&format!("{kept} IN ('c198', 'c199')")).await, 2);
    app.db.exec("UPDATE oauth_clients SET created_at = created_at - interval '1 hour'").await;
    app.new_client().await;
    assert_eq!(app.db.count(&format!("{kept} = 'c199'")).await, 0, "the oldest unused one");
    assert_eq!(app.db.count("SELECT count(*) FROM oauth_clients").await, 201);
}

#[tokio::test]
async fn a_request_we_cannot_trust_is_never_sent_back_to_the_app() {
    let app = TestApp::new().await;
    let (browser, client) = (app.browser().await, app.new_client().await);
    let long = "x".repeat(2_400);
    for changes in [
        [("client_id", "unknown")],
        [("client_id", "a\0b")],
        [("client_id", "")],
        [("redirect_uri", "https://client.example/other")],
        [("redirect_uri", "")],
        [("state", long.as_str())],
    ] {
        let reply = app.authorize(&browser, &client, &changes).await;
        assert_error(&reply, 400, "invalid_request");
        assert_eq!(reply.header("location"), "");
    }
    let twice = format!("/oauth/authorize?client_id={client}&client_id={client}");
    assert_error(&app.get(&browser, &twice).await, 400, "invalid_request");
}

#[tokio::test]
async fn other_mistakes_go_back_to_the_app() {
    let app = TestApp::new().await;
    let (browser, client) = (app.browser().await, app.new_client().await);
    for (change, error) in [
        (("response_type", "token"), "unsupported_response_type"),
        (("code_challenge_method", "plain"), "invalid_request"),
        (("code_challenge", "short"), "invalid_request"),
        (("resource", "https://other.example/mcp"), "invalid_target"),
        (("scope", "films:admin"), "invalid_scope"),
        (("scope", ""), "invalid_scope"),
    ] {
        let reply = app.authorize(&browser, &client, &[change]).await;
        assert_eq!(reply.status, 302);
        let sent = answer(&reply);
        assert_eq!((&*sent["error"], &*sent["iss"]), (error, ORIGIN));
        assert_eq!((&*sent["state"], sent.get("code")), ("client state", None));
    }
}

#[tokio::test]
async fn someone_signed_out_signs_in_and_comes_back_to_the_request() {
    let app = TestApp::new().await;
    let client = app.new_client().await;
    let start = async || {
        let reply = app.authorize(&Who::new(), &client, &[]).await;
        assert_eq!((reply.status, reply.header("cache-control")), (302, "no-store"));
        let state = reply.header("location").split_once("state=").unwrap().1.to_owned();
        let cookie = format!("darkroom_oidc={}", reply.cookie("darkroom_oidc").unwrap());
        (vec![("cookie", cookie)], state)
    };
    let retry = |page: &Reply| {
        let (_, rest) = page.text.split_once("<a href='").unwrap();
        rest.split_once("'>Try again").unwrap().0.replace("&amp;", "&")
    };

    let (cookie, state) = start().await;
    let cancelled = format!("/api/auth/callback?error=access_denied&state={state}");
    let page = app.get(&cookie, &cancelled).await;
    assert_eq!(page.status, 400);
    assert_eq!(app.get(&Who::new(), &retry(&page)).await.status, 302, "it can be tried again");

    app.google.script().identity.email = "other@example.com".into();
    let page = app.get(&cookie, &format!("/api/auth/callback?code=c&state={state}")).await;
    assert_eq!(page.status, 400, "a newer sign-in has replaced this one");
    let (cookie, state) = start().await;
    let page = app.get(&cookie, &format!("/api/auth/callback?code=c&state={state}")).await;
    assert_eq!((page.status, page.cookie("darkroom_session")), (403, None));

    app.google.script().identity.email = "me@example.com".into();
    let (cookie, state) = start().await;
    let back = app.get(&cookie, &format!("/api/auth/callback?code=c&state={state}")).await;
    assert_eq!(back.status, 302);
    let session = format!("darkroom_session={}", back.cookie("darkroom_session").unwrap());
    let who = vec![("cookie", session), ("origin", ORIGIN.into())];
    let page = app.get(&who, back.header("location")).await;
    let reply = app.decide(&who, &transaction(&page), "approve").await;
    assert_eq!(answer(&reply)["state"], "client state");

    app.google.script().fail = true;
    let page = app.authorize(&Who::new(), &client, &[]).await;
    assert_eq!(page.status, 503);
    assert!(retry(&page).starts_with("/oauth/authorize?client_id="));
}

#[tokio::test]
async fn the_consent_page_says_who_is_asking_for_what() {
    let app = TestApp::new().await;
    let browser = app.browser().await;
    let client = app.register(json!({ "client_name": "<b>Film</b>" })).await.json();
    let client = client["client_id"].as_str().unwrap();
    let page = app.authorize(&browser, client, &[]).await;
    for text in [
        "<strong>&lt;b&gt;Film&lt;/b&gt;</strong> requests access",
        "<strong>Redirect host</strong> client.example<br>",
        "<code>https://client.example/callback?mode=mcp</code>",
        "Read your film records and stock (<code>films:read</code>)",
        "Record and edit your film data, including read access (<code>films:write</code>)",
    ] {
        assert!(page.text.contains(text), "{text}\n{}", page.text);
    }
    assert_eq!(page.header("cache-control"), "no-store");
    let policy = page.header("content-security-policy");
    assert!(policy.contains("frame-ancestors 'none'") && policy.starts_with("default-src 'none'"));
    let read_only = app.authorize(&browser, client, &[("scope", "films:read")]).await;
    assert!(!read_only.text.contains("films:write"));
}

#[tokio::test]
async fn only_the_person_who_saw_the_page_can_answer_it_and_only_once() {
    let app = TestApp::new().await;
    let (browser, client) = (app.browser().await, app.new_client().await);
    let form = transaction(&app.authorize(&browser, &client, &[]).await);

    let mut elsewhere = browser.clone();
    elsewhere[1].1 = "https://evil.example".into();
    assert_eq!(app.decide(&elsewhere, &form, "approve").await.status, 403);
    let other_session = app.browser().await;
    assert_eq!(app.decide(&other_session, &form, "approve").await.status, 403);
    assert_error(&app.decide(&Who::new(), &form, "approve").await, 401, "login_required");
    let tampered = format!("{form}x");
    assert_error(&app.decide(&browser, &tampered, "approve").await, 400, "invalid_request");
    assert_eq!(app.decide(&browser, &form, "maybe").await.status, 422);
    assert_eq!(app.db.count("SELECT count(*) FROM oauth_codes").await, 0);

    let denied = answer(&app.decide(&browser, &form, "deny").await);
    assert_eq!((&*denied["error"], denied.get("code")), ("access_denied", None));

    let allowed = app.decide(&browser, &form, "approve").await;
    assert_eq!(allowed.status, 303);
    let sent = answer(&allowed);
    assert_eq!((&*sent["iss"], &*sent["state"], &*sent["mode"]), (ORIGIN, "client state", "mcp"));
    let stored = format!(
        "SELECT count(*) FROM oauth_codes WHERE code_hash = encode(sha256('{}'), 'hex') \
         AND expires_at - created_at = interval '60 seconds' AND consumed_at IS NULL \
         AND scopes = '{{films:read,films:write}}'",
        sent["code"]
    );
    assert_eq!(app.db.count(&stored).await, 1);
    assert_error(&app.decide(&browser, &form, "approve").await, 400, "invalid_request");
}

#[tokio::test]
async fn a_code_becomes_tokens_that_work_on_mcp() {
    let app = TestApp::new().await;
    let (_, token) = app.connected().await;
    assert_eq!((&token["token_type"], &token["expires_in"]), (&json!("Bearer"), &json!(3600)));
    assert_eq!(token["scope"], "films:read films:write");
    let access = token["access_token"].as_str().unwrap();
    assert!(access.starts_with("dro_"));
    assert!(token["refresh_token"].as_str().unwrap().starts_with("drr_"));
    assert_eq!(connect(&app, access).await.status, 200);
    let lifetimes = "SELECT count(*) FROM oauth_tokens \
                     WHERE access_expires_at - created_at = interval '1 hour' \
                     AND refresh_expires_at - created_at = interval '30 days' \
                     AND length(access_token_hash) = 64 AND length(refresh_token_hash) = 64";
    assert_eq!(app.db.count(lifetimes).await, 1);
}

#[tokio::test]
async fn a_wrong_guess_spends_the_code() {
    let app = TestApp::new().await;
    let client = app.new_client().await;
    let wrong = "w".repeat(43);
    for (change, error) in [
        (("code_verifier", wrong.as_str()), "invalid_grant"),
        (("code_verifier", "short"), "invalid_grant"),
        (("redirect_uri", "https://client.example/other"), "invalid_grant"),
        (("resource", "https://other.example/mcp"), "invalid_target"),
    ] {
        let code = app.code(&client, &[]).await;
        assert_error(&app.exchange(&client, &code, &[change]).await, 400, error);
        assert_error(&app.exchange(&client, &code, &[]).await, 400, "invalid_grant");
    }
    let code = app.code(&client, &[]).await;
    let other = app.new_client().await;
    assert_error(&app.exchange(&other, &code, &[]).await, 400, "invalid_grant");
    let reply = app.exchange(&client, &code, &[("resource", "")]).await;
    assert_eq!(reply.status, 200, "another app's guess does not count, and resource is optional");

    for change in ["oauth_codes SET expires_at = now()", "users SET is_active = false"] {
        let code = app.code(&client, &[]).await;
        app.db.exec(&format!("UPDATE {change}")).await;
        assert_error(&app.exchange(&client, &code, &[]).await, 400, "invalid_grant");
    }
}

#[tokio::test]
async fn two_exchanges_of_one_code_at_once_issue_one_token() {
    let app = TestApp::new().await;
    let client = app.new_client().await;
    for _ in 0..5 {
        app.db.exec("DELETE FROM oauth_tokens").await;
        let code = app.code(&client, &[]).await;
        let (a, b, c, d) = tokio::join!(
            app.exchange(&client, &code, &[]),
            app.exchange(&client, &code, &[]),
            app.exchange(&client, &code, &[]),
            app.exchange(&client, &code, &[]),
        );
        let mut statuses = [a, b, c, d].map(|reply| reply.status);
        statuses.sort_unstable();
        assert_eq!(statuses, [200, 400, 400, 400]);
        assert_eq!(app.db.count("SELECT count(*) FROM oauth_tokens").await, 1);
    }
}

#[tokio::test]
async fn refreshing_replaces_the_tokens_and_reuse_ends_them_all() {
    let app = TestApp::new().await;
    let (client, first) = app.connected().await;
    let second = app.refresh(&client, &first, "").await;
    assert_eq!(second.status, 200, "{}", second.text);
    let second = second.json();
    assert_eq!(second["scope"], first["scope"]);
    assert_ne!(second["refresh_token"], first["refresh_token"]);
    assert_ne!(second["access_token"], first["access_token"]);

    let access = second["access_token"].as_str().unwrap();
    assert_eq!(connect(&app, access).await.status, 200);
    assert_error(&app.refresh(&client, &first, "").await, 400, "invalid_grant");
    assert_eq!(connect(&app, access).await.status, 401, "a copied token ends the connection");
    assert_error(&app.refresh(&client, &second, "").await, 400, "invalid_grant");
}

#[tokio::test]
async fn two_refreshes_at_once_never_both_succeed() {
    let app = TestApp::new().await;
    let (client, token) = app.connected().await;
    // Hold the token's row until both requests are waiting for it.
    let mut hold = app.db.pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM oauth_tokens FOR UPDATE").execute(&mut *hold).await.unwrap();
    let release = async {
        let waiting = "SELECT count(*) FROM pg_stat_activity \
                       WHERE datname = current_database() AND wait_event_type = 'Lock'";
        while app.db.count(waiting).await < 2 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        hold.commit().await.unwrap();
    };
    let refresh = || app.refresh(&client, &token, "");
    let (a, b, ()) = tokio::join!(refresh(), refresh(), release);
    let mut statuses = [a.status, b.status];
    statuses.sort_unstable();
    assert_eq!(statuses, [200, 400]);
}

#[tokio::test]
async fn refreshing_can_ask_for_less_and_never_for_more() {
    let app = TestApp::new().await;
    let (client, token) = app.connected().await;
    assert_error(&app.refresh(&client, &token, "films:admin").await, 400, "invalid_scope");
    let less = app.refresh(&client, &token, "films:read").await.json();
    assert_eq!(less["scope"], "films:read");
    let more = app.refresh(&client, &less, "films:read films:write").await;
    assert_error(&more, 400, "invalid_scope");
    assert_eq!(app.refresh(&client, &less, "").await.status, 200, "it was not used up");
}

#[tokio::test]
async fn a_refresh_token_needs_its_own_app_a_live_user_and_time_left() {
    let app = TestApp::new().await;
    let (client, token) = app.connected().await;
    let other = app.new_client().await;
    assert_error(&app.refresh(&other, &token, "").await, 400, "invalid_grant");
    for (broken, mended) in [
        (
            "oauth_tokens SET refresh_expires_at = now()",
            "oauth_tokens SET refresh_expires_at = now() + interval '1 day'",
        ),
        ("users SET is_active = false", "users SET is_active = true"),
    ] {
        app.db.exec(&format!("UPDATE {broken}")).await;
        assert_error(&app.refresh(&client, &token, "").await, 400, "invalid_grant");
        app.db.exec(&format!("UPDATE {mended}")).await;
    }
    assert_eq!(app.refresh(&client, &token, "").await.status, 200);
}

#[tokio::test]
async fn either_token_revokes_the_connection_but_only_for_its_own_app() {
    let app = TestApp::new().await;
    for kind in ["access_token", "refresh_token"] {
        let (client, token) = app.connected().await;
        let other = app.new_client().await;
        let access = token["access_token"].as_str().unwrap();
        let sent = token[kind].as_str().unwrap();
        for (client, sent, works) in
            [(&client, "junk", 200), (&other, sent, 200), (&client, sent, 401)]
        {
            let fields = [("token", sent), ("client_id", client)];
            assert_eq!(app.form(&Who::new(), "/oauth/revoke", &fields).await.status, 200);
            assert_eq!(connect(&app, access).await.status, works, "{kind}");
        }
        assert_error(&app.refresh(&client, &token, "").await, 400, "invalid_grant");
    }
}

#[tokio::test]
async fn unknown_apps_and_grants_are_refused() {
    let app = TestApp::new().await;
    let client = app.new_client().await;
    let unknown = [("client_id", "nope"), ("grant_type", "refresh_token"), ("token", "x")];
    for path in ["/oauth/token", "/oauth/revoke"] {
        assert_error(&app.form(&Who::new(), path, &unknown).await, 401, "invalid_client");
    }
    for (grant, error) in [
        ("password", "unsupported_grant_type"),
        ("authorization_code", "invalid_request"),
        ("refresh_token", "invalid_request"),
    ] {
        let fields = [("client_id", client.as_str()), ("grant_type", grant)];
        let reply = app.form(&Who::new(), "/oauth/token", &fields).await;
        assert_error(&reply, 400, error);
        assert_eq!(reply.header("pragma"), "no-cache");
    }
}
