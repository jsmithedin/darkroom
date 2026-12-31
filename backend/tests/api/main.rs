//! Tests against the real router and a real Postgres. Each test has its own database.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

mod commands;
mod health;
mod mcp;
mod migrations;
mod support;
