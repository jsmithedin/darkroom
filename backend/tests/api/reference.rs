//! Cameras, lenses, films, developers, filters and formats, the gear inventory, and settings.

use serde_json::{Value, json};

use crate::support::{TestApp, Who};

const KINDS: [&str; 6] = ["cameras", "lenses", "developers", "filters", "films", "formats"];

fn new(kind: &str, name: &str) -> Value {
    if kind == "films" {
        return json!({ "name": name, "type": "bw", "box_iso": 400 });
    }
    json!({ "name": name })
}

impl TestApp {
    /// Adds an item and returns it.
    #[track_caller]
    fn add(&self, who: &Who, kind: &str, body: Value) -> impl Future<Output = Value> {
        let path = format!("/api/{kind}");
        async move {
            let reply = self.post(who, &path, body).await;
            assert_eq!(reply.status, 201, "{}", reply.text);
            reply.json()
        }
    }

    async fn names(&self, who: &Who, path: &str) -> Vec<String> {
        let list = self.get(who, path).await.json();
        list.as_array().unwrap().iter().map(|i| i["name"].as_str().unwrap().to_owned()).collect()
    }
}

fn path(kind: &str, item: &Value) -> String {
    format!("/api/{kind}/{}", item["id"].as_str().unwrap())
}

#[tokio::test]
async fn every_kind_can_be_added_renamed_archived_and_brought_back() {
    let app = TestApp::new().await;
    let me = app.browser().await;
    for kind in KINDS {
        let item = app.add(&me, kind, new(kind, " Alpha ")).await;
        assert_eq!((&item["name"], &item["archived_at"]), (&json!("Alpha"), &json!(null)));
        let one = path(kind, &item);
        let renamed = app.patch(&me, &one, json!({ "name": "Beta" })).await;
        assert_eq!((renamed.status, &renamed.json()["name"]), (200, &json!("Beta")));

        let list = format!("/api/{kind}");
        assert!(app.names(&me, &list).await.contains(&"Beta".into()));
        let archive = format!("{one}/archive");
        let first = app.post(&me, &archive, json!(null)).await;
        assert_eq!(first.status, 200);
        assert!(first.json()["archived_at"].is_string());
        let again = app.post(&me, &archive, json!(null)).await.json();
        assert_eq!(again["archived_at"], first.json()["archived_at"], "the first date is kept");
        assert!(!app.names(&me, &list).await.contains(&"Beta".into()));
        let all = format!("{list}?include_archived=true");
        assert!(app.names(&me, &all).await.contains(&"Beta".into()));

        let back = app.post(&me, &format!("{one}/unarchive"), json!(null)).await;
        assert_eq!((back.status, &back.json()["archived_at"]), (200, &json!(null)));
        assert!(app.names(&me, &list).await.contains(&"Beta".into()));
    }
    let mine =
        "SELECT count(*) FROM lenses l JOIN users u ON l.created_by = u.id AND l.updated_by = u.id";
    assert_eq!(app.db.count(mine).await, 1);
}

#[tokio::test]
async fn names_are_unique_whatever_their_case() {
    let app = TestApp::new().await;
    let me = app.browser().await;
    for kind in KINDS {
        let item = app.add(&me, kind, new(kind, "Same")).await;
        let singular = if kind == "lenses" { "lens" } else { &kind[..kind.len() - 1] };
        let reply = app.post(&me, &format!("/api/{kind}"), new(kind, "  SAME ")).await;
        let detail = format!("A {singular} named 'SAME' already exists.");
        assert_eq!((reply.status, reply.json()), (409, json!({ "detail": detail })));

        let other = app.add(&me, kind, new(kind, "Other")).await;
        let reply = app.patch(&me, &path(kind, &other), json!({ "name": "same" })).await;
        assert_eq!(reply.status, 409);
        let recased = app.patch(&me, &path(kind, &item), json!({ "name": "SAME" })).await;
        assert_eq!((recased.status, &recased.json()["name"]), (200, &json!("SAME")));

        let gone = app.post(&me, &format!("{}/archive", path(kind, &item)), json!(null)).await;
        assert_eq!(gone.status, 200, "{}", gone.text);
        assert!(gone.json()["archived_at"].is_string(), "{}", gone.text);
        let reply = app.post(&me, &format!("/api/{kind}"), new(kind, "Same")).await;
        let detail = reply.json()["detail"].as_str().unwrap().to_owned();
        assert!(detail.ends_with("It is archived; unarchive it instead."), "{detail}");
    }
}

