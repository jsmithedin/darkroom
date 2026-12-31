//! Rolls in cameras and rolls waiting to be developed. They leave stock when they are loaded.

use std::time::Duration;

use serde_json::{Value, json};

use crate::{
    rolls::{Log, NOWHERE, ROLLS},
    shelf::{merge, one},
    support::Reply,
};

const LOADED: &str = "/api/loaded-rolls";
const GONE: &str = "That roll is no longer loaded or waiting. It may already have been logged.";

impl Log {
    /// Loads a 35mm roll of Tri-X in the FM2, with changes.
    async fn load(&self, changes: Value) -> Reply {
        let mut body = json!({
            "camera_id": self.fm2, "film_id": self.shelf.trix, "format_id": self.shelf.f35,
            "ei": 1600, "loaded_on": "2026-03-12",
        });
        merge(&mut body, changes);
        self.app().post(&self.shelf.me, LOADED, body).await
    }

    async fn loads(&self, changes: Value) -> Value {
        let reply = self.load(changes).await;
        assert_eq!(reply.status, 201, "{}", reply.text);
        reply.json()
    }

    async fn edit(&self, roll: &Value, body: Value) -> Reply {
        self.app().patch(&self.shelf.me, &one(LOADED, roll), body).await
    }

    async fn develop(&self, roll: &Value, mut changes: Value) -> Reply {
        merge(&mut changes, json!({ "loaded_roll_id": roll["id"] }));
        self.log(changes).await
    }

    async fn remove(&self, roll: &Value, outcome: &str) -> Reply {
        self.delete(&format!("{}?outcome={outcome}", one(LOADED, roll))).await
    }

    /// Every loaded roll as `camera loaded finished`, in the order they are listed.
    async fn cameras(&self) -> Vec<String> {
        let list = self.get(LOADED).await.json();
        let line = |roll: &Value| {
            let day = |of: &str| roll[of].as_str().map_or("-", |day| &day[5..]).to_owned();
            let camera = roll["camera"]["name"].as_str().unwrap();
            format!("{camera} {} {}", day("loaded_on"), day("finished_on"))
        };
        list.as_array().unwrap().iter().map(line).collect()
    }
}

fn detail(reply: &Reply) -> (u16, String) {
    (reply.status, reply.json()["detail"].as_str().unwrap_or(&reply.text).to_owned())
}

#[tokio::test]
async fn loading_takes_a_roll_from_stock() {
    let l = Log::with(2).await;
    let roll = l.loads(json!({ "ei": "1600", "notes": "Expired 2019", "source": "bulk" })).await;
    let expected = json!({
        "id": roll["id"], "camera": { "id": l.fm2, "name": "FM2" },
        "film": { "id": l.shelf.trix, "name": "Tri-X", "type": "bw", "box_iso": 400 },
        "format": { "id": l.shelf.f35, "name": "35mm" }, "ei": 1600.0, "stops_vs_box": "+2",
        "loaded_on": "2026-03-12", "finished_on": null, "source": "bulk",
        "counts_against_stock": true, "notes": "Expired 2019",
    });
    assert_eq!(roll, expected);
    assert_eq!(l.get(LOADED).await.json(), json!([expected]));
    assert_eq!(l.stock().await, (1, 0));
    assert_eq!(l.get(ROLLS).await.json()["total"], 0, "it has not been developed");
    let mine = "SELECT count(*) FROM loaded_rolls r JOIN users u \
                ON r.created_by = u.id AND r.updated_by = u.id";
    assert_eq!(l.app().db.count(mine).await, 1);

    let already = l.loads(json!({ "camera_id": l.xa, "counts_against_stock": false })).await;
    let plain = (&json!("factory"), &json!(null));
    assert_eq!((&already["source"], &already["notes"]), plain);
    assert_eq!(l.stock().await, (1, 0), "it had left stock before");
}

