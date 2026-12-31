//! JSON bodies, query strings and ids, refused with a 422 that names the field.

use std::future::ready;

use axum::{
    body::Bytes,
    extract::{FromRequest, FromRequestParts, RawPathParams, Request},
    http::request::Parts,
    response::{IntoResponse, Response},
};
use serde::de::DeserializeOwned;
use serde_json::Value;
use uuid::Uuid;

use crate::error::{AppError, FieldError};

/// Rules about several fields together, checked after each has been read.
pub trait Check {
    fn check(&self) -> Result<(), String> {
        Ok(())
    }
}

/// A JSON body.
#[derive(Debug)]
pub struct Body<T>(pub T);

/// The fields of an HTML form.
#[derive(Debug)]
pub struct Form<T>(pub T);

/// The id in the path.
#[derive(Debug)]
pub struct Id(pub Uuid);

/// The query string.
#[derive(Debug)]
pub struct Query<T>(pub T);

impl<S: Send + Sync, T: DeserializeOwned + Check> FromRequest<S> for Body<T> {
    type Rejection = Response;

    async fn from_request(request: Request, state: &S) -> Result<Self, Self::Rejection> {
        let bytes =
            Bytes::from_request(request, state).await.map_err(IntoResponse::into_response)?;
        let mut json = serde_json::Deserializer::from_slice(&bytes);
        let value: T = serde_path_to_error::deserialize(&mut json)
            .map_err(|e| refusal(&["body"], &e).into_response())?;
        json.end().map_err(|e| invalid(&["body"], &e.to_string()).into_response())?;
        value.check().map_err(|msg| invalid(&["body"], &msg).into_response())?;
        Ok(Self(value))
    }
}

impl<S: Send + Sync, T: DeserializeOwned> FromRequest<S> for Form<T> {
    type Rejection = Response;

    async fn from_request(request: Request, state: &S) -> Result<Self, Self::Rejection> {
        let bytes =
            Bytes::from_request(request, state).await.map_err(IntoResponse::into_response)?;
        let pairs = serde_urlencoded::Deserializer::new(url::form_urlencoded::parse(&bytes));
        let read = serde_path_to_error::deserialize(pairs).map(Self);
        read.map_err(|e| refusal(&["body"], &e).into_response())
    }
}

impl<S: Send + Sync> FromRequestParts<S> for Id {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let path =
            RawPathParams::from_request_parts(parts, state).await.map_err(AppError::internal)?;
        let (name, value) = path.iter().next().unwrap_or_default();
        let id = value.parse().map_err(|_| invalid(&["path", name], "Input should be a UUID"))?;
        Ok(Self(id))
    }
}

impl<S: Send + Sync, T: DeserializeOwned + Send> FromRequestParts<S> for Query<T> {
    type Rejection = AppError;

    fn from_request_parts(
        parts: &mut Parts,
        _: &S,
    ) -> impl Future<Output = Result<Self, Self::Rejection>> + Send {
        let query = parts.uri.query().unwrap_or_default().as_bytes();
        let pairs = serde_urlencoded::Deserializer::new(url::form_urlencoded::parse(query));
        let read = serde_path_to_error::deserialize(pairs).map(Self);
        ready(read.map_err(|e| refusal(&["query"], &e)))
    }
}

/// The arguments of an MCP tool.
pub fn arguments<T: DeserializeOwned>(sent: serde_json::Map<String, Value>) -> Result<T, AppError> {
    serde_path_to_error::deserialize(Value::Object(sent)).map_err(|e| refusal(&[], &e))
}

fn refusal<E: std::error::Error>(part: &[&str], error: &serde_path_to_error::Error<E>) -> AppError {
    let path: Vec<String> = error.path().iter().map(ToString::to_string).collect();
    let steps = path.iter().map(|step| step.trim_matches(['[', ']'])).filter(|step| *step != "?");
    let mut loc: Vec<&str> = part.iter().copied().chain(steps).collect();
    let message = error.inner().to_string();
    // serde_json adds " at line 1 column 9", which means nothing to someone filling in a form.
    let message = message.split(" at line ").next().unwrap_or_default();
    // The path ends where the field should have been, so its name is only in serde's message.
    if let Some(name) = message.strip_prefix("missing field `").and_then(|m| m.strip_suffix('`')) {
        loc.push(name);
        return invalid(&loc, "Field required");
    }
    invalid(&loc, message)
}

