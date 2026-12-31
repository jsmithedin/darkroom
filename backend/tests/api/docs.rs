//! The API's description of itself.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use crate::support::{TestApp, Who};

const METHODS: [&str; 4] = ["get", "post", "patch", "delete"];

async fn document() -> Value {
    let app = TestApp::new().await;
    let reply = app.get(&app.token("films:read").await, "/api/openapi.json").await;
    assert_eq!((reply.status, reply.header("content-type")), (200, "application/json"));
    reply.json()
}

fn operations(document: &Value) -> impl Iterator<Item = (String, &Value)> {
    document["paths"].as_object().unwrap().iter().flat_map(|(path, item)| {
        METHODS.iter().filter_map(move |method| {
            Some((format!("{} {path}", method.to_uppercase()), item.get(method)?))
        })
    })
}

/// Every value stored under `key`, however deep.
fn all<'a>(value: &'a Value, key: &str, found: &mut Vec<&'a Value>) {
    match value {
        Value::Object(fields) => {
            found.extend(fields.get(key));
            fields.values().for_each(|field| all(field, key, found));
        }
        Value::Array(items) => items.iter().for_each(|item| all(item, key, found)),
        _ => {}
    }
}

#[tokio::test]
async fn openapi_lists_every_route() {
    let document = document().await;
    let listed: BTreeSet<String> = operations(&document).map(|(name, _)| name).collect();
    // The docs describe the API, not themselves.
    let themselves = ["/api/openapi.json", "/api/docs", "/api/redoc"];
    let routes = include_str!("routes.txt").lines().map(|line| line.rsplit_once(' ').unwrap().0);
    let routes: BTreeSet<String> = routes
        .filter(|route| !themselves.iter().any(|docs| route.ends_with(docs)))
        .map(str::to_owned)
        .collect();
    assert_eq!(listed, routes);
}

#[tokio::test]
async fn every_operation_is_described_in_full() {
    let document = document().await;
    assert_eq!(
        (&document["openapi"], &document["info"]["title"]),
        (&json!("3.1.0"), &json!("Darkroom"))
    );
    let mut ids = BTreeSet::new();
    for (name, operation) in operations(&document) {
        assert!(operation["summary"].as_str().is_some_and(|text| !text.is_empty()), "{name}");
        assert!(ids.insert(operation["operationId"].as_str().unwrap()), "{name}");
        let in_path: BTreeSet<&str> =
            name.split('/').filter_map(|part| part.strip_prefix('{')?.strip_suffix('}')).collect();
        let parameters = operation["parameters"].as_array().into_iter().flatten();
        let described: BTreeSet<&str> = parameters
            .filter(|parameter| parameter["in"] == "path" && parameter["required"] == true)
            .map(|parameter| parameter["name"].as_str().unwrap())
            .collect();
        assert_eq!(described, in_path, "{name}");
    }
    let mut references = Vec::new();
    all(&document, "$ref", &mut references);
    assert!(references.len() > 50);
    for reference in references {
        let pointer = reference.as_str().unwrap().strip_prefix('#').unwrap();
        assert!(document.pointer(pointer).is_some(), "{reference}");
    }
}

#[tokio::test]
async fn a_route_says_what_it_takes_and_answers() {
    let document = document().await;
    let paths = &document["paths"];

    let create = &paths["/api/rolls"]["post"];
    let body = &create["requestBody"]["content"]["application/json"]["schema"];
    assert_eq!(create["requestBody"]["required"], true);
    assert_eq!(body["properties"]["film_id"], json!({ "type": "string", "format": "uuid" }));
    let answer = &create["responses"]["201"]["content"]["application/json"]["schema"]["$ref"];
    let roll = document.pointer(answer.as_str().unwrap().strip_prefix('#').unwrap()).unwrap();
    assert_eq!(roll["properties"]["ei"]["type"], "number");
    assert!(create["responses"]["4XX"].is_object());

    let list = &paths["/api/rolls"]["get"];
    let parameter = |name: &str| {
        list["parameters"].as_array().unwrap().iter().find(|one| one["name"] == name).unwrap()
    };
    let limit = parameter("limit");
    assert_eq!((&limit["in"], &limit["required"]), (&json!("query"), &json!(false)));
    assert_eq!(
        (&limit["schema"]["minimum"], &limit["schema"]["maximum"]),
        (&json!(1), &json!(200))
    );

    let one = &paths["/api/rolls/{roll_id}"]["delete"];
    assert_eq!(one["parameters"][0]["schema"], json!({ "type": "string", "format": "uuid" }));
    assert!(one["responses"]["204"].get("content").is_none());
    let app = &paths["/api/connections/{client_id}"]["delete"];
    assert_eq!(app["parameters"][0]["schema"], json!({ "type": "string" }));

    let form = &paths["/oauth/token"]["post"]["requestBody"]["content"];
    assert!(form["application/x-www-form-urlencoded"]["schema"]["properties"].is_object());
}

