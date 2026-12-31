//! The film log: rolls that have been developed.

use serde_json::{Value, json};

use crate::{
    shelf::{Shelf, merge, one},
    support::{Reply, TestApp},
};

pub(crate) const ROLLS: &str = "/api/rolls";
pub(crate) const NOWHERE: &str = "00000000-0000-0000-0000-000000000000";

/// Film, and the gear to shoot and develop it with.
pub(crate) struct Log {
    pub(crate) shelf: Shelf,
    pub(crate) fm2: String,
    pub(crate) xa: String,
    pub(crate) fifty: String,
    pub(crate) wide: String,
    pub(crate) hc110: String,
    pub(crate) rodinal: String,
    pub(crate) yellow: String,
}

impl Log {
    pub(crate) async fn new() -> Self {
        let shelf = Shelf::new().await;
        let item = async |kind: &str, name: &str| {
            let reply = shelf.app.post(&shelf.me, kind, json!({ "name": name })).await;
            assert_eq!(reply.status, 201, "{}", reply.text);
            reply.json()["id"].as_str().unwrap().to_owned()
        };
        let (fm2, xa) = (item("/api/cameras", "FM2").await, item("/api/cameras", "XA").await);
        let (fifty, wide) = (item("/api/lenses", "50mm").await, item("/api/lenses", "28mm").await);
        let hc110 = item("/api/developers", "HC-110").await;
        let rodinal = item("/api/developers", "Rodinal").await;
        let yellow = item("/api/filters", "Yellow").await;
        Self { shelf, fm2, xa, fifty, wide, hc110, rodinal, yellow }
    }

    /// The same, with this many 35mm rolls of Tri-X in stock.
    pub(crate) async fn with(rolls: i32) -> Self {
        let log = Self::new().await;
        log.shelf.recorded("purchase", rolls, json!({})).await;
        log
    }

    pub(crate) fn app(&self) -> &TestApp {
        &self.shelf.app
    }

    /// Logs a roll of 35mm Tri-X from the FM2, with changes.
    pub(crate) async fn log(&self, changes: Value) -> Reply {
        let mut body = json!({
            "dev_date": "2026-03-15", "camera_id": self.fm2, "film_id": self.shelf.trix,
            "format_id": self.shelf.f35, "ei": 400, "developer_id": self.hc110,
        });
        merge(&mut body, changes);
        self.app().post(&self.shelf.me, ROLLS, body).await
    }

    pub(crate) async fn logged(&self, changes: Value) -> Value {
        let reply = self.log(changes).await;
        assert_eq!(reply.status, 201, "{}", reply.text);
        reply.json()
    }

    pub(crate) async fn get(&self, path: &str) -> Reply {
        self.app().get(&self.shelf.me, path).await
    }

    async fn change(&self, roll: &Value, body: Value) -> Reply {
        self.app().patch(&self.shelf.me, &one(ROLLS, roll), body).await
    }

    pub(crate) async fn delete(&self, path: &str) -> Reply {
        self.app().delete(&self.shelf.me, path).await
    }

    pub(crate) async fn archive(&self, kind: &str, id: &str) {
        let path = format!("/api/{kind}/{id}/archive");
        assert_eq!(self.app().post(&self.shelf.me, &path, json!({})).await.status, 200);
    }

    /// The subjects of the rolls a search finds, in order.
    async fn subjects(&self, query: &str) -> Vec<String> {
        let page = self.get(&format!("{ROLLS}?{query}")).await.json();
        let rolls = page["items"].as_array().unwrap_or_else(|| panic!("{page}"));
        rolls.iter().map(|roll| roll["subject"].as_str().unwrap().to_owned()).collect()
    }

    /// 35mm rolls of Tri-X and of Portra in stock.
    pub(crate) async fn stock(&self) -> (i64, i64) {
        (self.shelf.left(&self.shelf.trix).await, self.shelf.left(&self.shelf.portra).await)
    }
}

fn names(items: &Value) -> Vec<&str> {
    items.as_array().unwrap().iter().map(|item| item["name"].as_str().unwrap()).collect()
}

