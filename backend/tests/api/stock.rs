//! Purchases, bulk film, gifts and recounts, and the rule that stock never goes below zero.

use std::time::Duration;

use serde_json::{Value, json};

use crate::support::{Reply, TestApp, Who};

const DAY: &str = "2026-11-05";
const MOVEMENTS: &str = "/api/stock-movements";

/// Tri-X and Portra, with the ids of the formats they come in.
struct Shelf {
    app: TestApp,
    me: Who,
    trix: String,
    portra: String,
    f35: String,
    f120: String,
}

impl Shelf {
    async fn new() -> Self {
        let app = TestApp::new().await;
        let me = app.browser().await;
        let trix = app.film("Tri-X", "bw").await;
        let portra = app.film("Portra", "colour").await;
        let (f35, f120) = (app.format("35mm").await, app.format("120").await);
        Self { app, me, trix, portra, f35, f120 }
    }

    /// Records a movement of 35mm Tri-X, with changes.
    async fn record(&self, kind: &str, rolls: i32, changes: Value) -> Reply {
        let mut body = json!({ "kind": kind, "film_id": self.trix, "format_id": self.f35,
                               "occurred_on": DAY, "rolls": rolls });
        if kind == "purchase" {
            body["cost_pence"] = json!(1_000);
        }
        merge(&mut body, changes);
        self.app.post(&self.me, MOVEMENTS, body).await
    }

    async fn recorded(&self, kind: &str, rolls: i32, changes: Value) -> Value {
        let reply = self.record(kind, rolls, changes).await;
        assert_eq!(reply.status, 201, "{}", reply.text);
        reply.json()
    }

    async fn spool(&self, label: &str, changes: Value) -> Value {
        let mut body = json!({ "label": label, "film_id": self.trix, "length_mm": 17_000,
                               "used_before_mm": 9_700 });
        merge(&mut body, changes);
        let reply = self.app.post(&self.me, "/api/bulk-rolls", body).await;
        assert_eq!(reply.status, 201, "{}", reply.text);
        reply.json()
    }

    async fn load(&self, spool: &Value, rolls: i32, exposures: i32) -> Value {
        let body = json!({ "kind": "bulk_load", "bulk_roll_id": spool["id"], "occurred_on": DAY,
                           "rolls": rolls, "exposures_per_cassette": exposures });
        let reply = self.app.post(&self.me, MOVEMENTS, body).await;
        assert_eq!(reply.status, 201, "{}", reply.text);
        reply.json()
    }

    async fn recount(&self, counted: i32) -> Reply {
        let body = json!({ "film_id": self.trix, "format_id": self.f35, "counted": counted,
                           "occurred_on": DAY });
        self.app.post(&self.me, "/api/stock-adjustments", body).await
    }

    async fn change(&self, movement: &Value, body: Value) -> Reply {
        self.app.patch(&self.me, &one(MOVEMENTS, movement), body).await
    }

    async fn remove(&self, movement: &Value) -> Reply {
        self.app.delete(&self.me, &one(MOVEMENTS, movement)).await
    }

    /// Stock as `film format rolls`, in the order it is listed.
    async fn stock(&self, query: &str) -> Vec<String> {
        let rows = self.app.get(&self.me, &format!("/api/stock{query}")).await.json();
        let row = |row: &Value| {
            let name = |of: &str| row[of]["name"].as_str().unwrap().to_owned();
            format!("{} {} {}", name("film"), name("format"), row["rolls"])
        };
        rows.as_array().unwrap().iter().map(row).collect()
    }

    /// How many 35mm rolls of `film` there are.
    async fn left(&self, film: &str) -> i64 {
        let level = format!(
            "SELECT coalesce(sum(rolls), 0)::bigint FROM stock_levels \
             WHERE film_id = '{film}' AND format_id = '{}'",
            self.f35
        );
        self.app.db.count(&level).await
    }
}

fn merge(body: &mut Value, changes: Value) {
    if let Value::Object(changes) = changes {
        body.as_object_mut().unwrap().extend(changes);
    }
}

