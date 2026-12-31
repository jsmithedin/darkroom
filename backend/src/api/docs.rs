//! The API's description of itself, for signed-in people and for tokens: it lists every address.
//!
//! It is put together from the notes that `route` takes of each handler's types.

use std::sync::LazyLock;

use axum::{
    Json,
    http::{Method, header},
    response::{Html, IntoResponse, Response},
};
use base64::{Engine, prelude::BASE64_STANDARD};
use schemars::{SchemaGenerator, generate::SchemaSettings};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::route::{Api, Need, Route};
use crate::{auth::caller::Reader, auth::sessions, error::Result};

const TAG: &str = "docs";
const LOCKED: &str = "object-src 'none'; base-uri 'none'; frame-ancestors 'none'";

pub fn routes(api: Api) -> Api {
    api.tag(TAG)
        .get("/api/openapi.json", "This description", openapi)
        .get("/api/docs", "The API, to read and try out", swagger)
        .get("/api/redoc", "The API, to read", redoc)
}

async fn openapi(Reader(_): Reader) -> Result<Json<&'static Value>> {
    static DOCUMENT: LazyLock<Value> = LazyLock::new(document);
    Ok(Json(&DOCUMENT))
}

/// A viewer's file at one exact version. The browser refuses it if its content is not what it was
/// when the version was chosen, so whoever runs the CDN cannot change what these pages do.
struct Remote {
    url: &'static str,
    hash: &'static str,
}

const SWAGGER_JS: Remote = Remote {
    url: "https://cdn.jsdelivr.net/npm/swagger-ui-dist@5.36.0/swagger-ui-bundle.js",
    hash: "sha384-fUpRgC19yPykTqzdrUbdAg8NTiu16NEKf9U12J+IJWCg8/1mEI8f2+PEIz60Wyd+",
};
const SWAGGER_CSS: Remote = Remote {
    url: "https://cdn.jsdelivr.net/npm/swagger-ui-dist@5.36.0/swagger-ui.css",
    hash: "sha384-z/AtSaOHGn5MJ5auAHXUypohywlIWLBZo1jeGmhdpVIbCnFhxAH92cwdV41oyINc",
};
const REDOC_JS: Remote = Remote {
    url: "https://cdn.jsdelivr.net/npm/redoc@2.5.4/bundles/redoc.standalone.js",
    hash: "sha384-w447zOpYfw/1Tv/5AK9NfHTlQIqE3RVR6KY62jCyy9zNDgO64cMwGGP1Fj0zJVf5",
};

