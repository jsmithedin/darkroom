//! The few pages the server writes itself, outside the web app.

use std::borrow::Cow;

use axum::{
    http::{StatusCode, header},
    response::{Html, IntoResponse, Response},
};

use crate::security;

/// A plain page around `main`, which is already HTML.
#[must_use]
pub fn page(status: StatusCode, main: &str) -> Response {
    let html = format!(
        "<!doctype html><meta charset=utf-8><meta name=viewport content='width=device-width'>\
         <title>Darkroom</title>\
         <main style='font-family:system-ui;max-width:30rem;margin:3rem auto;padding:0 1rem'>\
         {main}</main>"
    );
    send(status, html)
}

/// A page that is never cached and runs no script.
#[must_use]
pub fn send(status: StatusCode, html: String) -> Response {
    let headers = [
        (header::CACHE_CONTROL, "no-store"),
        (header::CONTENT_SECURITY_POLICY, security::INLINE_STYLE_CSP),
    ];
    (status, headers, Html(html)).into_response()
}

/// Makes text safe to put inside an element or a quoted attribute.
#[must_use]
pub fn escape(text: &str) -> Cow<'_, str> {
    if !text.contains(['&', '<', '>', '"', '\'']) {
        return text.into();
    }
    let mut safe = String::with_capacity(text.len() + 16);
    for c in text.chars() {
        match c {
            '&' => safe.push_str("&amp;"),
            '<' => safe.push_str("&lt;"),
            '>' => safe.push_str("&gt;"),
            '"' => safe.push_str("&quot;"),
            '\'' => safe.push_str("&#x27;"),
            _ => safe.push(c),
        }
    }
    safe.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_everything_that_could_end_the_text() {
        assert_eq!(escape("Film Assistant"), "Film Assistant");
        let safe = "&lt;a href=&quot;x&quot; b=&#x27;y&#x27;&gt;&amp;amp;é";
        assert_eq!(escape("<a href=\"x\" b='y'>&amp;é"), safe);
    }
}
