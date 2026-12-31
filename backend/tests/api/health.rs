use serde_json::json;

use crate::support::{TestApp, Who};

#[tokio::test]
async fn health_says_whether_the_database_is_up() {
    let app = TestApp::new().await;
    let reply = app.get(&Who::new(), "/api/health").await;
    assert_eq!((reply.status, reply.json()), (200, json!({"status": "ok", "db": true})));
    app.db.pool.close().await;
    let reply = app.get(&Who::new(), "/api/health").await;
    assert_eq!((reply.status, reply.json()), (503, json!({"status": "error", "db": false})));
}