fn one(path: &str, item: &Value) -> String {
    format!("{path}/{}", item["id"].as_str().unwrap())
}

#[tokio::test]
async fn a_movement_comes_back_with_everything_about_it() {
    let s = Shelf::new().await;
    let extra = json!({ "supplier": "Analogue", "notes": "Sale", "rolls": "5" });
    let mut bought = s.recorded("purchase", 5, extra).await;
    let film = json!({ "id": s.trix, "name": "Tri-X", "type": "bw" });
    for vary in ["id", "created_at"] {
        assert!(bought.as_object_mut().unwrap().remove(vary).unwrap().is_string());
    }
    let expected = json!({
        "kind": "purchase", "film": film, "format": { "id": s.f35, "name": "35mm" },
        "occurred_on": DAY, "rolls": 5, "notes": "Sale", "cost_pence": 1_000,
        "supplier": "Analogue", "bulk_roll_id": null, "exposures_per_cassette": null,
        "metres_mm": null, "counted_to": null,
    });
    assert_eq!(bought, expected);
    s.recorded("given_away", -2, json!({})).await;
    s.recorded("opening", 4, json!({ "film_id": s.portra, "format_id": s.f120 })).await;
    assert_eq!(s.stock("").await, ["Tri-X 35mm 3", "Portra 120 4"]);
    let mine = "SELECT count(*) FROM stock_movements m JOIN users u \
                ON m.created_by = u.id AND m.updated_by = u.id";
    assert_eq!(s.app.db.count(mine).await, 3);
}

#[tokio::test]
async fn stock_is_listed_by_type_and_name_without_the_empty_rows() {
    let s = Shelf::new().await;
    let other = s.app.film("HP5", "bw").await;
    for film in [&s.trix, &s.portra, &other] {
        for format in [&s.f35, &s.f120] {
            s.recorded("opening", 1, json!({ "film_id": film, "format_id": format })).await;
        }
    }
    s.recorded("given_away", -1, json!({})).await;
    let shown = ["HP5 120 1", "HP5 35mm 1", "Tri-X 120 1", "Portra 120 1", "Portra 35mm 1"];
    assert_eq!(s.stock("").await, shown);
    let all = s.stock("?include_zero=true").await;
    assert_eq!((all.len(), all.contains(&"Tri-X 35mm 0".into())), (6, true));
}

#[tokio::test]
async fn movements_that_make_no_sense_are_refused() {
    let s = Shelf::new().await;
    let nothing = "00000000-0000-4000-8000-000000000000";
    for (kind, rolls, changes) in [
        ("purchase", 0, json!({})),
        ("purchase", -1, json!({})),
        ("purchase", 10_001, json!({})),
        ("purchase", 1, json!({ "cost_pence": null })),
        ("purchase", 1, json!({ "cost_pence": -1 })),
        ("purchase", 1, json!({ "cost_pence": 1.5 })),
        ("purchase", 1, json!({ "occurred_on": "yesterday" })),
        ("purchase", 1, json!({ "counted_to": 3 })),
        ("given_away", 1, json!({})),
        ("given_away", -1, json!({ "cost_pence": 1 })),
        ("opening", -1, json!({})),
        ("adjustment", 1, json!({})),
        ("bulk_load", 1, json!({})),
    ] {
        let reply = s.record(kind, rolls, changes.clone()).await;
        assert_eq!(reply.status, 422, "{kind} {rolls} {changes}");
    }
    let reply = s.record("purchase", 0, json!({})).await.json();
    assert_eq!(reply["detail"][0]["msg"], "rolls: Input should be greater than 0");
    for (change, detail) in [
        (json!({ "film_id": nothing }), "Unknown film."),
        (json!({ "format_id": nothing }), "Unknown format."),
    ] {
        for (kind, rolls) in [("purchase", 1), ("given_away", -1), ("opening", 1)] {
            let reply = s.record(kind, rolls, change.clone()).await;
            assert_eq!((reply.status, reply.json()), (422, json!({ "detail": detail })));
        }
    }
    let load = json!({ "kind": "bulk_load", "bulk_roll_id": nothing, "occurred_on": DAY,
                       "rolls": 1, "exposures_per_cassette": 36 });
    let reply = s.app.post(&s.me, MOVEMENTS, load).await;
    assert_eq!((reply.status, reply.json()), (422, json!({ "detail": "Unknown bulk roll." })));
    assert_eq!(s.app.patch(&s.me, &format!("{MOVEMENTS}/{nothing}"), json!({})).await.status, 404);
    assert_eq!(s.app.delete(&s.me, &format!("{MOVEMENTS}/{nothing}")).await.status, 404);
}

