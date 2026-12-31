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

pub type Limit = Int<1, 200>;
pub type Offset = Int<0, { i32::MAX }>;

impl Default for Limit {
    fn default() -> Self {
        Self::fixed::<50>()
    }
}

/// Which part.
#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Slice {
    pub limit: Limit,
    pub offset: Offset,
}

impl Check for Slice {}
