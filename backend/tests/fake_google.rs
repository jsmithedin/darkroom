//! Stands in for Google: the test decides who signs in. Shared with `examples/test_server.rs`.

use std::sync::{Mutex, MutexGuard};

use darkroom::auth::google::{Answer, Identity, LoginError, OidcProvider};
use url::Url;

#[derive(Debug)]
pub(crate) struct FakeGoogle(Mutex<Script>);

#[derive(Debug)]
pub(crate) struct Script {
    pub(crate) identity: Identity,
    pub(crate) fail: bool,
    nonce: String,
}

impl FakeGoogle {
    pub(crate) fn new() -> Self {
        let identity = Identity {
            sub: "sub-1".into(),
            email: "me@example.com".into(),
            email_verified: true,
            name: "Me".into(),
        };
        Self(Mutex::new(Script { identity, fail: false, nonce: String::new() }))
    }

    pub(crate) fn script(&self) -> MutexGuard<'_, Script> {
        self.0.lock().unwrap()
    }
}

impl OidcProvider for FakeGoogle {
    fn authorization_url<'a>(
        &'a self,
        state: &'a str,
        nonce: &'a str,
        _: &'a str,
    ) -> Answer<'a, Url> {
        let mut script = self.script();
        if script.fail {
            return Box::pin(async { Err(LoginError::Untrusted("the test says no")) });
        }
        nonce.clone_into(&mut script.nonce);
        let url = format!("https://accounts.example/auth?state={state}").parse();
        Box::pin(async { Ok(url?) })
    }

    fn exchange<'a>(&'a self, _: &'a str, _: &'a str, nonce: &'a str) -> Answer<'a, Identity> {
        let script = self.script();
        let ok = !script.fail && script.nonce == nonce;
        let identity = script.identity.clone();
        Box::pin(async move {
            if ok { Ok(identity) } else { Err(LoginError::Untrusted("the test says no")) }
        })
    }
}