#[tokio::test]
async fn taking_more_than_there_is_says_what_is_left() {
    let s = Shelf::new().await;
    let reply = s.record("given_away", -1, json!({})).await;
    let mut expected = json!({
        "detail": "No Tri-X 35mm in stock. Record a purchase or a recount first.",
        "code": "insufficient_stock", "film_id": s.trix, "format_id": s.f35,
        "film": "Tri-X", "format": "35mm", "available": 0,
    });
    assert_eq!((reply.status, reply.json()), (409, expected.clone()));
    s.recorded("purchase", 2, json!({})).await;
    let reply = s.record("given_away", -3, json!({})).await;
    expected["available"] = json!(2);
    expected["detail"] = json!(
        "Only 2 Tri-X 35mm in stock, not enough for this. Record a purchase or a recount first."
    );
    assert_eq!((reply.status, reply.json()), (409, expected));
    assert_eq!(s.left(&s.trix).await, 2, "nothing was written");
}

#[tokio::test]
async fn edits_and_deletes_are_checked_when_they_lower_stock() {
    let s = Shelf::new().await;
    let bought = s.recorded("purchase", 3, json!({})).await;
    let gift = s.recorded("given_away", -2, json!({})).await;
    assert_eq!(s.change(&bought, json!({ "rolls": 1 })).await.status, 409);
    assert_eq!(s.change(&bought, json!({ "film_id": s.portra })).await.status, 409);
    assert_eq!(s.change(&gift, json!({ "rolls": -4 })).await.status, 409);
    assert_eq!(s.change(&gift, json!({ "film_id": s.portra })).await.status, 409);
    assert_eq!(s.remove(&bought).await.status, 409);
    assert_eq!(s.left(&s.trix).await, 1);

    assert_eq!(s.change(&bought, json!({ "rolls": 2 })).await.status, 200);
    assert_eq!(s.change(&gift, json!({ "rolls": -1 })).await.status, 200);
    assert_eq!(s.remove(&gift).await.status, 204);
    let moved = s.change(&bought, json!({ "film_id": s.portra })).await;
    assert_eq!((moved.status, &moved.json()["film"]["name"]), (200, &json!("Portra")));
    assert_eq!((s.left(&s.trix).await, s.left(&s.portra).await), (0, 2));
    assert_eq!(s.remove(&bought).await.status, 204);
}

#[tokio::test]
async fn an_edit_that_helps_is_allowed_while_stock_is_short() {
    let s = Shelf::new().await;
    let bought = s.recorded("purchase", 1, json!({})).await;
    // An older version, or the import, could leave a shortfall.
    let gift = format!(
        "INSERT INTO stock_movements (kind, film_id, format_id, occurred_on, rolls) \
         VALUES ('given_away', '{}', '{}', now(), -5)",
        s.trix, s.f35
    );
    s.app.db.exec(&gift).await;
    assert_eq!(s.change(&bought, json!({ "rolls": 2 })).await.status, 200);
    assert_eq!(s.change(&bought, json!({ "notes": "Still short" })).await.status, 200);
    assert_eq!(s.recount(0).await.json()["rolls"], 3);
    assert_eq!(s.left(&s.trix).await, 0);
}

