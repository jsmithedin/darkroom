//! Tests against the real router and a real Postgres. Each test has its own database.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

mod access;
mod commands;
mod devtimes;
mod docs;
mod export;
#[path = "../fake_google.rs"]
mod fake_google;
mod health;
mod loaded;
mod login;
mod mcp;
mod migrations;
mod oauth;
mod purge;
mod reference;
mod rolls;
mod shelf;
mod stats;
mod stock;
mod support;
mod tokens;
mod tools;
mod web;
