//! Signing in with Google: an authorization code, exchanged for a signed ID token, with PKCE.

use std::{fmt, pin::Pin, time::Duration};

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use jsonwebtoken::{Algorithm, DecodingKey, Validation, jwk::JwkSet};
use reqwest::Client;
use secrecy::{ExposeSecret, SecretString};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tokio::sync::OnceCell;
use url::Url;

use super::secret;
use crate::config::Settings;

const DISCOVERY: &str = "https://accounts.google.com/.well-known/openid-configuration";
const ISSUERS: [&str; 2] = ["https://accounts.google.com", "accounts.google.com"];

/// Who the provider says has signed in.
#[derive(Debug, Clone)]
pub struct Identity {
    pub sub: String,
    pub email: String,
    pub email_verified: bool,
    pub name: String,
}

/// The provider could not be reached, or its answer cannot be trusted.
#[derive(Debug, thiserror::Error)]
pub enum LoginError {
    #[error("the sign-in provider request failed")]
    Request(#[from] reqwest::Error),
    #[error("the sign-in provider sent an unusable address")]
    Address(#[from] url::ParseError),
    #[error("the ID token is not valid")]
    Token(#[from] jsonwebtoken::errors::Error),
    #[error("the ID token cannot be trusted: {0}")]
    Untrusted(&'static str),
}

pub type Answer<'a, T> = Pin<Box<dyn Future<Output = Result<T, LoginError>> + Send + 'a>>;

/// What signing in needs from a provider. The tests put a fake in its place.
pub trait OidcProvider: fmt::Debug + Send + Sync {
    /// Where to send the browser.
    fn authorization_url<'a>(
        &'a self,
        state: &'a str,
        nonce: &'a str,
        verifier: &'a str,
    ) -> Answer<'a, Url>;

    /// Who came back with `code`.
    fn exchange<'a>(
        &'a self,
        code: &'a str,
        verifier: &'a str,
        nonce: &'a str,
    ) -> Answer<'a, Identity>;
}

#[derive(Debug)]
pub struct Google {
    http: Client,
    discovery: Url,
    client_id: String,
    client_secret: SecretString,
    redirect_uri: String,
    metadata: OnceCell<Metadata>,
}

#[derive(Debug, Deserialize)]
struct Metadata {
    authorization_endpoint: Url,
    token_endpoint: Url,
    jwks_uri: Url,
}

impl Google {
    pub fn new(settings: &Settings) -> Result<Self, LoginError> {
        Self::at(Url::parse(DISCOVERY)?, settings)
    }

    fn at(discovery: Url, settings: &Settings) -> Result<Self, LoginError> {
        Ok(Self {
            http: Client::builder().timeout(Duration::from_secs(10)).build()?,
            discovery,
            client_id: settings.google_client_id.clone(),
            client_secret: settings.google_client_secret.clone(),
            redirect_uri: format!("{}/api/auth/callback", settings.base()),
            metadata: OnceCell::new(),
        })
    }

    /// Read once; a failure is not remembered.
    async fn metadata(&self) -> Result<&Metadata, LoginError> {
        self.metadata.get_or_try_init(|| async { self.get(&self.discovery).await }).await
    }

    async fn get<T: serde::de::DeserializeOwned>(&self, url: &Url) -> Result<T, LoginError> {
        let response = self.http.get(url.clone()).send().await?.error_for_status()?;
        Ok(response.json().await?)
    }
}

impl OidcProvider for Google {
    fn authorization_url<'a>(
        &'a self,
        state: &'a str,
        nonce: &'a str,
        verifier: &'a str,
    ) -> Answer<'a, Url> {
        Box::pin(async move {
            let mut url = self.metadata().await?.authorization_endpoint.clone();
            url.query_pairs_mut()
                .append_pair("response_type", "code")
                .append_pair("client_id", &self.client_id)
                .append_pair("redirect_uri", &self.redirect_uri)
                .append_pair("scope", "openid email profile")
                .append_pair("state", state)
                .append_pair("nonce", nonce)
                .append_pair("code_challenge", &pkce_challenge(verifier))
                .append_pair("code_challenge_method", "S256");
            Ok(url)
        })
    }