#[tokio::test]
async fn each_kind_can_only_change_what_it_has() {
    let s = Shelf::new().await;
    let bought = s.recorded("purchase", 3, json!({ "notes": "x", "supplier": "y" })).await;
    let gift = s.recorded("given_away", -1, json!({})).await;
    let counted = s.recount(5).await.json();
    for (movement, change, detail) in [
        (
            &bought,
            json!({ "exposures_per_cassette": 36 }),
            "A purchase cannot change: exposures_per_cassette.",
        ),
        (
            &gift,
            json!({ "supplier": "x", "cost_pence": 1 }),
            "A given away cannot change: cost_pence, supplier.",
        ),
        (
            &counted,
            json!({ "rolls": 1, "film_id": s.portra }),
            "A adjustment cannot change: film_id, rolls.",
        ),
        (
            &gift,
            json!({ "rolls": 1 }),
            "That change does not fit this kind of movement (for example, a purchase needs a positive number of rolls).",
        ),
        (&bought, json!({ "film_id": "00000000-0000-4000-8000-000000000000" }), "Unknown film."),
        (
            &bought,
            json!({ "format_id": "00000000-0000-4000-8000-000000000000" }),
            "Unknown format.",
        ),
    ] {
        let reply = s.change(movement, change).await;
        assert_eq!((reply.status, reply.json()), (422, json!({ "detail": detail })));
    }
    for null in ["occurred_on", "film_id", "format_id", "rolls", "cost_pence"] {
        assert_eq!(s.change(&bought, json!({ null: null })).await.status, 422, "{null}");
    }
    let change = json!({ "notes": null, "supplier": null, "cost_pence": 0,
                         "occurred_on": "2026-11-01", "format_id": s.f120 });
    // One was given away from the three, so the rest cannot all leave this format.
    assert_eq!(s.change(&bought, change.clone()).await.status, 200, "the recount covers it");
    let listed = s.app.get(&s.me, &format!("{MOVEMENTS}?format={}", s.f120)).await.json();
    let now = &listed["items"][0];
    assert_eq!((&now["notes"], &now["supplier"]), (&json!(null), &json!(null)));
    assert_eq!((&now["cost_pence"], &now["occurred_on"]), (&json!(0), &json!("2026-11-01")));
    assert_eq!(s.change(&counted, json!({ "notes": "By hand" })).await.json()["notes"], "By hand");
}

#[tokio::test]
async fn a_recount_stores_the_difference_and_the_figure() {
    let s = Shelf::new().await;
    s.recorded("purchase", 5, json!({})).await;
    let made = s.recount(3).await;
    assert_eq!(made.status, 201);
    let made = made.json();
    assert_eq!((&made["kind"], &made["rolls"]), (&json!("adjustment"), &json!(-2)));
    assert_eq!(made["counted_to"], 3);
    let same = s.recount(3).await;
    let detail = "Stock already shows 3; nothing to adjust.";
    assert_eq!((same.status, same.json()), (422, json!({ "detail": detail })));
    assert_eq!(s.recount(-1).await.status, 422);
    assert_eq!(s.recount(100_001).await.status, 422);
}

#[tokio::test]
async fn movements_are_listed_newest_first_and_can_be_filtered() {
    let s = Shelf::new().await;
    s.recorded("purchase", 5, json!({ "occurred_on": "2026-01-01", "notes": "a" })).await;
    s.recorded("purchase", 5, json!({ "occurred_on": "2026-03-01", "notes": "b" })).await;
    s.recorded("given_away", -1, json!({ "occurred_on": "2026-02-01", "notes": "c" })).await;
    let other = json!({ "film_id": s.portra, "format_id": s.f120,
                        "occurred_on": "2026-02-01", "notes": "d" });
    s.recorded("opening", 1, other).await;
    let list = async |query: &str| {
        let page = s.app.get(&s.me, &format!("{MOVEMENTS}?{query}")).await.json();
        let items = page["items"].as_array().unwrap().iter();
        let notes: String = items.map(|item| item["notes"].as_str().unwrap()).collect();
        (notes, page["total"].as_i64().unwrap())
    };
    let is = |notes: &str, total| (notes.to_owned(), total);
    assert_eq!(list("").await, is("bdca", 4));
    assert_eq!(list("limit=2&offset=1").await, is("dc", 4));
    assert_eq!(list("kind=purchase").await, is("ba", 2));
    assert_eq!(list(&format!("film={}", s.portra)).await, is("d", 1));
    assert_eq!(list(&format!("format={}", s.f35)).await, is("bca", 3));
    assert_eq!(list("from=2026-02-01&to=2026-02-28").await, is("dc", 2));
    for bad in ["kind=lost", "limit=0", "limit=201", "offset=-1", "from=x", "film=x"] {
        assert_eq!(s.app.get(&s.me, &format!("{MOVEMENTS}?{bad}")).await.status, 422, "{bad}");
    }
}