#[tokio::test]
async fn a_roll_comes_back_with_everything_about_it() {
    let l = Log::with(2).await;
    let roll = l
        .logged(json!({
            "ei": "1600", "dev_time_min": "9.50", "lens_ids": [l.wide, l.fifty],
            "filter_id": l.yellow, "subject": "Harbour", "notes": "Fog", "source": "bulk",
        }))
        .await;
    let item = |id: &String, name: &str| json!({ "id": id, "name": name });
    let expected = json!({
        "id": roll["id"], "dev_date": "2026-03-15", "year": 2026, "month": 3,
        "camera": item(&l.fm2, "FM2"), "lenses": [item(&l.wide, "28mm"), item(&l.fifty, "50mm")],
        "film": { "id": l.shelf.trix, "name": "Tri-X", "type": "bw", "box_iso": 400 },
        "film_type": "bw", "box_iso": 400, "stops_vs_box": "+2",
        "format": item(&l.shelf.f35, "35mm"), "ei": 1600.0, "dev_time_min": 9.5,
        "developer": item(&l.hc110, "HC-110"), "filter": item(&l.yellow, "Yellow"),
        "subject": "Harbour", "notes": "Fog", "source": "bulk", "counts_against_stock": true,
        "loaded_on": null,
    });
    assert_eq!(roll, expected);
    assert_eq!(l.get(&one(ROLLS, &roll)).await.json(), expected);
    let list = json!({ "items": [expected], "total": 1, "limit": 50, "offset": 0 });
    assert_eq!(l.get(ROLLS).await.json(), list);
    assert_eq!(l.get(&format!("/api/cameras/{}/last-roll", l.fm2)).await.json(), expected);

    let plain = l.logged(json!({})).await;
    assert_eq!((&plain["lenses"], &plain["source"]), (&json!([]), &json!("factory")));
    for empty in ["dev_time_min", "filter", "subject", "notes"] {
        assert_eq!(plain[empty], Value::Null, "{empty}");
    }
    let mine = "SELECT count(*) FROM rolls r JOIN users u \
                ON r.created_by = u.id AND r.updated_by = u.id";
    assert_eq!(l.app().db.count(mine).await, 2);
}

#[tokio::test]
async fn rolls_that_make_no_sense_are_refused() {
    let l = Log::with(5).await;
    let eleven: Vec<_> = (0..11).map(|n| format!("00000000-0000-0000-0000-{n:012}")).collect();
    for (change, message) in [
        (json!({ "ei": 0 }), "Input should be greater than 0"),
        (json!({ "ei": 1.234 }), "Decimal input should have no more than 2 decimal places"),
        (json!({ "ei": 100_000 }), "no more than 5 digits before the decimal point"),
        (json!({ "ei": null }), ""),
        (json!({ "dev_time_min": -1 }), "Input should be greater than 0"),
        (json!({ "dev_time_min": 1_000 }), "no more than 3 digits before the decimal point"),
        (json!({ "source": "gift" }), ""),
        (json!({ "subject": "x".repeat(5_001) }), "at most 5000 characters"),
        (json!({ "notes": "x".repeat(5_001) }), "at most 5000 characters"),
        (json!({ "iso": 400 }), "unknown field"),
        (json!({ "lens_ids": [l.fifty, l.fifty] }), "a lens is listed twice"),
        (json!({ "lens_ids": eleven }), "at most 10"),
        (json!({ "camera_id": NOWHERE }), "Unknown camera."),
        (json!({ "format_id": NOWHERE }), "Unknown format."),
        (json!({ "film_id": NOWHERE }), "Unknown film."),
        (json!({ "developer_id": NOWHERE }), "Unknown developer."),
        (json!({ "filter_id": NOWHERE }), "Unknown filter."),
        (json!({ "lens_ids": [NOWHERE] }), "Unknown lens."),
    ] {
        let reply = l.log(change.clone()).await;
        assert_eq!(reply.status, 422, "{change}: {}", reply.text);
        assert!(reply.text.contains(message), "{change}: {}", reply.text);
    }
    assert_eq!(l.app().db.count("SELECT count(*) FROM rolls").await, 0);
    for query in ["from=soon", "source=gift", "film=x", "limit=0", "limit=201", "offset=-1"] {
        assert_eq!(l.get(&format!("{ROLLS}?{query}")).await.status, 422, "{query}");
    }
}

