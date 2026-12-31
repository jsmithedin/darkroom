"""The default session secret is refused, and every response carries security headers (#130)."""

import pytest
from httpx import ASGITransport, AsyncClient

from app.config import Settings
from app.main import create_app


@pytest.mark.parametrize("secret", ["change-me", ""])
def test_a_public_https_app_refuses_a_placeholder_secret(secret: str) -> None:
    settings = Settings(public_base_url="https://film.jamielab.uk", session_secret=secret)
    with pytest.raises(RuntimeError, match="SESSION_SECRET"):
        create_app(settings)


def test_local_development_may_use_the_default_secret() -> None:
    create_app(Settings(public_base_url="http://localhost:8000", session_secret="change-me"))


@pytest.mark.parametrize("path", ["/", "/api/me", "/api/health", "/oauth/nothing"])
async def test_every_response_has_the_security_headers(client: AsyncClient, path: str) -> None:
    headers = (await client.get(path)).headers
    policy = headers["Content-Security-Policy"]
    assert "default-src 'self'" in policy
    assert "frame-ancestors 'none'" in policy
    assert "unsafe" not in policy
    assert headers["X-Content-Type-Options"] == "nosniff"
    assert headers["Referrer-Policy"] == "same-origin"
    assert headers["Strict-Transport-Security"] == "max-age=31536000"


async def test_no_hsts_over_plain_http() -> None:
    app = create_app(Settings(public_base_url="http://localhost:8000"))
    async with AsyncClient(transport=ASGITransport(app=app), base_url="http://localhost") as c:
        headers = (await c.get("/api/nothing")).headers
    assert "Strict-Transport-Security" not in headers
    assert headers["X-Content-Type-Options"] == "nosniff"


async def test_sign_in_error_page_may_use_its_inline_style(client: AsyncClient) -> None:
    response = await client.get("/api/auth/callback")
    assert "style-src 'unsafe-inline'" in response.headers["Content-Security-Policy"]


@pytest.mark.parametrize("path", ["/api/docs", "/api/redoc"])
async def test_api_docs_may_load_their_cdn_assets(authed: AsyncClient, path: str) -> None:
    policy = (await authed.get(path)).headers["Content-Security-Policy"]
    assert "https://cdn.jsdelivr.net" in policy
    assert "frame-ancestors 'none'" in policy