#[tokio::test]
async fn loading_cassettes_keeps_the_length_used_on_the_day() {
    let s = Shelf::new().await;
    let spool = s.spool("Bulk 1", json!({ "cost_pence": 1_700 })).await;
    let figures = |spool: &Value| {
        ["cassettes_loaded", "used_mm", "left_mm", "exposures_left", "cost_per_36_pence"]
            .map(|figure| spool[figure].as_i64().unwrap())
    };
    assert_eq!(figures(&spool), [0, 9_700, 7_300, 185, 162]);
    let load = s.load(&spool, 2, 36).await;
    assert_eq!((&load["metres_mm"], &load["format"]["name"]), (&json!(3_236), &json!("35mm")));
    assert_eq!(s.left(&s.trix).await, 2);
    s.app.patch(&s.me, "/api/settings", json!({ "leader_mm": 100, "frame_pitch_mm": 30 })).await;
    let now = s.app.get(&s.me, &one("/api/bulk-rolls", &spool)).await.json();
    // The film used stays as it was; what is left is counted with today's settings.
    assert_eq!(figures(&now), [2, 12_936, 4_064, 132, 118]);

    let noted = s.change(&load, json!({ "notes": "x" })).await.json();
    assert_eq!(noted["metres_mm"], 3_236);
    let edited = s.change(&load, json!({ "exposures_per_cassette": 24 })).await.json();
    assert_eq!(edited["metres_mm"], 2 * (100 + 24 * 30));
    let more = s.change(&load, json!({ "rolls": 10 })).await;
    assert_eq!((more.status, &more.json()["metres_mm"]), (200, &json!(10 * 820)));
    let over = s.app.get(&s.me, "/api/bulk-rolls").await.json();
    assert_eq!(figures(&over[0]), [10, 17_900, -900, 0, 118], "an overdrawn spool shows it");

    s.recorded("given_away", -9, json!({})).await;
    assert_eq!(s.change(&load, json!({ "rolls": 8 })).await.status, 409);
    assert_eq!(s.remove(&load).await.status, 409);

    s.app.db.exec("UPDATE formats SET name = '35 mm' WHERE name = '35mm'").await;
    let body = json!({ "kind": "bulk_load", "bulk_roll_id": spool["id"], "occurred_on": DAY,
                       "rolls": 1, "exposures_per_cassette": 36 });
    let reply = s.app.post(&s.me, MOVEMENTS, body).await;
    let detail = "There is no 35mm format; bulk film is loaded as 35mm.";
    assert_eq!((reply.status, reply.json()), (422, json!({ "detail": detail })));
}

