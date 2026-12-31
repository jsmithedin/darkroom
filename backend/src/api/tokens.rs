//! Personal access tokens, managed from the web app only: a token cannot make or revoke tokens.

use axum::{Json, extract::State, response::NoContent};

use super::route::{Api, Created};
use crate::{
    auth::caller::BrowserSession,
    error::Result,
    extract::{Body, Id},
    server::AppState,
    services::tokens::{self, NewToken, Token, TokenCreated},
};

pub fn routes(api: Api) -> Api {
    api.tag("tokens")
        .get("/api/tokens", "List your tokens", list)
        .post("/api/tokens", "Create a token", create)
        .delete("/api/tokens/{token_id}", "Revoke a token", revoke)
}

async fn list(
    BrowserSession(who): BrowserSession,
    State(state): State<AppState>,
) -> Result<Json<Vec<Token>>> {
    tokens::list(&state.pool, who.user_id).await.map(Json)
}

async fn create(
    BrowserSession(who): BrowserSession,
    State(state): State<AppState>,
    Body(new): Body<NewToken>,
) -> Result<Created<TokenCreated>> {
    tokens::create(&state.pool, who.user_id, new).await.map(Created)
}

async fn revoke(
    BrowserSession(who): BrowserSession,
    State(state): State<AppState>,
    Id(id): Id,
) -> Result<NoContent> {
    tokens::revoke(&state.pool, who.user_id, id).await?;
    Ok(NoContent)
}
