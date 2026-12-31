//! Development times: what was logged, beside a reference typed in by hand.

use serde_json::{Value, json};

use crate::{
    rolls::{Log, NOWHERE},
    shelf::{merge, one},
    support::Reply,
};

const REFS: &str = "/api/dev-time-refs";

impl Log {
    /// Logs a roll that was never in stock.
    async fn timed(&self, mut changes: Value) {
        merge(&mut changes, json!({ "counts_against_stock": false }));
        self.logged(changes).await;
    }

    /// Adds a reference for Tri-X at 400 in HC-110, with changes.
    async fn reference(&self, changes: Value) -> Reply {
        let mut body = json!({ "film_id": self.shelf.trix, "ei": 400, "developer_id": self.hc110,
                               "minutes": 9.5 });
        merge(&mut body, changes);
        self.app().post(&self.shelf.me, REFS, body).await
    }

    async fn change_ref(&self, reference: &Value, body: Value) -> Reply {
        self.app().patch(&self.shelf.me, &one(REFS, reference), body).await
    }

    /// Each group as `film ei developer: minutes, minutes (reference)`.
    async fn times(&self, query: &str) -> Vec<String> {
        let groups = self.get(&format!("/api/dev-times?{query}")).await.json();
        let line = |group: &Value| {
            let name = |of: &str| group[of]["name"].as_str().unwrap().to_owned();
            let entries = group["entries"].as_array().unwrap().iter();
            let minutes: Vec<_> = entries.map(|entry| entry["minutes"].to_string()).collect();
            let reference = &group["reference"]["minutes"];
            let of = format!("{} {} {}", name("film"), group["ei"], name("developer"));
            format!("{of}: {} ({reference})", minutes.join(", "))
        };
        groups.as_array().unwrap_or_else(|| panic!("{groups}")).iter().map(line).collect()
    }
}

#[tokio::test]
async fn times_are_grouped_by_film_ei_and_developer() {
    let l = Log::new().await;
    for (day, change) in [
        ("2026-01-01", json!({ "dev_time_min": 8 })),
        ("2026-03-01", json!({ "dev_time_min": 9.25 })),
        ("2026-02-01", json!({ "dev_time_min": 10 })),
        ("2026-02-02", json!({})), // no time was noted
        ("2026-01-01", json!({ "dev_time_min": 11, "ei": 800 })),
        ("2026-01-01", json!({ "dev_time_min": 7, "developer_id": l.rodinal })),
        ("2026-01-01", json!({ "dev_time_min": 6, "film_id": l.shelf.portra })),
    ] {
        let mut roll = change;
        merge(&mut roll, json!({ "dev_date": day }));
        l.timed(roll).await;
    }
    for change in [json!({}), json!({ "ei": 1600, "minutes": 14 })] {
        assert_eq!(l.reference(change).await.status, 201);
    }
    let portra = "Portra 400.0 HC-110: 6.0 (null)";
    let trix = "Tri-X 400.0 HC-110: 9.25, 10.0, 8.0 (9.5)"; // newest first
    let rodinal = "Tri-X 400.0 Rodinal: 7.0 (null)";
    let pushed = "Tri-X 800.0 HC-110: 11.0 (null)";
    let alone = "Tri-X 1600.0 HC-110:  (14.0)";
    assert_eq!(l.times("").await, [portra, trix, rodinal, pushed, alone]);
    assert_eq!(l.times(&format!("film={}", l.shelf.portra)).await, [portra]);
    assert_eq!(l.times("ei=800").await, [pushed]);
    assert_eq!(l.times("ei=1600.0").await, [alone]);
    assert_eq!(l.times(&format!("developer={}", l.rodinal)).await, [rodinal]);
    let both = format!("film={}&developer={}&ei=400", l.shelf.trix, l.hc110);
    assert_eq!(l.times(&both).await, [trix]);
    assert_eq!(l.get("/api/dev-times?ei=fast").await.status, 422);

    let group = &l.get(&format!("/api/dev-times?{both}")).await.json()[0];
    let film = json!({ "id": l.shelf.trix, "name": "Tri-X", "type": "bw" });
    let developer = json!({ "id": l.hc110, "name": "HC-110" });
    assert_eq!([&group["film"], &group["developer"]], [&film, &developer]);
    let entry = &group["entries"][0];
    assert_eq!([&entry["dev_date"], &entry["minutes"]], [&json!("2026-03-01"), &json!(9.25)]);
    let roll = l.get(&format!("/api/rolls/{}", entry["roll_id"].as_str().unwrap())).await;
    assert_eq!(roll.json()["dev_time_min"], 9.25);
}