#[tokio::test]
async fn spools_can_be_edited_until_they_are_used() {
    let s = Shelf::new().await;
    let spool = s.spool(" Bulk 1 ", json!({ "supplier": "x", "bought_on": DAY })).await;
    let path = one("/api/bulk-rolls", &spool);
    assert_eq!((&spool["label"], &spool["film"]["name"]), (&json!("Bulk 1"), &json!("Tri-X")));
    assert_eq!((&spool["cost_pence"], &spool["cost_per_36_pence"]), (&json!(null), &json!(null)));
    let taken = json!({ "label": "bulk 1", "film_id": s.trix, "length_mm": 1 });
    let reply = s.app.post(&s.me, "/api/bulk-rolls", taken).await;
    let detail = "A bulk roll labelled 'bulk 1' already exists.";
    assert_eq!((reply.status, reply.json()), (409, json!({ "detail": detail })));

    let change = json!({ "label": "BULK 1", "film_id": s.portra, "supplier": null,
                         "bought_on": null, "cost_pence": 5, "finished": true });
    let changed = s.app.patch(&s.me, &path, change).await.json();
    assert_eq!((&changed["label"], &changed["film"]["name"]), (&json!("BULK 1"), &json!("Portra")));
    assert_eq!((&changed["supplier"], &changed["bought_on"]), (&json!(null), &json!(null)));
    assert_eq!((&changed["cost_pence"], &changed["finished"]), (&json!(5), &json!(true)));
    let other = s.spool("Another", json!({})).await;
    let other = one("/api/bulk-rolls", &other);
    assert_eq!(s.app.patch(&s.me, &other, json!({ "label": "bulk 1" })).await.status, 409);

    let load = s.load(&spool, 1, 36).await;
    let film = json!({ "film_id": s.trix });
    let reply = s.app.patch(&s.me, &path, film.clone()).await;
    let detail = "The film cannot change once cassettes have been loaded from this spool.";
    assert_eq!((reply.status, reply.json()), (409, json!({ "detail": detail })));
    let same = json!({ "film_id": s.portra, "notes": "y" });
    assert_eq!(s.app.patch(&s.me, &path, same).await.status, 200);
    let reply = s.app.delete(&s.me, &path).await;
    let detail = "'BULK 1' has 1 cassette load(s) recorded against it. \
                  Mark it finished instead, or delete those loads first.";
    assert_eq!((reply.status, reply.json()), (409, json!({ "detail": detail })));
    assert_eq!(s.remove(&load).await.status, 204);
    assert_eq!(s.app.patch(&s.me, &path, film).await.status, 200);

    let labels = async |query: &str| {
        let list = s.app.get(&s.me, &format!("/api/bulk-rolls{query}")).await.json();
        let labels = list.as_array().unwrap().iter().map(|b| b["label"].clone());
        labels.collect::<Vec<_>>()
    };
    assert_eq!(labels("").await, ["Another", "BULK 1"], "finished ones last");
    assert_eq!(labels("?include_finished=false").await, ["Another"]);
    assert_eq!(s.app.delete(&s.me, &path).await.status, 204);
    assert_eq!(s.app.get(&s.me, &path).await.status, 404);
    assert_eq!(s.app.patch(&s.me, &path, json!({})).await.status, 404);
    assert_eq!(s.app.delete(&s.me, &path).await.status, 404);

    let good = json!({ "label": "New", "film_id": s.trix, "length_mm": 1_000 });
    for bad in [
        json!({ "label": " " }),
        json!({ "length_mm": 0 }),
        json!({ "length_mm": 1_000_001 }),
        json!({ "cost_pence": -1 }),
        json!({ "used_before_mm": -1 }),
        json!({ "extra": 1 }),
        json!({ "film_id": "00000000-0000-4000-8000-000000000000" }),
    ] {
        let mut body = good.clone();
        merge(&mut body, bad.clone());
        assert_eq!(s.app.post(&s.me, "/api/bulk-rolls", body).await.status, 422, "{bad}");
        assert_eq!(s.app.patch(&s.me, &other, bad.clone()).await.status, 422, "{bad}");
    }
    for null in ["label", "film_id", "length_mm", "used_before_mm", "finished"] {
        let reply = s.app.patch(&s.me, &other, json!({ null: null })).await;
        assert_eq!(reply.status, 422, "{null}");
    }
}

