"""The connected apps list in Settings, and revoking one."""

from httpx import AsyncClient
from sqlalchemy.ext.asyncio import AsyncEngine, AsyncSession

from app.auth.verifier import verify_bearer
from tests.auth.conftest import ISSUER
from tests.auth.test_oauth_token import exchange, get_code, refresh, tokens  # noqa: F401

__all__ = ["tokens"]


async def works_on_mcp(engine: AsyncEngine, access_token: str) -> bool:
    async with AsyncSession(engine) as db:
        return await verify_bearer(db, access_token, audience=f"{ISSUER}/mcp") is not None


async def test_lists_a_live_grant_once_however_often_it_refreshed(
    authed: AsyncClient,
    auth_params: dict[str, str],
    tokens: dict[str, str],  # noqa: F811
) -> None:
    await refresh(authed, auth_params, tokens["refresh_token"])
    [app] = (await authed.get("/api/connections")).json()
    assert app["client_id"] == "film-assistant"
    assert app["name"] == "Film Assistant"
    assert app["scopes"] == ["films:read", "films:write"]
    assert app["connected_at"] < app["last_refreshed_at"] < app["expires_at"]


async def test_revoking_cuts_the_app_off(
    authed: AsyncClient,
    auth_params: dict[str, str],
    tokens: dict[str, str],  # noqa: F811
    engine: AsyncEngine,
) -> None:
    pending_code = await get_code(authed, auth_params)
    assert await works_on_mcp(engine, tokens["access_token"])

    assert (await authed.delete("/api/connections/film-assistant")).status_code == 204

    assert not await works_on_mcp(engine, tokens["access_token"])
    refused = await refresh(authed, auth_params, tokens["refresh_token"])
    assert refused.json()["error"] == "invalid_grant"
    spent = await exchange(authed, pending_code, auth_params)
    assert spent.json()["error"] == "invalid_grant"
    assert (await authed.get("/api/connections")).json() == []
    assert (await authed.delete("/api/connections/film-assistant")).status_code == 404


async def test_a_token_cannot_see_or_revoke_apps(
    authed: AsyncClient,
    tokens: dict[str, str],  # noqa: F811
) -> None:
    created = await authed.post("/api/tokens", json={"name": "t", "scopes": ["films:write"]})
    pat = {"Authorization": f"Bearer {created.json()['token']}"}
    assert (await authed.get("/api/connections", headers=pat)).status_code == 403
    assert (await authed.delete("/api/connections/film-assistant", headers=pat)).status_code == 403