impl Remote {
    fn script(&self) -> String {
        let Self { url, hash } = self;
        format!(r#"<script src="{url}" integrity="{hash}" crossorigin="anonymous"></script>"#)
    }

    fn style(&self) -> String {
        let Self { url, hash } = self;
        format!(
            r#"<link rel="stylesheet" href="{url}" integrity="{hash}" crossorigin="anonymous">"#
        )
    }
}

async fn swagger(Reader(_): Reader) -> Result<Response> {
    const START: &str = "SwaggerUIBundle({ url: '/api/openapi.json', dom_id: '#api' });";
    let start = BASE64_STANDARD.encode(Sha256::digest(START));
    let policy = format!(
        "default-src 'self'; script-src {} 'sha256-{start}'; style-src {} 'unsafe-inline'; \
         img-src 'self' data:; {LOCKED}",
        SWAGGER_JS.url, SWAGGER_CSS.url
    );
    let (style, script) = (SWAGGER_CSS.style(), SWAGGER_JS.script());
    let body = format!(r#"{style}<div id="api"></div>{script}<script>{START}</script>"#);
    Ok(page(&policy, &body))
}

async fn redoc(Reader(_): Reader) -> Result<Response> {
    let policy = format!(
        "default-src 'self'; script-src {}; style-src 'unsafe-inline'; worker-src blob:; \
         img-src 'self' data:; {LOCKED}",
        REDOC_JS.url
    );
    let body = format!(r#"<redoc spec-url="/api/openapi.json"></redoc>{}"#, REDOC_JS.script());
    Ok(page(&policy, &body))
}

fn page(policy: &str, body: &str) -> Response {
    let html = format!(
        r#"<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width"><title>Darkroom API</title>{body}</html>"#
    );
    ([(header::CONTENT_SECURITY_POLICY, policy)], Html(html)).into_response()
}

fn document() -> Value {
    let settings = SchemaSettings::draft2020_12().with(|settings| {
        settings.meta_schema = None;
        settings.definitions_path = "/components/schemas".into();
    });
    let mut asked = settings.clone().with(|s| s.inline_subschemas = true).into_generator();
    let mut answered = settings.for_serialize().into_generator();
    let mut paths = Map::new();
    for route in super::routes().routes.iter().filter(|route| route.tag != TAG) {
        let methods = paths.entry(route.path).or_insert_with(|| json!({}));
        if let Value::Object(methods) = methods {
            let method = route.method.as_str().to_ascii_lowercase();
            methods.insert(method, operation(route, &mut asked, &mut answered));
        }
    }
    json!({
        "openapi": "3.1.0",
        "info": {
            "title": "Darkroom",
            "version": env!("CARGO_PKG_VERSION"),
            "description": "Money is in whole pence and lengths are in whole millimetres.",
        },
        "paths": paths,
        "components": {
            "schemas": answered.take_definitions(true),
            "responses": { "Refused": refused() },
            "securitySchemes": schemes(),
        },
    })
}

fn operation(route: &Route, asked: &mut SchemaGenerator, answered: &mut SchemaGenerator) -> Value {
    let mut operation = json!({
        "tags": [route.tag],
        "summary": route.summary,
        "operationId": id(route),
        "parameters": parameters(route, asked),
        "security": security(route),
        "responses": answers(route, answered),
    });
    if let (Some(body), Value::Object(fields)) = (route.body, &mut operation) {
        let media =
            if route.form { "application/x-www-form-urlencoded" } else { "application/json" };
        let content = json!({ media: { "schema": body(asked) } });
        fields.insert("requestBody".into(), json!({ "required": true, "content": content }));
    }
    operation
}

/// `GET /api/rolls/{roll_id}` is `get_api_rolls_roll_id`.
fn id(route: &Route) -> String {
    let name = format!("{} {}", route.method, route.path).to_ascii_lowercase();
    let words = name.split(|c: char| !c.is_ascii_alphanumeric()).filter(|word| !word.is_empty());
    words.collect::<Vec<_>>().join("_")
}

fn parameters(route: &Route, asked: &mut SchemaGenerator) -> Vec<Value> {
    let names = route.path.split('/').filter_map(|part| part.strip_prefix('{')?.strip_suffix('}'));
    let in_path = names.map(|name| {
        let schema = if route.id {
            json!({ "type": "string", "format": "uuid" })
        } else {
            json!({ "type": "string" })
        };
        json!({ "name": name, "in": "path", "required": true, "schema": schema })
    });
    let query = route.query.map(|query| query(asked).to_value()).unwrap_or_default();
    let field = |name| query.get(name).cloned().unwrap_or_default();
    let (required, properties) = (field("required"), field("properties"));
    let is_required = |name: &str| {
        required.as_array().is_some_and(|required| required.iter().any(|one| one == name))
    };
    let in_query = properties.as_object().into_iter().flatten().map(|(name, schema)| {
        json!({ "name": name, "in": "query", "required": is_required(name), "schema": schema })
    });
    in_path.chain(in_query).collect()
}

/// A list of ways in, each a set of things to send.
fn security(route: &Route) -> Value {
    let token = |scope| json!({ "token": [scope] });
    let page = if route.method == Method::GET {
        json!({ "session": [] })
    } else {
        json!({ "session": [], "csrf": [] })
    };
    match route.need {
        Need::Anyone => json!([]),
        Need::Read => json!([page, token("films:read")]),
        Need::Write => json!([page, token("films:write")]),
        Need::Browser => json!([page]),
    }
}

fn schemes() -> Value {
    json!({
        "session": { "type": "apiKey", "in": "cookie", "name": sessions::COOKIE },
        "csrf": {
            "type": "apiKey", "in": "header", "name": "X-CSRF-Token",
            "description": "From `/api/me`. The request must also come from Darkroom's own pages.",
        },
        "token": {
            "type": "http", "scheme": "bearer",
            "description": "A personal access token, made on the Settings screen.",
        },
    })
}

fn answers(route: &Route, answered: &mut SchemaGenerator) -> Value {
    let Some(status) = route.status else {
        return json!({ "default": { "description": "A page, a redirect or a standard's answer" } });
    };
    let mut answer = json!({ "description": status.canonical_reason().unwrap_or_default() });
    if let (Some(schema), Value::Object(fields)) = (route.answer, &mut answer) {
        let content = json!({ route.media: { "schema": schema(answered) } });
        fields.insert("content".into(), content);
    }
    let refused = json!({ "$ref": "#/components/responses/Refused" });
    json!({ status.as_str(): answer, "4XX": refused })
}

fn refused() -> Value {
    json!({
        "description": "Refused, with the reason",
        "content": { "application/json": { "schema": {
            "type": "object",
            "required": ["detail"],
            "properties": {
                "detail": {
                    "description": "The reason, or for a 422 a list of what is wrong and where.",
                    "type": ["string", "array"],
                },
                "code": {
                    "description": "Set when the app can offer a way out, with fields for it.",
                    "enum": ["insufficient_stock", "stock_changed"],
                },
            },
        } } },
    })
}
