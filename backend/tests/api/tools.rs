//! The MCP tools. Each is a thin layer over a service, so these tests cover what that layer adds:
//! names instead of ids, defaults, `clear`, who may write, Activity, and answers equal to REST's.

use std::collections::BTreeSet;

use serde_json::{Map, Value, json};

use crate::{
    mcp::rpc,
    rolls::{Log, NOWHERE},
    shelf::{MOVEMENTS, merge},
};

/// What the tools were called, said and accepted in the Python app, in the shape `outline` gives.
const RECORDED: &str = include_str!("tools.json");

/// Claude, with a token.
struct Claude {
    log: Log,
    token: String,
}

impl Claude {
    /// With seven 35mm rolls of Tri-X in stock.
    async fn with(scope: &str) -> Self {
        let log = Log::with(7).await;
        let token = log.app().pat(scope).await;
        Self { log, token }
    }

    async fn writer() -> Self {
        Self::with("films:write").await
    }

    async fn result(&self, tool: &str, arguments: Value) -> Value {
        let params = json!({ "name": tool, "arguments": arguments });
        rpc(self.log.app(), &self.token, "tools/call", params).await["result"].take()
    }

    /// The structured answer, without the wrapper that lists have.
    async fn ask(&self, tool: &str, arguments: Value) -> Value {
        let mut result = self.result(tool, arguments).await;
        assert_eq!(result["isError"], false, "{tool}: {result}");
        let mut answer = result["structuredContent"].take();
        if answer.as_object().unwrap().keys().eq(["result"]) {
            answer["result"].take()
        } else {
            answer
        }
    }

    /// What it says when it refuses.
    async fn refusal(&self, tool: &str, arguments: Value) -> String {
        let result = self.result(tool, arguments).await;
        assert_eq!(result["isError"], true, "{tool}: {result}");
        assert_eq!(result.get("structuredContent"), None);
        let said = result["content"][0]["text"].as_str().unwrap();
        said.strip_prefix(&format!("Error executing tool {tool}: ")).unwrap().to_owned()
    }

    async fn activity(&self) -> Vec<Value> {
        let mut page = self.log.get("/api/audit-events").await.json();
        page["items"].as_array_mut().unwrap().drain(..).rev().collect()
    }

    /// Logs a roll of Tri-X from the FM2, with changes.
    fn roll(changes: Value) -> Value {
        let mut roll = json!({ "dev_date": "2026-11-12", "camera": "FM2", "film": "Tri-X",
                               "ei": 400, "developer": "HC-110" });
        merge(&mut roll, changes);
        roll
    }

    fn load(changes: Value) -> Value {
        let mut load = json!({ "camera": "FM2", "film": "Tri-X", "ei": 1600,
                               "loaded_on": "2026-11-05" });
        merge(&mut load, changes);
        load
    }

    async fn trix_left(&self) -> i64 {
        self.ask("get_stock", json!({})).await[0]["rolls"].as_i64().unwrap_or(0)
    }
}

// The list of tools.

/// A tool as Claude reads it: how a schema is written does not matter, what it allows does.
fn outline(tool: &Value) -> Value {
    let schema = &tool["inputSchema"];
    let required = schema["required"].as_array().cloned().unwrap_or_default();
    let mut arguments = Map::new();
    for (name, field) in schema["properties"].as_object().unwrap() {
        arguments.insert(name.clone(), argument(field, schema, required.contains(&json!(name))));
    }
    json!({ "name": tool["name"], "description": one_line(&tool["description"]),
            "arguments": arguments })
}

fn one_line(text: &Value) -> String {
    text.as_str().unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ")
}

fn argument(field: &Value, schema: &Value, required: bool) -> Value {
    let mut out = Map::new();
    let mut read = |part: &Value| {
        for (key, value) in part.as_object().unwrap() {
            let (key, value) = match (key.as_str(), value) {
                ("anyOf" | "$ref" | "title", _) | ("default", Value::Null) => continue,
                ("description", text) => ("description", json!(one_line(text))),
                ("type", Value::Array(types)) => {
                    ("type", types.iter().find(|kind| *kind != "null").unwrap().clone())
                }
                // A number may also be sent as text, whether or not the schema says so.
                ("type", kind)
                    if kind == "null"
                        || (kind == "string" && field["anyOf"][0]["type"] == "number") =>
                {
                    continue;
                }
                ("enum", Value::Array(names)) => {
                    let names = names.iter().filter(|name| !name.is_null());
                    ("choices", names.cloned().collect())
                }
                // `> 0` is `>= 1` for a whole number, and the most a column holds is no limit.
                ("exclusiveMinimum", _) if part["type"] == "integer" => ("minimum", json!(1)),
                ("exclusiveMinimum", _) => ("above", json!(0)),
                ("maximum", most) if *most == json!(i32::MAX) => continue,
                ("format", form) if !["date", "uuid"].map(Value::from).contains(form) => continue,
                (key, value) => (key, value.clone()),
            };
            out.entry(key).or_insert(value);
        }
    };
    let target = |part: &Value| {
        let name = part["$ref"].as_str()?.strip_prefix("#/$defs/")?;
        Some(schema["$defs"][name].clone())
    };
    read(field);
    if let Some(target) = target(field) {
        read(&target);
    }
    for option in field["anyOf"].as_array().into_iter().flatten() {
        read(option);
    }
    if let Some(items) = out.get("items").cloned() {
        out.insert("items".into(), argument(&items, schema, true));
    }
    if !required {
        out.insert("optional".into(), json!(true));
    }
    Value::Object(out)
}