#[tokio::test]
async fn two_items_with_one_name_at_once_make_one() {
    let app = TestApp::new().await;
    let me = app.browser().await;
    // Hold the first insert open, so that the second passes the friendly check and meets the index.
    let mut other = app.db.pool.begin().await.unwrap();
    let insert = "INSERT INTO filters (name) VALUES ('Red')";
    sqlx::query(insert).execute(&mut *other).await.unwrap();
    let release = async {
        app.db.wait_for_locks(1).await;
        other.commit().await.unwrap();
    };
    let body = json!({ "name": "red" });
    let (reply, ()) = tokio::join!(app.post(&me, "/api/filters", body), release);
    assert_eq!(
        (reply.status, &reply.json()["detail"]),
        (409, &json!("A filter named 'red' already exists."))
    );
}

#[tokio::test]
async fn bad_values_are_refused() {
    let app = TestApp::new().await;
    let me = app.browser().await;
    let long = "x".repeat(101);
    for (kind, body) in [
        ("lenses", json!({ "name": "  " })),
        ("lenses", json!({ "name": long })),
        ("lenses", json!({ "name": "x", "archived_at": "2020-01-01T00:00:00Z" })),
        ("lenses", json!({ "name": "x", "focal_min_mm": 0 })),
        ("lenses", json!({ "name": "x", "focal_min_mm": 50, "focal_max_mm": 35 })),
        ("lenses", json!({ "name": "x", "focal_max_mm": 85 })),
        ("lenses", json!({ "name": "x", "max_aperture": 0 })),
        ("lenses", json!({ "name": "x", "max_aperture": 1.234 })),
        ("cameras", json!({ "name": "x", "focal_min_mm": 50 })),
        ("cameras", json!({ "name": "x", "status": "lost" })),
        ("developers", json!({ "name": "x", "status": "owned" })),
        ("films", json!({ "name": "x" })),
        ("films", json!({ "name": "x", "type": "infrared", "box_iso": 100 })),
        ("films", json!({ "name": "x", "type": "bw", "box_iso": 0 })),
        ("films", json!({ "name": "x", "type": "bw", "box_iso": "fast" })),
    ] {
        let reply = app.post(&me, &format!("/api/{kind}"), body.clone()).await;
        assert_eq!(reply.status, 422, "{kind} {body}");
    }
    for kind in KINDS {
        let nowhere = format!("/api/{kind}/00000000-0000-4000-8000-000000000000");
        assert_eq!(app.patch(&me, &nowhere, json!({ "name": "x" })).await.status, 404);
        for action in ["archive", "unarchive"] {
            let reply = app.post(&me, &format!("{nowhere}/{action}"), json!(null)).await;
            assert_eq!(reply.status, 404);
        }
    }
}

