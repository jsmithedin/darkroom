//! Everything a request can be refused with. REST answers with the status and body below; an MCP
//! tool answers with the same text.

use axum::{
    Json,
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Serialize;
use serde_json::json;
use sqlx::error::DatabaseError;
use uuid::Uuid;

pub type Result<T, E = AppError> = std::result::Result<T, E>;

/// One thing wrong with a request, in the shape the frontend reads.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct FieldError {
    pub loc: Vec<String>,
    pub msg: String,
    #[serde(rename = "type")]
    pub kind: &'static str,
}

/// Stock that would have gone below zero, with enough detail for the app to offer a recount.
#[derive(Debug, Clone, Serialize)]
pub struct Shortfall {
    pub film_id: Uuid,
    pub format_id: Uuid,
    pub film: String,
    pub format: String,
    pub available: i64,
}

/// A row whose stock moved between being reviewed and being applied.
#[derive(Debug, Clone, Serialize)]
pub struct ChangedRow {
    pub film_id: Uuid,
    pub format_id: Uuid,
    pub film: String,
    pub format: String,
    pub expected: i64,
    pub current: i64,
}

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("Not authenticated")]
    Unauthenticated,
    #[error("Insufficient scope: requires {0}")]
    Scope(&'static str),
    #[error("{0}")]
    Forbidden(String),
    #[error("{0}")]
    NotFound(String),
    #[error("{0}")]
    Conflict(String),
    #[error("{message}")]
    InsufficientStock { message: String, shortfall: Box<Shortfall> },
    #[error("{message}")]
    StockChanged { message: String, rows: Vec<ChangedRow> },
    /// The request itself is malformed.
    #[error("{}", .0.iter().map(|e| format!("{}: {}", e.loc.join("."), e.msg)).collect::<Vec<_>>().join("; "))]
    Invalid(Vec<FieldError>),
    /// Well formed, but a rule says no.
    #[error("{0}")]
    Rejected(String),
    #[error("Internal Server Error")]
    Internal(#[source] Box<dyn std::error::Error + Send + Sync>),
}

impl AppError {
    pub fn internal(cause: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> Self {
        Self::Internal(cause.into())
    }

    /// One problem with one field.
    pub fn field(loc: &[&str], msg: impl Into<String>) -> Self {
        Self::Invalid(vec![FieldError {
            loc: loc.iter().map(|&part| part.to_owned()).collect(),
            msg: msg.into(),
            kind: "value_error",
        }])
    }
}

impl AppError {
    /// A 409 if the write failed because something must be unique.
    pub fn conflict_if_taken(error: sqlx::Error, message: impl FnOnce() -> String) -> Self {
        let taken = error.as_database_error().is_some_and(DatabaseError::is_unique_violation);
        if taken { Self::Conflict(message()) } else { error.into() }
    }
}

impl From<sqlx::Error> for AppError {
    fn from(error: sqlx::Error) -> Self {
        Self::internal(error)
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let detail = self.to_string();
        let plain = |status| (status, Json(json!({ "detail": detail }))).into_response();
        let challenge = |mut response: Response, value: &str| {
            if let Ok(value) = HeaderValue::from_str(value) {
                response.headers_mut().insert(header::WWW_AUTHENTICATE, value);
            }
            response
        };
        match self {
            Self::Unauthenticated => challenge(plain(StatusCode::UNAUTHORIZED), "Bearer"),
            Self::Scope(scope) => challenge(
                plain(StatusCode::FORBIDDEN),
                &format!(r#"Bearer error="insufficient_scope", scope="{scope}""#),
            ),
            Self::Forbidden(_) => plain(StatusCode::FORBIDDEN),
            Self::NotFound(_) => plain(StatusCode::NOT_FOUND),
            Self::Conflict(_) => plain(StatusCode::CONFLICT),
            Self::Rejected(_) => plain(StatusCode::UNPROCESSABLE_ENTITY),
            Self::InsufficientStock { shortfall: s, .. } => {
                let body = json!({
                    "detail": detail, "code": "insufficient_stock",
                    "film_id": s.film_id, "format_id": s.format_id,
                    "film": s.film, "format": s.format, "available": s.available,
                });
                (StatusCode::CONFLICT, Json(body)).into_response()
            }
            Self::StockChanged { rows, .. } => {
                let body = json!({ "detail": detail, "code": "stock_changed", "rows": rows });
                (StatusCode::CONFLICT, Json(body)).into_response()
            }
            Self::Invalid(errors) => {
                (StatusCode::UNPROCESSABLE_ENTITY, Json(json!({ "detail": errors })))
                    .into_response()
            }
            Self::Internal(cause) => {
                tracing::error!(error = ?cause, "request failed");
                (StatusCode::INTERNAL_SERVER_ERROR, "Internal Server Error").into_response()
            }
        }
    }
}
