//! Darkroom: the REST API, the MCP server, sign-in and the built web app, in one process.

pub mod api;
pub mod auth;
pub mod config;
pub mod db;
pub mod domain;
pub mod error;
pub mod extract;
pub mod mcp;
pub mod security;
pub mod server;
pub mod services;
pub mod spa;
