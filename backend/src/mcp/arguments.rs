//! What the tools' arguments have in common. Claude names things as people do, so a name does
//! wherever the API wants an id.

use schemars::JsonSchema;
use serde::{
    Deserialize, Deserializer, Serialize,
    de::{DeserializeOwned, Error},
};
use serde_json::Value;
use uuid::Uuid;

use super::tools::Call;
use crate::{
    domain::input::Patch,
    error::{AppError, Result},
    services::reference::{self, RefKind},
};

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(transparent)]
#[schemars(description = "Name (any case) or id; see list_reference_data.")]
pub(super) struct Which(pub(super) String);

/// Format name or id.
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub(super) struct Format(pub(super) String);

impl Default for Format {
    fn default() -> Self {
        Self("35mm".into())
    }
}

pub(super) async fn find(call: &Call, kind: RefKind, wanted: Option<&str>) -> Result<Option<Uuid>> {
    let Some(wanted) = wanted.map(str::trim).filter(|wanted| !wanted.is_empty()) else {
        return Ok(None);
    };
    if let Ok(id) = wanted.parse() {
        return Ok(Some(id));
    }
    let unknown = || {
        let (one, all) = (kind.singular(), kind.as_str());
        AppError::Rejected(format!("No {one} named '{wanted}'. Use list_reference_data('{all}')."))
    };
    reference::id_of(&call.pool, kind, wanted).await?.ok_or_else(unknown).map(Some)
}

pub(super) async fn need(call: &Call, kind: RefKind, wanted: &str) -> Result<Uuid> {
    let missing = || AppError::Rejected(format!("A {} is required.", kind.singular()));
    find(call, kind, Some(wanted)).await?.ok_or_else(missing)
}

/// For an edit: only what was sent is looked up, and it cannot be blank.
pub(super) async fn changed(
    call: &Call,
    kind: RefKind,
    wanted: Option<&str>,
) -> Result<Option<Uuid>> {
    match wanted {
        Some(wanted) => need(call, kind, wanted).await.map(Some),
        None => Ok(None),
    }
}

/// `#[serde(default, deserialize_with = "list")]`: a list, which Claude may send as text.
pub(super) fn list<'de, D, T>(input: D) -> Result<Option<Vec<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    let mut sent = Value::deserialize(input)?;
    if let Some(list) = sent.as_str().and_then(|text| serde_json::from_str(text).ok()) {
        sent = list;
    }
    serde_json::from_value(sent).map_err(D::Error::custom)
}

/// What an edit does to a field that may be empty.
pub(super) fn patch<T>(value: Option<T>, clear: bool, name: &str) -> Result<Patch<T>> {
    match (value, clear) {
        (Some(_), true) => {
            Err(AppError::Rejected(format!("{name} is both set and cleared: pick one.")))
        }
        (Some(value), false) => Ok(Patch::Value(value)),
        (None, true) => Ok(Patch::Null),
        (None, false) => Ok(Patch::Missing),
    }
}

/// The same, for the tools that leave clearing a field to the app.
pub(super) fn set<T>(value: Option<T>) -> Patch<T> {
    value.map_or(Patch::Missing, Patch::Value)
}

pub(super) fn not_empty<T: Default + PartialEq>(change: T) -> Result<T> {
    if change == T::default() {
        let nothing = "Nothing to change: pass at least one field.";
        return Err(AppError::Rejected(nothing.into()));
    }
    Ok(change)
}