    fn exchange<'a>(
        &'a self,
        code: &'a str,
        verifier: &'a str,
        nonce: &'a str,
    ) -> Answer<'a, Identity> {
        #[derive(Deserialize)]
        struct Tokens {
            id_token: String,
        }
        Box::pin(async move {
            let metadata = self.metadata().await?;
            let form = [
                ("grant_type", "authorization_code"),
                ("code", code),
                ("redirect_uri", &self.redirect_uri),
                ("code_verifier", verifier),
            ];
            let request = self
                .http
                .post(metadata.token_endpoint.clone())
                .basic_auth(&self.client_id, Some(self.client_secret.expose_secret()))
                .form(&form);
            let tokens: Tokens = request.send().await?.error_for_status()?.json().await?;
            // Google replaces its keys every few days, so they are not kept.
            let keys = self.get(&metadata.jwks_uri).await?;
            verify(&tokens.id_token, &keys, &self.client_id, nonce)
        })
    }
}

/// The PKCE challenge (S256) for a verifier.
#[must_use]
pub fn pkce_challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier))
}

/// Checks the signature, issuer, audience, expiry and nonce.
fn verify(
    id_token: &str,
    keys: &JwkSet,
    client_id: &str,
    nonce: &str,
) -> Result<Identity, LoginError> {
    #[derive(Deserialize)]
    struct Claims {
        sub: String,
        nonce: String,
        #[serde(default)]
        email: String,
        #[serde(default)]
        email_verified: serde_json::Value,
        name: Option<String>,
    }
    let kid = jsonwebtoken::decode_header(id_token)?.kid;
    let key = kid.and_then(|kid| keys.find(&kid)).ok_or(LoginError::Untrusted("unknown key"))?;

    let mut rules = Validation::new(Algorithm::RS256);
    rules.leeway = 0;
    rules.set_audience(&[client_id]);
    rules.set_issuer(&ISSUERS);
    rules.set_required_spec_claims(&["exp", "aud", "iss", "sub"]);
    let claims =
        jsonwebtoken::decode::<Claims>(id_token, &DecodingKey::from_jwk(key)?, &rules)?.claims;
    if !secret::same(&claims.nonce, nonce) {
        return Err(LoginError::Untrusted("it was made for another sign-in"));
    }
    if claims.sub.is_empty() {
        return Err(LoginError::Untrusted("it names nobody"));
    }
    Ok(Identity {
        name: claims.name.filter(|name| !name.is_empty()).unwrap_or_else(|| claims.email.clone()),
        email_verified: claims.email_verified == true, // the text "true" does not count
        email: claims.email,
        sub: claims.sub,
    })
}

#[cfg(test)]
mod tests {
    use std::sync::LazyLock;

    use aws_lc_rs::{
        encoding::{AsDer, Pkcs8V1Der, PublicKeyX509Der},
        rsa::{KeyPair, KeySize},
        signature::KeyPair as _,
    };
    use axum::{Router, extract::State, http::StatusCode, http::Uri, response::IntoResponse};
    use jsonwebtoken::{EncodingKey, Header, encode, jwk::Jwk};
    use serde_json::{Value, json};
    use tokio::sync::Mutex;

    use super::*;

    struct Keys {
        ours: EncodingKey,
        /// Same `kid`, not the key Google publishes.
        other: EncodingKey,
        public: JwkSet,
        /// What an attacker would use as the HS256 "secret": the published key.
        published: Vec<u8>,
    }

    static KEYS: LazyLock<Keys> = LazyLock::new(|| {
        let new = || KeyPair::generate(KeySize::Rsa2048).unwrap();
        let private = |pair: &KeyPair| {
            let der: Pkcs8V1Der<'_> = pair.as_der().unwrap();
            EncodingKey::from_rsa_der(&der.as_ref()[26..]) // without its PKCS#8 wrapping
        };
        let pair = new();
        let der: PublicKeyX509Der<'_> = pair.public_key().as_der().unwrap();
        let ours = private(&pair);
        let mut jwk = Jwk::from_encoding_key(&ours, Algorithm::RS256).unwrap();
        jwk.common.key_id = Some("k1".into());
        let public = JwkSet { keys: vec![jwk] };
        Keys { ours, other: private(&new()), public, published: der.as_ref().to_vec() }
    });