#[tokio::test]
async fn a_load_that_is_refused_changes_nothing() {
    let l = Log::with(1).await;
    l.loads(json!({})).await;
    let refused = l.load(json!({ "loaded_on": "2026-03-20" })).await;
    assert_eq!((refused.status, &refused.json()["code"]), (409, &json!("insufficient_stock")));
    l.archive("cameras", &l.xa).await;
    for (change, message) in [
        (json!({ "camera_id": NOWHERE }), "Unknown camera."),
        (json!({ "film_id": NOWHERE }), "Unknown film."),
        (json!({ "format_id": NOWHERE }), "Unknown format."),
        (json!({ "camera_id": l.xa }), "The camera 'XA' is archived."),
    ] {
        assert_eq!(detail(&l.load(change).await), (422, message.into()));
    }
    for change in [json!({ "ei": 0 }), json!({ "source": "gift" }), json!({ "iso": 400 })] {
        assert_eq!(l.load(change.clone()).await.status, 422, "{change}");
    }
    assert_eq!(l.cameras().await, ["FM2 03-12 -"], "still in the camera");
}

#[tokio::test]
async fn loading_a_camera_finishes_the_roll_in_it() {
    let l = Log::with(9).await;
    l.loads(json!({ "camera_id": l.xa })).await;
    l.loads(json!({})).await;
    l.loads(json!({ "loaded_on": "2026-03-20" })).await;
    assert_eq!(l.cameras().await, ["FM2 03-20 -", "XA 03-12 -", "FM2 03-12 03-20"]);
    // Two film backs in use at once.
    l.loads(json!({ "loaded_on": "2026-03-21", "keep_current": true })).await;
    // Entered late: a roll cannot be finished before it was loaded.
    l.loads(json!({ "loaded_on": "2026-03-01" })).await;
    let after =
        ["FM2 03-01 -", "XA 03-12 -", "FM2 03-12 03-20", "FM2 03-20 03-20", "FM2 03-21 03-21"];
    assert_eq!(l.cameras().await, after);
}

#[tokio::test]
async fn a_loaded_roll_can_be_corrected() {
    let l = Log::with(1).await;
    let mut roll = l.loads(json!({ "notes": "x" })).await;
    assert_eq!(l.edit(&roll, json!({})).await.json(), roll);

    for day in [json!("2026-03-12"), json!(null)] {
        let reply = l.edit(&roll, json!({ "finished_on": day })).await;
        assert_eq!((reply.status, &reply.json()["finished_on"]), (200, &day));
    }
    let early = (422, "A roll cannot be finished before it was loaded.".to_owned());
    assert_eq!(detail(&l.edit(&roll, json!({ "finished_on": "2026-03-11" })).await), early);
    l.edit(&roll, json!({ "finished_on": "2026-03-20" })).await;
    assert_eq!(detail(&l.edit(&roll, json!({ "loaded_on": "2026-03-21" })).await), early);

    let change = json!({ "camera_id": l.xa, "ei": 200, "loaded_on": "2026-03-13",
                         "finished_on": null, "source": "bulk", "notes": null });
    let reply = l.edit(&roll, change).await;
    let expected = json!({ "camera": { "id": l.xa, "name": "XA" }, "ei": 200.0,
                           "stops_vs_box": "-1", "loaded_on": "2026-03-13", "source": "bulk",
                           "notes": null });
    merge(&mut roll, expected);
    assert_eq!((reply.status, reply.json()), (200, roll.clone()));

    for field in
        ["camera_id", "film_id", "format_id", "ei", "loaded_on", "source", "counts_against_stock"]
    {
        let reply = l.edit(&roll, json!({ field: null })).await;
        assert_eq!(reply.status, 422, "{field}");
        assert!(reply.text.contains("cannot be null"), "{field}: {}", reply.text);
    }
    l.archive("cameras", &l.fm2).await;
    let archived = (422, "The camera 'FM2' is archived.".to_owned());
    assert_eq!(detail(&l.edit(&roll, json!({ "camera_id": l.fm2 })).await), archived);
    l.archive("cameras", &l.xa).await;
    assert_eq!(l.edit(&roll, json!({ "camera_id": l.xa, "ei": 400 })).await.status, 200);
}

#[tokio::test]
async fn correcting_the_film_of_a_loaded_roll_moves_stock() {
    let l = Log::with(1).await;
    let roll = l.loads(json!({})).await;
    let to_portra = json!({ "film_id": l.shelf.portra });
    assert_eq!(l.edit(&roll, to_portra.clone()).await.status, 409);
    assert_eq!(l.get(LOADED).await.json(), json!([roll]), "nothing was saved");
    l.shelf.recorded("purchase", 1, to_portra.clone()).await;
    assert_eq!(l.edit(&roll, to_portra).await.json()["film"]["name"], "Portra");
    assert_eq!(l.stock().await, (1, 0));
    for (counts, portra) in [(false, 1), (true, 0)] {
        let reply = l.edit(&roll, json!({ "counts_against_stock": counts })).await;
        assert_eq!((reply.status, l.stock().await), (200, (1, portra)));
    }
}

