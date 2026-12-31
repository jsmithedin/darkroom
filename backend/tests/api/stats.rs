//! Tallies of rolls, spend, idle cameras and film running low. "Today" is passed in, so each test
//! picks its own.

use chrono::NaiveDate;
use darkroom::services::stats::{self, Count, Period};
use serde_json::json;

use crate::rolls::Log;

fn day(text: &str) -> NaiveDate {
    text.parse().unwrap()
}

impl Log {
    /// Rolls developed on these days that were never in stock, with one thing changed.
    async fn developed(&self, days: &[&str], column: &str, value: &str) {
        let sql = format!(
            "INSERT INTO rolls (dev_date, camera_id, film_id, format_id, developer_id, ei, source, \
                                counts_against_stock) \
             SELECT day::date, r.camera_id, r.film_id, r.format_id, r.developer_id, 400, r.source, false \
             FROM unnest('{{{}}}'::text[]) AS day, \
                  jsonb_populate_record(NULL::rolls, '{}'::jsonb || jsonb_build_object('{column}', '{value}')) r",
            days.join(","),
            json!({ "camera_id": self.fm2, "film_id": self.shelf.trix, "format_id": self.shelf.f35,
                    "developer_id": self.hc110, "source": "factory" }),
        );
        self.app().db.exec(&sql).await;
    }

    async fn on(&self, days: &[&str]) {
        self.developed(days, "source", "factory").await;
    }
}

fn counts(rows: &[Count]) -> Vec<(&str, i64)> {
    rows.iter().map(|row| (row.name.as_str(), row.count)).collect()
}

#[tokio::test]
async fn a_year_counts_months_up_to_today_and_compares_the_same_dates() {
    let l = Log::new().await;
    l.on(&["2025-08-01", "2025-12-01", "2026-01-01", "2026-06-01", "2026-08-01"]).await;
    let pool = &l.app().db.pool;
    let now = stats::year(pool, 2026, day("2026-07-02")).await.unwrap();
    let totals: Vec<_> = now.monthly.iter().map(|month| month.cumulative).collect();
    let one = Some(1);
    let two = Some(2);
    assert_eq!(totals, [one, one, one, one, one, two, two, None, None, None, None, None]);
    assert_eq!((now.monthly[7].month, now.monthly[7].count), (8, 1), "counted, but not added up");
    let before: Vec<_> = now.previous_monthly.iter().map(|month| month.cumulative).collect();
    assert_eq!(before[6..], [Some(0), one, one, one, one, two]);
    assert_eq!((now.ytd.this_year, now.ytd.last_year_to_date), (2, 0));

    let past = stats::year(pool, 2025, day("2026-07-02")).await.unwrap();
    assert_eq!(
        (past.ytd.this_year, past.ytd.last_year_to_date),
        (2, 0),
        "a finished year is whole"
    );
    let future = stats::year(pool, 2027, day("2026-07-02")).await.unwrap();
    assert!(future.monthly.iter().all(|month| month.cumulative.is_none()));
    assert_eq!((future.ytd.this_year, future.ytd.last_year_to_date), (0, 0));
}

#[tokio::test]
async fn a_leap_day_is_compared_with_the_28th() {
    let l = Log::new().await;
    l.on(&["2023-02-28", "2023-03-01", "2024-02-29", "2024-03-01"]).await;
    let pool = &l.app().db.pool;
    let leap = day("2024-02-29");
    let year = stats::year(pool, 2024, leap).await.unwrap();
    assert_eq!((year.ytd.this_year, year.ytd.last_year_to_date), (1, 1));
    let period = stats::period(pool, Period::Year, leap).await.unwrap();
    assert_eq!((period.total, period.previous_total), (1, 1));
    let years = stats::compare(pool, leap, false).await.unwrap().years;
    let ends: Vec<_> = years.iter().map(|year| (year.end, year.rolls)).collect();
    assert_eq!(ends, [(leap, 1), (day("2023-02-28"), 1)]);
}

