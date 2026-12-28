"""Rolls in cameras and rolls waiting to be developed (#150).

Writers lock the loaded rows they touch first and the stock pairs second, always in that order
(`services/rolls.py` does the same when it develops one), so they cannot deadlock.
"""

import uuid
from datetime import date
from typing import Any, Literal

from sqlalchemy import select
from sqlalchemy.ext.asyncio import AsyncSession

from app.auth.identity import Principal
from app.models import Camera, LoadedRoll, StockMovement
from app.schemas.loaded import LoadedRollIn, LoadedRollUpdate
from app.services.rolls import check_refs, get_loaded_roll
from app.services.stock import Pair, assert_non_negative, lock_pairs

Outcome = Literal["restock", "wasted"]


class InvalidLoadedRollError(Exception):
    """The loaded roll is not acceptable as submitted."""


async def list_loaded(db: AsyncSession) -> list[LoadedRoll]:
    """Rolls in cameras by camera name, then those waiting, the longest wait first."""
    in_camera = LoadedRoll.finished_on.is_(None)
    rows = await db.execute(
        select(LoadedRoll)
        .join(Camera, Camera.id == LoadedRoll.camera_id)
        .order_by(
            in_camera.desc(),
            LoadedRoll.finished_on,
            Camera.name,
            LoadedRoll.loaded_on,
            LoadedRoll.created_at,
        )
    )
    return list(rows.scalars())


async def find_match(
    db: AsyncSession, camera_id: uuid.UUID, film_id: uuid.UUID, format_id: uuid.UUID
) -> LoadedRoll | None:
    """The loaded roll most likely to be the one just developed: waiting first, then oldest."""
    row = await db.execute(
        select(LoadedRoll)
        .where(
            LoadedRoll.camera_id == camera_id,
            LoadedRoll.film_id == film_id,
            LoadedRoll.format_id == format_id,
        )
        .order_by(LoadedRoll.finished_on.asc().nulls_last(), LoadedRoll.loaded_on)
        .limit(1)
    )
    return row.scalar_one_or_none()


async def load_camera(db: AsyncSession, actor: Principal, data: LoadedRollIn) -> LoadedRoll:
    """Take a roll from stock into a camera, finishing the roll already in it."""
    values = data.model_dump(exclude={"keep_current"})
    await check_refs(db, values, None)
    if not data.keep_current:
        current = await db.execute(
            select(LoadedRoll)
            .where(LoadedRoll.camera_id == data.camera_id, LoadedRoll.finished_on.is_(None))
            .order_by(LoadedRoll.id)
            .with_for_update(of=LoadedRoll)
        )
        for old in current.scalars():
            old.finished_on = max(old.loaded_on, data.loaded_on)
            old.updated_by = actor.user_id
    roll = LoadedRoll(**values, created_by=actor.user_id, updated_by=actor.user_id)
    pair: Pair = (roll.film_id, roll.format_id)
    before = await lock_pairs(db, [pair]) if roll.counts_against_stock else {}
    db.add(roll)
    await db.flush()
    if roll.counts_against_stock:
        await assert_non_negative(db, [pair], before)
    await db.commit()
    await db.refresh(roll)
    return roll


async def update_loaded(
    db: AsyncSession, actor: Principal, loaded_id: uuid.UUID, data: LoadedRollUpdate
) -> LoadedRoll:
    roll = await get_loaded_roll(db, loaded_id)
    values: dict[str, Any] = data.model_dump(exclude_unset=True)
    await check_refs(db, values, roll)
    finished_on: date | None = values.get("finished_on", roll.finished_on)
    if finished_on is not None and finished_on < values.get("loaded_on", roll.loaded_on):
        raise InvalidLoadedRollError("A roll cannot be finished before it was loaded.")

    old_pair: Pair = (roll.film_id, roll.format_id)
    old_counts = roll.counts_against_stock
    new_pair: Pair = (
        values.get("film_id", roll.film_id),
        values.get("format_id", roll.format_id),
    )
    new_counts = values.get("counts_against_stock", old_counts)
    before = await lock_pairs(db, [old_pair, new_pair])
    for key, value in values.items():
        setattr(roll, key, value)
    roll.updated_by = actor.user_id
    await db.flush()
    # As for a developed roll: stock only falls for a pair it did not count against before.
    if new_counts and (not old_counts or new_pair != old_pair):
        await assert_non_negative(db, [new_pair], before)
    await db.commit()
    await db.refresh(roll)
    return roll


async def remove_loaded(
    db: AsyncSession, actor: Principal, loaded_id: uuid.UUID, outcome: Outcome, today: date
) -> None:
    """Forget a loaded roll. Wasted film stays out of stock and shows in its history."""
    roll = await get_loaded_roll(db, loaded_id)
    await lock_pairs(db, [(roll.film_id, roll.format_id)])
    if outcome == "wasted" and roll.counts_against_stock:
        db.add(
            StockMovement(
                kind="given_away",
                film_id=roll.film_id,
                format_id=roll.format_id,
                occurred_on=today,
                rolls=-1,
                notes=f"Wasted in {roll.camera.name}",
                created_by=actor.user_id,
                updated_by=actor.user_id,
            )
        )
    await db.delete(roll)
    await db.commit()
