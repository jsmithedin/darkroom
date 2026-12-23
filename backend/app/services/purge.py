"""Delete sign-in data that can no longer be used."""

import asyncio
import logging
from datetime import UTC, datetime, timedelta

from sqlalchemy import CursorResult, delete, exists, func, or_, select
from sqlalchemy.ext.asyncio import AsyncEngine, AsyncSession, async_sessionmaker

from app.auth.sessions import ABSOLUTE
from app.models import AuditEvent, OAuthClient, OAuthCode, OAuthToken, UserSession

INTERVAL = timedelta(days=1)
# Kept a while after expiry: a code's id is what stops one consent form being approved twice.
CODE_GRACE = timedelta(days=1)
# A client that registered but holds nothing may still come back to sign in.
UNUSED_CLIENT_AGE = timedelta(days=30)

logger = logging.getLogger(__name__)


def unused_client() -> tuple[object, ...]:
    """Conditions for a client that holds no tokens or codes and appears nowhere in Activity."""
    return (
        ~exists().where(OAuthToken.client_id == OAuthClient.id),
        ~exists().where(OAuthCode.client_id == OAuthClient.id),
        ~exists().where(AuditEvent.client_id == OAuthClient.id),
    )


async def purge_expired(db: AsyncSession) -> dict[str, int]:
    """Remove dead sessions, codes, token families and unused clients; return the counts."""
    now = datetime.now(UTC)
    # Rotated tokens must outlive rotation, or replaying one would not revoke its family.
    dead_families = (
        select(OAuthToken.family_id)
        .group_by(OAuthToken.family_id)
        .having(func.max(OAuthToken.refresh_expires_at) <= now)
    )
    statements = {
        "sessions": delete(UserSession).where(
            or_(UserSession.expires_at <= now, UserSession.created_at <= now - ABSOLUTE)
        ),
        "codes": delete(OAuthCode).where(OAuthCode.expires_at <= now - CODE_GRACE),
        "tokens": delete(OAuthToken).where(OAuthToken.family_id.in_(dead_families)),
        "clients": delete(OAuthClient).where(
            OAuthClient.created_at <= now - UNUSED_CLIENT_AGE,
            *unused_client(),  # type: ignore[arg-type]
        ),
    }
    counts = {}
    for name, statement in statements.items():
        result = await db.execute(statement)
        assert isinstance(result, CursorResult)
        counts[name] = result.rowcount
    await db.commit()
    return counts


async def purge_once(engine: AsyncEngine) -> None:
    """One purge; a failure is logged and never stops the app."""
    try:
        async with async_sessionmaker(engine)() as db:
            logger.info("purged expired sign-in data: %s", await purge_expired(db))
    except Exception:
        logger.exception("could not purge expired sign-in data")


async def purge_daily(engine: AsyncEngine) -> None:
    while True:
        await asyncio.sleep(INTERVAL.total_seconds())
        await purge_once(engine)
