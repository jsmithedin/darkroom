"""Who may still use the app: ALLOWED_EMAILS applied to the users already created."""

from sqlalchemy import func, update
from sqlalchemy.ext.asyncio import AsyncSession

from app.models import User


async def sync_allowed_users(db: AsyncSession, allowed_emails: list[str]) -> None:
    """Switch each user on or off to match the list.

    Every session, personal access token and OAuth check refuses an inactive user, so this
    one flag covers them all. Nothing is deleted: putting an address back restores access.
    """
    allowed = [email.lower() for email in allowed_emails]
    await db.execute(update(User).values(is_active=func.lower(User.email).in_(allowed)))
    await db.commit()
