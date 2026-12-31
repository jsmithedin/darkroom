//! The rules the database keeps by itself. The app checks them first and says it better; these are
//! for the day it does not.

use std::collections::BTreeSet;

use darkroom::db;
use sqlx::AssertSqlSafe;

use crate::support::TestDb;

/// One good row of everything, including a stock movement of each kind.
const ROWS: &str = "
    INSERT INTO films (name, type, box_iso) VALUES ('Tri-X', 'bw', 400);
    INSERT INTO cameras (name) VALUES ('FM2');
    INSERT INTO lenses (name, focal_min_mm) VALUES ('50/1.8', 50);
    INSERT INTO developers (name) VALUES ('HC-110');
    INSERT INTO bulk_rolls (label, film_id, length_mm) SELECT 'Bulk 1', id, 17000 FROM films;
    INSERT INTO dev_time_refs (film_id, ei, developer_id, minutes)
        SELECT f.id, 400, d.id, 7 FROM films f, developers d;
    INSERT INTO rolls (dev_date, camera_id, film_id, format_id, ei, developer_id)
        SELECT '2026-11-01', c.id, f.id, t.id, 400, d.id
        FROM cameras c, films f, formats t, developers d WHERE t.name = '35mm';
    INSERT INTO roll_lenses (roll_id, lens_id, position) SELECT r.id, l.id, 0 FROM rolls r, lenses l;
    INSERT INTO loaded_rolls (loaded_on, camera_id, film_id, format_id, ei)
        SELECT '2026-11-01', c.id, f.id, t.id, 400 FROM cameras c, films f, formats t
        WHERE t.name = '35mm';
    INSERT INTO stock_movements (film_id, format_id, occurred_on, kind, rolls, cost_pence, supplier,
                                 bulk_roll_id, exposures_per_cassette, metres_mm, counted_to)
        SELECT f.id, t.id, '2026-11-01', m.*
        FROM films f, formats t, bulk_rolls b, LATERAL (VALUES
            ('purchase', 5, 1500, 'Shop', NULL::uuid, NULL::int, NULL::int, NULL::int),
            ('bulk_load', 2, NULL, NULL, b.id, 36, 3236, NULL),
            ('given_away', -1, NULL, NULL, NULL, NULL, NULL, NULL),
            ('adjustment', 3, NULL, NULL, NULL, NULL, NULL, 10),
            ('opening', 61, NULL, NULL, NULL, NULL, NULL, NULL)) m
        WHERE t.name = '35mm';";

/// Each rule of the database, and changes to the rows above that break it.
const BROKEN: [(&str, &str, &[&str]); 31] = [
    ("bulk_rolls", "cost_non_negative", &["cost_pence = -1"]),
    ("bulk_rolls", "length_positive", &["length_mm = 0"]),
    ("bulk_rolls", "used_before_non_negative", &["used_before_mm = -1"]),
    ("cameras", "gone_is_archived", &["status = 'sold'"]),
    ("cameras", "status", &["status = 'lost', archived_at = now()"]),
    ("dev_time_refs", "ei_positive", &["ei = 0"]),
    ("dev_time_refs", "minutes_positive", &["minutes = 0"]),
    ("films", "box_iso_positive", &["box_iso = 0"]),
    ("films", "type", &["type = 'x-ray'"]),
    ("lenses", "focal_min_positive", &["focal_min_mm = 0"]),
    ("lenses", "focal_range", &["focal_max_mm = 35", "focal_min_mm = NULL, focal_max_mm = 35"]),
    ("lenses", "gone_is_archived", &["status = 'broken'"]),
    ("lenses", "max_aperture_positive", &["max_aperture = 0"]),
    ("lenses", "status", &["status = 'lost', archived_at = now()"]),
    ("loaded_rolls", "ei_positive", &["ei = 0"]),
    ("loaded_rolls", "finished_after_loaded", &["finished_on = '2026-10-31'"]),
    ("loaded_rolls", "source", &["source = 'gift'"]),
    ("roll_lenses", "position_non_negative", &["position = -1"]),
    ("rolls", "dev_time_positive", &["dev_time_min = 0"]),
    ("rolls", "ei_positive", &["ei = 0"]),
    ("rolls", "source", &["source = 'gift'"]),
    ("settings", "frame_pitch_mm_positive", &["frame_pitch_mm = 0"]),
    ("settings", "leader_mm_positive", &["leader_mm = 0"]),
    ("settings", "singleton", &["singleton = false"]),
    ("stock_movements", "kind", &["kind = 'gift'"]),
    ("stock_movements", "rolls_non_zero", &["rolls = 0 WHERE kind = 'adjustment'"]),
    (
        "stock_movements",
        "purchase_shape",
        &[
            "cost_pence = NULL WHERE kind = 'purchase'",
            "cost_pence = -1 WHERE kind = 'purchase'",
            "exposures_per_cassette = 36 WHERE kind = 'purchase'",
            "metres_mm = 100 WHERE kind = 'purchase'",
            "counted_to = 5 WHERE kind = 'purchase'",
            "rolls = -5 WHERE kind = 'purchase'",
        ],
    ),
    (
        "stock_movements",
        "bulk_load_shape",
        &[
            "bulk_roll_id = NULL WHERE kind = 'bulk_load'",
            "exposures_per_cassette = NULL WHERE kind = 'bulk_load'",
            "metres_mm = NULL WHERE kind = 'bulk_load'",
            "cost_pence = 100 WHERE kind = 'bulk_load'",
            "rolls = -2 WHERE kind = 'bulk_load'",
        ],
    ),
    (
        "stock_movements",
        "given_away_shape",
        &["rolls = 1 WHERE kind = 'given_away'", "cost_pence = 100 WHERE kind = 'given_away'"],
    ),
    (
        "stock_movements",
        "adjustment_shape",
        &[
            "counted_to = NULL WHERE kind = 'adjustment'",
            "counted_to = -1 WHERE kind = 'adjustment'",
            "supplier = 'x' WHERE kind = 'adjustment'",
        ],
    ),
    (
        "stock_movements",
        "opening_shape",
        &["rolls = -1 WHERE kind = 'opening'", "counted_to = 3 WHERE kind = 'opening'"],
    ),
];

