//! Whether the app is well, and what it says when it is not.

use serde_json::json;

use crate::{
    mcp::rpc,
    support::{TestApp, Who},
};

#[tokio::test]
async fn health_says_whether_the_database_is_up() {
    let app = TestApp::new().await;
    let reply = app.get(&Who::new(), "/api/health").await;
    assert_eq!((reply.status, reply.json()), (200, json!({"status": "ok", "db": true})));
    app.db.pool.close().await;
    let reply = app.get(&Who::new(), "/api/health").await;
    assert_eq!((reply.status, reply.json()), (503, json!({"status": "error", "db": false})));
}

/// The cause goes to the log. It could name tables, addresses or worse.
#[tokio::test]
async fn a_fault_is_not_explained_to_the_caller() {
    let app = TestApp::new().await;
    let token = app.pat("films:read").await;
    app.db.exec("DROP VIEW stock_levels").await;
    let who = vec![("authorization", format!("Bearer {token}"))];
    let reply = app.get(&who, "/api/stock").await;
    assert_eq!((reply.status, reply.text.as_str()), (500, "Internal Server Error"));
    let ask = json!({ "name": "get_stock", "arguments": {} });
    let answer = &rpc(&app, &token, "tools/call", ask).await["result"];
    let said = json!([{ "type": "text", "text": "Error executing tool get_stock: Internal Server Error" }]);
    assert_eq!((&answer["isError"], &answer["content"]), (&json!(true), &said));
}
