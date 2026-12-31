//! Personal access tokens, connected apps and Activity.

use darkroom::{
    auth::bearer,
    services::audit::{record, rest_write},
};
use serde_json::json;
use uuid::Uuid;

use crate::support::TestApp;

#[tokio::test]
async fn a_token_is_shown_once_and_only_its_hash_is_kept() {
    let app = TestApp::new().await;
    let browser = app.browser().await;
    let body = json!({ "name": " cli ", "scopes": ["films:write", "films:read"] });
    let reply = app.post(&browser, "/api/tokens", body).await;
    assert_eq!(reply.status, 201);
    let mut made = reply.json();
    let raw = made["token"].as_str().unwrap().to_owned();
    assert!(raw.starts_with("drk_") && raw.len() == 47);
    assert_eq!((&made["name"], &made["prefix"]), (&json!("cli"), &json!(raw[..8])));
    assert_eq!(made["scopes"], json!(["films:read", "films:write"]));
    for empty in ["expires_at", "last_used_at", "revoked_at"] {
        assert_eq!(made.get(empty), Some(&json!(null)), "{empty}");
    }

    made.as_object_mut().unwrap().remove("token");
    assert_eq!(app.get(&browser, "/api/tokens").await.json(), json!([made]));
    let row: String = sqlx::query_scalar("SELECT t::text FROM personal_access_tokens t")
        .fetch_one(&app.db.pool)
        .await
        .unwrap();
    assert!(!row.contains(&raw[8..]), "{row}");
}

#[tokio::test]
async fn tokens_are_listed_newest_first() {
    let app = TestApp::new().await;
    let browser = app.browser().await;
    for name in ["first", "second"] {
        let body = json!({ "name": name, "scopes": ["films:read"] });
        assert_eq!(app.post(&browser, "/api/tokens", body).await.status, 201);
    }
    let listed = app.get(&browser, "/api/tokens").await.json();
    assert_eq!((&listed[0]["name"], &listed[1]["name"]), (&json!("second"), &json!("first")));
}

#[tokio::test]
async fn a_token_works_until_it_is_revoked_or_expires() {
    let app = TestApp::new().await;
    let token = app.token("films:read").await;
    let used = "SELECT count(*) FROM personal_access_tokens \
                WHERE last_used_at > now() - interval '30 seconds'";
    assert_eq!(app.db.count(used).await, 0);
    assert_eq!(app.get(&token, "/api/audit-events").await.status, 200);
    assert_eq!(app.db.count(used).await, 1);
    for (change, status) in [
        ("expires_at = now() - interval '1 second'", 401),
        ("expires_at = now() + interval '1 hour'", 200),
        ("revoked_at = now()", 401),
    ] {
        app.db.exec(&format!("UPDATE personal_access_tokens SET {change}")).await;
        assert_eq!(app.get(&token, "/api/audit-events").await.status, status, "{change}");
    }
}

#[tokio::test]
async fn revoking_keeps_the_first_date_and_only_works_on_your_own() {
    let app = TestApp::new().await;
    let (browser, token) = (app.browser().await, app.token("films:read").await);
    let id = app.get(&browser, "/api/tokens").await.json()[0]["id"].as_str().unwrap().to_owned();
    let path = format!("/api/tokens/{id}");
    assert_eq!(app.delete(&browser, &path).await.status, 204);
    assert_eq!(app.get(&token, "/api/audit-events").await.status, 401);
    let first = app.get(&browser, "/api/tokens").await.json()[0]["revoked_at"].clone();
    assert!(first.is_string());
    assert_eq!(app.delete(&browser, &path).await.status, 204);
    assert_eq!(app.get(&browser, "/api/tokens").await.json()[0]["revoked_at"], first);

    app.db
        .exec("INSERT INTO users (email, name, google_sub) VALUES ('b@example.com', 'B', 'sub-2')")
        .await;
    app.db
        .exec("UPDATE personal_access_tokens SET user_id = (SELECT id FROM users WHERE name = 'B')")
        .await;
    let nobodys = format!("/api/tokens/{}", Uuid::nil());
    for path in [&path, &nobodys] {
        let reply = app.delete(&browser, path).await;
        assert_eq!((reply.status, &reply.json()["detail"]), (404, &json!("Token not found")));
    }
    let reply = app.delete(&browser, "/api/tokens/nonsense").await;
    assert_eq!(reply.status, 422);
    assert_eq!(reply.json()["detail"][0]["loc"], json!(["path", "token_id"]));
}

#[tokio::test]
async fn a_bad_token_request_names_the_field() {
    let app = TestApp::new().await;
    let browser = app.browser().await;
    for (field, value) in [
        ("name", json!("")),
        ("name", json!("x".repeat(101))),
        ("scopes", json!([])),
        ("scopes", json!(["films:delete"])),
        ("expires_at", json!("2001-01-01T00:00:00Z")),
        ("expires_at", json!("2999-01-01T00:00:00")),
    ] {
        let mut body = json!({ "name": "x", "scopes": ["films:read"] });
        body[field] = value;
        let reply = app.post(&browser, "/api/tokens", body.clone()).await;
        assert_eq!(reply.status, 422, "{body}");
        assert_eq!(reply.json()["detail"][0]["loc"][1].as_str().unwrap()[..4], field[..4]);
    }
}

/// A second, older token in the same family and one from a separate sign-in.
async fn refreshed(app: &TestApp) -> String {
    let raw = app.oauth_token("https://film.jamielab.uk/mcp").await;
    app.db
        .exec(
            "INSERT INTO oauth_tokens (client_id, user_id, family_id, access_token_hash, \
             refresh_token_hash, resource, scopes, created_at, access_expires_at, \
             refresh_expires_at, rotated_at) \
             SELECT client_id, user_id, family_id, 'a', 'b', resource, '{films:write}', \
             now() - interval '3 days', now(), now() + interval '99 days', now() FROM oauth_tokens",
        )
        .await;
    raw
}

