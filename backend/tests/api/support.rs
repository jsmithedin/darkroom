//! A database per test, cloned from a migrated template, and an app to go with it.

use std::sync::atomic::{AtomicU32, Ordering};

use axum::{
    Router,
    body::Body,
    http::{HeaderMap, Request},
};
use darkroom::{config::Settings, db};
use http_body_util::BodyExt;
use serde_json::Value;
use sqlx::{Connection, PgConnection, PgPool, postgres::PgConnectOptions, postgres::PgPoolOptions};
use tower::ServiceExt;
use uuid::Uuid;

/// Any Postgres 16 server the tests may create databases on.
fn server() -> PgConnectOptions {
    std::env::var("TEST_DATABASE_URL")
        .unwrap_or_else(|_| "postgresql://darkroom:darkroom@127.0.0.1:55432/darkroom".into())
        .parse()
        .expect("TEST_DATABASE_URL")
}

pub(crate) struct TestDb {
    pub(crate) name: String,
    pub(crate) pool: PgPool,
}

impl TestDb {
    /// An empty database with no schema.
    pub(crate) async fn empty() -> Self {
        Self::create("template0").await
    }

    /// A migrated database, ready to use.
    pub(crate) async fn migrated() -> Self {
        Self::create(&template().await).await
    }

    async fn create(template: &str) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("t_{}_{n}", std::process::id());
        let mut admin = PgConnection::connect_with(&server()).await.expect("test Postgres");
        run(&mut admin, format!("DROP DATABASE IF EXISTS {name} WITH (FORCE)")).await;
        run(&mut admin, format!("CREATE DATABASE {name} TEMPLATE {template}")).await;
        let options = server().database(&name);
        let pool = PgPoolOptions::new().max_connections(8).connect_with(options).await.unwrap();
        Self { name, pool }
    }

    pub(crate) async fn exec(&self, sql: &str) {
        sqlx::raw_sql(sqlx::AssertSqlSafe(sql)).execute(&self.pool).await.unwrap();
    }

    pub(crate) async fn count(&self, sql: &str) -> i64 {
        sqlx::query_scalar(sqlx::AssertSqlSafe(sql)).fetch_one(&self.pool).await.unwrap()
    }
}

impl Drop for TestDb {
    fn drop(&mut self) {
        let name = std::mem::take(&mut self.name);
        // Drop is not async and the test's runtime is shutting down, so use another one.
        let _ = std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build();
            runtime.unwrap().block_on(async {
                let mut admin = PgConnection::connect_with(&server()).await.unwrap();
                run(&mut admin, format!("DROP DATABASE IF EXISTS {name} WITH (FORCE)")).await;
            });
        })
        .join();
    }
}

async fn run(conn: &mut PgConnection, sql: String) {
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql)).execute(conn).await.unwrap();
}

/// The template's name, creating it first if this set of migrations has none. Tests run as
/// separate processes, so an advisory lock on the server makes one of them do it.
async fn template() -> String {
    let checksum = db::MIGRATOR.iter().flat_map(|m| m.checksum.iter().take(4)).fold(
        String::from("darkroom_template_"),
        |mut name, byte| {
            use std::fmt::Write;
            write!(name, "{byte:02x}").unwrap();
            name
        },
    );
    let mut admin = PgConnection::connect_with(&server()).await.expect("test Postgres");
    let found = "SELECT EXISTS (SELECT 1 FROM pg_database WHERE datname = $1 AND datistemplate)";
    if !sqlx::query_scalar::<_, bool>(found).bind(&checksum).fetch_one(&mut admin).await.unwrap() {
        run(&mut admin, "SELECT pg_advisory_lock(20261231)".into()).await;
        if !sqlx::query_scalar::<_, bool>(found)
            .bind(&checksum)
            .fetch_one(&mut admin)
            .await
            .unwrap()
        {
            run(&mut admin, format!("DROP DATABASE IF EXISTS {checksum}")).await;
            run(&mut admin, format!("CREATE DATABASE {checksum}")).await;
            let pool = PgPool::connect_with(server().database(&checksum)).await.unwrap();
            db::migrate(&pool).await.unwrap();
            pool.close().await;
            run(&mut admin, format!("ALTER DATABASE {checksum} IS_TEMPLATE true")).await;
        }
        run(&mut admin, "SELECT pg_advisory_unlock(20261231)".into()).await;
    }
    checksum
}