#[tokio::test]
async fn a_removed_roll_goes_back_to_stock_or_is_recorded_as_wasted() {
    let l = Log::with(3).await;
    let roll = l.loads(json!({})).await;
    for query in ["", "?outcome=lost"] {
        assert_eq!(l.delete(&format!("{}{query}", one(LOADED, &roll))).await.status, 422);
    }
    assert_eq!(l.remove(&roll, "restock").await.status, 204);
    assert_eq!((l.stock().await, l.cameras().await.len()), ((3, 0), 0));

    // On either side of the date line, so that one of them has another date than UTC.
    for (timezone, left) in [("Pacific/Kiritimati", 2), ("Pacific/Pago_Pago", 1)] {
        let settings = json!({ "timezone": timezone });
        assert_eq!(l.app().patch(&l.shelf.me, "/api/settings", settings).await.status, 200);
        let roll = l.loads(json!({})).await;
        assert_eq!(l.remove(&roll, "wasted").await.status, 204);
        assert_eq!((l.stock().await, l.cameras().await.len()), ((left, 0), 0));
        let recorded = format!(
            "SELECT count(*) FROM stock_movements m JOIN users u ON u.id = m.created_by \
             WHERE kind = 'given_away' AND rolls = -1 AND notes = 'Wasted in FM2' \
             AND occurred_on = (now() AT TIME ZONE '{timezone}')::date"
        );
        assert_eq!(l.app().db.count(&recorded).await, 1, "{timezone}");
    }
    let uncounted = l.loads(json!({ "counts_against_stock": false })).await;
    assert_eq!(l.remove(&uncounted, "wasted").await.status, 204);
    assert_eq!(l.stock().await, (1, 0));
    let given = "SELECT count(*) FROM stock_movements WHERE kind = 'given_away'";
    assert_eq!(l.app().db.count(given).await, 2, "it was never in stock");
}

#[tokio::test]
async fn a_loaded_roll_that_has_gone_is_a_404() {
    let l = Log::with(2).await;
    let gone = json!({ "id": NOWHERE });
    let missing = (404, GONE.to_owned());
    assert_eq!(detail(&l.edit(&gone, json!({ "ei": 400 })).await), missing);
    assert_eq!(detail(&l.remove(&gone, "restock").await), missing);
    assert_eq!(detail(&l.develop(&gone, json!({})).await), missing);
    assert_eq!(l.stock().await, (2, 0));
}

#[tokio::test]
async fn developing_a_loaded_roll_logs_it_without_using_stock_again() {
    let l = Log::with(2).await;
    let (roll, other) = (l.loads(json!({})).await, l.loads(json!({ "camera_id": l.xa })).await);
    let reply = l.develop(&roll, json!({ "ei": 800, "loaded_roll_id": roll["id"] })).await;
    assert_eq!(reply.status, 201, "{}", reply.text);
    let logged = reply.json();
    assert_eq!([&logged["loaded_on"], &logged["dev_date"]], ["2026-03-12", "2026-03-15"]);
    assert_eq!((l.stock().await, l.cameras().await), ((0, 0), vec!["XA 03-12 -".into()]));
    assert_eq!(l.develop(&roll, json!({})).await.status, 404, "only once");

    // It was another film after all, of which there is none.
    let portra = json!({ "camera_id": l.xa, "film_id": l.shelf.portra });
    assert_eq!(l.develop(&other, portra.clone()).await.status, 409);
    assert_eq!(l.cameras().await, ["XA 03-12 -"], "still there");
    l.shelf.recorded("purchase", 1, json!({ "film_id": l.shelf.portra })).await;
    assert_eq!(l.develop(&other, portra).await.status, 201);
    assert_eq!(l.stock().await, (1, 0));

    assert_eq!(l.delete(&one(ROLLS, &logged)).await.status, 204);
    assert_eq!(l.stock().await, (2, 0));
    let free = l.loads(json!({ "counts_against_stock": false })).await;
    let logged = l.develop(&free, json!({ "counts_against_stock": true })).await.json();
    assert_eq!(logged["counts_against_stock"], false, "as it was when it was loaded");
    assert_eq!(l.stock().await, (2, 0));
}