#[tokio::test]
async fn a_stocktake_writes_the_differences_once_or_not_at_all() {
    let s = Shelf::new().await;
    s.recorded("purchase", 5, json!({})).await;
    s.recorded("purchase", 2, json!({ "format_id": s.f120 })).await;
    let count = |film: &str, format: &str, expected: i32, counted: i32| json!({ "film_id": film, "format_id": format, "expected": expected, "counted": counted });
    let send = async |batch: &str, counts: Value| {
        let body = json!({ "batch_id": batch, "occurred_on": DAY, "counts": counts });
        s.app.post(&s.me, "/api/stocktakes", body).await
    };
    let batch = "11111111-1111-4111-8111-111111111111";
    let stale = json!([count(&s.trix, &s.f35, 5, 4), count(&s.trix, &s.f120, 1, 1)]);
    let reply = send(batch, stale).await;
    let expected = json!({
        "detail": "Stock changed since you reviewed it. Check the flagged rows.",
        "code": "stock_changed",
        "rows": [{ "film_id": s.trix, "format_id": s.f120, "film": "Tri-X", "format": "120",
                   "expected": 1, "current": 2 }],
    });
    assert_eq!((reply.status, reply.json()), (409, expected));
    assert_eq!(s.left(&s.trix).await, 5);

    let counts = json!([
        count(&s.trix, &s.f35, 5, 4),
        count(&s.trix, &s.f120, 2, 2),
        count(&s.portra, &s.f35, 0, 3),
    ]);
    let first = send(batch, counts.clone()).await;
    assert_eq!(first.status, 201);
    let mut first = first.json();
    assert_eq!(
        (&first["replayed"], first["adjustments"].as_array().unwrap().len()),
        (&json!(false), 2)
    );
    first["replayed"] = json!(true);
    assert_eq!(send(batch, counts).await.json(), first, "sent again, it writes nothing");
    assert_eq!((s.left(&s.trix).await, s.left(&s.portra).await), (4, 3));

    let other = "22222222-2222-4222-8222-222222222222";
    let twice = json!([count(&s.trix, &s.f35, 4, 1), count(&s.trix, &s.f35, 4, 2)]);
    let unknown = json!([count("00000000-0000-4000-8000-000000000000", &s.f35, 0, 1)]);
    for bad in [json!([]), twice, unknown, json!([count(&s.trix, &s.f35, 4, -1)])] {
        assert_eq!(send(other, bad.clone()).await.status, 422, "{bad}");
    }
    assert_eq!(s.app.db.count("SELECT count(*) FROM stock_movements").await, 4);
}

#[tokio::test]
async fn one_stocktake_sent_twice_at_once_is_applied_once() {
    let s = Shelf::new().await;
    for round in 0..10 {
        let body = json!({
            "batch_id": uuid::Uuid::new_v4(), "occurred_on": DAY,
            "counts": [{ "film_id": s.trix, "format_id": s.f35, "expected": round,
                         "counted": round + 1 }],
        });
        let send = || s.app.post(&s.me, "/api/stocktakes", body.clone());
        let (a, b) = tokio::join!(send(), send());
        assert_eq!((a.status, b.status), (201, 201), "{} {}", a.text, b.text);
        assert_eq!(a.json()["adjustments"], b.json()["adjustments"]);
    }
    assert_eq!(s.app.db.count("SELECT count(*) FROM stock_movements").await, 10);
}

#[tokio::test]
async fn the_last_cassette_goes_to_one_of_two() {
    let s = Shelf::new().await;
    for _ in 0..20 {
        s.recorded("purchase", 1, json!({})).await;
        let give = || s.record("given_away", -1, json!({}));
        let (a, b, c) = tokio::join!(give(), give(), give());
        let mut statuses = [a.status, b.status, c.status];
        statuses.sort_unstable();
        assert_eq!(statuses, [201, 409, 409]);
        assert_eq!(s.left(&s.trix).await, 0);
    }
}

#[tokio::test]
async fn a_gift_and_the_deletion_of_its_purchase_never_both_happen() {
    let s = Shelf::new().await;
    for _ in 0..20 {
        let bought = s.recorded("purchase", 1, json!({})).await;
        let (gift, gone) = tokio::join!(s.record("given_away", -1, json!({})), s.remove(&bought));
        assert!(
            matches!((gift.status, gone.status), (201, 409) | (409, 204)),
            "{} {}",
            gift.text,
            gone.text
        );
        assert_eq!(s.left(&s.trix).await, 0);
    }
}