#[tokio::test]
async fn a_roll_that_is_not_there_is_a_404() {
    let l = Log::new().await;
    let missing = json!({ "detail": "No such roll." });
    let path = format!("{ROLLS}/{NOWHERE}");
    for reply in [
        l.get(&path).await,
        l.app().patch(&l.shelf.me, &path, json!({ "ei": 1 })).await,
        l.delete(&path).await,
    ] {
        assert_eq!((reply.status, reply.json()), (404, missing.clone()));
    }
}

#[tokio::test]
async fn an_edit_changes_only_what_is_sent() {
    let l = Log::with(1).await;
    let all = json!({ "subject": "Harbour", "notes": "Fog", "filter_id": l.yellow,
                      "dev_time_min": 9, "lens_ids": [l.fifty] });
    let mut roll = l.logged(all).await;
    assert_eq!(l.change(&roll, json!({})).await.json(), roll);

    let clear = json!({ "notes": null, "filter_id": null, "dev_time_min": null, "ei": 800 });
    let reply = l.change(&roll, clear).await;
    let changes = json!({ "notes": null, "filter": null, "dev_time_min": null, "ei": 800.0,
                          "stops_vs_box": "+1" });
    merge(&mut roll, changes);
    assert_eq!((reply.status, reply.json()), (200, roll.clone()));

    let to = json!({ "dev_date": "2025-12-31", "camera_id": l.xa, "developer_id": l.rodinal,
                     "source": "bulk", "subject": "Pier" });
    let moved = l.change(&roll, to).await.json();
    assert_eq!([&moved["year"], &moved["month"]], [&json!(2025), &json!(12)]);
    assert_eq!([&moved["camera"]["name"], &moved["developer"]["name"]], ["XA", "Rodinal"]);
    assert_eq!([&moved["source"], &moved["subject"]], ["bulk", "Pier"]);

    for field in [
        "dev_date",
        "camera_id",
        "lens_ids",
        "format_id",
        "film_id",
        "ei",
        "developer_id",
        "source",
        "counts_against_stock",
    ] {
        let reply = l.change(&roll, json!({ field: null })).await;
        assert_eq!(reply.status, 422, "{field}");
        assert!(reply.text.contains("cannot be null"), "{field}: {}", reply.text);
    }
    assert_eq!(l.change(&roll, json!({ "loaded_roll_id": NOWHERE })).await.status, 422);
}

#[tokio::test]
async fn lenses_keep_their_order_and_are_replaced_as_a_list() {
    let l = Log::with(1).await;
    let roll = l.logged(json!({ "lens_ids": [l.fifty, l.wide] })).await;
    assert_eq!(names(&roll["lenses"]), ["50mm", "28mm"]);
    let edit = async |change: Value| {
        let reply = l.change(&roll, change).await;
        assert_eq!(reply.status, 200, "{}", reply.text);
        reply.json()["lenses"].clone()
    };
    assert_eq!(names(&edit(json!({ "subject": "Leith" })).await), ["50mm", "28mm"]);
    assert_eq!(names(&edit(json!({ "lens_ids": [l.wide, l.fifty] })).await), ["28mm", "50mm"]);
    assert_eq!(names(&edit(json!({ "lens_ids": [l.fifty] })).await), ["50mm"]);
    assert_eq!(edit(json!({ "lens_ids": [] })).await, json!([]));
    assert_eq!(names(&edit(json!({ "lens_ids": [l.wide] })).await), ["28mm"]);
    assert_eq!(l.delete(&one(ROLLS, &roll)).await.status, 204);
    assert_eq!(l.app().db.count("SELECT count(*) FROM roll_lenses").await, 0);
}

#[tokio::test]
async fn archived_gear_stays_on_old_rolls_but_cannot_be_chosen() {
    let l = Log::with(5).await;
    let roll = l.logged(json!({ "lens_ids": [l.fifty], "filter_id": l.yellow })).await;
    for (kind, id) in [
        ("cameras", &l.fm2),
        ("lenses", &l.fifty),
        ("filters", &l.yellow),
        ("developers", &l.rodinal),
    ] {
        l.archive(kind, id).await;
    }
    for (change, detail) in [
        (json!({}), "The camera 'FM2' is archived."),
        (json!({ "camera_id": l.xa, "lens_ids": [l.fifty] }), "The lens '50mm' is archived."),
        (json!({ "camera_id": l.xa, "filter_id": l.yellow }), "The filter 'Yellow' is archived."),
    ] {
        let reply = l.log(change).await;
        assert_eq!((reply.status, reply.json()), (422, json!({ "detail": detail })));
    }
    let same = json!({ "camera_id": l.fm2, "lens_ids": [l.wide, l.fifty], "notes": "x" });
    assert_eq!(l.change(&roll, same).await.status, 200);
    let reply = l.change(&roll, json!({ "developer_id": l.rodinal })).await;
    let detail = "The developer 'Rodinal' is archived.";
    assert_eq!((reply.status, reply.json()), (422, json!({ "detail": detail })));
}