#[tokio::test]
async fn the_tools_say_and_accept_what_they_did() {
    let claude = Claude::with("films:read").await;
    let mut listed = rpc(claude.log.app(), &claude.token, "tools/list", json!({})).await;
    if let Ok(path) = std::env::var("OUTLINE") {
        listed = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        listed = json!({ "result": listed });
    }
    let listed = listed["result"]["tools"].as_array().unwrap();
    let mut ours: Vec<Value> = listed.iter().map(outline).collect();
    ours.sort_by_key(|tool| tool["name"].to_string());
    if let Ok(path) = std::env::var("OUTLINE_TO") {
        std::fs::write(path, serde_json::to_string_pretty(&ours).unwrap() + "\n").unwrap();
    }
    let recorded: Vec<Value> = serde_json::from_str(RECORDED).unwrap();
    for (ours, recorded) in ours.iter().zip(&recorded) {
        assert_eq!(ours, recorded, "{}", ours["name"]);
    }
    assert_eq!(ours.len(), recorded.len());
    assert!(!ours.iter().any(|tool| tool["name"].as_str().unwrap().contains("delete")));
}

/// The Claude skills in `plugins/` tell Claude which tools to use.
#[test]
fn the_skills_name_every_tool_and_no_others() {
    let recorded: Vec<Value> = serde_json::from_str(RECORDED).unwrap();
    let names = recorded.iter().map(|tool| tool["name"].as_str().unwrap().to_owned());
    let tools: BTreeSet<String> = names.filter(|name| name != "ping").collect();
    let skills = concat!(env!("CARGO_MANIFEST_DIR"), "/plugins/darkroom-skills/skills");
    let mut mentioned = BTreeSet::new();
    for skill in std::fs::read_dir(skills).unwrap() {
        let text = std::fs::read_to_string(skill.unwrap().path().join("SKILL.md")).unwrap();
        let section = text.split("## Tools").nth(1).unwrap().split("\n## ").next().unwrap();
        for line in section.lines().filter(|line| line.starts_with("- `")) {
            // - `list_rolls`, `log_roll`: what for
            let list = line.split(':').next().unwrap();
            mentioned.extend(list.split('`').skip(1).step_by(2).map(str::to_owned));
        }
    }
    assert_eq!(mentioned, tools);
}

// Reading.

