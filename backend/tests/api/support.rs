//! A database per test, cloned from a migrated template, and an app to go with it.

use std::sync::atomic::{AtomicU32, Ordering};

use darkroom::{config::Settings, db};
use sqlx::{Connection, PgConnection, PgPool, postgres::PgConnectOptions, postgres::PgPoolOptions};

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
