//! The binary as the image and the deploy script run it.

use std::{
    io::Read,
    process::{Child, Command, Stdio},
};

use darkroom::db;

use crate::support::{TestApp, TestDb, free_port, url_of};

fn darkroom(db: &TestDb, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_darkroom"));
    command.args(args).stdout(Stdio::null()).stderr(Stdio::null());
    command.env("DATABASE_URL", url_of(&db.name)).env("SESSION_SECRET", "test-secret");
    command
}

struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Starts the app and waits for it to pass its own health check.
async fn serve(db: &TestDb) -> Running {
    let address = format!("127.0.0.1:{}", free_port());
    let url = format!("http://{address}/api/health");
    let healthy = || darkroom(db, &["healthcheck", "--url", &url]).status().unwrap().success();
    assert!(!healthy(), "nothing is listening yet");
    let app = Running(darkroom(db, &["serve", "--listen", &address]).spawn().unwrap());
    for _ in 0..100 {
        if healthy() {
            return app;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    panic!("the app never became healthy")
}

#[tokio::test]
async fn serve_migrates_and_stops_when_told() {
    let db = TestDb::empty().await;
    let mut app = serve(&db).await;
    assert_eq!(db.count("SELECT max(version) FROM _sqlx_migrations").await, 14);
    let pid = app.0.id().to_string();
    assert!(Command::new("kill").args(["-TERM", &pid]).status().unwrap().success());
    assert!(app.0.wait().unwrap().success(), "SIGTERM is a normal stop");
}

#[tokio::test]
async fn serve_applies_the_allowed_list_and_purges_old_sessions() {
    let app = TestApp::new().await;
    app.browser().await;
    app.db.exec("UPDATE sessions SET expires_at = now()").await;
    let _running = serve(&app.db).await; // with nobody on the list
    assert_eq!(app.db.count("SELECT count(*) FROM users WHERE is_active").await, 0);
    assert_eq!(app.db.count("SELECT count(*) FROM sessions").await, 0);
}

#[tokio::test]
async fn the_health_check_fails_when_the_database_does() {
    let TestApp { db, router: app, .. } = TestApp::new().await;
    db.pool.close().await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/api/health", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await });
    let mut check = darkroom(&db, &["healthcheck", "--url", &url]);
    let status = tokio::task::spawn_blocking(move || check.status()).await.unwrap().unwrap();
    assert_eq!(status.code(), Some(1));
}

#[tokio::test]
async fn migrate_goes_up_and_refuses_to_go_too_far_down() {
    let db = TestDb::empty().await;
    assert!(darkroom(&db, &["migrate"]).status().unwrap().success());
    assert!(darkroom(&db, &["migrate", "--to", "14"]).status().unwrap().success());
    assert!(!darkroom(&db, &["migrate", "--to", "13"]).status().unwrap().success());
    db::migrate(&db.pool).await.unwrap();
    assert_eq!(db.count("SELECT count(*) FROM formats").await, 3);
}

#[tokio::test]
async fn a_failure_is_logged_with_the_request_and_the_id_it_was_answered_with() {
    let db = TestDb::migrated().await;
    let address = format!("127.0.0.1:{}", free_port());
    let mut serve = darkroom(&db, &["serve", "--listen", &address]);
    let mut app = Running(serve.stdout(Stdio::piped()).spawn().unwrap());
    let url = format!("http://{address}/api/health");
    while !darkroom(&db, &["healthcheck", "--url", &url]).status().unwrap().success() {
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    db.exec("DROP TABLE personal_access_tokens").await;
    let request = reqwest::Client::new().get(format!("http://{address}/api/rolls?q=private"));
    let reply = request.bearer_auth("drk_any").send().await.unwrap();
    assert_eq!(reply.status(), 500);
    let id = reply.headers()["x-request-id"].to_str().unwrap().to_owned();

    app.0.kill().unwrap();
    let mut log = String::new();
    app.0.stdout.take().unwrap().read_to_string(&mut log).unwrap();
    let line = log.lines().find(|line| line.contains("request failed")).unwrap();
    for part in [id.as_str(), "GET", "/api/rolls", "personal_access_tokens"] {
        assert!(line.contains(part), "{part}: {line}");
    }
    assert!(!log.contains("private"), "an address can carry a sign-in code: {log}");
}