#[tokio::test]
async fn moves_in_opposite_directions_do_not_wait_for_each_other_for_ever() {
    let s = Shelf::new().await;
    let a = s.recorded("purchase", 1, json!({})).await;
    let b = s.recorded("purchase", 1, json!({ "film_id": s.portra })).await;
    for round in 0..20 {
        let (to_a, to_b) = if round % 2 == 0 { (&s.portra, &s.trix) } else { (&s.trix, &s.portra) };
        let both = async {
            tokio::join!(
                s.change(&a, json!({ "film_id": to_a })),
                s.change(&b, json!({ "film_id": to_b })),
            )
        };
        let both = tokio::time::timeout(Duration::from_secs(10), both).await.unwrap();
        assert_eq!((both.0.status, both.1.status), (200, 200), "{} {}", both.0.text, both.1.text);
        assert_eq!((s.left(&s.trix).await, s.left(&s.portra).await), (1, 1));
    }
}

#[tokio::test]
async fn two_edits_of_one_movement_at_once_are_both_kept() {
    let s = Shelf::new().await;
    let bought = s.recorded("purchase", 1, json!({})).await;
    let mut hold = s.app.db.pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM stock_movements FOR UPDATE").execute(&mut *hold).await.unwrap();
    let release = async {
        s.app.db.wait_for_locks(2).await;
        hold.commit().await.unwrap();
    };
    let edit = |change| s.change(&bought, change);
    let (notes, supplier, ()) =
        tokio::join!(edit(json!({ "notes": "a" })), edit(json!({ "supplier": "b" })), release);
    assert_eq!((notes.status, supplier.status), (200, 200));
    let both = "SELECT count(*) FROM stock_movements WHERE notes = 'a' AND supplier = 'b'";
    assert_eq!(s.app.db.count(both).await, 1);
}

#[tokio::test]
async fn a_dropped_request_releases_its_locks() {
    let s = Shelf::new().await;
    s.recorded("purchase", 1, json!({})).await;
    // Stop the gift after it has locked the film, while it is writing.
    let mut table = s.app.db.pool.begin().await.unwrap();
    sqlx::query("LOCK TABLE stock_movements IN SHARE MODE").execute(&mut *table).await.unwrap();
    tokio::select! {
        _ = s.record("given_away", -1, json!({})) => panic!("it should be waiting"),
        () = s.app.db.wait_for_locks(1) => {}
    }
    table.commit().await.unwrap();
    let again = s.record("given_away", -1, json!({}));
    let again = tokio::time::timeout(Duration::from_secs(1), again).await.unwrap();
    assert_eq!(again.status, 201, "the dropped one was undone: {}", again.text);
}

#[tokio::test]
async fn a_tokens_stock_changes_are_listed_in_activity() {
    let s = Shelf::new().await;
    let token = s.app.token("films:write").await;
    let s = Shelf { me: token, ..s };
    let bought = s.recorded("purchase", 1, json!({})).await;
    s.change(&bought, json!({ "notes": "x" })).await;
    s.recount(3).await;
    let body = json!({
        "batch_id": uuid::Uuid::new_v4(), "occurred_on": DAY,
        "counts": [{ "film_id": s.trix, "format_id": s.f35, "expected": 3, "counted": 1 }],
    });
    for _ in 0..2 {
        s.app.post(&s.me, "/api/stocktakes", body.clone()).await;
    }
    let spool = s.spool("Bulk 1", json!({})).await;
    s.app.patch(&s.me, &one("/api/bulk-rolls", &spool), json!({ "notes": "x" })).await;
    s.load(&spool, 1, 36).await;
    let events = s.app.get(&s.me, "/api/audit-events").await.json();
    let events = events["items"].as_array().unwrap().iter().rev();
    let seen: Vec<_> = events
        .map(|e| format!("{} {}", e["tool"].as_str().unwrap(), e["entity_type"].as_str().unwrap()))
        .collect();
    let expected = [
        "record_purchase stock_movement",
        "update_stock_movement stock_movement",
        "record_stock_adjustment stock_movement",
        "record_stocktake stocktake",
        "create_bulk_roll bulk_roll",
        "update_bulk_roll bulk_roll",
        "record_bulk_load stock_movement",
    ];
    assert_eq!(seen, expected);
}