#[tokio::test]
async fn references_can_be_added_changed_and_deleted() {
    let l = Log::new().await;
    let reply = l.reference(json!({ "ei": "400", "minutes": "9.50", "notes": "Stand" })).await;
    let mut item = reply.json();
    let expected = json!({
        "id": item["id"], "film": { "id": l.shelf.trix, "name": "Tri-X", "type": "bw" },
        "ei": 400.0, "developer": { "id": l.hc110, "name": "HC-110" }, "minutes": 9.5,
        "notes": "Stand",
    });
    assert_eq!((reply.status, &item), (201, &expected));
    assert_eq!(l.change_ref(&item, json!({})).await.json(), item);
    let changed = l.change_ref(&item, json!({ "minutes": 10.25, "notes": null })).await;
    merge(&mut item, json!({ "minutes": 10.25, "notes": null }));
    assert_eq!((changed.status, changed.json()), (200, item.clone()));

    let other = json!({ "film_id": l.shelf.portra, "ei": 100, "developer_id": l.rodinal });
    let other = l.reference(other).await.json();
    assert_eq!(l.get(REFS).await.json(), json!([other, item]), "by film");
    let moved = json!({ "film_id": l.shelf.trix, "ei": 200, "developer_id": l.hc110 });
    assert_eq!(l.change_ref(&other, moved).await.json()["film"]["name"], "Tri-X");

    assert_eq!(l.delete(&one(REFS, &item)).await.status, 204);
    let missing = json!({ "detail": "No such reference time." });
    let gone = [l.delete(&one(REFS, &item)).await, l.change_ref(&item, json!({ "ei": 1 })).await];
    for reply in gone {
        assert_eq!((reply.status, reply.json()), (404, missing.clone()));
    }
    let mine = "SELECT count(*) FROM dev_time_refs r JOIN users u \
                ON r.created_by = u.id AND r.updated_by = u.id";
    assert_eq!(l.app().db.count(mine).await, 1);
}

#[tokio::test]
async fn references_that_make_no_sense_are_refused() {
    let l = Log::new().await;
    let item = l.reference(json!({})).await.json();
    let other = l.reference(json!({ "ei": 800 })).await.json();
    let taken = "A reference time for that film, EI and developer already exists.";
    let taken = (409, json!({ "detail": taken }));
    let again = l.reference(json!({ "ei": "400.00", "minutes": 10 })).await;
    assert_eq!((again.status, again.json()), taken);
    let onto = l.change_ref(&other, json!({ "ei": 400 })).await;
    assert_eq!((onto.status, onto.json()), taken);

    for (change, message) in [
        (json!({ "film_id": NOWHERE }), "Unknown film."),
        (json!({ "developer_id": NOWHERE }), "Unknown developer."),
        (json!({ "minutes": 0 }), "Input should be greater than 0"),
        (json!({ "ei": 0 }), "Input should be greater than 0"),
        (json!({ "film_id": null }), ""),
        (json!({ "minutes": null }), ""),
        (json!({ "time": 9 }), "unknown field"),
    ] {
        for reply in [l.reference(change.clone()).await, l.change_ref(&item, change.clone()).await]
        {
            assert_eq!(reply.status, 422, "{change}");
            assert!(reply.text.contains(message), "{change}: {}", reply.text);
        }
    }
    assert_eq!(l.get(REFS).await.json(), json!([item, other]), "nothing changed");
}

#[tokio::test]
async fn a_tokens_references_are_listed_in_activity() {
    let mut l = Log::new().await;
    l.shelf.me = l.app().token("films:write").await;
    let item = l.reference(json!({})).await.json();
    l.change_ref(&item, json!({ "minutes": 9 })).await;
    let events = l.get("/api/audit-events").await.json();
    let event = |n: usize| [&events["items"][n]["tool"], &events["items"][n]["entity_type"]];
    assert_eq!(event(1), ["add_dev_time_ref", "dev_time_ref"]);
    assert_eq!(event(0), ["update_dev_time_ref", "dev_time_ref"]);
}