/// Settings like production's, with the one allowed user the tests sign in as.
pub(crate) fn settings() -> Settings {
    let vars = [
        ("PUBLIC_BASE_URL", "https://film.jamielab.uk"),
        ("ALLOWED_EMAILS", r#"["me@example.com"]"#),
        ("SESSION_SECRET", "test-secret"),
    ];
    Settings::from_vars(&vars.map(|(k, v)| (k.to_owned(), v.to_owned())).into()).unwrap()
}

/// How a program started by a test reaches a test's database.
pub(crate) fn url_of(database: &str) -> String {
    sqlx::ConnectOptions::to_url_lossy(&server().database(database)).to_string()
}

pub(crate) fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

/// The app on its own database, with one signed-up user.
pub(crate) struct TestApp {
    pub(crate) db: TestDb,
    pub(crate) router: Router,
    pub(crate) user: Uuid,
}

impl TestApp {
    pub(crate) async fn new() -> Self {
        let db = TestDb::migrated().await;
        let user = "INSERT INTO users (email, name, google_sub) \
                    VALUES ('me@example.com', 'Me', 'sub-1') RETURNING id";
        let user = sqlx::query_scalar(user).fetch_one(&db.pool).await.unwrap();
        let router = darkroom::server::app(settings(), db.pool.clone());
        Self { db, router, user }
    }

    /// A new personal access token.
    pub(crate) async fn pat(&self, scope: &str) -> String {
        let raw = format!("drk_{}", Uuid::new_v4().simple());
        sqlx::query(
            "INSERT INTO personal_access_tokens (user_id, name, prefix, token_hash, scopes) \
             VALUES ($1, 't', left($2, 8), encode(sha256($2::bytea), 'hex'), ARRAY[$3])",
        )
        .bind(self.user)
        .bind(&raw)
        .bind(scope)
        .execute(&self.db.pool)
        .await
        .unwrap();
        raw
    }

    /// A new OAuth access token for `resource`.
    pub(crate) async fn oauth_token(&self, resource: &str) -> String {
        self.db
            .exec(
                "INSERT INTO oauth_clients (id, name, redirect_uris) \
                 VALUES ('claude', 'Claude', '{https://c.example/cb}') ON CONFLICT DO NOTHING",
            )
            .await;
        let raw = format!("dro_{}", Uuid::new_v4().simple());
        sqlx::query(
            "INSERT INTO oauth_tokens (client_id, user_id, family_id, access_token_hash, \
             refresh_token_hash, resource, scopes, access_expires_at, refresh_expires_at) \
             VALUES ('claude', $1, gen_random_uuid(), encode(sha256($2::bytea), 'hex'), $2, $3, \
             '{films:read}', now() + interval '1 hour', now() + interval '30 days')",
        )
        .bind(self.user)
        .bind(&raw)
        .bind(resource)
        .execute(&self.db.pool)
        .await
        .unwrap();
        raw
    }

    pub(crate) async fn send(&self, request: Request<Body>) -> Reply {
        let response = self.router.clone().oneshot(request).await.unwrap();
        let (parts, body) = response.into_parts();
        let body = body.collect().await.unwrap().to_bytes();
        Reply {
            status: parts.status.as_u16(),
            headers: parts.headers,
            text: String::from_utf8_lossy(&body).into_owned(),
        }
    }
}

#[derive(Debug)]
pub(crate) struct Reply {
    pub(crate) status: u16,
    pub(crate) headers: HeaderMap,
    pub(crate) text: String,
}

impl Reply {
    pub(crate) fn json(&self) -> Value {
        serde_json::from_str(&self.text).unwrap_or_else(|e| panic!("{e}: {}", self.text))
    }

    pub(crate) fn header(&self, name: &str) -> &str {
        self.headers.get(name).map_or("", |value| value.to_str().unwrap())
    }
}
