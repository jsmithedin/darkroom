//! The built web app, and every address that nothing else answers.

use std::{fs, path::PathBuf};

use axum::{body::Body, http::Request};
use serde_json::json;
use uuid::Uuid;

use crate::support::{Reply, TestApp, Who, settings};

/// The app with a small built frontend, and a file beside it that must stay private.
struct Site {
    app: TestApp,
    folder: PathBuf,
}

impl Site {
    async fn new() -> Self {
        let folder = std::env::temp_dir().join(format!("darkroom-{}", Uuid::new_v4()));
        let dist = folder.join("dist");
        for (file, text) in [
            ("private.txt", "private"),
            ("dist/index.html", "<title>Darkroom</title>"),
            ("dist/manifest.webmanifest", "{}"),
            ("dist/icons/icon.svg", "<svg/>"),
            ("dist/assets/app-1a2b.js", "start()"),
            ("dist/assets/app-1a2b.css", "a{}"),
            ("dist/assets/font-1a2b.woff2", "font"),
            ("dist/assets/odd.xyz", "?"),
        ] {
            let path = folder.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        for link in ["link.txt", "assets/link.txt"] {
            std::os::unix::fs::symlink(folder.join("private.txt"), dist.join(link)).unwrap();
        }
        let mut settings = settings();
        settings.frontend_dist = dist.to_str().unwrap().to_owned();
        Self { app: TestApp::with(settings).await, folder }
    }

    async fn get(&self, path: &str) -> Reply {
        self.app.get(&Who::new(), path).await
    }

    async fn if_changed(&self, path: &str, known: &str) -> Reply {
        let request = Request::get(path).header("if-none-match", known);
        self.app.send(request.body(Body::empty()).unwrap()).await
    }
}

impl Drop for Site {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

#[tokio::test]
async fn every_screen_of_the_app_opens_it() {
    let site = Site::new().await;
    for path in ["/", "/index.html", "/rolls", "/stock/deep/link?tab=past", "/icons", "/apis"] {
        let reply = site.get(path).await;
        assert_eq!((reply.status, reply.text.as_str()), (200, "<title>Darkroom</title>"), "{path}");
        assert_eq!(reply.header("content-type"), "text/html; charset=utf-8", "{path}");
        assert_eq!(reply.header("cache-control"), "no-cache", "{path}");
    }
}

#[tokio::test]
async fn files_have_their_type_and_only_the_hashed_ones_are_kept() {
    const YEAR: &str = "public, max-age=31536000, immutable";
    let site = Site::new().await;
    for (path, text, kind, keep) in [
        ("/assets/app-1a2b.js", "start()", "text/javascript; charset=utf-8", YEAR),
        ("/assets/app-1a2b.css", "a{}", "text/css; charset=utf-8", YEAR),
        ("/assets/font-1a2b.woff2", "font", "font/woff2", YEAR),
        ("/assets/odd.xyz", "?", "application/octet-stream", YEAR),
        ("/manifest.webmanifest", "{}", "application/manifest+json", "no-cache"),
        ("/icons/icon.svg", "<svg/>", "image/svg+xml", "no-cache"),
    ] {
        let reply = site.get(path).await;
        assert_eq!((reply.status, reply.text.as_str()), (200, text), "{path}");
        assert_eq!(reply.header("content-type"), kind, "{path}");
        assert_eq!(reply.header("cache-control"), keep, "{path}");
    }
}

#[tokio::test]
async fn head_answers_like_get_without_the_body() {
    let site = Site::new().await;
    for path in ["/", "/assets/app-1a2b.js", "/assets/gone.js"] {
        let (get, head) =
            (site.get(path).await, site.app.call(&Who::new(), "HEAD", path, "").await);
        assert_eq!((head.status, head.text.as_str()), (get.status, ""), "{path}");
        assert_eq!(head.header("content-length"), get.text.len().to_string(), "{path}");
        assert_eq!(head.header("etag"), get.header("etag"), "{path}");
    }
}

/// An old page asking for a file from an earlier build must not be given the start page as script.
#[tokio::test]
async fn what_does_not_exist_is_a_404() {
    let site = Site::new().await;
    let long = format!("/{}", "a".repeat(5000));
    for (method, path) in [
        ("GET", "/assets/app-0000.js"),
        ("GET", "/assets"),
        ("GET", "/api"),
        ("GET", "/api/nothing"),
        ("GET", "/oauth/nothing"),
        ("GET", "/mcp/nothing"),
        ("GET", "/.well-known/nothing"),
        ("GET", "/%00"),
        ("GET", "/assets/%00.js"),
        ("GET", "/%ff"),
        ("GET", &long),
        ("POST", "/rolls"),
        ("DELETE", "/"),
    ] {
        let reply = site.app.call(&Who::new(), method, path, "").await;
        assert_eq!(
            (reply.status, reply.json()),
            (404, json!({ "detail": "Not Found" })),
            "{method} {path}"
        );
    }
}

#[tokio::test]
async fn nothing_outside_the_folder_can_be_read() {
    let site = Site::new().await;
    let absolute = format!("/%2f{}/private.txt", site.folder.display());
    for path in [
        "/../private.txt",
        "/../nothing.txt", // the answer must not tell which files exist
        "/..%2fprivate.txt",
        "/%2e%2e/private.txt",
        "/%2e%2e%2fprivate.txt",
        "/assets/../../private.txt",
        "/assets/..%2f..%2fprivate.txt",
        "/link.txt",
        "/assets/link.txt",
        &absolute,
    ] {
        let reply = site.get(path).await;
        assert_ne!(reply.text, "private", "{path}");
        assert_eq!(reply.status, if path == absolute { 200 } else { 404 }, "{path}");
    }
}

#[tokio::test]
async fn an_unchanged_page_is_not_sent_again() {
    let site = Site::new().await;
    let tag = site.get("/").await.header("etag").to_owned();
    assert!(tag.starts_with('"') && tag.ends_with('"'), "{tag}");
    // Cloudflare marks the tag as weak when it compresses the page.
    for known in [tag.clone(), format!("W/{tag}"), format!("\"other\", W/{tag}"), "*".into()] {
        let reply = site.if_changed("/rolls", &known).await;
        assert_eq!((reply.status, reply.text.as_str()), (304, ""), "{known}");
        assert_eq!((reply.header("etag"), reply.header("cache-control")), (&*tag, "no-cache"));
    }
    assert_eq!(site.if_changed("/", "\"other\"").await.status, 200);

    fs::write(site.folder.join("dist/index.html"), "<title>Next build</title>").unwrap();
    let reply = site.if_changed("/", &tag).await;
    assert_eq!((reply.status, reply.text.as_str()), (200, "<title>Next build</title>"));
}

#[tokio::test]
async fn without_a_built_frontend_only_the_api_answers() {
    let app = TestApp::new().await;
    assert_eq!(app.get(&Who::new(), "/").await.status, 404);
    assert_eq!(app.get(&Who::new(), "/api/health").await.status, 200);
}

#[tokio::test]
async fn a_wrong_method_says_which_are_right() {
    let app = TestApp::new().await;
    let reply = app.call(&Who::new(), "PUT", "/api/rolls", "").await;
    assert_eq!((reply.status, reply.json()), (405, json!({ "detail": "Method Not Allowed" })));
    assert_eq!(reply.header("allow"), "GET,HEAD,POST");
}

#[tokio::test]
async fn over_plain_http_browsers_are_not_told_to_insist_on_https() {
    let mut settings = settings();
    settings.public_base_url = "http://localhost:8000".parse().unwrap();
    let reply = TestApp::with(settings).await.get(&Who::new(), "/api/health").await;
    assert_eq!(reply.header("strict-transport-security"), "");
    assert_eq!(reply.header("x-content-type-options"), "nosniff");
}