#[tokio::test]
async fn reading_answers_what_the_api_answers() {
    let claude = Claude::with("films:read").await;
    let log = &claude.log;
    let lens = json!({ "lens_ids": [log.fifty], "dev_time_min": 9 });
    for (day, subject) in [("2026-11-01", "Harbour"), ("2026-11-10", "Market")] {
        let mut roll = json!({ "dev_date": day, "subject": subject });
        merge(&mut roll, lens.clone());
        log.logged(roll).await;
    }
    log.shelf.spool("Bulk 1", json!({})).await;
    let load = json!({ "camera_id": log.xa, "film_id": log.shelf.trix, "format_id": log.shelf.f35,
                       "ei": 1600, "loaded_on": "2026-12-12" });
    let loaded = log.app().post(&log.shelf.me, "/api/loaded-rolls", load).await;
    assert_eq!(loaded.status, 201);

    let trix = &log.shelf.trix;
    for (tool, arguments, path) in [
        ("list_rolls", json!({ "limit": 1, "offset": 1 }), "/api/rolls?limit=1&offset=1"),
        (
            "list_rolls",
            json!({ "film": "tri-x", "camera": "fm2", "developer": log.hc110, "source": "factory",
                    "q": "market", "date_from": "2026-11-02", "date_to": "2026-11-30" }),
            &format!("/api/rolls?film={trix}&q=market"),
        ),
        ("list_rolls", json!({ "date_to": "2026-11-02" }), "/api/rolls?q=harbour"),
        ("list_rolls", json!({ "camera": "XA" }), &format!("/api/rolls?camera={}", log.xa)),
        ("list_rolls", json!({ "source": "bulk" }), "/api/rolls?source=bulk"),
        ("list_loaded_rolls", json!({}), "/api/loaded-rolls"),
        ("list_stock_movements", json!({ "limit": 1 }), &format!("{MOVEMENTS}?limit=1")),
        (
            "list_stock_movements",
            json!({ "film": "Tri-X", "format": "35MM", "kind": "purchase",
                    "date_from": "2026-01-01", "date_to": "2026-12-31" }),
            &format!("{MOVEMENTS}?kind=purchase"),
        ),
        ("list_stock_movements", json!({ "format": "120" }), &format!("{MOVEMENTS}?kind=opening")),
        ("get_stock", json!({}), "/api/stock"),
        ("get_bulk_rolls", json!({}), "/api/bulk-rolls"),
        ("get_stats", json!({}), "/api/stats"),
        ("get_stats", json!({ "year": "2025" }), "/api/stats?year=2025"),
        ("get_period_stats", json!({}), "/api/stats/period"),
        ("get_period_stats", json!({ "period": "last12" }), "/api/stats/period?period=last12"),
        ("compare_years", json!({}), "/api/stats/compare"),
        ("compare_years", json!({ "whole_years": true }), "/api/stats/compare?whole_years=true"),
        ("get_dev_times", json!({ "film": "Tri-X", "ei": 400 }), "/api/dev-times"),
        ("get_dev_times", json!({ "ei": "800" }), "/api/dev-times?ei=800"),
        ("get_dev_times", json!({ "developer": "Rodinal" }), "/api/dev-times?ei=800"),
        ("get_inventory", json!({}), "/api/inventory"),
        ("get_inventory", json!({ "status": "sold" }), "/api/inventory?status=sold"),
        ("get_low_stock", json!({}), "/api/stats/low-stock"),
        ("get_stock_cover", json!({}), "/api/stats/stock-cover"),
        ("get_camera_idle", json!({}), "/api/stats/camera-idle"),
        ("get_lens_idle", json!({}), "/api/stats/lens-idle"),
        ("get_spend", json!({}), "/api/stats/spend"),
        ("list_reference_data", json!({ "kind": "cameras" }), "/api/cameras"),
        ("list_reference_data", json!({ "kind": "lenses" }), "/api/lenses"),
        ("list_reference_data", json!({ "kind": "films" }), "/api/films"),
        ("list_reference_data", json!({ "kind": "developers" }), "/api/developers"),
        ("list_reference_data", json!({ "kind": "filters" }), "/api/filters"),
        ("list_reference_data", json!({ "kind": "formats" }), "/api/formats"),
    ] {
        let reply = log.get(path).await;
        assert_eq!(reply.status, 200, "{path}");
        assert_eq!(claude.ask(tool, arguments.clone()).await, reply.json(), "{tool} {arguments}");
    }
}

#[tokio::test]
async fn retired_items_are_listed_only_when_asked_for() {
    let claude = Claude::with("films:read").await;
    claude.log.archive("lenses", &claude.log.wide).await;
    for (all, count) in [(false, 1), (true, 2)] {
        let ask = json!({ "kind": "lenses", "include_archived": all });
        let lenses = claude.ask("list_reference_data", ask).await;
        assert_eq!(lenses.as_array().unwrap().len(), count);
    }
}

/// Older clients show only the text, where a list has a block for each item.
#[tokio::test]
async fn an_answer_is_also_given_as_text() {
    let claude = Claude::with("films:read").await;
    let ask = json!({ "kind": "lenses" });
    let result = claude.result("list_reference_data", ask).await;
    let lenses = result["structuredContent"]["result"].as_array().unwrap();
    let blocks = result["content"].as_array().unwrap();
    assert_eq!((lenses.len(), blocks.len()), (2, 2));
    for (lens, block) in lenses.iter().zip(blocks) {
        let text: Value = serde_json::from_str(block["text"].as_str().unwrap()).unwrap();
        assert_eq!(&text, lens);
    }
    let none = claude.result("get_low_stock", json!({})).await;
    assert_eq!(none["content"][0]["text"], "[]", "nothing would look like a failure");
    let page = claude.result("list_rolls", json!({})).await;
    assert_eq!(page["content"].as_array().unwrap().len(), 1);
}

// Writing.

/// Each writing tool with arguments that work, in an order that works, and what it changes.
fn writes() -> [(&'static str, Value, &'static str); 14] {
    let day = "2026-11-12";
    [
        ("add_reference_item", json!({ "kind": "lenses", "name": "85mm" }), "lenses"),
        ("update_gear", json!({ "kind": "cameras", "item": "fm2", "mount": "F" }), "cameras"),
        (
            "add_dev_time_ref",
            json!({ "film": "Tri-X", "ei": 400, "developer": "HC-110", "minutes": 9 }),
            "dev_time_ref",
        ),
        ("update_dev_time_ref", json!({ "ref_id": "last", "minutes": 10 }), "dev_time_ref"),
        (
            "record_purchase",
            json!({ "film": "Tri-X", "occurred_on": day, "rolls": 2, "cost_pence": 900 }),
            "stock_movement",
        ),
        (
            "create_bulk_roll",
            json!({ "label": "Bulk 1", "film": "Tri-X", "length_mm": 30_000 }),
            "bulk_roll",
        ),
        ("update_bulk_roll", json!({ "bulk_roll": "bulk 1", "notes": "x" }), "bulk_roll"),
        (
            "record_bulk_load",
            json!({ "bulk_roll": "Bulk 1", "occurred_on": day, "rolls": 1 }),
            "stock_movement",
        ),
        (
            "record_given_away",
            json!({ "film": "Tri-X", "occurred_on": day, "rolls": 1 }),
            "stock_movement",
        ),
        (
            "record_stock_adjustment",
            json!({ "film": "Tri-X", "counted": 5, "occurred_on": day }),
            "stock_movement",
        ),
        ("log_roll", Claude::roll(json!({})), "roll"),
        ("update_roll", json!({ "roll_id": "last", "notes": "x" }), "roll"),
        ("load_camera", Claude::load(json!({})), "loaded_roll"),
        ("update_loaded_roll", json!({ "loaded_roll_id": "last", "notes": "x" }), "loaded_roll"),
    ]
}

