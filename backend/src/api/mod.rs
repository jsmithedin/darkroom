//! The REST API: thin adapters over `services`.

pub mod audit;
pub mod auth;
pub mod bulk;
pub mod connections;
pub mod devtimes;
pub mod docs;
pub mod export;
pub mod health;
pub mod html;
pub mod loaded;
pub mod oauth;
pub mod reference;
pub mod rolls;
pub mod route;
pub mod settings;
pub mod stats;
pub mod stock;
pub mod tokens;

use route::Api;

/// Every route, with what each needs.
#[must_use]
pub fn routes() -> Api {
    [
        health::routes,
        auth::routes,
        tokens::routes,
        connections::routes,
        audit::routes,
        oauth::routes,
        reference::routes,
        settings::routes,
        stock::routes,
        bulk::routes,
        rolls::routes,
        loaded::routes,
        devtimes::routes,
        stats::routes,
        export::routes,
        docs::routes,
    ]
    .into_iter()
    .fold(Api::default(), |api, add| add(api))
}