#[tokio::test]
async fn a_change_touches_only_what_it_names() {
    let app = TestApp::new().await;
    let me = app.browser().await;
    let body = json!({ "name": "XA", "fixed_lens": true, "mount": " None ", "notes": " Zone " });
    let camera = app.add(&me, "cameras", body).await;
    assert_eq!((&camera["mount"], &camera["notes"]), (&json!("None"), &json!(" Zone ")));
    assert_eq!((&camera["status"], &camera["fixed_lens"]), (&json!("owned"), &json!(true)));
    let one = path("cameras", &camera);
    // null clears what can be empty, and leaves the rest as it was.
    let nulls = json!({ "notes": null, "name": null, "fixed_lens": null, "status": null });
    let changed = app.patch(&me, &one, nulls).await.json();
    let mut expected = camera.clone();
    expected["notes"] = json!(null);
    expected["updated_at"] = changed["updated_at"].clone();
    assert_eq!(changed, expected);

    let body = json!({ "name": "Zoom", "mount": "Nikon F", "focal_min_mm": 28,
                       "focal_max_mm": 85, "max_aperture": "3.5" });
    let lens = app.add(&me, "lenses", body).await;
    assert_eq!((&lens["focal_min_mm"], &lens["max_aperture"]), (&json!(28), &json!(3.5)));
    let one = path("lenses", &lens);
    // The range is checked against what is stored.
    let reply = app.patch(&me, &one, json!({ "focal_max_mm": 20 })).await;
    let detail = "The maximum focal length (20 mm) is shorter than the minimum (28 mm).";
    assert_eq!((reply.status, reply.json()), (422, json!({ "detail": detail })));
    let reply = app.patch(&me, &one, json!({ "focal_min_mm": null })).await;
    let detail = "A lens with a maximum focal length needs a minimum one too.";
    assert_eq!((reply.status, reply.json()), (422, json!({ "detail": detail })));
    let clear = json!({ "focal_min_mm": null, "focal_max_mm": null, "max_aperture": null });
    let cleared = app.patch(&me, &one, clear).await.json();
    assert_eq!((&cleared["focal_min_mm"], &cleared["max_aperture"]), (&json!(null), &json!(null)));
    assert_eq!(cleared["mount"], "Nikon F");

    let film = app.add(&me, "films", new("films", "HP5")).await;
    let change = json!({ "type": "slide", "box_iso": "200" });
    let film = app.patch(&me, &path("films", &film), change).await.json();
    assert_eq!((&film["type"], &film["box_iso"]), (&json!("slide"), &json!(200)));
}

#[tokio::test]
async fn gear_that_has_gone_is_archived_until_it_is_owned_again() {
    let app = TestApp::new().await;
    let me = app.browser().await;
    for kind in ["cameras", "lenses"] {
        let sold = app.add(&me, kind, json!({ "name": "Old", "status": "sold" })).await;
        assert!(sold["archived_at"].is_string());
        let one = path(kind, &sold);
        let given = app.patch(&me, &one, json!({ "status": "given_away" })).await.json();
        assert_eq!(given["archived_at"], sold["archived_at"], "the first date is kept");
        let refused = app.post(&me, &format!("{one}/unarchive"), json!(null)).await;
        let detail = "'Old' is marked given away; mark it owned first.";
        assert_eq!((refused.status, refused.json()), (409, json!({ "detail": detail })));
        let back = app.patch(&me, &one, json!({ "status": "owned" })).await.json();
        assert_eq!(back["archived_at"], json!(null));
        // Something still owned can be put away by hand, and stays there when it is edited.
        app.post(&me, &format!("{one}/archive"), json!(null)).await;
        let edited = app.patch(&me, &one, json!({ "status": "owned", "mount": "M42" })).await;
        assert!(edited.json()["archived_at"].is_string());
    }
}

#[tokio::test]
async fn the_inventory_is_what_is_owned_by_mount_then_name() {
    let app = TestApp::new().await;
    let me = app.browser().await;
    for body in [
        json!({ "name": "Nikon FM2", "mount": "Nikon F" }),
        json!({ "name": "Nikon F2", "mount": "Nikon F" }),
        json!({ "name": "Mamiya", "mount": "Mamiya 645" }),
        json!({ "name": "XA", "status": "sold" }),
        json!({ "name": "Canon" }),
    ] {
        let camera = app.add(&me, "cameras", body).await;
        if camera["name"] == "Canon" {
            let archive = format!("{}/archive", path("cameras", &camera));
            app.post(&me, &archive, json!(null)).await;
        }
    }
    app.add(&me, "lenses", json!({ "name": "50/1.8" })).await;
    let names = async |query: &str| {
        let found = app.get(&me, &format!("/api/inventory{query}")).await.json();
        let of = |kind: &str| -> Vec<String> {
            let items = found[kind].as_array().unwrap().iter();
            items.map(|item| item["name"].as_str().unwrap().to_owned()).collect()
        };
        (of("cameras"), of("lenses"))
    };
    let (cameras, lenses) = names("").await;
    assert_eq!(cameras, ["Mamiya", "Nikon F2", "Nikon FM2", "Canon"]);
    assert_eq!(lenses, ["50/1.8"]);
    assert_eq!(names("?status=sold").await, (vec!["XA".to_owned()], vec![]));
    assert_eq!(names("?status=all").await.0.len(), 5);
    assert_eq!(app.get(&me, "/api/inventory?status=lost").await.status, 422);
}

