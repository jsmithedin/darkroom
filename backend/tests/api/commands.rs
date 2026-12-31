//! The binary as the image and the deploy script run it.

use std::process::{Child, Command, Stdio};

use darkroom::db;

use crate::support::{TestDb, free_port, url_of};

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

#[tokio::test]
async fn serve_migrates_answers_the_health_check_and_stops_when_told() {
    let db = TestDb::empty().await;
    let address = format!("127.0.0.1:{}", free_port());
    let url = format!("http://{address}/api/health");
    let healthy = || darkroom(&db, &["healthcheck", "--url", &url]).status().unwrap().success();
    assert!(!healthy(), "nothing is listening yet");

    let mut app = Running(darkroom(&db, &["serve", "--listen", &address]).spawn().unwrap());
    let mut tries = 0;
    while !healthy() {
        tries += 1;
        assert!(tries < 100, "the app never became healthy");
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    assert_eq!(db.count("SELECT max(version) FROM _sqlx_migrations").await, 14);

    let pid = app.0.id().to_string();
    assert!(Command::new("kill").args(["-TERM", &pid]).status().unwrap().success());
    assert!(app.0.wait().unwrap().success(), "SIGTERM is a normal stop");
}

#[tokio::test]
async fn the_health_check_fails_when_the_database_does() {
    let db = TestDb::migrated().await;
    let app = darkroom::server::app(crate::support::settings(), db.pool.clone());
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