#[tokio::test]
async fn a_route_says_who_may_call_it() {
    let document = document().await;
    let needs = |path: &str, method: &str| document["paths"][path][method]["security"].clone();
    let token = |scope| json!({ "token": [scope] });
    assert_eq!(needs("/api/health", "get"), json!([]));
    assert_eq!(needs("/api/rolls", "get"), json!([{ "session": [] }, token("films:read")]));
    let page = json!({ "session": [], "csrf": [] });
    assert_eq!(needs("/api/rolls", "post"), json!([page.clone(), token("films:write")]));
    assert_eq!(needs("/api/rolls/{roll_id}", "delete"), json!([page]));
    let mut schemes: Vec<_> =
        document["components"]["securitySchemes"].as_object().unwrap().keys().collect();
    schemes.sort();
    assert_eq!(schemes, ["csrf", "session", "token"]);
}

#[tokio::test]
async fn downloads_are_declared_as_csv() {
    let document = document().await;
    let answers = &document["paths"]["/api/export/{file}"]["get"]["responses"]["200"]["content"];
    assert_eq!(answers, &json!({ "text/csv": { "schema": { "type": "string" } } }));
}

#[tokio::test]
async fn the_pages_run_only_the_exact_viewers_we_checked() {
    let app = TestApp::new().await;
    let browser = app.browser().await;
    for (path, files) in [("/api/docs", 2), ("/api/redoc", 1)] {
        let reply = app.get(&browser, path).await;
        assert_eq!((reply.status, reply.header("content-type")), (200, "text/html; charset=utf-8"));
        assert!(reply.text.contains("/api/openapi.json"), "{path}");
        assert_eq!(reply.text.matches("https://").count(), files, "{path}");
        assert_eq!(reply.text.matches("integrity=\"sha384-").count(), files, "{path}");
        assert_eq!(reply.text.matches("crossorigin=\"anonymous\"").count(), files, "{path}");
        let policy = reply.header("content-security-policy");
        assert!(policy.contains("frame-ancestors 'none'"), "{path}");
        let scripts = policy.split("; ").find(|rule| rule.starts_with("script-src ")).unwrap();
        assert!(!scripts.contains("unsafe"), "{path}");
        for source in scripts.split(' ').filter(|source| source.starts_with("https://")) {
            assert!(source.matches('/').count() > 3 && source.contains('@'), "{path}: {source}");
            assert!(reply.text.contains(source), "{path}: {source}");
        }
    }
}

/// The usual addresses for such pages, which anyone could open.
#[tokio::test]
async fn nobody_else_can_read_the_docs() {
    let app = TestApp::new().await;
    for path in ["/openapi.json", "/docs", "/redoc"] {
        assert_eq!(app.get(&Who::new(), path).await.status, 404, "{path}");
    }
    for path in ["/api/openapi.json", "/api/docs", "/api/redoc"] {
        let reply = app.get(&Who::new(), path).await;
        assert_eq!((reply.status, reply.text.contains("/api/rolls")), (401, false), "{path}");
    }
}

/// The date fields of a body, each with the `kind` of the body that has it, if it has kinds.
fn dates<'a>(schema: &'a Value, found: &mut Vec<(&'a Value, &'a String)>) {
    for (name, field) in schema["properties"].as_object().into_iter().flatten() {
        if field["format"] == "date" {
            found.push((&schema["properties"]["kind"]["const"], name));
        }
    }
    schema["oneOf"].as_array().into_iter().flatten().for_each(|one| dates(one, found));
}

#[tokio::test]
async fn a_date_is_refused_unless_written_in_full() {
    let app = TestApp::new().await;
    let writer = app.token("films:write").await;
    let document = app.get(&writer, "/api/openapi.json").await.json();
    let mut tried = 0;
    for (name, operation) in operations(&document) {
        let (method, path) = name.split_once(' ').unwrap();
        let path = path
            .split('/')
            .map(|part| if part.starts_with('{') { crate::rolls::NOWHERE } else { part })
            .collect::<Vec<_>>()
            .join("/");
        for parameter in operation["parameters"].as_array().into_iter().flatten() {
            if parameter["in"] == "query" && parameter["schema"]["format"] == "date" {
                let name = parameter["name"].as_str().unwrap();
                let reply = app.get(&writer, &format!("{path}?{name}=05-01-26")).await;
                assert_eq!(reply.status, 422, "{path} {name}");
                assert!(reply.json().to_string().contains("YYYY-MM-DD"), "{path} {name}");
                tried += 1;
            }
        }
        let mut found = Vec::new();
        dates(&operation["requestBody"]["content"]["application/json"]["schema"], &mut found);
        for (kind, field) in found {
            let mut body = json!({ field: "05-01-26" });
            if !kind.is_null() {
                body["kind"] = kind.clone();
            }
            let reply = app.call(&writer, method, &path, &body.to_string()).await;
            assert_eq!(reply.status, 422, "{name} {body}");
            assert!(reply.json().to_string().contains("YYYY-MM-DD"), "{name} {body}");
            tried += 1;
        }
    }
    assert_eq!(tried, 18, "every date in the API");
}