#[tokio::test]
async fn a_tokens_changes_are_listed_in_activity() {
    let app = TestApp::new().await;
    let token = app.token("films:write").await;
    let item = app.add(&token, "filters", json!({ "name": "Red" })).await;
    let one = path("filters", &item);
    app.patch(&token, &one, json!({ "name": "Orange" })).await;
    app.post(&token, &format!("{one}/archive"), json!(null)).await;
    app.post(&token, &format!("{one}/unarchive"), json!(null)).await;
    app.patch(&token, "/api/settings", json!({ "leader_mm": 260 })).await;
    let events = app.get(&token, "/api/audit-events").await.json();
    let events = events["items"].as_array().unwrap().iter().rev();
    let seen: Vec<_> = events.map(|e| (e["tool"].clone(), e["entity_type"].clone())).collect();
    let on = |tool: &str, kind: &str| (json!(tool), json!(kind));
    let expected = [
        on("add_reference_item", "filters"),
        on("update_reference_item", "filters"),
        on("archive_reference_item", "filters"),
        on("unarchive_reference_item", "filters"),
        on("update_settings", "settings"),
    ];
    assert_eq!(seen, expected);
}

#[tokio::test]
async fn settings_change_one_at_a_time_and_only_to_sensible_values() {
    let app = TestApp::new().await;
    let me = app.browser().await;
    let now = async || {
        let s = app.get(&me, "/api/settings").await.json();
        (s["leader_mm"].clone(), s["frame_pitch_mm"].clone(), s["timezone"].clone())
    };
    assert_eq!(now().await, (json!(250), json!(38), json!("Europe/London")));
    for bad in [
        json!({ "leader_mm": 0 }),
        json!({ "leader_mm": 10_001 }),
        json!({ "leader_mm": 1.5 }),
        json!({ "frame_pitch_mm": 1_001 }),
        json!({ "timezone": "" }),
        json!({ "timezone": "../../etc/passwd" }),
        json!({ "colour": "red" }),
    ] {
        assert_eq!(app.patch(&me, "/api/settings", bad.clone()).await.status, 422, "{bad}");
    }
    let both = json!({ "leader_mm": 300, "timezone": "Mars/Olympus" });
    let reply = app.patch(&me, "/api/settings", both).await;
    assert_eq!(reply.json(), json!({ "detail": "Unknown timezone 'Mars/Olympus'." }));
    let reply = app.patch(&me, "/api/settings", json!({ "timezone": null })).await;
    let detail = json!({ "detail": "Settings values cannot be null." });
    assert_eq!((reply.status, reply.json()), (422, detail));
    assert_eq!(now().await, (json!(250), json!(38), json!("Europe/London")), "nothing changed");

    let reply = app.patch(&me, "/api/settings", json!({ "leader_mm": 300 })).await;
    assert_eq!((reply.status, &reply.json()["leader_mm"]), (200, &json!(300)));
    let change = json!({ "frame_pitch_mm": 40, "timezone": " America/New_York " });
    assert_eq!(app.patch(&me, "/api/settings", change).await.status, 200);
    assert_eq!(now().await, (json!(300), json!(40), json!("America/New_York")));
    let mine = "SELECT count(*) FROM settings s JOIN users u ON s.updated_by = u.id";
    assert_eq!(app.db.count(mine).await, 1);
}
