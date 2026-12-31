//! Lists that are sent a part at a time.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::input::Int;
use crate::extract::Check;

/// Part of a longer list.
#[derive(Debug, Serialize, JsonSchema)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub total: i64,
    pub limit: i32,
    pub offset: i32,
}

/// Which part.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct Slice {
    #[serde(default = "fifty")]
    pub limit: Int<1, 200>,
    #[serde(default)]
    pub offset: Int<0, { i32::MAX }>,
}

impl Check for Slice {}

fn fifty() -> Int<1, 200> {
    Int::fixed::<50>()
}