#[tokio::test]
async fn every_write_is_listed_in_activity_as_it_was_answered() {
    let claude = Claude::writer().await;
    let mut last = Value::Null;
    for (tool, mut arguments, entity) in writes() {
        for id in arguments.as_object_mut().unwrap().values_mut().filter(|v| **v == "last") {
            *id = last["id"].take();
        }
        last = claude.ask(tool, arguments).await;
        let event = claude.activity().await.pop().unwrap();
        assert_eq!((&event["tool"], &event["entity_type"]), (&json!(tool), &json!(entity)));
        assert_eq!((&event["entity_id"], &event["summary"]), (&last["id"], &last), "{tool}");
        assert_eq!((&event["via"], &event["actor"]), (&json!("pat"), &json!("t")));
        assert!(event["token_id"].is_string());
    }
    assert_eq!(claude.activity().await.len(), writes().len());
}

#[tokio::test]
async fn reading_and_refused_writes_are_not_in_activity() {
    let claude = Claude::writer().await;
    claude.ask("get_stock", json!({})).await;
    let away = json!({ "film": "Tri-X", "occurred_on": "2026-11-12", "rolls": 99 });
    claude.refusal("record_given_away", away).await;
    assert_eq!(claude.activity().await, [] as [Value; 0]);
}

#[tokio::test]
async fn a_token_that_may_only_read_cannot_write() {
    let claude = Claude::with("films:read").await;
    let listed = rpc(claude.log.app(), &claude.token, "tools/list", json!({})).await;
    let listed = listed["result"]["tools"].as_array().unwrap();
    let mut refused = Vec::new();
    for tool in listed.iter().map(|tool| tool["name"].as_str().unwrap()) {
        // Without any arguments, so that nothing but the scope can be the reason.
        let result = claude.result(tool, json!({})).await;
        if result["content"][0]["text"].as_str().is_some_and(|text| text.contains("films:write")) {
            refused.push(tool.to_owned());
        }
    }
    let mut writes = writes().map(|(tool, ..)| tool.to_owned());
    refused.sort_unstable();
    writes.sort_unstable();
    assert_eq!(refused, writes);
}

#[tokio::test]
async fn an_unknown_tool_is_an_error_of_the_protocol() {
    let claude = Claude::writer().await;
    let params = json!({ "name": "delete_roll", "arguments": {} });
    let answer = rpc(claude.log.app(), &claude.token, "tools/call", params).await;
    assert_eq!(answer["error"]["code"], -32602, "{answer}");
}

// Arguments.

#[tokio::test]
async fn things_are_found_by_name_or_id() {
    let claude = Claude::writer().await;
    let log = &claude.log;
    for camera in ["FM2", " fm2 ", &log.fm2] {
        let roll = claude.ask("log_roll", Claude::roll(json!({ "camera": camera }))).await;
        assert_eq!(roll["camera"]["name"], "FM2", "{camera}");
    }
    let refusal = claude.refusal("log_roll", Claude::roll(json!({ "camera": "Leica" }))).await;
    assert_eq!(refusal, "No camera named 'Leica'. Use list_reference_data('cameras').");
    let refusal = claude.refusal("log_roll", Claude::roll(json!({ "film": " " }))).await;
    assert_eq!(refusal, "A film is required.");
    let refusal = claude.refusal("log_roll", Claude::roll(json!({ "film": NOWHERE }))).await;
    assert_eq!(refusal, "Unknown film.");
    let refusal = claude.refusal("list_rolls", json!({ "film": "Velvia" })).await;
    assert_eq!(refusal, "No film named 'Velvia'. Use list_reference_data('films').");
    // A blank filter is none at all.
    assert_eq!(claude.ask("list_rolls", json!({ "film": "", "camera": null })).await["total"], 3);

    let spool = log.shelf.spool("Bulk 1", json!({})).await;
    let load = |spool: &str| json!({ "bulk_roll": spool, "occurred_on": "2026-11-12", "rolls": 1 });
    for name in [" bulk 1", spool["id"].as_str().unwrap()] {
        let loaded = claude.ask("record_bulk_load", load(name)).await;
        assert_eq!(
            (&loaded["bulk_roll_id"], &loaded["exposures_per_cassette"]),
            (&spool["id"], &json!(36))
        );
    }
    let refusal = claude.refusal("record_bulk_load", load("Bulk 9")).await;
    assert_eq!(refusal, "No bulk spool labelled 'Bulk 9'. Use get_bulk_rolls.");
}

