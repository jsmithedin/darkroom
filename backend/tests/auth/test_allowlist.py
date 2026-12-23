"""Taking an email off ALLOWED_EMAILS takes away everything it could already do."""

from httpx import AsyncClient
from sqlalchemy.ext.asyncio import AsyncEngine, AsyncSession

from app.services.access import sync_allowed_users
from tests.auth.test_oauth_token import exchange, get_code, refresh, tokens  # noqa: F401
from tests.support import FakeOIDC, sign_in, start_login

__all__ = ["tokens"]


async def allow(engine: AsyncEngine, *emails: str) -> None:
    async with AsyncSession(engine) as db:
        await sync_allowed_users(db, list(emails))


async def test_removed_email_loses_every_credential(
    authed: AsyncClient,
    auth_params: dict[str, str],
    tokens: dict[str, str],  # noqa: F811
    engine: AsyncEngine,
) -> None:
    created = await authed.post("/api/tokens", json={"name": "t", "scopes": ["films:read"]})
    pat = {"Authorization": f"Bearer {created.json()['token']}"}
    pending_code = await get_code(authed, auth_params)

    await allow(engine, "someone-else@example.com")

    assert (await authed.get("/api/me")).status_code == 401
    assert (await authed.get("/api/rolls", headers=pat)).status_code == 401
    refused = await refresh(authed, auth_params, tokens["refresh_token"])
    assert refused.json()["error"] == "invalid_grant"
    spent = await exchange(authed, pending_code, auth_params)
    assert spent.json()["error"] == "invalid_grant"

    # Putting the address back restores what was not used up in the meantime.
    await allow(engine, "ME@example.com")  # case does not matter
    assert (await authed.get("/api/me")).status_code == 200
    assert (await authed.get("/api/rolls", headers=pat)).status_code == 200
    assert (await refresh(authed, auth_params, tokens["refresh_token"])).status_code == 200


async def test_the_app_applies_the_list_on_start_up(
    authed: AsyncClient, engine: AsyncEngine
) -> None:
    app = authed._transport.app  # type: ignore[attr-defined]
    # a copy: the settings object is shared by every test
    app.state.settings = app.state.settings.model_copy(update={"allowed_emails": []})
    async with app.router.lifespan_context(app):
        assert (await authed.get("/api/me")).status_code == 401


async def test_signing_in_again_reactivates(
    client: AsyncClient, oidc: FakeOIDC, engine: AsyncEngine
) -> None:
    await sign_in(client)
    async with AsyncSession(engine) as db:
        await sync_allowed_users(db, [])
    client.cookies.clear()
    await start_login(client)
    await sign_in(client)
    assert (await client.get("/api/me")).status_code == 200
