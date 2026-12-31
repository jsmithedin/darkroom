//! Who may call what.

use darkroom::api::{self, route::Need};
use serde_json::json;

use crate::support::{ORIGIN, TestApp, Who};

/// `METHOD path need`, a line each. A new route is added here by hand, as a second opinion.
const ROUTES: &str = include_str!("routes.txt");
/// The parts of the API that have been moved to Rust so far.
const MOVED: [&str; 23] = [
    "/api/audit-events",
    "/api/auth/",
    "/api/bulk-rolls",
    "/api/cameras",
    "/api/connections",
    "/api/developers",
    "/api/dev-time",
    "/api/export",
    "/api/films",
    "/api/filters",
    "/api/formats",
    "/api/health",
    "/api/inventory",
    "/api/lenses",
    "/api/loaded-rolls",
    "/api/me",
    "/api/rolls",
    "/api/settings",
    "/api/stats",
    "/api/stock",
    "/api/tokens",
    "/oauth/",
    "/.well-known/",
];

fn routes() -> impl Iterator<Item = [&'static str; 3]> {
    let lines = ROUTES.lines().map(|line| line.split(' ').collect::<Vec<_>>().try_into().unwrap());
    lines.filter(|[_, path, _]: &[&str; 3]| MOVED.iter().any(|moved| path.starts_with(moved)))
}

#[test]
fn every_route_needs_the_scope_it_had() {
    let name = |need| match need {
        Need::Anyone => "anyone",
        Need::Read => "read",
        Need::Write => "write",
        Need::Browser => "browser",
    };
    let ours = api::routes().routes;
    let mut ours: Vec<_> =
        ours.iter().map(|route| [route.method.as_str(), route.path, name(route.need)]).collect();
    let mut wanted: Vec<_> = routes().collect();
    ours.sort_unstable();
    wanted.sort_unstable();
    assert_eq!(ours, wanted);
}

#[tokio::test]
async fn every_route_checks_who_is_asking() {
    const OTHERS: [&str; 3] = [
        "Insufficient scope: requires films:read",
        "Insufficient scope: requires films:write",
        "This action needs a browser session",
    ];
    let app = TestApp::new().await;
    let nobody = Who::new();
    let (reader, writer) = (app.token("films:read").await, app.token("films:write").await);
    let no_scope = app.token("films:admin").await;
    for [method, path, need] in routes().filter(|[_, _, need]| *need != "anyone") {
        // Signing out ends the session, so each route gets a new one.
        let browser = app.browser().await;
        let id = "00000000-0000-0000-0000-000000000000";
        let url = path.split('/').map(|part| if part.starts_with('{') { id } else { part });
        let url = url.collect::<Vec<_>>().join("/");
        let try_as = async |who: &Who| {
            let reply = app.call(who, method, &url, "").await;
            let refusal = match reply.status {
                401 | 403 => reply.json()["detail"].as_str().unwrap().to_owned(),
                _ => String::new(),
            };
            (reply.status, refusal)
        };
        let context = format!("{method} {path}");
        let refused = |n: usize| (403, OTHERS[n].to_owned());

        assert_eq!(try_as(&nobody).await, (401, "Not authenticated".into()), "{context}");
        let (needs, reader_may, writer_may) = match need {
            "read" => (0, true, true),
            "write" => (1, false, true),
            _ => (2, false, false),
        };
        assert_eq!(try_as(&no_scope).await, refused(needs), "{context}");
        for (who, may) in [(&reader, reader_may), (&writer, writer_may)] {
            let expected = if may { String::new() } else { OTHERS[needs].to_owned() };
            assert_eq!(try_as(who).await.1, expected, "{context}");
        }
        if method != "GET" {
            let cookie = browser[0].clone();
            let forged = vec![cookie.clone(), browser[2].clone()];
            assert_eq!(try_as(&forged).await, (403, "Bad origin".into()), "{context}");
            let forged = vec![cookie, ("origin", ORIGIN.to_owned())];
            let refusal = (403, "Missing or invalid CSRF token".into());
            assert_eq!(try_as(&forged).await, refusal, "{context}");
        }
        assert_eq!(try_as(&browser).await.1, "", "{context}");
    }
}

#[tokio::test]
async fn another_sites_origin_or_a_wrong_csrf_token_is_refused() {
    let app = TestApp::new().await;
    let good = app.browser().await;
    let body = json!({ "name": "t", "scopes": ["films:read"] });
    for (header, value) in [(1, "https://evil.example"), (1, "null"), (2, "wrong"), (2, "")] {
        let mut forged = good.clone();
        value.clone_into(&mut forged[header].1);
        assert_eq!(app.post(&forged, "/api/tokens", body.clone()).await.status, 403, "{value}");
    }
    assert_eq!(app.post(&good, "/api/tokens", body).await.status, 201);
}

#[tokio::test]
async fn a_bad_authorization_header_never_falls_back_to_the_cookie() {
    let app = TestApp::new().await;
    let browser = app.browser().await;
    assert_eq!(app.get(&browser, "/api/audit-events").await.status, 200);
    let oauth = app.oauth_token("https://film.jamielab.uk/mcp").await;
    let oauth = format!("Bearer {oauth}"); // only good for /mcp
    for bad in ["Bearer drk_nope", "Bearer", "Basic abc", "Bearer xyz", "", &oauth] {
        let mut who = browser.clone();
        who.push(("authorization", bad.to_owned()));
        let reply = app.get(&who, "/api/audit-events").await;
        assert_eq!((reply.status, reply.header("www-authenticate")), (401, "Bearer"), "{bad}");
    }
}

#[tokio::test]
async fn every_response_carries_the_security_headers() {
    let app = TestApp::new().await;
    for path in ["/api/health", "/api/me", "/mcp", "/nothing"] {
        let reply = app.get(&Who::new(), path).await;
        let policy = reply.header("content-security-policy");
        assert!(policy.starts_with("default-src 'self'; img-src 'self' data:;"), "{path}");
        assert!(policy.contains("frame-ancestors 'none'") && !policy.contains("unsafe"), "{path}");
        assert_eq!(reply.header("x-content-type-options"), "nosniff", "{path}");
        assert_eq!(reply.header("referrer-policy"), "same-origin", "{path}");
        assert_eq!(reply.header("strict-transport-security"), "max-age=31536000", "{path}");
    }
}