#[tokio::test]
async fn claude_may_send_numbers_and_lists_as_text() {
    let claude = Claude::writer().await;
    let sent = json!({ "ei": "800", "dev_time_min": "9.5", "counts_against_stock": "false",
                       "lenses": r#"["28mm", "50MM"]"# });
    let roll = claude.ask("log_roll", Claude::roll(sent)).await;
    let read = [&roll["ei"], &roll["dev_time_min"], &roll["counts_against_stock"]];
    assert_eq!(read, [&json!(800.0), &json!(9.5), &json!(false)]);
    let lenses = [&roll["lenses"][0]["name"], &roll["lenses"][1]["name"]];
    assert_eq!(lenses, ["28mm", "50mm"]);
}

#[tokio::test]
async fn a_date_is_refused_unless_written_in_full() {
    let claude = Claude::writer().await;
    let tools = rpc(claude.log.app(), &claude.token, "tools/list", json!({})).await;
    let mut tried = 0;
    for tool in tools["result"]["tools"].as_array().unwrap() {
        for (field, schema) in tool["inputSchema"]["properties"].as_object().unwrap() {
            if schema["format"] == "date" {
                let name = tool["name"].as_str().unwrap();
                let said = claude.refusal(name, json!({ field: "05-01-26" })).await;
                assert!(said.contains("YYYY-MM-DD"), "{name} {field}: {said}");
                tried += 1;
            }
        }
    }
    assert_eq!(tried, 15, "every date the tools take");
}

#[tokio::test]
async fn a_malformed_call_says_what_is_wrong() {
    let claude = Claude::writer().await;
    for (arguments, wrong) in [
        (json!({ "ei": 0 }), "ei: Input should be greater than 0"),
        (json!({ "lens": "50mm" }), "unknown field `lens`"),
        (json!({ "lenses": "50mm" }), "lenses: "),
        (json!({ "source": "homemade" }), "source: unknown variant `homemade`"),
    ] {
        let refusal = claude.refusal("log_roll", Claude::roll(arguments)).await;
        assert!(refusal.contains(wrong), "{refusal}");
    }
    let refusal = claude.refusal("log_roll", json!({ "dev_date": "2026-11-12" })).await;
    assert_eq!(refusal, "camera: Field required");
    assert_eq!(claude.activity().await.len(), 0);
}

// Tools that do more than pass on their arguments.

#[tokio::test]
async fn a_new_roll_has_defaults() {
    let claude = Claude::writer().await;
    let roll = claude.ask("log_roll", Claude::roll(json!({ "lenses": ["none", "N/A"] }))).await;
    assert_eq!((&roll["format"]["name"], &roll["source"]), (&json!("35mm"), &json!("factory")));
    assert_eq!((&roll["lenses"], &roll["counts_against_stock"]), (&json!([]), &json!(true)));
    let full = json!({ "format": "120", "source": "bulk", "filter": "yellow", "subject": "Docks",
                       "notes": "n", "counts_against_stock": false });
    let roll = claude.ask("log_roll", Claude::roll(full)).await;
    assert_eq!((&roll["format"]["name"], &roll["source"]), (&json!("120"), &json!("bulk")));
    assert_eq!((&roll["filter"]["name"], &roll["subject"]), (&json!("Yellow"), &json!("Docks")));
    assert_eq!((&roll["notes"], &roll["counts_against_stock"]), (&json!("n"), &json!(false)));

    let refusal = claude.refusal("log_roll", Claude::roll(json!({ "format": "120" }))).await;
    assert!(refusal.contains("Tri-X") && refusal.contains("120"), "{refusal}");
}

/// A roll that was loaded has left stock already, so logging it as another would count it twice.
#[tokio::test]
async fn logging_asks_about_a_loaded_roll_that_matches() {
    let claude = Claude::writer().await;
    let loaded = claude.ask("load_camera", Claude::load(json!({}))).await;
    let left = claude.trix_left().await;
    let id = loaded["id"].as_str().unwrap();
    let refusal = claude.refusal("log_roll", Claude::roll(json!({}))).await;
    let question = format!(
        "This looks like the Tri-X loaded in the FM2 on 2026-11-05 (id {id}). Pass loaded_roll \
         with that id, or loaded_roll='none' if it is a different roll."
    );
    assert_eq!(refusal, question);
    let refusal =
        claude.refusal("log_roll", Claude::roll(json!({ "loaded_roll": "the FM2 one" }))).await;
    assert_eq!(refusal, "loaded_roll must be an id from list_loaded_rolls, or 'none'.");
    assert_eq!(claude.trix_left().await, left);

    let other = claude.ask("log_roll", Claude::roll(json!({ "loaded_roll": "None" }))).await;
    assert_eq!(other["loaded_on"], json!(null));
    assert_eq!(claude.trix_left().await, left - 1);
    let same = claude.ask("log_roll", Claude::roll(json!({ "loaded_roll": id }))).await;
    assert_eq!(same["loaded_on"], "2026-11-05");
    assert_eq!(claude.trix_left().await, left - 1);
    assert_eq!(claude.ask("list_loaded_rolls", json!({})).await, json!([]));
    // Only the same camera, film and format look like that roll.
    claude.ask("load_camera", Claude::load(json!({ "camera": "XA" }))).await;
    claude.ask("log_roll", Claude::roll(json!({}))).await;
}

/// One that is waiting is likelier than one still in the camera.
#[tokio::test]
async fn the_roll_that_has_waited_longest_is_the_likeliest() {
    let claude = Claude::writer().await;
    let mut ids = Vec::new();
    for (day, done) in [
        ("2026-11-01", None),
        ("2026-11-03", Some("2026-11-05")),
        ("2026-11-02", Some("2026-11-06")),
    ] {
        let load = Claude::load(json!({ "loaded_on": day, "keep_current": true }));
        let loaded = claude.ask("load_camera", load).await;
        if let Some(day) = done {
            let done = json!({ "loaded_roll_id": loaded["id"], "finished_on": day });
            claude.ask("update_loaded_roll", done).await;
        }
        ids.push(loaded["id"].as_str().unwrap().to_owned());
    }
    for likeliest in [&ids[1], &ids[2], &ids[0]] {
        let refusal = claude.refusal("log_roll", Claude::roll(json!({}))).await;
        assert!(refusal.contains(likeliest.as_str()), "{refusal}");
        claude.ask("log_roll", Claude::roll(json!({ "loaded_roll": likeliest }))).await;
    }
}

#[tokio::test]
async fn a_loaded_rolls_source_and_notes_are_kept_unless_others_are_given() {
    let claude = Claude::writer().await;
    for (given, source, notes) in [
        (json!({}), "bulk", "expired"),
        (json!({ "source": "factory", "notes": "fogged" }), "factory", "fogged"),
    ] {
        let load = Claude::load(json!({ "source": "bulk", "notes": "expired" }));
        let loaded = claude.ask("load_camera", load).await;
        let mut roll = Claude::roll(json!({ "loaded_roll": loaded["id"] }));
        merge(&mut roll, given);
        let roll = claude.ask("log_roll", roll).await;
        assert_eq!((&roll["source"], &roll["notes"]), (&json!(source), &json!(notes)));
    }
}

#[tokio::test]
async fn an_edit_changes_what_is_sent_and_empties_what_is_named() {
    let claude = Claude::writer().await;
    let full = json!({ "filter": "Yellow", "subject": "s", "notes": "n", "dev_time_min": 9 });
    let roll = claude.ask("log_roll", Claude::roll(full)).await;
    let id = json!({ "roll_id": roll["id"] });
    let change = |changes: Value| {
        let mut all = id.clone();
        merge(&mut all, changes);
        all
    };
    let new = json!({ "dev_date": "2026-11-13", "camera": "XA", "film": "Portra", "ei": 200,
                      "developer": "Rodinal", "format": "120", "lenses": ["28mm"],
                      "source": "bulk", "counts_against_stock": false });
    let edited = claude.ask("update_roll", change(new)).await;
    let names = ["camera", "film", "developer", "format", "filter"].map(|key| &edited[key]["name"]);
    assert_eq!(names, ["XA", "Portra", "Rodinal", "120", "Yellow"]);
    assert_eq!((&edited["lenses"][0]["name"], &edited["ei"]), (&json!("28mm"), &json!(200.0)));
    let rest = ["dev_date", "source", "subject", "notes"].map(|key| &edited[key]);
    assert_eq!(rest, ["2026-11-13", "bulk", "s", "n"]);
    assert_eq!(
        (&edited["counts_against_stock"], &edited["dev_time_min"]),
        (&json!(false), &json!(9.0))
    );

    let clear = json!({ "clear": ["filter", "subject", "notes", "dev_time_min"], "lenses": [] });
    let cleared = claude.ask("update_roll", change(clear)).await;
    for key in ["filter", "subject", "notes", "dev_time_min"] {
        assert_eq!(cleared[key], json!(null), "{key}");
    }
    assert_eq!((&cleared["lenses"], &cleared["source"]), (&json!([]), &json!("bulk")));

    let both =
        claude.refusal("update_roll", change(json!({ "notes": "x", "clear": ["notes"] }))).await;
    assert_eq!(both, "notes is both set and cleared: pick one.");
    let nothing = claude.refusal("update_roll", change(json!({ "clear": [] }))).await;
    assert_eq!(nothing, "Nothing to change: pass at least one field.");
}

#[tokio::test]
async fn a_loaded_roll_is_finished_and_put_back() {
    let claude = Claude::writer().await;
    let loaded = claude.ask("load_camera", Claude::load(json!({ "notes": "n" }))).await;
    let change = |changes: Value| {
        let mut all = json!({ "loaded_roll_id": loaded["id"] });
        merge(&mut all, changes);
        all
    };
    let new = json!({ "finished_on": "2026-11-09", "camera": "XA", "film": "Tri-X", "format": "35mm",
                      "ei": 800, "loaded_on": "2026-11-04", "source": "bulk",
                      "counts_against_stock": false });
    let edited = claude.ask("update_loaded_roll", change(new)).await;
    let read = ["finished_on", "loaded_on", "source", "notes"].map(|key| &edited[key]);
    assert_eq!(read, ["2026-11-09", "2026-11-04", "bulk", "n"]);
    assert_eq!((&edited["camera"]["name"], &edited["ei"]), (&json!("XA"), &json!(800.0)));
    let early =
        claude.refusal("update_loaded_roll", change(json!({ "finished_on": "2026-11-01" }))).await;
    assert!(early.contains("before it was loaded"), "{early}");
    let back = json!({ "clear": ["finished_on", "notes"] });
    let back = claude.ask("update_loaded_roll", change(back)).await;
    assert_eq!([&back["finished_on"], &back["notes"]], [&json!(null); 2]);
    let both = json!({ "finished_on": "2026-11-09", "clear": ["finished_on"] });
    let both = claude.refusal("update_loaded_roll", change(both)).await;
    assert_eq!(both, "finished_on is both set and cleared: pick one.");
    let nothing = claude.refusal("update_loaded_roll", change(json!({}))).await;
    assert_eq!(nothing, "Nothing to change: pass at least one field.");
}

#[tokio::test]
async fn film_given_away_is_a_positive_number_here() {
    let claude = Claude::writer().await;
    let away = json!({ "film": "Tri-X", "occurred_on": "2026-11-12", "rolls": 2, "notes": "Sam" });
    let given = claude.ask("record_given_away", away).await;
    assert_eq!((&given["rolls"], &given["notes"]), (&json!(-2), &json!("Sam")));
    let bought = json!({ "film": "Portra", "format": "120", "occurred_on": "2026-11-12", "rolls": 5,
                         "cost_pence": 6000, "supplier": "Shop", "notes": "n" });
    let bought = claude.ask("record_purchase", bought).await;
    let read = [&bought["format"]["name"], &bought["supplier"], &bought["notes"]];
    assert_eq!(
        (read, &bought["cost_pence"]),
        ([&json!("120"), &json!("Shop"), &json!("n")], &json!(6000))
    );
    let count = json!({ "film": "Portra", "format": "120", "occurred_on": "2026-11-13",
                        "counted": 3, "notes": "found" });
    let counted = claude.ask("record_stock_adjustment", count).await;
    assert_eq!((&counted["rolls"], &counted["counted_to"]), (&json!(-2), &json!(3)));
    let none = json!({ "film": "Portra", "format": "120", "occurred_on": "2026-11-14",
                       "counted": 0 });
    claude.ask("record_stock_adjustment", none).await;
    let left = claude.ask("get_stock", json!({})).await;
    let films: Vec<_> = left.as_array().unwrap().iter().map(|row| &row["film"]["name"]).collect();
    assert_eq!(films, ["Tri-X"]); // what has run out is left out
}

#[tokio::test]
async fn a_spool_is_added_and_changed() {
    let claude = Claude::writer().await;
    let new = json!({ "label": "Bulk 1", "film": "Tri-X", "length_mm": 30_480, "cost_pence": 5000,
                      "supplier": "Shop", "bought_on": "2026-04-01", "used_before_mm": 480,
                      "notes": "n" });
    let spool = claude.ask("create_bulk_roll", new.clone()).await;
    let film = json!(spool["film"]["name"]);
    for (key, sent) in new.as_object().unwrap() {
        let read = if key == "film" { &film } else { &spool[key] };
        assert_eq!(read, sent, "{key}");
    }
    let change = json!({ "label": "Bulk A", "length_mm": 30_000, "cost_pence": 1, "supplier": "x",
                         "bought_on": "2026-04-02", "used_before_mm": 0, "finished": true,
                         "notes": "y" });
    let mut sent = change.clone();
    sent["bulk_roll"] = json!("bulk 1");
    let edited = claude.ask("update_bulk_roll", sent).await;
    for (key, sent) in change.as_object().unwrap() {
        assert_eq!(&edited[key], sent, "{key}");
    }
    let nothing = claude.refusal("update_bulk_roll", json!({ "bulk_roll": "Bulk A" })).await;
    assert_eq!(nothing, "Nothing to change: pass at least one field.");
}

#[tokio::test]
async fn a_reference_time_is_added_and_changed() {
    let claude = Claude::writer().await;
    let new = json!({ "film": "Tri-X", "ei": 1600, "developer": "HC-110", "minutes": 14,
                      "notes": "chart" });
    let added = claude.ask("add_dev_time_ref", new).await;
    assert_eq!((&added["minutes"], &added["notes"]), (&json!(14.0), &json!("chart")));
    let edited = json!({ "ref_id": added["id"], "minutes": 15 });
    let edited = claude.ask("update_dev_time_ref", edited).await;
    assert_eq!((&edited["minutes"], &edited["notes"]), (&json!(15.0), &json!("chart")));
    let edited = json!({ "ref_id": added["id"], "notes": "20C" });
    let edited = claude.ask("update_dev_time_ref", edited).await;
    assert_eq!((&edited["minutes"], &edited["notes"]), (&json!(15.0), &json!("20C")));
    let nothing = claude.refusal("update_dev_time_ref", json!({ "ref_id": added["id"] })).await;
    assert_eq!(nothing, "Nothing to change: pass minutes or notes.");
}

#[tokio::test]
async fn an_item_is_added_with_the_fields_of_its_kind() {
    let claude = Claude::writer().await;
    let film = json!({ "kind": "films", "name": "Ektar", "film_type": "colour", "box_iso": 100 });
    let film = claude.ask("add_reference_item", film).await;
    assert_eq!((&film["type"], &film["box_iso"]), (&json!("colour"), &json!(100)));
    let half = json!({ "kind": "films", "name": "Ektachrome", "film_type": "slide" });
    let refusal = claude.refusal("add_reference_item", half).await;
    assert_eq!(refusal, "A film needs film_type (bw, colour, slide) and box_iso.");

    let camera = json!({ "kind": "cameras", "name": "Rolleiflex", "fixed_lens": true,
                         "mount": "none", "notes": "n" });
    let camera = claude.ask("add_reference_item", camera).await;
    assert_eq!((&camera["fixed_lens"], &camera["status"]), (&json!(true), &json!("owned")));
    assert_eq!([&camera["mount"], &camera["notes"]], ["none", "n"]);

    let lens = json!({ "kind": "lenses", "name": "80-200", "mount": "F", "notes": "n",
                       "focal_min_mm": 80, "focal_max_mm": 200, "max_aperture": 2.8 });
    let lens = claude.ask("add_reference_item", lens).await;
    let read = ["focal_min_mm", "focal_max_mm", "max_aperture", "mount", "notes"].map(|k| &lens[k]);
    assert_eq!(read, [&json!(80), &json!(200), &json!(2.8), &json!("F"), &json!("n")]);

    for (kind, name) in [("developers", "D-76"), ("filters", "Red"), ("formats", "4x5")] {
        let added = claude.ask("add_reference_item", json!({ "kind": kind, "name": name })).await;
        assert_eq!(added["name"], name);
        let listed = claude.log.get(&format!("/api/{kind}")).await.json();
        assert!(listed.as_array().unwrap().contains(&added), "{listed}");
    }
}

#[tokio::test]
async fn gear_is_sold_and_found_again() {
    let claude = Claude::writer().await;
    let gear = |changes: Value| {
        let mut all = json!({ "kind": "lenses", "item": "50mm" });
        merge(&mut all, changes);
        all
    };
    let new = json!({ "status": "sold", "notes": "eBay", "mount": "F", "name": "50mm f/1.8",
                      "focal_min_mm": 50, "focal_max_mm": 60, "max_aperture": 1.8 });
    let sold = claude.ask("update_gear", gear(new.clone())).await;
    for (key, sent) in new.as_object().unwrap() {
        assert_eq!(&sold[key], sent, "{key}");
    }
    assert!(sold["archived_at"].is_string());
    let back = json!({ "item": "50mm f/1.8", "status": "owned" });
    assert_eq!(claude.ask("update_gear", gear(back)).await["archived_at"], json!(null));

    let camera = |changes: Value| {
        let mut all = json!({ "kind": "cameras", "item": "FM2" });
        merge(&mut all, changes);
        all
    };
    let new = json!({ "status": "broken", "notes": "shutter", "mount": "F", "name": "FM2n" });
    let broken = claude.ask("update_gear", camera(new.clone())).await;
    for (key, sent) in new.as_object().unwrap() {
        assert_eq!(&broken[key], sent, "{key}");
    }
    let wrong = camera(json!({ "item": "XA", "max_aperture": 2.8 }));
    let refusal = claude.refusal("update_gear", wrong).await;
    assert_eq!(refusal, "Focal length and aperture apply to lenses only.");
    let refusal = claude.refusal("update_gear", camera(json!({ "item": "XA" }))).await;
    assert_eq!(refusal, "Nothing to change: pass at least one field.");
}
