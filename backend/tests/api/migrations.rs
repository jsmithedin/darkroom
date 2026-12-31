use std::process::Command;

use darkroom::db::{self, MigrateError};

use crate::support::TestDb;

/// What Alembic leaves behind in a database that the Python app has been using.
const ALEMBIC: &str = "CREATE TABLE alembic_version (version_num varchar(32) PRIMARY KEY);";

async fn python_database(revision: &str) -> TestDb {
    let db = TestDb::empty().await;
    db.exec(include_str!("../../migrations/0014_baseline.sql")).await;
    db.exec(ALEMBIC).await;
    db.exec(&format!("INSERT INTO alembic_version VALUES ('{revision}')")).await;
    db.exec("INSERT INTO films (name, type, box_iso) VALUES ('Tri-X', 'bw', 400)").await;
    db
}

#[tokio::test]
async fn a_new_database_gets_the_schema_and_the_seed_rows() {
    let db = TestDb::empty().await;
    db::migrate(&db.pool).await.unwrap();
    assert_eq!(db.count("SELECT count(*) FROM formats").await, 3);
    assert_eq!(db.count("SELECT count(*) FROM settings").await, 1);
    db::migrate(&db.pool).await.unwrap(); // every start-up runs it again
}

#[tokio::test]
async fn a_python_database_is_adopted_untouched() {
    let db = python_database("0014").await;
    db::migrate(&db.pool).await.unwrap();
    db::migrate(&db.pool).await.unwrap();
    assert_eq!(db.count("SELECT count(*) FROM films").await, 1);
    assert_eq!(db.count("SELECT max(version) FROM _sqlx_migrations WHERE success").await, 14);
    // The last Python release must still be able to start after a rollback.
    let left = "SELECT count(*) FROM alembic_version WHERE version_num = '0014'";
    assert_eq!(db.count(left).await, 1);
}

#[tokio::test]
async fn any_other_python_revision_is_refused_and_nothing_is_written() {
    let db = python_database("0013").await;
    let refused = db::migrate(&db.pool).await.unwrap_err();
    assert!(matches!(&refused, MigrateError::Revision(found) if found == "0013"));
    assert!(refused.to_string().contains("0014"), "{refused}");
    assert_eq!(db.count("SELECT count(*) FROM pg_tables WHERE tablename LIKE '\\_sqlx%'").await, 0);
}

#[tokio::test]
async fn the_baseline_cannot_be_undone() {
    let db = TestDb::migrated().await;
    assert!(matches!(db::downgrade_to(&db.pool, 13).await, Err(MigrateError::BelowBaseline)));
    db::downgrade_to(&db.pool, 14).await.unwrap(); // nothing above it: nothing to do
    assert_eq!(db.count("SELECT count(*) FROM formats").await, 3);
}

/// `py_schema` is made by the Python migrations while both exist (see the conformance README).
#[tokio::test]
async fn the_baseline_equals_the_python_schema() {
    let Ok(container) = std::env::var("TEST_PG_CONTAINER") else { return };
    let ours = TestDb::migrated().await;
    let dump = |name: &str| {
        let mut args = vec!["exec", &container, "pg_dump", "-U", "darkroom", "--schema-only"];
        args.extend(["--no-owner", "-T", "alembic_version", "-T", "_sqlx_migrations", name]);
        let out = Command::new("docker").args(args).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let text = String::from_utf8(out.stdout).unwrap();
        text.lines().filter(|l| !l.contains("restrict ")).collect::<Vec<_>>().join("\n")
    };
    let (ours, python) = (dump(&ours.name), dump("py_schema"));
    for (ours, python) in ours.lines().zip(python.lines()) {
        assert_eq!(ours, python);
    }
    assert_eq!(ours.len(), python.len());
}
