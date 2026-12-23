import asyncio
from datetime import UTC, datetime, timedelta
from uuid import UUID, uuid4

import pytest
from httpx import AsyncClient
from sqlalchemy import select
from sqlalchemy.ext.asyncio import AsyncEngine, AsyncSession

from app.auth import oauth_server
from app.models import AuditEvent, OAuthClient, OAuthCode, OAuthToken, User, UserSession
from app.services import purge

NOW = datetime.now(UTC)
DAY = timedelta(days=1)


def client_row(name: str, age: timedelta = 40 * DAY) -> OAuthClient:
    return OAuthClient(
        id=name, name=name, redirect_uris=["https://c.example/cb"], created_at=NOW - age
    )


def token(client: str, user: UUID, family: UUID, expires: timedelta, **over: object) -> OAuthToken:
    key = uuid4().hex
    return OAuthToken(
        client_id=client,
        user_id=user,
        family_id=family,
        access_token_hash="a" + key,
        refresh_token_hash="r" + key,
        resource="x",
        scopes=[],
        access_expires_at=NOW,
        refresh_expires_at=NOW + expires,
        **over,
    )


def session(user: UUID, name: str, expires: timedelta, age: timedelta = DAY) -> UserSession:
    return UserSession(
        user_id=user,
        token_hash=name,
        csrf_token="c",
        created_at=NOW - age,
        expires_at=NOW + expires,
    )


def code(user: UUID, client: str, name: str, expires: timedelta) -> OAuthCode:
    return OAuthCode(
        client_id=client,
        user_id=user,
        code_hash=name,
        code_challenge="c",
        redirect_uri="r",
        resource="x",
        scopes=[],
        expires_at=NOW + expires,
    )


async def test_purge_removes_only_what_cannot_be_used(
    client: AsyncClient, engine: AsyncEngine
) -> None:
    dead, live = uuid4(), uuid4()
    async with AsyncSession(engine) as db:
        user = User(email="me@example.com", name="Me", google_sub="s")
        db.add(user)
        db.add_all(
            client_row(n) for n in ("dead", "live", "coded", "audited", "abandoned", "recent-code")
        )
        db.add(client_row("new", age=DAY))
        await db.flush()
        db.add_all(
            [
                session(user.id, "expired", -DAY),
                session(user.id, "too-old", DAY, age=91 * DAY),
                session(user.id, "good", DAY),
                code(user.id, "coded", "old", -2 * DAY),
                code(user.id, "recent-code", "recent", -timedelta(minutes=5)),
                token("dead", user.id, dead, -DAY, rotated_at=NOW),
                token("dead", user.id, dead, -DAY),
                # the rotated one has expired, but its family lives on
                token("live", user.id, live, -DAY, rotated_at=NOW),
                token("live", user.id, live, DAY),
                AuditEvent(
                    user_id=user.id,
                    via="oauth",
                    client_id="audited",
                    tool="t",
                    entity_type="e",
                    summary={},
                ),
            ]
        )
        await db.commit()

        counts = await purge.purge_expired(db)

        assert counts == {"sessions": 2, "codes": 1, "tokens": 2, "clients": 3}
        assert set(await db.scalars(select(UserSession.token_hash))) == {"good"}
        assert set(await db.scalars(select(OAuthCode.code_hash))) == {"recent"}
        assert set(await db.scalars(select(OAuthToken.family_id))) == {live}
        assert len(list(await db.scalars(select(OAuthToken)))) == 2
        assert set(await db.scalars(select(OAuthClient.id))) == {
            "live",
            "audited",
            "recent-code",
            "new",
        }


async def test_registration_evicts_the_oldest_unused_client_at_the_cap(
    client: AsyncClient, engine: AsyncEngine, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setattr(oauth_server, "UNUSED_CLIENT_LIMIT", 2)
    async with AsyncSession(engine) as db:
        db.add_all([client_row("oldest", 3 * DAY), client_row("older", 2 * DAY)])
        await db.commit()
    response = await client.post(
        "/oauth/register", json={"redirect_uris": ["https://c.example/cb"]}
    )
    assert response.status_code == 201, response.text
    async with AsyncSession(engine) as db:
        assert set(await db.scalars(select(OAuthClient.id))) == {
            "older",
            response.json()["client_id"],
        }


async def test_a_failing_purge_does_not_raise(monkeypatch: pytest.MonkeyPatch) -> None:
    logged: list[str] = []
    monkeypatch.setattr(purge.logger, "exception", logged.append)
    await purge.purge_once(None)  # type: ignore[arg-type]
    assert logged == ["could not purge expired sign-in data"]


async def test_daily_loop_purges_repeatedly(monkeypatch: pytest.MonkeyPatch) -> None:
    calls: list[object] = []

    async def record(engine: object) -> None:
        calls.append(engine)

    monkeypatch.setattr(purge, "purge_once", record)
    monkeypatch.setattr(purge, "INTERVAL", timedelta(0))
    task = asyncio.create_task(purge.purge_daily("engine"))  # type: ignore[arg-type]
    for _ in range(5):
        await asyncio.sleep(0.01)
    task.cancel()
    assert len(calls) > 1
