//! Tables as CSV, for a spreadsheet.

use std::collections::BTreeSet;

use serde_json::json;

use crate::{rolls::Log, support::TestApp};

const TABLES: [&str; 13] = [
    "bulk_rolls",
    "cameras",
    "dev_time_refs",
    "developers",
    "filters",
    "films",
    "formats",
    "lenses",
    "loaded_rolls",
    "roll_lenses",
    "rolls",
    "settings",
    "stock_movements",
];
/// Tables nobody can export. A new table goes here or in `TABLES`.
const PRIVATE: [&str; 10] = [
    "_sqlx_migrations",
    "alembic_version",
    "audit_events",
    "import_ledger",
    "oauth_clients",
    "oauth_codes",
    "oauth_tokens",
    "personal_access_tokens",
    "sessions",
    "users",
];

#[tokio::test]
async fn every_table_is_either_exported_whole_or_private() {
    let app = TestApp::new().await;
    let me = app.token("films:read").await;
    assert_eq!(app.get(&me, "/api/export").await.json(), json!(TABLES));
    let tables = "SELECT table_name::text FROM information_schema.tables \
                  WHERE table_schema = 'public' AND table_type = 'BASE TABLE'";
    let tables: BTreeSet<String> =
        sqlx::query_scalar(tables).fetch_all(&app.db.pool).await.unwrap().into_iter().collect();
    let known: BTreeSet<_> = TABLES.iter().chain(&PRIVATE).map(ToString::to_string).collect();
    assert_eq!(tables.difference(&known).collect::<Vec<_>>(), [] as [&String; 0]);

    for table in TABLES {
        let reply = app.get(&me, &format!("/api/export/{table}.csv")).await;
        assert_eq!(reply.status, 200, "{table}: {}", reply.text);
        assert_eq!(reply.header("content-type"), "text/csv; charset=utf-8");
        let name = format!("attachment; filename=\"darkroom-{table}.csv\"");
        assert_eq!(reply.header("content-disposition"), name);
        // Cloudflare keeps .csv files unless it is told not to.
        assert_eq!(reply.header("cache-control"), "private, no-store");
        let header: BTreeSet<_> = reply.text.lines().next().unwrap().split(',').collect();
        let columns = "SELECT column_name::text FROM information_schema.columns \
                       WHERE table_schema = 'public' AND table_name = $1";
        let columns: Vec<String> =
            sqlx::query_scalar(columns).bind(table).fetch_all(&app.db.pool).await.unwrap();
        assert_eq!(header, columns.iter().map(String::as_str).collect(), "{table}");
    }
    for table in PRIVATE.iter().chain(&["stock_levels", "nope", "rolls;"]) {
        for path in [format!("/api/export/{table}.csv"), format!("/api/export/{table}")] {
            assert_eq!(app.get(&me, &path).await.status, 404, "{path}");
        }
    }
    assert_eq!(app.get(&me, "/api/export/rolls").await.status, 404, "only as .csv");
}

#[tokio::test]
async fn cells_keep_their_values_and_cannot_be_formulas() {
    let l = Log::new().await;
    let id = |n: u8| format!("00000000-0000-0000-0000-{n:012}");
    let texts = [
        ("plain", "plain"),
        ("a, \"b\"", "\"a, \"\"b\"\"\""),
        ("two\nlines", "\"two\nlines\""),
        ("a\rb", "\"a\rb\""),
        ("=1+1", "'=1+1"),
        ("+1", "'+1"),
        ("-1", "'-1"),
        ("@x", "'@x"),
        ("\tx", "'\tx"),
        ("\rx", "\"'\rx\""),
        ("=a,b", "\"'=a,b\""),
        ("\u{ff1d}1", "'\u{ff1d}1"), // full-width forms
        ("\u{ff0b}1", "'\u{ff0b}1"),
        ("\u{ff0d}1", "'\u{ff0d}1"),
        ("\u{ff20}x", "'\u{ff20}x"),
        ("1=1", "1=1"),
        ("", ""),
    ];
    let mut expected = String::from(
        "film_id,format_id,kind,occurred_on,rolls,notes,cost_pence,supplier,bulk_roll_id,\
         exposures_per_cassette,metres_mm,counted_to,count_batch_id,id,created_at,updated_at,\
         created_by,updated_by\r\n",
    );
    let (trix, f35, user) = (&l.shelf.trix, &l.shelf.f35, l.app().user);
    for (n, (text, cell)) in (1..).zip(texts) {
        sqlx::query(
            "INSERT INTO stock_movements (id, kind, film_id, format_id, occurred_on, rolls, notes, \
                                          created_at, updated_at, created_by) \
             VALUES ($1::uuid, 'given_away', $2::uuid, $3::uuid, '2026-03-01', -2, $4, \
                     '2026-03-01 10:00:00.120+00', '2026-07-01 00:30:00+01', $5)",
        )
        .bind(id(n))
        .bind(trix)
        .bind(f35)
        .bind(text)
        .bind(user)
        .execute(&l.app().db.pool)
        .await
        .unwrap();
        let line = format!(
            "{trix},{f35},given_away,2026-03-01,-2,{cell},,,,,,,,{},\
             2026-03-01T10:00:00.120000+00:00,2026-06-30T23:30:00+00:00,{user},\r\n",
            id(n)
        );
        expected.push_str(&line);
    }
    assert_eq!(l.get("/api/export/stock_movements.csv").await.text, expected);
}

#[tokio::test]
async fn numbers_and_flags_are_exported_as_they_are_stored() {
    let l = Log::new().await;
    let lens = json!({ "name": "Zoom", "max_aperture": 3.5, "focal_min_mm": 28, "status": "sold" });
    assert_eq!(l.app().post(&l.shelf.me, "/api/lenses", lens).await.status, 201);
    let free =
        json!({ "counts_against_stock": false, "dev_time_min": 9, "lens_ids": [l.wide, l.fifty] });
    let roll = l.logged(free).await;
    let export = async |table: &str| l.get(&format!("/api/export/{table}.csv")).await.text;
    let lenses = export("lenses").await;
    assert!(lenses.contains("\r\n28,,3.5,sold,,,Zoom,"), "{lenses}");
    let rolls = export("rolls").await;
    let gear =
        format!("2026-03-15,{},{},{},400.00,{},9.00,", l.fm2, l.shelf.f35, l.shelf.trix, l.hc110);
    assert!(rolls.contains(&format!("\r\n{gear},,,factory,false,,")), "{rolls}");
    let id = roll["id"].as_str().unwrap();
    let mut links = [format!("{id},{},0", l.wide), format!("{id},{},1", l.fifty)];
    links.sort_unstable();
    let expected = format!("roll_id,lens_id,position\r\n{}\r\n", links.join("\r\n"));
    assert_eq!(export("roll_lenses").await, expected);
}