async fn text(db: &TestDb, sql: &'static str) -> Vec<String> {
    sqlx::query_scalar(sql).fetch_all(&db.pool).await.unwrap()
}

#[tokio::test]
async fn the_database_refuses_what_the_app_would_never_write() {
    let db = TestDb::migrated().await;
    db.exec(ROWS).await;
    for (table, rule, changes) in BROKEN {
        for change in changes {
            let sql = AssertSqlSafe(format!("UPDATE {table} SET {change}"));
            let error = sqlx::raw_sql(sql).execute(&db.pool).await.expect_err(change);
            let broken = error.as_database_error().and_then(|error| error.constraint());
            assert_eq!(broken, Some(&*format!("ck_{table}_{rule}")), "{table}: {change}");
        }
    }
    let rules = "SELECT conname::text FROM pg_constraint \
                 WHERE contype = 'c' AND connamespace = 'public'::regnamespace";
    let rules: BTreeSet<String> = text(&db, rules).await.into_iter().collect();
    let tried = BROKEN.iter().map(|(table, rule, _)| format!("ck_{table}_{rule}")).collect();
    assert_eq!(rules, tried);
}

/// A failed release is undone by its own image, and the one before it has to start again.
#[tokio::test]
async fn every_migration_can_be_undone_and_done_again() {
    const SCHEMA: &str = "
        SELECT concat_ws(' ', table_name, column_name, data_type, udt_name, is_nullable,
                         column_default, numeric_precision, numeric_scale, character_maximum_length)
        FROM information_schema.columns WHERE table_schema = 'public'
        UNION ALL SELECT conrelid::regclass || ' ' || conname || ' ' || pg_get_constraintdef(oid)
        FROM pg_constraint WHERE connamespace = 'public'::regnamespace
        UNION ALL SELECT indexdef FROM pg_indexes WHERE schemaname = 'public'
        UNION ALL SELECT viewname || ' ' || definition FROM pg_views WHERE schemaname = 'public'
        ORDER BY 1";
    let db = TestDb::empty().await;
    db.exec(include_str!("../../migrations/0014_baseline.sql")).await;
    db.exec("CREATE TABLE _sqlx_migrations (version bigint)").await;
    let baseline = text(&db, SCHEMA).await;
    assert!(baseline.len() > 150);

    let db = TestDb::migrated().await;
    let newest = text(&db, SCHEMA).await;
    db::downgrade_to(&db.pool, 14).await.unwrap();
    // Its columns are SQLx's business.
    let ours = |mut schema: Vec<String>| {
        schema.retain(|line| !line.contains("_sqlx_migrations"));
        schema
    };
    assert_eq!(ours(text(&db, SCHEMA).await), ours(baseline));
    db::migrate(&db.pool).await.unwrap();
    assert_eq!(text(&db, SCHEMA).await, newest);
}