#[tokio::test]
async fn rolls_are_listed_newest_first_and_can_be_searched() {
    let l = Log::with(5).await;
    l.shelf.recorded("purchase", 5, json!({ "film_id": l.shelf.portra })).await;
    for roll in [
        json!({ "subject": "a", "dev_date": "2026-01-10", "notes": "50% off_peak" }),
        json!({ "subject": "b", "dev_date": "2026-02-10", "film_id": l.shelf.portra,
                "camera_id": l.xa }),
        json!({ "subject": "d", "dev_date": "2026-04-10", "source": "bulk" }),
        json!({ "subject": "c Harbour", "dev_date": "2026-03-10", "developer_id": l.rodinal }),
        json!({ "subject": "e", "dev_date": "2026-04-10", "notes": "near the HARBOUR" }),
    ] {
        l.logged(roll).await;
    }
    let (portra, fm2, rodinal) = (&l.shelf.portra, &l.fm2, &l.rodinal);
    for (query, found) in [
        ("", vec!["e", "d", "c Harbour", "b", "a"]), // on the same day, the last one logged first
        (&format!("film={portra}"), vec!["b"]),
        (&format!("camera={fm2}"), vec!["e", "d", "c Harbour", "a"]),
        (&format!("developer={rodinal}"), vec!["c Harbour"]),
        ("source=bulk", vec!["d"]),
        ("from=2026-02-10&to=2026-03-10", vec!["c Harbour", "b"]),
        (&format!("camera={fm2}&source=factory&to=2026-03-31"), vec!["c Harbour", "a"]),
        (&format!("camera={fm2}&film={portra}"), vec![]),
        ("q=harbour", vec!["e", "c Harbour"]),
        ("q=%25", vec!["a"]), // a percent sign or an underscore means itself
        ("q=f_p", vec!["a"]),
        ("q=n_a", vec![]),
        ("q=%5C", vec![]),
        ("q=%20%20", vec!["e", "d", "c Harbour", "b", "a"]),
        ("limit=2&offset=1", vec!["d", "c Harbour"]),
    ] {
        assert_eq!(l.subjects(query).await, found, "{query}");
    }
    let page = l.get(&format!("{ROLLS}?limit=1&offset=1&camera={fm2}")).await.json();
    let counts = [&page["total"], &page["limit"], &page["offset"]];
    assert_eq!(counts, [&json!(4), &json!(1), &json!(1)]);
}

#[tokio::test]
async fn the_last_roll_of_a_camera_is_the_latest_developed() {
    let l = Log::with(5).await;
    let last = async |camera: &str| {
        let reply = l.get(&format!("/api/cameras/{camera}/last-roll")).await;
        let json = reply.json();
        (reply.status, json["subject"].as_str().or(json["detail"].as_str()).unwrap().to_owned())
    };
    assert_eq!(last(&l.fm2).await, (404, "No rolls logged for this camera yet.".into()));
    assert_eq!(last(NOWHERE).await, (404, "No such camera.".into()));
    for (subject, day, camera) in [
        ("first that day", "2026-06-01", &l.fm2),
        ("newest", "2026-06-01", &l.fm2),
        ("logged late", "2026-01-01", &l.fm2),
        ("other camera", "2026-07-01", &l.xa),
    ] {
        l.logged(json!({ "subject": subject, "dev_date": day, "camera_id": camera })).await;
    }
    assert_eq!(last(&l.fm2).await, (200, "newest".into()));
}

