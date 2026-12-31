//! Headers sent with every response, unless the response set its own.

use axum::{
    extract::State,
    http::{HeaderName, HeaderValue, header},
    response::Response,
};

pub const APP_CSP: &str = "default-src 'self'; img-src 'self' data:; \
    object-src 'none'; base-uri 'none'; frame-ancestors 'none'";
/// For the pages the server writes itself.
pub const INLINE_STYLE_CSP: &str = "default-src 'none'; style-src 'unsafe-inline'; \
    object-src 'none'; base-uri 'none'; frame-ancestors 'none'";

const HEADERS: [(HeaderName, &str); 3] = [
    (header::CONTENT_SECURITY_POLICY, APP_CSP),
    (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
    (header::REFERRER_POLICY, "same-origin"),
];

/// Use with `map_response_with_state`; the state says whether the app is on HTTPS.
pub async fn headers(State(https): State<bool>, mut response: Response) -> Response {
    let hsts = https.then_some((header::STRICT_TRANSPORT_SECURITY, "max-age=31536000"));
    for (name, value) in HEADERS.into_iter().chain(hsts) {
        response.headers_mut().entry(name).or_insert(HeaderValue::from_static(value));
    }
    response
}
