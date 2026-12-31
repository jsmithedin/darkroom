//! Settings from the environment, or from a `.env` file in the working directory.

use std::collections::HashMap;

use secrecy::{ExposeSecret, SecretString};
use url::Url;

/// Published in `.env.example`, so anyone could sign cookies with it.
const PLACEHOLDER_SECRETS: [&str; 2] = ["", "change-me"];

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("{name} is not valid: {reason}")]
    Invalid { name: &'static str, reason: String },
    #[error("Set SESSION_SECRET to a long random value before serving over https")]
    PlaceholderSecret,
}

#[derive(Debug, Clone)]
pub struct Settings {
    /// Holds the database password.
    pub database_url: SecretString,
    /// Where people reach the app. Every external URL is built from it, never from a request.
    pub public_base_url: Url,
    pub allowed_emails: Vec<String>,
    pub session_secret: SecretString,
    pub google_client_id: String,
    pub google_client_secret: SecretString,
    pub frontend_dist: String,
}

impl Settings {
    /// Real environment variables win over the `.env` file.
    pub fn from_env() -> Result<Self, ConfigError> {
        let mut vars: HashMap<String, String> =
            dotenvy::dotenv_iter().map(|file| file.flatten().collect()).unwrap_or_default();
        vars.extend(std::env::vars());
        Self::from_vars(&vars)
    }

    pub fn from_vars(vars: &HashMap<String, String>) -> Result<Self, ConfigError> {
        let get = |name: &str, default: &str| {
            vars.get(name).map_or_else(|| default.to_owned(), Clone::clone)
        };
        let invalid = |name, reason: String| ConfigError::Invalid { name, reason };

        let base = get("PUBLIC_BASE_URL", "https://film.jamielab.uk");
        let public_base_url =
            Url::parse(&base).map_err(|e| invalid("PUBLIC_BASE_URL", e.to_string()))?;
        check_issuer(&base, &public_base_url).map_err(|e| invalid("PUBLIC_BASE_URL", e))?;
        let allowed_emails = serde_json::from_str(&get("ALLOWED_EMAILS", "[]")).map_err(|_| {
            invalid("ALLOWED_EMAILS", r#"expected a JSON list such as ["me@example.com"]"#.into())
        })?;
        let database_url =
            get("DATABASE_URL", "postgresql://darkroom:darkroom@localhost:5432/darkroom")
                // The Python releases named their driver in the URL.
                .replacen("postgresql+asyncpg://", "postgresql://", 1);
        let session_secret = get("SESSION_SECRET", "change-me");
        if public_base_url.scheme() == "https"
            && PLACEHOLDER_SECRETS.contains(&session_secret.as_str())
        {
            return Err(ConfigError::PlaceholderSecret);
        }
        Ok(Self {
            database_url: database_url.into(),
            public_base_url,
            allowed_emails,
            session_secret: session_secret.into(),
            google_client_id: get("GOOGLE_CLIENT_ID", ""),
            google_client_secret: get("GOOGLE_CLIENT_SECRET", "").into(),
            frontend_dist: get("FRONTEND_DIST", "frontend/dist"),
        })
    }

    /// `https://film.example`, with no slash at the end.
    #[must_use]
    pub fn base(&self) -> &str {
        self.public_base_url.as_str().trim_end_matches('/')
    }

    /// The `Origin` header a browser sends from our own pages.
    #[must_use]
    pub fn origin(&self) -> String {
        self.public_base_url.origin().ascii_serialization()
    }

    #[must_use]
    pub fn is_https(&self) -> bool {
        self.public_base_url.scheme() == "https"
    }

    #[must_use]
    pub fn signing_key(&self) -> &[u8] {
        self.session_secret.expose_secret().as_bytes()
    }
}

/// The base URL is also the OAuth issuer, which RFC 8414 restricts.
fn check_issuer(raw: &str, url: &Url) -> Result<(), String> {
    let local = matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    if url.scheme() != "https" && !(url.scheme() == "http" && local) {
        return Err("it must be HTTPS (or http on localhost)".into());
    }
    if raw.contains('?') || raw.contains('#') {
        return Err("it must not have a query string or fragment, even an empty one".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(vars: &[(&str, &str)]) -> Result<Settings, ConfigError> {
        let vars = vars.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect();
        Settings::from_vars(&vars)
    }

    #[test]
    fn https_needs_a_real_session_secret() {
        for secret in PLACEHOLDER_SECRETS {
            let refused = read(&[("SESSION_SECRET", secret)]);
            assert!(matches!(refused, Err(ConfigError::PlaceholderSecret)), "{secret:?}");
        }
        assert!(matches!(read(&[]), Err(ConfigError::PlaceholderSecret)));
        read(&[("SESSION_SECRET", "long and random")]).unwrap();
        read(&[("PUBLIC_BASE_URL", "http://localhost:8000")]).unwrap();
    }

    #[test]
    fn the_python_database_url_still_works() {
        let settings = read(&[
            ("SESSION_SECRET", "s"),
            ("DATABASE_URL", "postgresql+asyncpg://darkroom:pw@db:5432/darkroom"),
        ])
        .unwrap();
        let url = settings.database_url.expose_secret();
        assert_eq!(url, "postgresql://darkroom:pw@db:5432/darkroom");
    }

    #[test]
    fn allowed_emails_is_a_json_list() {
        let ok = read(&[("SESSION_SECRET", "s"), ("ALLOWED_EMAILS", r#"["a@b.c", "d@e.f"]"#)]);
        assert_eq!(ok.unwrap().allowed_emails, ["a@b.c", "d@e.f"]);
        let bad = read(&[("SESSION_SECRET", "s"), ("ALLOWED_EMAILS", "a@b.c")]).unwrap_err();
        assert!(bad.to_string().contains("ALLOWED_EMAILS"));
    }

    #[test]
    fn a_base_url_that_cannot_be_an_issuer_is_refused() {
        for bad in [
            "http://darkroom.example",
            "https://darkroom.example?mode=dev",
            "https://darkroom.example#dev",
            "https://darkroom.example?",
            "https://darkroom.example#",
            "not a url",
        ] {
            let refused = read(&[("SESSION_SECRET", "s"), ("PUBLIC_BASE_URL", bad)]);
            assert!(matches!(refused, Err(ConfigError::Invalid { .. })), "{bad}");
        }
    }

    #[test]
    fn printing_settings_shows_no_secret() {
        let settings = read(&[
            ("SESSION_SECRET", "hush-1"),
            ("GOOGLE_CLIENT_SECRET", "hush-2"),
            ("DATABASE_URL", "postgresql://u:hush-3@db/d"),
        ])
        .unwrap();
        assert!(!format!("{settings:?}").contains("hush"));
    }

    #[test]
    fn base_and_origin_have_no_slash() {
        let settings =
            read(&[("SESSION_SECRET", "s"), ("PUBLIC_BASE_URL", "https://film.example/")]).unwrap();
        assert_eq!(settings.base(), "https://film.example");
        assert_eq!(settings.origin(), "https://film.example");
    }
}
