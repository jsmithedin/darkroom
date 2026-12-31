use axum::{body::Body, http::Request};
use darkroom::server;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::support::{self, TestDb};

async fn health(app: axum::Router) -> (u16, Value) {
    let request = Request::get("/api/health").body(Body::empty()).unwrap();
    let response = app.oneshot(request).await.unwrap();
    let status = response.status().as_u16();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&body).unwrap())
}

#[tokio::test]
async fn health_says_the_database_is_up() {
    let db = TestDb::migrated().await;
    let app = server::app(support::settings(), db.pool.clone());
    assert_eq!(health(app).await, (200, json!({"status": "ok", "db": true})));
}

#[tokio::test]
async fn health_is_503_when_the_database_is_down() {
    let db = TestDb::migrated().await;
    let app = server::app(support::settings(), db.pool.clone());
    db.pool.close().await;
    assert_eq!(health(app).await, (503, json!({"status": "error", "db": false})));
}
