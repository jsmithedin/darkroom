import time
from typing import Any

import httpx
import httpx2
import pytest
from joserfc import jwt
from joserfc.jwk import RSAKey

from app.auth.google import GoogleOIDC, LoginError, verify_id_token

CLIENT_ID = "client-123"
KEY = RSAKey.generate_key(2048, {"kid": "k1", "use": "sig"})
JWKS: dict[str, Any] = {"keys": [KEY.as_dict(private=False)]}


def make_token(key: RSAKey = KEY, **overrides: Any) -> str:
    claims: dict[str, Any] = {
        "iss": "https://accounts.google.com",
        "aud": CLIENT_ID,
        "sub": "abc",
        "email": "me@example.com",
        "email_verified": True,
        "name": "Me",
        "nonce": "n1",
        "exp": int(time.time()) + 300,
    }
    claims.update(overrides)
    claims = {k: v for k, v in claims.items() if v is not None}
    return jwt.encode({"alg": "RS256", "kid": "k1"}, claims, key)


def test_valid_token() -> None:
    ident = verify_id_token(make_token(), JWKS, CLIENT_ID, "n1")
    assert (ident.sub, ident.email, ident.email_verified) == ("abc", "me@example.com", True)


@pytest.mark.parametrize(
    "overrides",
    [
        {"nonce": "other"},
        {"aud": "someone-else"},
        {"iss": "https://evil.example"},
        {"exp": int(time.time()) - 10},
        {"nonce": None},
    ],
)
def test_bad_claims_rejected(overrides: dict[str, Any]) -> None:
    with pytest.raises(LoginError):
        verify_id_token(make_token(**overrides), JWKS, CLIENT_ID, "n1")


def test_wrong_signing_key_rejected() -> None:
    other = RSAKey.generate_key(2048, {"kid": "k1", "use": "sig"})
    with pytest.raises(LoginError):
        verify_id_token(make_token(key=other), JWKS, CLIENT_ID, "n1")


def test_unverified_email_is_reported_not_raised() -> None:
    ident = verify_id_token(make_token(email_verified=False), JWKS, CLIENT_ID, "n1")
    assert ident.email_verified is False


METADATA = {
    "authorization_endpoint": "https://accounts.google.com/auth",
    "token_endpoint": "https://accounts.google.com/token",
    "jwks_uri": "https://accounts.google.com/certs",
}
FAILURES = {
    "unreachable": None,
    "server error": (500, b""),
    "not json": (200, b"<html>"),
    "missing fields": (200, b"{}"),
    "oauth error": (400, b'{"error": "invalid_grant"}'),
}


def fake_google(monkeypatch: pytest.MonkeyPatch, broken: str, failure: str) -> None:
    """Answer like Google, except for the `broken` URL.

    Discovery and the key fetch use httpx; Authlib's token request uses httpx2.
    """

    def answer_with(library: Any) -> Any:
        async def handle(_: object, request: Any) -> Any:
            url = str(request.url)
            if url.endswith(broken):
                outcome = FAILURES[failure]
                if outcome is None:
                    raise library.ConnectError("no route")
                status, content = outcome
                return library.Response(status, content=content)
            if url.endswith("openid-configuration"):
                return library.Response(200, json=METADATA)
            if url.endswith("/token"):
                return library.Response(200, json={"access_token": "a", "id_token": make_token()})
            return library.Response(200, json=JWKS)

        return handle

    for library in (httpx, httpx2):
        monkeypatch.setattr(
            library.AsyncHTTPTransport, "handle_async_request", answer_with(library)
        )


def google() -> GoogleOIDC:
    return GoogleOIDC(CLIENT_ID, "secret", "https://film.jamielab.uk/api/auth/callback")


async def test_exchange_succeeds_against_the_fake(monkeypatch: pytest.MonkeyPatch) -> None:
    fake_google(monkeypatch, "nothing", "unreachable")
    assert (await google().exchange("code", "v" * 43, "n1")).sub == "abc"


@pytest.mark.parametrize("failure", ["unreachable", "server error", "not json", "missing fields"])
async def test_broken_discovery_is_a_login_error(
    monkeypatch: pytest.MonkeyPatch, failure: str
) -> None:
    fake_google(monkeypatch, "openid-configuration", failure)
    with pytest.raises(LoginError):
        await google().authorization_url("s", "n1", "v" * 43)


@pytest.mark.parametrize("broken", ["/token", "/certs"])
@pytest.mark.parametrize("failure", list(FAILURES))
async def test_broken_exchange_is_a_login_error(
    monkeypatch: pytest.MonkeyPatch, broken: str, failure: str
) -> None:
    fake_google(monkeypatch, broken, failure)
    with pytest.raises(LoginError):
        await google().exchange("code", "v" * 43, "n1")
