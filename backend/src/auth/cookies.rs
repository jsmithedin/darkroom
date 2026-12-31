//! Reading and writing the two cookies the app uses. Their values never need quoting.

use axum::http::{HeaderMap, header};
use chrono::TimeDelta;

/// The value of a cookie the browser sent.
#[must_use]
pub fn get<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|line| line.to_str().ok())
        .flat_map(|line| line.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find_map(|(key, value)| (key == name).then_some(value))
}

/// A `Set-Cookie` that scripts cannot read, sent back over HTTPS only.
#[must_use]
pub fn set(name: &str, value: &str, path: &str, lifetime: TimeDelta) -> String {
    let seconds = lifetime.num_seconds();
    format!("{name}={value}; HttpOnly; Max-Age={seconds}; Path={path}; SameSite=lax; Secure")
}

/// A `Set-Cookie` that makes the browser forget the cookie.
#[must_use]
pub fn forget(name: &str, path: &str) -> String {
    format!("{name}=; expires=Thu, 01 Jan 1970 00:00:00 GMT; Max-Age=0; Path={path}; SameSite=lax")
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderValue;

    use super::*;

    #[test]
    fn finds_a_cookie_among_others() {
        let mut headers = HeaderMap::new();
        headers.append(header::COOKIE, HeaderValue::from_static("a=1; darkroom=x=y; b=2"));
        headers.append(header::COOKIE, HeaderValue::from_static("c=3"));
        assert_eq!(get(&headers, "darkroom"), Some("x=y"));
        assert_eq!(get(&headers, "c"), Some("3"));
        assert_eq!(get(&headers, "room"), None);
    }
}
