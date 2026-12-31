//! Signing in with Google, sessions, and the list of who is allowed.

use darkroom::services::access;

use crate::{
    mcp::connect,
    support::{Reply, TestApp, Who},
};

const SESSIONS: &str = "SELECT count(*) FROM sessions";

impl TestApp {
    /// Goes to the sign-in page; returns the cookie and the `state` sent to Google.
    async fn start_login(&self) -> (Who, String) {
        let reply = self.get(&Who::new(), "/api/auth/login").await;
        assert_eq!((reply.status, reply.header("cache-control")), (302, "no-store"));
        let state = reply.header("location").split_once("state=").unwrap().1.to_owned();
        let line = reply.cookie_line("darkroom_oidc").unwrap().to_owned();
        assert!(line.ends_with("HttpOnly; Max-Age=600; Path=/api/auth; SameSite=lax; Secure"));
        (vec![("cookie", line.split(';').next().unwrap().to_owned())], state)
    }

    /// Goes to the sign-in page and comes back from Google.
    async fn sign_in(&self) -> Reply {
        let (cookie, state) = self.start_login().await;
        self.get(&cookie, &format!("/api/auth/callback?code=c&state={state}")).await
    }

    async fn is_signed_in(&self, who: &Who) -> bool {
        self.get(who, "/api/me").await.status == 200
    }
}

/// The page says `message`, offers to try again, and nobody is signed in.
#[track_caller]
fn assert_refused(reply: &Reply, status: u16, message: &str) {
    assert_eq!(reply.status, status, "{}", reply.text);
    assert!(reply.text.contains(&format!("<p>{message}</p>")), "{}", reply.text);
    assert!(reply.text.contains("<a href='/api/auth/login'>Try again</a>"), "{}", reply.text);
    assert_eq!(reply.header("cache-control"), "no-store");
    assert!(reply.header("content-security-policy").contains("style-src 'unsafe-inline'"));
    assert_eq!(reply.cookie("darkroom_session"), None);
}

#[tokio::test]
async fn an_allowed_person_gets_a_session() {
    let app = TestApp::new().await;
    let reply = app.sign_in().await;
    assert_eq!((reply.status, reply.header("location")), (302, "/"));
    let line = reply.cookie_line("darkroom_session").unwrap();
    assert!(line.ends_with("; HttpOnly; Max-Age=7776000; Path=/; SameSite=lax; Secure"), "{line}");
    assert_eq!(reply.cookie("darkroom_oidc").as_deref(), Some(""), "the sign-in is over");

    let raw = reply.cookie("darkroom_session").unwrap();
    let stored: String = sqlx::query_scalar("SELECT token_hash FROM sessions")
        .fetch_one(&app.db.pool)
        .await
        .unwrap();
    assert!(stored.len() == 64 && stored != raw, "only a hash is stored");

    let me = app.get(&vec![("cookie", format!("darkroom_session={raw}"))], "/api/me").await.json();
    assert_eq!((&me["email"], &me["name"]), (&"me@example.com".into(), &"Me".into()));
    assert_eq!(me["csrf_token"].as_str().unwrap().len(), 43);
}

#[tokio::test]
async fn signing_in_again_updates_the_same_user() {
    let app = TestApp::new().await;
    app.google.script().identity.email = "ME@Example.com".into();
    assert_eq!(app.sign_in().await.status, 302, "case does not matter");
    app.google.script().identity.name = "New".into();
    assert_eq!(app.sign_in().await.status, 302);
    let user = "SELECT count(*) FROM users WHERE name = 'New' AND email::text = 'ME@Example.com'";
    assert_eq!(app.db.count(user).await, 1);
    assert_eq!(app.db.count("SELECT count(*) FROM users").await, 1);
}

#[tokio::test]
async fn strangers_and_unverified_addresses_are_refused() {
    let app = TestApp::new().await;
    app.google.script().identity.email_verified = false;
    assert_refused(&app.sign_in().await, 403, "Your Google email address is not verified.");

    let mut stranger = app.google.script().identity.clone();
    (stranger.email_verified, stranger.sub) = (true, "sub-2".into());
    stranger.email = "eve@example.com".into();
    app.google.script().identity = stranger;
    let message = "This Google account is not authorised to use Darkroom.";
    assert_refused(&app.sign_in().await, 403, message);
    assert_eq!(app.db.count(SESSIONS).await, 0);
    assert_eq!(app.db.count("SELECT count(*) FROM users").await, 1);
}

#[tokio::test]
async fn a_sign_in_must_come_back_to_the_browser_that_started_it() {
    const EXPIRED: &str = "Sign-in session expired. Please try again.";
    const CANCELLED: &str = "Sign-in was cancelled or failed.";
    const UNVERIFIABLE: &str = "Sign-in could not be verified. Please try again.";
    let app = TestApp::new().await;
    let (cookie, state) = app.start_login().await;
    let forged = vec![("cookie", format!("{}x", cookie[0].1))];
    for (who, query, message) in [
        (&Who::new(), format!("code=c&state={state}"), EXPIRED),
        (&Who::new(), "error=access_denied".into(), CANCELLED),
        (&forged, format!("code=c&state={state}"), EXPIRED),
        (&cookie, "code=c&state=forged".into(), UNVERIFIABLE),
        (&cookie, "code=c".into(), UNVERIFIABLE),
        (&cookie, format!("state={state}"), UNVERIFIABLE),
        (&cookie, format!("state={state}&error=access_denied"), CANCELLED),
    ] {
        let reply = app.get(who, &format!("/api/auth/callback?{query}")).await;
        assert_refused(&reply, 400, message);
    }
    app.google.script().fail = true;
    let reply = app.get(&cookie, &format!("/api/auth/callback?code=c&state={state}")).await;
    assert_refused(&reply, 400, UNVERIFIABLE);
    assert_eq!(app.db.count(SESSIONS).await, 0);
}