#[tokio::test]
async fn a_roll_leaves_stock_unless_it_is_not_counted() {
    let l = Log::with(1).await;
    let roll = l.logged(json!({})).await;
    assert_eq!(l.stock().await, (0, 0));
    let refused = l.log(json!({})).await;
    assert_eq!((refused.status, &refused.json()["code"]), (409, &json!("insufficient_stock")));
    let free = l.logged(json!({ "counts_against_stock": false })).await;
    assert_eq!(l.stock().await, (0, 0));

    // Edits: counting a roll, or changing its film, takes one; the rest is always allowed.
    let counted = json!({ "counts_against_stock": true });
    assert_eq!(l.change(&free, counted.clone()).await.status, 409);
    let to_portra = json!({ "film_id": l.shelf.portra });
    assert_eq!(l.change(&roll, to_portra.clone()).await.status, 409);
    assert_eq!(l.change(&roll, json!({ "format_id": l.shelf.f120 })).await.status, 409);
    assert_eq!(l.get(&one(ROLLS, &roll)).await.json(), roll, "nothing was saved");
    l.shelf.recorded("purchase", 1, json!({ "film_id": l.shelf.portra })).await;
    assert_eq!(l.change(&roll, to_portra).await.status, 200);
    assert_eq!(l.stock().await, (1, 0));
    assert_eq!(l.change(&free, counted).await.status, 200);
    assert_eq!(l.stock().await, (0, 0));
    assert_eq!(l.change(&free, json!({ "counts_against_stock": false })).await.status, 200);
    assert_eq!(l.stock().await, (1, 0));
    assert_eq!(l.delete(&one(ROLLS, &roll)).await.status, 204);
    assert_eq!(l.stock().await, (1, 1));
}

#[tokio::test]
async fn a_roll_can_be_corrected_while_stock_is_short() {
    let l = Log::with(1).await;
    let roll = l.logged(json!({})).await;
    l.app().db.exec("DELETE FROM stock_movements").await;
    assert_eq!(l.stock().await, (-1, 0));
    assert_eq!(l.change(&roll, json!({ "notes": "x" })).await.status, 200);
    let free = json!({ "counts_against_stock": false });
    assert_eq!(l.change(&roll, free).await.status, 200);
    assert_eq!(l.stock().await, (0, 0));
}

#[tokio::test]
async fn the_last_roll_in_stock_is_logged_once() {
    let l = Log::new().await;
    for _ in 0..20 {
        l.shelf.recorded("purchase", 1, json!({})).await;
        let (a, b, c) = tokio::join!(l.log(json!({})), l.log(json!({})), l.log(json!({})));
        let mut statuses = [a.status, b.status, c.status];
        statuses.sort_unstable();
        assert_eq!(statuses, [201, 409, 409]);
        assert_eq!(l.stock().await, (0, 0));
    }
}

#[tokio::test]
async fn a_roll_and_the_deletion_of_its_purchase_never_both_happen() {
    let l = Log::new().await;
    for _ in 0..20 {
        let bought = l.shelf.recorded("purchase", 1, json!({})).await;
        let (roll, gone) = tokio::join!(l.log(json!({})), l.shelf.remove(&bought));
        let one_of_them = matches!((roll.status, gone.status), (201, 409) | (409, 204));
        assert!(one_of_them, "{} {}", roll.text, gone.text);
        assert_eq!(l.stock().await, (0, 0));
    }
}

#[tokio::test]
async fn two_edits_of_one_roll_at_once_are_both_kept() {
    let l = Log::with(1).await;
    let roll = l.logged(json!({})).await;
    let db = &l.app().db;
    let rounds = [
        (json!({ "notes": "a" }), json!({ "lens_ids": [l.wide] }), ("a", "28mm")),
        (json!({ "lens_ids": [l.fifty] }), json!({ "notes": "b" }), ("b", "50mm")),
    ];
    for (first, second, both) in rounds {
        let mut hold = db.pool.begin().await.unwrap();
        sqlx::query("SELECT 1 FROM rolls FOR UPDATE").execute(&mut *hold).await.unwrap();
        // The second is waiting before the first can write.
        let second = async {
            db.wait_for_locks(1).await;
            l.change(&roll, second).await
        };
        let release = async {
            db.wait_for_locks(2).await;
            hold.commit().await.unwrap();
        };
        let (first, second, ()) = tokio::join!(l.change(&roll, first), second, release);
        assert_eq!((first.status, second.status), (200, 200));
        let now = l.get(&one(ROLLS, &roll)).await.json();
        assert_eq!((now["notes"].as_str().unwrap(), names(&now["lenses"])), (both.0, vec![both.1]));
    }
}