#[tokio::test]
async fn an_app_is_listed_once_however_often_it_refreshed() {
    let app = TestApp::new().await;
    let browser = app.browser().await;
    assert_eq!(app.get(&browser, "/api/connections").await.json(), json!([]));
    refreshed(&app).await;
    let listed = app.get(&browser, "/api/connections").await.json();
    let [one] = listed.as_array().unwrap().as_slice() else { panic!("{listed}") };
    assert_eq!((&one["client_id"], &one["name"]), (&json!("claude"), &json!("Claude")));
    assert_eq!(one["scopes"], json!(["films:read"]), "of the tokens it can still use");
    let day = |field: &str| {
        let time: chrono::DateTime<chrono::Utc> = one[field].as_str().unwrap().parse().unwrap();
        (time - chrono::Utc::now()).num_hours()
    };
    let days = (day("connected_at"), day("last_refreshed_at"), day("expires_at"));
    assert_eq!(days, (-72, 0, 719));

    for over in ["refresh_expires_at = now()", "revoked_at = now()"] {
        app.db.exec("UPDATE oauth_tokens SET refresh_expires_at = now() + interval '1 day'").await;
        assert_ne!(app.get(&browser, "/api/connections").await.json(), json!([]));
        app.db.exec(&format!("UPDATE oauth_tokens SET {over}")).await;
        assert_eq!(app.get(&browser, "/api/connections").await.json(), json!([]), "{over}");
    }
}

#[tokio::test]
async fn disconnecting_an_app_takes_back_everything_it_holds() {
    let app = TestApp::new().await;
    let browser = app.browser().await;
    let raw = refreshed(&app).await;
    app.db
        .exec(
            "INSERT INTO oauth_codes (client_id, user_id, code_hash, code_challenge, redirect_uri, \
             resource, scopes, expires_at, consumed_at) \
             SELECT 'claude', id, hash, 'c', 'r', 'x', '{}', now() + interval '1 minute', used \
             FROM users, (VALUES ('pending', NULL), ('used', now())) AS code (hash, used)",
        )
        .await;
    let works = async || {
        let audience = "https://film.jamielab.uk/mcp";
        bearer::verify(&app.db.pool, &raw, Some(audience)).await.unwrap().is_some()
    };
    assert!(works().await);
    let path = "/api/connections/claude";
    assert_eq!(app.delete(&browser, path).await.status, 204);
    assert!(!works().await);
    let live = "SELECT count(*) FROM oauth_tokens WHERE revoked_at IS NULL";
    assert_eq!(app.db.count(live).await, 0);
    let codes = "SELECT count(*) FROM oauth_codes WHERE code_hash";
    assert_eq!(app.db.count(&format!("{codes} = 'pending'")).await, 0);
    assert_eq!(app.db.count(&format!("{codes} = 'used'")).await, 1);

    let reply = app.delete(&browser, path).await;
    let detail = "That app is not connected.";
    assert_eq!((reply.status, &reply.json()["detail"]), (404, &json!(detail)));
}

#[tokio::test]
async fn activity_lists_what_tokens_and_apps_changed_and_not_the_browser() {
    let app = TestApp::new().await;
    let pool = &app.db.pool;
    let pat = bearer::verify(pool, &app.pat("films:write").await, None).await.unwrap().unwrap();
    let raw = app.oauth_token("https://film.jamielab.uk/mcp").await;
    let resource = Some("https://film.jamielab.uk/mcp");
    let claude = bearer::verify(pool, &raw, resource).await.unwrap().unwrap();
    let mut browser = pat.clone();
    browser.via = darkroom::auth::principal::Via::Session;

    let id = Uuid::new_v4();
    let roll = json!({ "id": id, "ei": 400.0 });
    assert_eq!(rest_write(pool, &browser, "log_roll", "roll", roll.clone()).await.unwrap(), roll);
    assert_eq!(rest_write(pool, &pat, "log_roll", "roll", roll.clone()).await.unwrap(), roll);
    rest_write(pool, &pat, "update_settings", "settings", json!({ "leader_mm": 1 })).await.unwrap();
    record(pool, &claude, "load_camera", "loaded_roll", Some(id), &json!({})).await.unwrap();

    let reader = app.token("films:read").await;
    let page = app.get(&reader, "/api/audit-events").await.json();
    let all = (&json!(3), &json!(50), &json!(0));
    assert_eq!((&page["total"], &page["limit"], &page["offset"]), all);
    let [third, second, first] = page["items"].as_array().unwrap().as_slice() else {
        panic!("{page}")
    };
    let id = json!(id);
    assert_eq!(
        (&first["tool"], &first["via"], &first["actor"]),
        (&json!("log_roll"), &json!("pat"), &json!("t"))
    );
    assert_eq!((&first["entity_id"], &first["summary"]), (&id, &roll));
    assert_eq!((&second["entity_type"], &second["entity_id"]), (&json!("settings"), &json!(null)));
    assert_eq!(
        (&third["via"], &third["client_id"], &third["actor"]),
        (&json!("oauth"), &json!("claude"), &json!("Claude"))
    );

    let page = app.get(&reader, "/api/audit-events?limit=1&offset=1").await.json();
    assert_eq!((&page["items"], &page["total"]), (&json!([second]), &json!(3)));
    for bad in ["limit=0", "limit=201", "offset=-1", "limit=x"] {
        assert_eq!(app.get(&reader, &format!("/api/audit-events?{bad}")).await.status, 422);
    }
}
