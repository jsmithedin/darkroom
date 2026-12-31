//! Deleting sign-in data that can no longer be used.

use std::time::Duration;

use darkroom::services::purge::{self, Purged};
use tokio::time::timeout;

use crate::support::TestApp;

/// Rows on both sides of every limit. A name that starts with `old` must go.
const ROWS: [&str; 5] = [
    "INSERT INTO sessions (user_id, token_hash, csrf_token, created_at, expires_at)
     SELECT id, row.name, 'c', now() - age::interval, now() + left_over::interval
     FROM users, (VALUES
         ('kept', '1 day', '1 day'),
         ('old expired', '1 day', '-1 second'),
         ('old age', '90 days', '1 day')) AS row (name, age, left_over)",
    "INSERT INTO oauth_clients (id, name, redirect_uris, created_at)
     SELECT name, name, '{https://c.example/cb}', now() - age::interval
     FROM (VALUES
         ('has live tokens', '40 days'), ('has a recent code', '40 days'),
         ('is in Activity', '40 days'), ('is new', '29 days'),
         ('old, had tokens', '40 days'), ('old, had a code', '40 days'),
         ('old, never used', '40 days')) AS row (name, age)",
    "INSERT INTO oauth_codes (client_id, user_id, code_hash, code_challenge, redirect_uri, resource,
                              scopes, expires_at)
     SELECT client, id, row.name, 'c', 'r', 'x', '{}', now() - age::interval
     FROM users, (VALUES
         ('has a recent code', 'recent', '23 hours'),
         ('old, had a code', 'old', '25 hours')) AS row (client, name, age)",
    "INSERT INTO oauth_tokens (client_id, user_id, family_id, access_token_hash, refresh_token_hash,
                               resource, scopes, access_expires_at, refresh_expires_at)
     SELECT client, id, family::uuid, row.name, row.name, 'x', '{}', now(), now() + left_over::interval
     FROM users, (VALUES
         ('old, had tokens', '00000000-0000-0000-0000-000000000001', 'old 1', '-2 days'),
         ('old, had tokens', '00000000-0000-0000-0000-000000000001', 'old 2', '-1 day'),
         ('has live tokens', '00000000-0000-0000-0000-000000000002', 'replaced', '-1 day'),
         ('has live tokens', '00000000-0000-0000-0000-000000000002', 'live', '1 day')
     ) AS row (client, family, name, left_over)",
    "INSERT INTO audit_events (user_id, via, client_id, tool, entity_type, summary)
     SELECT id, 'oauth', 'is in Activity', 't', 'e', '{}' FROM users",
];

const COUNTS: [(&str, i64); 4] = [
    ("SELECT count(*) FROM sessions WHERE token_hash", 1),
    ("SELECT count(*) FROM oauth_clients WHERE id", 4),
    ("SELECT count(*) FROM oauth_codes WHERE code_hash", 1),
    ("SELECT count(*) FROM oauth_tokens WHERE access_token_hash", 2),
];

#[tokio::test]
async fn only_what_can_no_longer_be_used_is_deleted() {
    let app = TestApp::new().await;
    for rows in ROWS {
        app.db.exec(rows).await;
    }
    let purged = purge::expired(&app.db.pool).await.unwrap();
    assert_eq!(purged, Purged { sessions: 2, codes: 1, tokens: 2, clients: 3 });
    for (rows, kept) in COUNTS {
        assert_eq!(app.db.count(&format!("{rows} LIKE 'old%'")).await, 0, "{rows}");
        assert_eq!(app.db.count(&format!("{rows} NOT LIKE 'old%'")).await, kept, "{rows}");
    }
}

#[tokio::test]
async fn it_runs_at_start_up_and_a_failure_does_not_end_it() {
    let app = TestApp::new().await;
    app.db.exec(ROWS[0]).await;
    let moment = Duration::from_millis(500);
    timeout(moment, purge::daily(app.db.pool.clone())).await.unwrap_err();
    assert_eq!(app.db.count("SELECT count(*) FROM sessions").await, 1);

    app.db.pool.close().await;
    timeout(moment, purge::daily(app.db.pool.clone())).await.unwrap_err();
}
