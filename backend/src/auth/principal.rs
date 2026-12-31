//! The caller, whatever the credential.

use std::fmt;

use schemars::JsonSchema;
use serde::Deserialize;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, JsonSchema)]
pub enum Scope {
    #[serde(rename = "films:read")]
    Read,
    /// Also allows reading.
    #[serde(rename = "films:write")]
    Write,
}

impl Scope {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Read => "films:read",
            Self::Write => "films:write",
        }
    }

    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        [Self::Read, Self::Write].into_iter().find(|scope| scope.as_str() == name)
    }
}

impl fmt::Display for Scope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Via {
    /// A signed-in browser.
    Session,
    /// A personal access token.
    Pat,
    /// An app connected through OAuth.
    OAuth,
}

impl Via {
    /// As stored with each entry in Activity.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Session => "session",
            Self::Pat => "pat",
            Self::OAuth => "oauth",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Principal {
    pub user_id: Uuid,
    pub scopes: Vec<Scope>,
    pub via: Via,
    /// The row of the personal or OAuth token.
    pub token_id: Option<Uuid>,
    /// The connected app.
    pub client_id: Option<String>,
}

impl Principal {
    /// `films:write` implies `films:read`.
    #[must_use]
    pub fn has(&self, wanted: Scope) -> bool {
        self.scopes.iter().any(|&held| held >= wanted)
    }
}

/// Scopes as stored. A name this release does not know grants nothing.
#[must_use]
pub fn scopes(stored: &[String]) -> Vec<Scope> {
    stored.iter().filter_map(|name| Scope::parse(name)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn holding(stored: &[&str]) -> Principal {
        let stored: Vec<String> = stored.iter().map(|&s| s.to_owned()).collect();
        let (user_id, via) = (Uuid::nil(), Via::Pat);
        Principal { user_id, scopes: scopes(&stored), via, token_id: None, client_id: None }
    }

    #[test]
    fn write_implies_read_and_not_the_other_way_round() {
        let (reader, writer) = (holding(&["films:read"]), holding(&["films:write"]));
        assert!(writer.has(Scope::Read) && writer.has(Scope::Write));
        assert!(reader.has(Scope::Read) && !reader.has(Scope::Write));
    }

    #[test]
    fn unknown_scopes_grant_nothing() {
        assert!(!holding(&["films:admin", ""]).has(Scope::Read));
    }
}