    /// A token as Google makes it, with some claims changed; `null` removes one.
    fn token(changes: &Value, header: &Header, key: &EncodingKey) -> String {
        let mut claims = json!({
            "iss": "https://accounts.google.com", "aud": "client-123", "sub": "abc",
            "email": "me@example.com", "email_verified": true, "name": "Me", "nonce": "n1",
            "exp": chrono::Utc::now().timestamp() + 300,
        });
        for (name, value) in changes.as_object().unwrap() {
            claims[name] = value.clone();
        }
        claims.as_object_mut().unwrap().retain(|_, value| !value.is_null());
        encode(header, &claims, key).unwrap()
    }

    fn header(algorithm: Algorithm) -> Header {
        Header { kid: Some("k1".into()), ..Header::new(algorithm) }
    }

    fn signed(changes: &Value) -> String {
        token(changes, &header(Algorithm::RS256), &KEYS.ours)
    }

    fn check(id_token: &str) -> Result<Identity, LoginError> {
        verify(id_token, &KEYS.public, "client-123", "n1")
    }

    #[test]
    fn a_good_token_says_who_signed_in() {
        let me = check(&signed(&json!({}))).unwrap();
        let expected = ("abc", "me@example.com", "Me", true);
        assert_eq!((&*me.sub, &*me.email, &*me.name, me.email_verified), expected);
        check(&signed(&json!({"iss": "accounts.google.com"}))).unwrap();
        assert_eq!(check(&signed(&json!({"name": null}))).unwrap().name, "me@example.com");
    }

    #[test]
    fn only_a_true_email_verified_counts() {
        for unverified in [json!(false), json!("true"), json!(1), json!(null)] {
            let me = check(&signed(&json!({"email_verified": unverified}))).unwrap();
            assert!(!me.email_verified, "{unverified}");
        }
    }

    #[test]
    fn wrong_claims_are_refused() {
        let past = chrono::Utc::now().timestamp() - 10;
        for wrong in [
            json!({"nonce": "other"}),
            json!({"nonce": null}),
            json!({"aud": "someone-else"}),
            json!({"aud": null}),
            json!({"iss": "https://evil.example"}),
            json!({"iss": null}),
            json!({"exp": past}),
            json!({"exp": null}),
            json!({"sub": null}),
            json!({"sub": ""}),
        ] {
            assert!(check(&signed(&wrong)).is_err(), "{wrong}");
        }
    }

    #[test]
    fn only_googles_own_signature_is_accepted() {
        let rs256 = header(Algorithm::RS256);
        assert!(check(&token(&json!({}), &rs256, &KEYS.other)).is_err(), "another key");

        let unknown = Header { kid: Some("k2".into()), ..Header::new(Algorithm::RS256) };
        assert!(check(&token(&json!({}), &unknown, &KEYS.ours)).is_err(), "unknown key id");

        let rs512 = header(Algorithm::RS512);
        assert!(check(&token(&json!({}), &rs512, &KEYS.ours)).is_err(), "another algorithm");

        let shared = EncodingKey::from_secret(&KEYS.published).unwrap();
        let hs256 = header(Algorithm::HS256);
        assert!(check(&token(&json!({}), &hs256, &shared)).is_err(), "HS256 with the public key");

        let good = signed(&json!({}));
        let claims = good.split('.').nth(1).unwrap();
        for algorithm in ["none", "None", "NONE"] {
            let header = json!({"alg": algorithm, "kid": "k1", "typ": "JWT"}).to_string();
            let header = URL_SAFE_NO_PAD.encode(header);
            assert!(check(&format!("{header}.{claims}.")).is_err(), "{algorithm}");
        }
        let unsigned = good.rsplit_once('.').unwrap().0;
        assert!(check(&format!("{unsigned}.")).is_err(), "no signature");
    }

