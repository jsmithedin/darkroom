//! Some film to record movements, rolls and loaded cameras with.

use serde_json::{Value, json};

use crate::support::{Reply, TestApp, Who};

pub(crate) const DAY: &str = "2026-11-05";
pub(crate) const MOVEMENTS: &str = "/api/stock-movements";

/// Tri-X and Portra, with the ids of the formats they come in.
pub(crate) struct Shelf {
    pub(crate) app: TestApp,
    pub(crate) me: Who,
    pub(crate) trix: String,
    pub(crate) portra: String,
    pub(crate) f35: String,
    pub(crate) f120: String,
}

impl Shelf {
    pub(crate) async fn new() -> Self {
        let app = TestApp::new().await;
        let me = app.browser().await;
        let trix = app.film("Tri-X", "bw").await;
        let portra = app.film("Portra", "colour").await;
        let (f35, f120) = (app.format("35mm").await, app.format("120").await);
        Self { app, me, trix, portra, f35, f120 }
    }

    /// Records a movement of 35mm Tri-X, with changes.
    pub(crate) async fn record(&self, kind: &str, rolls: i32, changes: Value) -> Reply {
        let mut body = json!({ "kind": kind, "film_id": self.trix, "format_id": self.f35,
                               "occurred_on": DAY, "rolls": rolls });
        if kind == "purchase" {
            body["cost_pence"] = json!(1_000);
        }
        merge(&mut body, changes);
        self.app.post(&self.me, MOVEMENTS, body).await
    }

    pub(crate) async fn recorded(&self, kind: &str, rolls: i32, changes: Value) -> Value {
        let reply = self.record(kind, rolls, changes).await;
        assert_eq!(reply.status, 201, "{}", reply.text);
        reply.json()
    }

    pub(crate) async fn spool(&self, label: &str, changes: Value) -> Value {
        let mut body = json!({ "label": label, "film_id": self.trix, "length_mm": 17_000,
                               "used_before_mm": 9_700 });
        merge(&mut body, changes);
        let reply = self.app.post(&self.me, "/api/bulk-rolls", body).await;
        assert_eq!(reply.status, 201, "{}", reply.text);
        reply.json()
    }

    pub(crate) async fn load(&self, spool: &Value, rolls: i32, exposures: i32) -> Value {
        let body = json!({ "kind": "bulk_load", "bulk_roll_id": spool["id"], "occurred_on": DAY,
                           "rolls": rolls, "exposures_per_cassette": exposures });
        let reply = self.app.post(&self.me, MOVEMENTS, body).await;
        assert_eq!(reply.status, 201, "{}", reply.text);
        reply.json()
    }

    pub(crate) async fn recount(&self, counted: i32) -> Reply {
        let body = json!({ "film_id": self.trix, "format_id": self.f35, "counted": counted,
                           "occurred_on": DAY });
        self.app.post(&self.me, "/api/stock-adjustments", body).await
    }

    pub(crate) async fn change(&self, movement: &Value, body: Value) -> Reply {
        self.app.patch(&self.me, &one(MOVEMENTS, movement), body).await
    }

    pub(crate) async fn remove(&self, movement: &Value) -> Reply {
        self.app.delete(&self.me, &one(MOVEMENTS, movement)).await
    }

    /// Stock as `film format rolls`, in the order it is listed.
    pub(crate) async fn stock(&self, query: &str) -> Vec<String> {
        let rows = self.app.get(&self.me, &format!("/api/stock{query}")).await.json();
        let row = |row: &Value| {
            let name = |of: &str| row[of]["name"].as_str().unwrap().to_owned();
            format!("{} {} {}", name("film"), name("format"), row["rolls"])
        };
        rows.as_array().unwrap().iter().map(row).collect()
    }

    /// How many 35mm rolls of `film` there are.
    pub(crate) async fn left(&self, film: &str) -> i64 {
        let level = format!(
            "SELECT coalesce(sum(rolls), 0)::bigint FROM stock_levels \
             WHERE film_id = '{film}' AND format_id = '{}'",
            self.f35
        );
        self.app.db.count(&level).await
    }
}

pub(crate) fn merge(body: &mut Value, changes: Value) {
    if let Value::Object(changes) = changes {
        body.as_object_mut().unwrap().extend(changes);
    }
}

pub(crate) fn one(path: &str, item: &Value) -> String {
    format!("{path}/{}", item["id"].as_str().unwrap())
}