fn invalid(loc: &[&str], msg: &str) -> AppError {
    AppError::Invalid(vec![FieldError {
        loc: loc.iter().map(|&part| part.to_owned()).collect(),
        msg: msg.to_owned(),
        kind: "value_error",
    }])
}

#[cfg(test)]
mod tests {
    use axum::{Router, body::Body as HttpBody, http, routing};
    use http_body_util::BodyExt;
    use serde::Deserialize;
    use serde_json::json;
    use tower::ServiceExt;

    use super::*;
    use crate::domain::input::Int;

    #[derive(Debug, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Load {
        rolls: Int<1, 10>,
        #[serde(default)]
        counts: Vec<Int<0, 5>>,
    }

    impl Check for Load {
        fn check(&self) -> Result<(), String> {
            let odd = self.rolls.get() == 7 && self.counts.is_empty();
            if odd { Err("seven is not allowed".into()) } else { Ok(()) }
        }
    }

    async fn send(uri: &str, body: &str) -> (u16, Value) {
        let app = Router::new()
            .route("/", routing::post(async |Body(load): Body<Load>| load.rolls.get().to_string()))
            .route("/q", routing::post(async |Query(q): Query<Load>| q.rolls.get().to_string()))
            .route("/f", routing::post(async |Form(f): Form<Load>| f.rolls.get().to_string()));
        let request = http::Request::post(uri).body(HttpBody::from(body.to_owned())).unwrap();
        let response = app.oneshot(request).await.unwrap();
        let status = response.status().as_u16();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (status, serde_json::from_slice(&bytes).unwrap())
    }

    #[tokio::test]
    async fn a_refusal_names_the_field() {
        assert_eq!(send("/", r#"{"rolls": 3}"#).await, (200, json!(3)));
        let (status, body) = send("/", r#"{"rolls": 11}"#).await;
        let msg = "Input should be less than or equal to 10";
        let detail = json!([{"loc": ["body", "rolls"], "msg": msg, "type": "value_error"}]);
        assert_eq!((status, body), (422, json!({ "detail": detail })));
        let (_, body) = send("/", r#"{"rolls": 1, "counts": [1, 9]}"#).await;
        assert_eq!(body["detail"][0]["loc"], json!(["body", "counts", "1"]));
        assert_eq!(
            send("/", r#"{"rolls": 7}"#).await.1["detail"][0]["msg"],
            "seven is not allowed"
        );
    }

    #[tokio::test]
    async fn anything_else_is_a_422_too() {
        for bad in ["", "{", "[]", r#"{"rolls": 1} x"#, r#"{"rolls": 1, "extra": 2}"#, "{}"] {
            assert_eq!(send("/", bad).await.0, 422, "{bad}");
        }
    }

    #[tokio::test]
    async fn a_missing_field_is_named_too() {
        let missing = |part| json!({ "loc": [part, "rolls"], "msg": "Field required", "type": "value_error" });
        for (uri, body, part) in [("/", "{}", "body"), ("/f", "", "body"), ("/q", "", "query")] {
            assert_eq!(send(uri, body).await, (422, json!({ "detail": [missing(part)] })));
        }
        assert_eq!(send("/f", "rolls=5").await, (200, json!(5)));
    }

    #[tokio::test]
    async fn query_strings_are_read_the_same_way() {
        assert_eq!(send("/q?rolls=4", "").await, (200, json!(4)));
        let (status, body) = send("/q?rolls=x", "").await;
        assert_eq!((status, &body["detail"][0]["loc"][0]), (422, &json!("query")));
    }
}