    /// The path that misbehaves, and how: a status and a body.
    type Fault = (&'static str, u16, &'static str);

    /// A `Google` that talks to a local stand-in, and what the stand-in was last sent.
    async fn stand_in(fault: Fault) -> (Google, &'static Mutex<String>) {
        async fn answer(
            State((fault, base, form)): State<(Fault, String, &'static Mutex<String>)>,
            uri: Uri,
            body: String,
        ) -> impl IntoResponse {
            if uri.path() == fault.0 {
                return (StatusCode::from_u16(fault.1).unwrap(), fault.2.to_owned());
            }
            let answer = match uri.path() {
                "/discovery" => json!({
                    "authorization_endpoint": "https://accounts.google.com/auth?hd=x",
                    "token_endpoint": format!("{base}/token"),
                    "jwks_uri": format!("{base}/certs"),
                }),
                "/token" => {
                    *form.lock().await = body;
                    json!({"access_token": "a", "id_token": signed(&json!({}))})
                }
                _ => json!(KEYS.public),
            };
            (StatusCode::OK, answer.to_string())
        }
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let form: &'static Mutex<String> = Box::leak(Box::default());
        let app = Router::new().fallback(answer).with_state((fault, base.clone(), form));
        tokio::spawn(async { axum::serve(listener, app).await });
        let vars = [("SESSION_SECRET", "s"), ("GOOGLE_CLIENT_ID", "client-123")];
        let vars = vars.map(|(k, v)| (k.to_owned(), v.to_owned())).into();
        let settings = Settings::from_vars(&vars).unwrap();
        (Google::at(format!("{base}/discovery").parse().unwrap(), &settings).unwrap(), form)
    }

    #[tokio::test]
    async fn signing_in_uses_pkce_from_end_to_end() {
        let (google, form) = stand_in(("", 0, "")).await;
        // The example from RFC 7636, appendix B.
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        let url = google.authorization_url("s1", "n1", verifier).await.unwrap();
        assert!(url.as_str().starts_with("https://accounts.google.com/auth?hd=x&"), "{url}");
        let sent: std::collections::HashMap<_, _> = url.query_pairs().into_owned().collect();
        for (name, value) in [
            ("response_type", "code"),
            ("client_id", "client-123"),
            ("redirect_uri", "https://film.jamielab.uk/api/auth/callback"),
            ("scope", "openid email profile"),
            ("state", "s1"),
            ("nonce", "n1"),
            ("code_challenge", "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"),
            ("code_challenge_method", "S256"),
        ] {
            assert_eq!(sent.get(name).map(String::as_str), Some(value), "{name}");
        }

        assert_eq!(google.exchange("the-code", verifier, "n1").await.unwrap().sub, "abc");
        let form = form.lock().await;
        assert!(form.contains("grant_type=authorization_code&code=the-code&"), "{form}");
        assert!(form.contains(&format!("code_verifier={verifier}")), "{form}");
    }

    #[tokio::test]
    async fn any_provider_failure_is_a_login_error() {
        let faults =
            [(500, ""), (200, "<html>"), (200, "{}"), (400, r#"{"error": "invalid_grant"}"#)];
        for (status, body) in faults {
            let (google, _) = stand_in(("/discovery", status, body)).await;
            google.authorization_url("s", "n1", "v").await.unwrap_err();
            for path in ["/token", "/certs"] {
                let (google, _) = stand_in((path, status, body)).await;
                let result = google.exchange("code", "v", "n1").await;
                assert!(result.is_err(), "{path} {status} {body}");
            }
        }
        let vars = [("SESSION_SECRET".to_owned(), "s".to_owned())].into();
        let settings = Settings::from_vars(&vars).unwrap();
        let nobody_there = "http://127.0.0.1:1/discovery".parse().unwrap();
        let google = Google::at(nobody_there, &settings).unwrap();
        google.authorization_url("s", "n1", "v").await.unwrap_err();
    }
}