#[tokio::test]
async fn gear_archived_since_loading_can_still_be_logged() {
    let l = Log::with(3).await;
    let roll = l.loads(json!({})).await;
    let future = l.loads(json!({ "camera_id": l.xa, "loaded_on": "2099-01-01" })).await;
    let third = l.app().post(&l.shelf.me, "/api/cameras", json!({ "name": "F3" })).await.json();
    let third = third["id"].as_str().unwrap();
    for (kind, id) in [
        ("cameras", l.fm2.as_str()),
        ("films", &l.shelf.trix),
        ("formats", &l.shelf.f35),
        ("lenses", &l.fifty),
        ("cameras", third),
    ] {
        l.archive(kind, id).await;
    }
    let refused = |detail: &str| (422, detail.to_owned());
    let swapped = l.develop(&roll, json!({ "camera_id": third })).await;
    assert_eq!(detail(&swapped), refused("The camera 'F3' is archived."));
    let early = json!({ "camera_id": l.xa, "lens_ids": [l.fifty] });
    let early = l.develop(&future, early).await;
    assert_eq!(detail(&early), refused("The lens '50mm' is archived."), "before it was loaded");
    let reply = l.develop(&roll, json!({ "lens_ids": [l.fifty] })).await;
    assert_eq!(reply.status, 201, "{}", reply.text);
}

#[tokio::test]
async fn a_loaded_roll_is_developed_once() {
    let l = Log::with(20).await;
    for round in 1..=20 {
        let roll = l.loads(json!({})).await;
        let (a, b) = tokio::join!(l.develop(&roll, json!({})), l.develop(&roll, json!({})));
        let mut statuses = [a.status, b.status];
        statuses.sort_unstable();
        assert_eq!(statuses, [201, 404]);
        assert_eq!(l.stock().await, (20 - round, 0));
    }
}

#[tokio::test]
async fn the_last_roll_in_stock_goes_into_one_camera() {
    let l = Log::new().await;
    for _ in 0..20 {
        l.shelf.recorded("purchase", 1, json!({})).await;
        let (a, b) = tokio::join!(l.load(json!({})), l.load(json!({ "camera_id": l.xa })));
        assert!(matches!((a.status, b.status), (201, 409) | (409, 201)), "{} {}", a.text, b.text);
        assert_eq!(l.stock().await, (0, 0));
    }
}

/// Every writer takes the loaded roll first and the film second.
#[tokio::test]
async fn writers_of_one_loaded_roll_do_not_wait_for_each_other_for_ever() {
    let l = Log::with(99).await;
    for _ in 0..20 {
        let roll = l.loads(json!({})).await;
        let all = async {
            tokio::join!(
                l.develop(&roll, json!({})),
                l.load(json!({ "loaded_on": "2026-03-20" })),
                l.edit(&roll, json!({ "counts_against_stock": false })),
                l.remove(&roll, "wasted"),
            )
        };
        let all = tokio::time::timeout(Duration::from_secs(10), all).await.unwrap();
        assert_eq!(all.1.status, 201, "{}", all.1.text);
        assert!(matches!(all.2.status, 200 | 404), "{}", all.2.text);
        assert!(matches!((all.0.status, all.3.status), (201, 404) | (404, 204)), "{}", all.0.text);
    }
}

#[tokio::test]
async fn a_tokens_rolls_are_listed_in_activity() {
    let mut l = Log::with(3).await;
    l.shelf.me = l.app().token("films:write").await;
    let roll = l.loads(json!({})).await;
    l.edit(&roll, json!({ "ei": 400 })).await;
    let logged = l.develop(&roll, json!({})).await.json();
    l.app().patch(&l.shelf.me, &one(ROLLS, &logged), json!({ "ei": 200 })).await;
    let events = l.get("/api/audit-events").await.json();
    let events = events["items"].as_array().unwrap().iter().rev();
    let seen: Vec<_> =
        events.map(|e| json!([e["tool"], e["entity_type"], e["entity_id"]])).collect();
    let expected = [
        json!(["load_camera", "loaded_roll", roll["id"]]),
        json!(["update_loaded_roll", "loaded_roll", roll["id"]]),
        json!(["log_roll", "roll", logged["id"]]),
        json!(["update_roll", "roll", logged["id"]]),
    ];
    assert_eq!(seen, expected);
}
