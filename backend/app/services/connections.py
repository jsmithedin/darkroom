"""The apps a person has let in through OAuth."""

import uuid
from datetime import UTC, datetime

from pydantic import BaseModel
from sqlalchemy import delete, func, select, update
from sqlalchemy.ext.asyncio import AsyncSession

from app.models import OAuthClient, OAuthCode, OAuthToken


class Connection(BaseModel):
    client_id: str
    name: str
    scopes: list[str]
    connected_at: datetime
    last_refreshed_at: datetime
    expires_at: datetime  # unless it refreshes again before then


async def list_connections(db: AsyncSession, user_id: uuid.UUID) -> list[Connection]:
    """One entry per app that still holds a usable refresh token."""
    now = datetime.now(UTC)
    rows = await db.execute(
        select(OAuthToken, OAuthClient.name)
        .join(OAuthClient, OAuthClient.id == OAuthToken.client_id)
        .where(OAuthToken.user_id == user_id)
        .order_by(OAuthToken.created_at)
    )
    first_seen: dict[uuid.UUID, datetime] = {}  # per sign-in (token family)
    live: dict[str, Connection] = {}
    for token, name in rows:
        since = first_seen.setdefault(token.family_id, token.created_at)
        if token.revoked_at or token.rotated_at or token.refresh_expires_at <= now:
            continue
        seen = live.get(token.client_id)
        live[token.client_id] = Connection(
            client_id=token.client_id,
            name=name,
            scopes=sorted(set(token.scopes) | set(seen.scopes if seen else [])),
            connected_at=min(since, seen.connected_at) if seen else since,
            last_refreshed_at=token.created_at,  # rows come oldest first
            expires_at=max(token.refresh_expires_at, seen.expires_at if seen else now),
        )
    return sorted(live.values(), key=lambda c: c.last_refreshed_at, reverse=True)


async def revoke_connection(db: AsyncSession, user_id: uuid.UUID, client_id: str) -> bool:
    """Revoke everything the app holds. False if it held nothing usable."""
    if client_id not in {c.client_id for c in await list_connections(db, user_id)}:
        return False
    await db.execute(
        update(OAuthToken)
        .where(
            OAuthToken.user_id == user_id,
            OAuthToken.client_id == client_id,
            OAuthToken.revoked_at.is_(None),
        )
        .values(revoked_at=func.now())
    )
    # a code already handed out but not yet exchanged would start a new grant
    await db.execute(
        delete(OAuthCode).where(
            OAuthCode.user_id == user_id,
            OAuthCode.client_id == client_id,
            OAuthCode.consumed_at.is_(None),
        )
    )
    await db.commit()
    return True