#[tokio::test]
async fn a_provider_that_is_down_gets_a_page_and_not_an_error() {
    let app = TestApp::new().await;
    app.google.script().fail = true;
    let reply = app.get(&Who::new(), "/api/auth/login").await;
    assert_refused(&reply, 503, "Google sign-in is unavailable. Please try again.");
}

#[tokio::test]
async fn signing_out_ends_the_session() {
    let app = TestApp::new().await;
    let (browser, elsewhere) = (app.browser().await, app.browser().await);
    let reply = app.call(&browser, "POST", "/api/auth/logout", "").await;
    assert_eq!((reply.status, reply.cookie("darkroom_session").as_deref()), (204, Some("")));
    assert!(!app.is_signed_in(&browser).await, "the old cookie no longer works");
    assert!(app.is_signed_in(&elsewhere).await, "other devices stay signed in");
}

#[tokio::test]
async fn a_session_ends_when_it_expires_or_is_90_days_old() {
    let app = TestApp::new().await;
    let browser = app.browser().await;
    for (change, live) in [
        ("expires_at = now() - interval '1 second'", false),
        ("expires_at = now() + interval '1 day'", true),
        ("created_at = now() - interval '91 days'", false),
    ] {
        app.db.exec(&format!("UPDATE sessions SET {change}")).await;
        assert_eq!(app.is_signed_in(&browser).await, live, "{change}");
    }
}

#[tokio::test]
async fn using_a_session_extends_it_up_to_the_limit() {
    let app = TestApp::new().await;
    let browser = app.browser().await;
    for (age, last_seen, days_left) in [
        ("1 day", "1 hour", 30),
        ("80 days", "1 hour", 10), // the 90-day limit is nearer than 30 days
        ("1 day", "5 minutes", 5), // too soon to write again
    ] {
        app.db
            .exec(&format!(
                "UPDATE sessions SET created_at = now() - interval '{age}', \
                 last_seen_at = now() - interval '{last_seen}', \
                 expires_at = now() + interval '5 days'"
            ))
            .await;
        assert!(app.is_signed_in(&browser).await);
        let left = "SELECT round(extract(epoch FROM expires_at - now()) / 86400)::bigint \
                    FROM sessions";
        assert_eq!(app.db.count(left).await, days_left, "{age}, {last_seen}");
    }
}

#[tokio::test]
async fn an_address_off_the_list_loses_every_credential_until_it_is_back() {
    let app = TestApp::new().await;
    let (browser, token) = (app.browser().await, app.token("films:read").await);
    let mcp = app.oauth_token("https://film.jamielab.uk/mcp").await;
    for (list, status) in [("someone-else@example.com", 401), ("ME@example.com", 200)] {
        access::sync_allowed_users(&app.db.pool, &[list.to_owned()]).await.unwrap();
        assert_eq!(app.get(&browser, "/api/me").await.status, status, "{list}");
        assert_eq!(app.get(&token, "/api/audit-events").await.status, status, "{list}");
        assert_eq!(connect(&app, &mcp).await.status, status, "{list}");
    }
}

#[tokio::test]
async fn signing_in_switches_a_user_back_on() {
    let app = TestApp::new().await;
    access::sync_allowed_users(&app.db.pool, &[]).await.unwrap();
    let raw = app.sign_in().await.cookie("darkroom_session").unwrap();
    assert!(app.is_signed_in(&vec![("cookie", format!("darkroom_session={raw}"))]).await);
}

#[tokio::test]
async fn sessions_and_tokens_made_by_the_python_app_still_work() {
    let app = TestApp::new().await;
    // Python: hash_token("python-session") and hash_token("drk_python-token")
    app.db
        .exec(
            "INSERT INTO sessions (user_id, token_hash, csrf_token, expires_at) \
             SELECT id, '09d0f8e098f404fd2cb619273ef0fac224b19ac53a061a79b20d63a2736bde30', 'csrf', now() + interval '30 days' FROM users",
        )
        .await;
    app.db
        .exec(
            "INSERT INTO personal_access_tokens (user_id, name, prefix, token_hash, scopes) \
             SELECT id, 'old', 'drk_pyth', 'ddb7a7bc6196772dc60c3ff6e90d2f940954b6286c9e07ec16197f4b834f1857', '{films:read}' FROM users",
        )
        .await;
    assert!(app.is_signed_in(&vec![("cookie", "darkroom_session=python-session".into())]).await);
    let token = vec![("authorization", "Bearer drk_python-token".into())];
    assert_eq!(app.get(&token, "/api/audit-events").await.status, 200);
}