#[tokio::test]
async fn rolls_are_ranked_by_what_they_were_shot_with() {
    let l = Log::new().await;
    l.on(&["2026-01-01", "2026-01-02"]).await;
    l.developed(&["2026-02-01"], "camera_id", &l.xa).await;
    l.developed(&["2026-02-02", "2026-02-03"], "film_id", &l.shelf.portra).await;
    l.developed(&["2026-02-04"], "source", "bulk").await;
    l.on(&["2025-01-01", "2026-12-01"]).await;
    l.archive("cameras", &l.xa).await;
    let pool = &l.app().db.pool;
    let period = stats::period(pool, Period::Year, day("2026-03-01")).await.unwrap();
    let by = &period.breakdowns;
    assert_eq!(counts(&by.camera), [("FM2", 5), ("XA", 1)]);
    assert_eq!(counts(&by.film), [("Tri-X", 4), ("Portra", 2)]);
    assert_eq!(counts(&by.developer), [("HC-110", 6)]);
    assert_eq!(counts(&by.format), [("35mm", 6)]);
    assert_eq!(counts(&by.r#type), [("bw", 4), ("colour", 2)]);
    assert_eq!(counts(&by.source), [("factory", 5), ("bulk", 1)]);
    assert_eq!(by.camera[0].id.unwrap().to_string(), l.fm2);
    assert_eq!(by.r#type[0].id, None);

    // The whole year, with what is still to come.
    let year = stats::year(pool, 2026, day("2026-03-01")).await.unwrap().breakdowns;
    assert_eq!(counts(&year.camera), [("FM2", 6), ("XA", 1)]);
    // Equal counts go by name.
    l.developed(&["2026-02-05", "2026-02-06"], "film_id", &l.shelf.portra).await;
    let period = stats::period(pool, Period::Year, day("2026-03-01")).await.unwrap();
    assert_eq!(counts(&period.breakdowns.film), [("Portra", 4), ("Tri-X", 4)]);
}

#[tokio::test]
async fn a_period_is_this_year_or_the_last_365_days() {
    let l = Log::new().await;
    let pool = &l.app().db.pool;
    l.on(&["2024-12-28", "2024-12-29", "2025-12-28", "2025-12-29", "2026-12-28"]).await;
    let recent = stats::period(pool, Period::Last12, day("2026-12-28")).await.unwrap();
    assert_eq!((recent.start, recent.end), (day("2025-12-29"), day("2026-12-28")));
    assert_eq!((recent.total, recent.previous_total), (2, 2));
    let months: Vec<_> = recent.points.iter().map(|p| (p.year, p.month, p.cumulative)).collect();
    assert_eq!(months.len(), 13, "the first and the last are part months");
    assert_eq!((months[0], months[12]), ((2025, 12, Some(1)), (2026, 12, Some(2))));
    let twelve = stats::period(pool, Period::Last12, day("2026-07-31")).await.unwrap().points;
    assert_eq!((twelve.len(), twelve[0].year, twelve[0].month), (12, 2025, 8));

    let year = stats::period(pool, Period::Year, day("2025-12-28")).await.unwrap();
    assert_eq!((year.start, year.end), (day("2025-01-01"), day("2025-12-28")));
    assert_eq!((year.total, year.previous_total, year.points.len()), (1, 1, 12));
    let new_year = stats::period(pool, Period::Year, day("2027-01-01")).await.unwrap();
    assert_eq!((new_year.total, new_year.previous_total), (0, 0));
    assert!(new_year.breakdowns.film.is_empty());
    let later: Vec<_> = new_year.points.iter().map(|point| point.cumulative).collect();
    assert_eq!((later[0], later[1]), (Some(0), None));
}

#[tokio::test]
async fn years_are_compared_to_the_same_date_or_whole() {
    let l = Log::new().await;
    let pool = &l.app().db.pool;
    let today = day("2026-06-30");
    let years = async |today, whole| {
        let years = stats::compare(pool, today, whole).await.unwrap().years;
        years.iter().map(|year| (year.year, year.rolls)).collect::<Vec<_>>()
    };
    assert_eq!(years(today, false).await, [(2026, 0)], "nothing logged");
    l.on(&["2026-09-01"]).await;
    assert_eq!(years(today, false).await, [(2026, 0)], "only a roll from the future");
    l.on(&["2025-02-01", "2025-11-01", "2026-02-01"]).await;
    assert_eq!(years(today, false).await, [(2026, 1), (2025, 1)]);
    assert_eq!(years(today, true).await, [(2026, 1), (2025, 2)]);
    l.on(&["2022-01-01", "2019-01-01"]).await;
    let five = [(2026, 1), (2025, 1), (2024, 0), (2023, 0), (2022, 1)];
    assert_eq!(years(today, false).await, five, "five at most");

    let to_date = stats::compare(pool, today, false).await.unwrap().years;
    assert_eq!(to_date[1].end, day("2025-06-30"));
    let running: Vec<_> = to_date[1].monthly.iter().map(|month| month.cumulative).collect();
    assert_eq!((running.len(), running[5], running[6]), (12, Some(1), None));
    let whole = stats::compare(pool, today, true).await.unwrap().years;
    assert_eq!((whole[0].end, whole[1].end), (today, day("2025-12-31")));
    assert_eq!(whole[1].monthly[11].cumulative, Some(2));
}

#[tokio::test]
async fn compared_rows_keep_what_is_no_longer_used() {
    let l = Log::new().await;
    let pool = &l.app().db.pool;
    let today = day("2026-06-30");
    l.on(&["2026-02-01"]).await;
    let alone = stats::compare(pool, today, false).await.unwrap().breakdowns;
    assert_eq!((&alone.film[0].counts, alone.film[0].change), (&vec![1], None));
    l.developed(&["2025-02-01", "2025-02-02"], "camera_id", &l.xa).await;
    let result = stats::compare(pool, today, false).await.unwrap();
    let cameras: Vec<_> = result.breakdowns.camera.iter().collect();
    let cameras: Vec<_> =
        cameras.iter().map(|c| (c.name.as_str(), c.counts.as_slice(), c.change)).collect();
    let expected: [(&str, &[i64], _); 2] = [("FM2", &[1, 0], Some(1)), ("XA", &[0, 2], Some(-2))];
    assert_eq!(cameras, expected);
    let kinds: Vec<_> = result.years.iter().map(|year| (year.films, year.cameras)).collect();
    assert_eq!(kinds, [(1, 1), (1, 1)]);
}

#[tokio::test]
async fn idle_cameras_come_first() {
    let l = Log::new().await;
    l.on(&["2024-03-01", "2025-04-01"]).await;
    l.developed(&["2024-09-01"], "camera_id", &l.xa).await;
    let camera = async |name: &str| {
        let body = json!({ "name": name });
        let camera = l.app().post(&l.shelf.me, "/api/cameras", body).await.json();
        camera["id"].as_str().unwrap().to_owned()
    };
    let (unused, gone) = (camera("Unused").await, camera("Gone").await);
    l.archive("cameras", &gone).await;
    l.developed(&["2026-07-03"], "camera_id", &unused).await; // after today: a slip
    let idle = stats::idle(&l.app().db.pool, day("2026-07-02")).await.unwrap();
    let idle: Vec<_> = idle.iter().map(|camera| (camera.name.as_str(), camera.last_used)).collect();
    let expected =
        [("Unused", None), ("XA", Some(day("2024-09-01"))), ("FM2", Some(day("2025-04-01")))];
    assert_eq!(idle, expected);
}

#[tokio::test]
async fn spend_is_what_was_paid_each_year_and_what_a_roll_cost() {
    let l = Log::new().await;
    let bought = json!({ "occurred_on": "2025-02-01", "cost_pence": 501 });
    l.shelf.recorded("purchase", 2, bought).await;
    for (label, price, day) in [
        ("priced", json!(300), json!("2025-03-01")),
        ("spend only", json!(100), json!("2026-03-01")),
        ("unpriced", json!(null), json!("2023-03-01")),
        ("undated", json!(900), json!(null)),
    ] {
        l.shelf.spool(label, json!({ "cost_pence": price, "bought_on": day })).await;
    }
    l.on(&["2024-01-01", "2025-01-01", "2025-12-01", "2026-07-03"]).await; // the last is a slip
    let spend = stats::spend(&l.app().db.pool, day("2026-07-02")).await.unwrap();
    let expected = json!([
        { "year": 2024, "purchases_pence": 0, "bulk_pence": 0, "rolls": 1,
          "cost_per_roll_pence": 0 },
        { "year": 2025, "purchases_pence": 501, "bulk_pence": 300, "rolls": 2,
          "cost_per_roll_pence": 401 }, // 400.5
        { "year": 2026, "purchases_pence": 0, "bulk_pence": 100, "rolls": 0,
          "cost_per_roll_pence": null },
    ]);
    assert_eq!(serde_json::to_value(spend).unwrap(), expected);
}

#[tokio::test]
async fn film_is_low_when_it_is_used_regularly_and_lasts_90_days_at_most() {
    let l = Log::new().await;
    let today = day("2026-11-23");
    let low = async || {
        let rows = stats::low_stock(&l.app().db.pool, today).await.unwrap();
        let row = |row: &stats::LowStock| {
            (row.film.name.clone(), row.rolls_remaining, row.rolls_developed, row.days_of_stock)
        };
        rows.iter().map(row).collect::<Vec<_>>()
    };
    let trix = |left, used, days| vec![("Tri-X".to_owned(), left, used, days)];
    // The 365 days start on 2025-11-24, and a roll from tomorrow is a slip.
    l.on(&["2026-11-01", "2026-11-23", "2025-11-23", "2026-11-24"]).await;
    assert_eq!(low().await, [], "two rolls are not regular use");
    l.on(&["2025-11-24"]).await;
    assert_eq!(low().await, trix(0, 3, 0));
    l.on(&["2026-10-01"]).await;
    l.shelf.recorded("opening", 1, json!({})).await;
    assert_eq!(low().await, [], "91 days");
    l.on(&["2026-10-02"]).await;
    assert_eq!(low().await, trix(1, 5, 73));

    // Each format alone, and the soonest to run out first.
    let days = ["2026-11-01", "2026-11-02", "2026-11-03"];
    l.developed(&days, "format_id", &l.shelf.f120).await;
    l.shelf.recorded("opening", 50, json!({ "format_id": l.shelf.f120 })).await;
    l.developed(&days, "film_id", &l.shelf.portra).await;
    let portra = ("Portra".to_owned(), 0, 3, 0);
    assert_eq!(low().await, [vec![portra.clone()], trix(1, 5, 73)].concat());

    l.app().db.exec("DELETE FROM stock_movements WHERE rolls < 50").await;
    l.app()
        .db
        .exec("UPDATE rolls SET counts_against_stock = true WHERE dev_date = '2026-10-01'")
        .await;
    assert_eq!(low().await, [vec![portra.clone()], trix(-1, 5, 0)].concat(), "stock is short");
    l.archive("films", &l.shelf.trix).await;
    assert_eq!(low().await, [portra]);
    l.archive("formats", &l.shelf.f35).await;
    assert_eq!(low().await, []);
}

#[tokio::test]
async fn low_film_may_only_need_loading_from_a_spool() {
    let l = Log::new().await;
    let days = ["2026-11-01", "2026-11-02", "2026-11-03"];
    l.on(&days).await;
    l.developed(&days, "format_id", &l.shelf.f120).await;
    let spool = async || {
        let rows = stats::low_stock(&l.app().db.pool, day("2026-11-23")).await.unwrap();
        rows.iter().map(|row| (row.format.name.clone(), row.on_bulk_spool)).collect::<Vec<_>>()
    };
    let expect = |loadable| [("120".to_owned(), false), ("35mm".to_owned(), loadable)];
    l.shelf.spool("Used up", json!({ "finished": true })).await;
    l.shelf.spool("Another film", json!({ "film_id": l.shelf.portra })).await;
    assert_eq!(spool().await, expect(false));
    l.shelf.spool("Bulk 1", json!({})).await;
    assert_eq!(spool().await, expect(true));
}

#[tokio::test]
async fn the_routes_answer_for_today() {
    let l = Log::new().await;
    // Two time zones that are never on the same date, so "today" must come from the settings.
    for timezone in ["Pacific/Kiritimati", "Pacific/Pago_Pago"] {
        let settings = json!({ "timezone": timezone });
        l.app().patch(&l.shelf.me, "/api/settings", settings).await;
        let today = format!("SELECT to_char(now() AT TIME ZONE '{timezone}', 'YYYYMMDD')::bigint");
        let today = l.app().db.count(&today).await.to_string();
        let today = format!("{}-{}-{}", &today[..4], &today[4..6], &today[6..]);
        let compare = l.get("/api/stats/compare").await.json();
        assert_eq!([&compare["today"], &compare["whole_years"]], [&json!(today), &json!(false)]);
        let period = l.get("/api/stats/period").await.json();
        assert_eq!([&period["end"], &period["period"]], [&json!(today), &json!("year")]);
        let year = l.get("/api/stats").await.json()["year"].to_string();
        assert_eq!(year, today[..4]);
        l.on(&[&today]).await;
        let idle = l.get("/api/stats/camera-idle").await.json();
        assert_eq!([&idle[0]["last_used"], &idle[1]["last_used"]], [&json!(null), &json!(today)]);
        l.app().db.exec("DELETE FROM rolls").await;
    }
    l.on(&["2026-01-01", "2026-01-01", "2026-01-01"]).await;
    for path in ["/api/stats/spend", "/api/stats/low-stock"] {
        assert_eq!(l.get(path).await.status, 200, "{path}");
    }
    let whole = l.get("/api/stats/compare?whole_years=true").await.json();
    assert_eq!(whole["whole_years"], true);
    assert_eq!(l.get("/api/stats/period?period=last12").await.json()["period"], "last12");
    for (query, status) in [
        ("?year=1899", 422),
        ("?year=1900", 200),
        ("?year=2200", 200),
        ("?year=2201", 422),
        ("/period?period=decade", 422),
    ] {
        assert_eq!(l.get(&format!("/api/stats{query}")).await.status, status, "{query}");
    }
}

#[tokio::test]
async fn a_roll_with_two_lenses_counts_for_both_but_is_one_roll() {
    let l = Log::new().await;
    let pool = &l.app().db.pool;
    let roll = |day: &str, lenses: &[&str]| json!({ "dev_date": day, "lens_ids": lenses, "counts_against_stock": false });
    l.logged(roll("2026-01-01", &[&l.fifty, &l.wide])).await;
    l.logged(roll("2026-01-02", &[&l.fifty])).await;
    l.logged(roll("2026-01-03", &[])).await;
    l.logged(roll("2025-01-01", &[&l.wide])).await;
    let today = day("2026-03-01");
    let period = stats::period(pool, Period::Year, today).await.unwrap();
    assert_eq!(counts(&period.breakdowns.lens), [("50mm", 2), ("28mm", 1)]);
    assert_eq!(period.breakdowns.lens[0].id.unwrap().to_string(), l.fifty);
    assert_eq!((period.total, counts(&period.breakdowns.camera)), (3, vec![("FM2", 3)]));
    let years = stats::compare(pool, today, false).await.unwrap().breakdowns.lens;
    let years: Vec<_> = years.iter().map(|lens| (lens.name.as_str(), &*lens.counts)).collect();
    let expected: [(&str, &[i64]); 2] = [("50mm", &[2, 0]), ("28mm", &[1, 1])];
    assert_eq!(years, expected);
}

#[tokio::test]
async fn film_is_pushed_or_pulled_against_its_box_speed() {
    let l = Log::new().await;
    let pool = &l.app().db.pool;
    let at =
        |ei: &str| json!({ "dev_date": "2026-01-01", "ei": ei, "counts_against_stock": false });
    // 390 is less than a tenth of a stop from 400, which History shows as no stops at all.
    for ei in ["400", "390", "1600", "1600", "800", "200"] {
        l.logged(at(ei)).await;
    }
    let period = stats::period(pool, Period::Year, day("2026-03-01")).await.unwrap();
    assert_eq!(counts(&period.breakdowns.exposure), [("pushed", 3), ("box", 2), ("pulled", 1)]);
    let expected = json!([
        { "film_id": l.shelf.trix, "name": "Tri-X", "ei": 1600.0, "stops": "+2", "count": 2 },
        { "film_id": l.shelf.trix, "name": "Tri-X", "ei": 800.0, "stops": "+1", "count": 1 },
        { "film_id": l.shelf.trix, "name": "Tri-X", "ei": 200.0, "stops": "-1", "count": 1 },
    ]);
    assert_eq!(serde_json::to_value(period.off_box).unwrap(), expected);
}

#[tokio::test]
async fn a_month_is_split_by_format_and_type() {
    let l = Log::new().await;
    let pool = &l.app().db.pool;
    l.on(&["2026-01-01", "2026-01-02", "2026-02-01"]).await;
    l.developed(&["2026-01-03"], "format_id", &l.shelf.f120).await;
    l.developed(&["2026-01-04"], "film_id", &l.shelf.portra).await;
    let points = stats::period(pool, Period::Year, day("2026-03-01")).await.unwrap().points;
    assert_eq!((points[0].count, counts(&points[0].formats)), (4, vec![("35mm", 3), ("120", 1)]));
    assert_eq!(counts(&points[0].types), [("bw", 3), ("colour", 1)]);
    assert_eq!(counts(&points[1].formats), [("35mm", 1)]);
    assert!(points[2].formats.is_empty() && points[2].types.is_empty());
}

#[tokio::test]
async fn unused_lenses_come_first() {
    let l = Log::new().await;
    let roll = |day: &str, lens: &str| json!({ "dev_date": day, "lens_ids": [lens], "counts_against_stock": false });
    let gone = l.app().post(&l.shelf.me, "/api/lenses", json!({ "name": "Gone" })).await.json();
    l.archive("lenses", gone["id"].as_str().unwrap()).await;
    l.logged(roll("2025-04-01", &l.fifty)).await;
    l.logged(roll("2024-04-01", &l.fifty)).await;
    let idle = async || {
        let idle = stats::idle_lenses(&l.app().db.pool, day("2025-07-02")).await.unwrap();
        idle.into_iter().map(|lens| (lens.name, lens.last_used)).collect::<Vec<_>>()
    };
    let fifty = ("50mm".to_owned(), Some(day("2025-04-01")));
    assert_eq!(idle().await, [("28mm".to_owned(), None), fifty.clone()]);
    l.logged(roll("2025-07-03", &l.wide)).await; // after today: a slip
    assert_eq!(idle().await, [("28mm".to_owned(), None), fifty.clone()]);
    l.logged(roll("2024-01-01", &l.wide)).await;
    assert_eq!(idle().await, [("28mm".to_owned(), Some(day("2024-01-01"))), fifty]);
}

#[tokio::test]
async fn stock_lasts_as_long_as_the_last_year_says() {
    let l = Log::new().await;
    let today = day("2026-11-23");
    let cover = async || {
        let rows = stats::stock_cover(&l.app().db.pool, today).await.unwrap();
        serde_json::to_value(rows).unwrap()
    };
    assert_eq!(cover().await, json!([]), "nothing in stock");
    // Both formats count, and a roll from a year ago or from tomorrow does not.
    l.shelf.recorded("opening", 8, json!({})).await;
    l.shelf.recorded("opening", 2, json!({ "format_id": l.shelf.f120 })).await;
    l.shelf.recorded("opening", 3, json!({ "film_id": l.shelf.portra })).await;
    let days = ["2025-11-24", "2026-01-01", "2026-02-01", "2026-03-01", "2026-11-23"];
    l.on(&days).await;
    l.on(&["2025-11-23", "2026-11-24"]).await;
    let expected = json!([
        { "type": "bw", "rolls": 10, "rolls_developed": 5, "window_days": 365, "days_of_stock": 730 },
        { "type": "colour", "rolls": 3, "rolls_developed": 0, "window_days": 365, "days_of_stock": null },
    ]);
    assert_eq!(cover().await, expected);
}
