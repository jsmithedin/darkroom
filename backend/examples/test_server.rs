//! The real app with a fake Google and a few test routes, for the tests that talk to a running
//! server. It is never part of the image.
//!
//!     cargo run --example test_server 127.0.0.1:8000
#![allow(clippy::unwrap_used)]

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::State,
    routing::{get, post},
};
use darkroom::{
    auth::{
        caller::{Reader, Writer},
        google::Identity,
        principal::Principal,
    },
    config::Settings,
    db,
    server::{self, AppState},
};
use serde::Deserialize;
use serde_json::{Value, json};

#[path = "../tests/fake_google.rs"]
mod fake_google;
use fake_google::FakeGoogle;

#[derive(Deserialize)]
struct Script {
    sub: String,
    email: String,
    email_verified: bool,
    name: String,
    fail: bool,
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_env("RUST_LOG"))
        .init();
    let settings = Settings::from_env().unwrap();
    let pool = db::connect(&settings).unwrap();
    db::migrate(&pool).await.unwrap();

    let google = Arc::new(FakeGoogle::new());
    let state = AppState { pool, settings: Arc::new(settings), oidc: google.clone() };
    let script = async |State(google): State<Arc<FakeGoogle>>, Json(next): Json<Script>| {
        let Script { sub, email, email_verified, name, fail } = next;
        let mut script = google.script();
        script.identity = Identity { sub, email, email_verified, name };
        script.fail = fail;
    };
    let via = |who: Principal| Json(json!({ "via": who.via.as_str() }));
    let extra = Router::<AppState>::new()
        .route("/api/_test/read", get(async move |Reader(who): Reader| -> Json<Value> { via(who) }))
        .route(
            "/api/_test/write",
            post(async move |Writer(who): Writer| -> Json<Value> { via(who) }),
        )
        .with_state(state.clone())
        .merge(Router::new().route("/api/_test/oidc", post(script)).with_state(google));

    let address = std::env::args().nth(1).unwrap_or_else(|| "127.0.0.1:8000".into());
    let listener = tokio::net::TcpListener::bind(address).await.unwrap();
    axum::serve(listener, server::app(state).merge(extra)).await.unwrap();
}
