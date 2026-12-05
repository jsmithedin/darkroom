import uuid
from datetime import UTC, datetime
from typing import Any, Literal

from sqlalchemy import select
from sqlalchemy.exc import IntegrityError
from sqlalchemy.ext.asyncio import AsyncSession

from app.models.reference import MODELS, Camera, GearItem, Lens, NamedItem, RefKind


class NotFoundError(Exception):
    """No such reference item."""


class DuplicateNameError(Exception):
    """Another item of this kind already has the name."""


class InvalidItemError(Exception):
    """The fields contradict each other (for example a lens focal range that runs backwards)."""


class GoneItemError(Exception):
    """The camera or lens is sold, given away or broken, so it cannot be unarchived."""


# Columns that are not nullable: a null in a PATCH means "unchanged".
_NOT_NULL = {"name", "type", "box_iso", "fixed_lens", "status"}


_SINGULAR = {
    RefKind.CAMERAS: "camera",
    RefKind.LENSES: "lens",
    RefKind.DEVELOPERS: "developer",
    RefKind.FILTERS: "filter",
    RefKind.FILMS: "film",
    RefKind.FORMATS: "format",
}


def _duplicate(kind: RefKind, name: str, archived: bool) -> DuplicateNameError:
    note = " It is archived; unarchive it instead." if archived else ""
    return DuplicateNameError(f"A {_SINGULAR[kind]} named '{name}' already exists.{note}")


async def list_items(
    db: AsyncSession, kind: RefKind, include_archived: bool = False
) -> list[NamedItem]:
    model = MODELS[kind]
    stmt = select(model).order_by(model.name)
    if not include_archived:
        stmt = stmt.where(model.archived_at.is_(None))
    return list((await db.execute(stmt)).scalars())


async def get_item(db: AsyncSession, kind: RefKind, item_id: uuid.UUID) -> NamedItem:
    item = await db.get(MODELS[kind], item_id)
    if item is None:
        raise NotFoundError(f"No such {_SINGULAR[kind]}.")
    return item


async def _check_name_free(
    db: AsyncSession, kind: RefKind, name: str, exclude: uuid.UUID | None = None
) -> None:
    model = MODELS[kind]
    stmt = select(model).where(model.name == name)
    if exclude is not None:
        stmt = stmt.where(model.id != exclude)
    existing = (await db.execute(stmt)).scalars().first()
    if existing is not None:
        raise _duplicate(kind, name, existing.archived_at is not None)


async def _commit(db: AsyncSession, kind: RefKind, name: str) -> None:
    """Commit; a lost race on the unique name still comes back as a duplicate error."""
    try:
        await db.commit()
    except IntegrityError as exc:
        await db.rollback()
        raise _duplicate(kind, name, False) from exc


def _check_lens(item: NamedItem) -> None:
    if not isinstance(item, Lens) or item.focal_max_mm is None:
        return
    if item.focal_min_mm is None:
        raise InvalidItemError("A lens with a maximum focal length needs a minimum one too.")
    if item.focal_max_mm < item.focal_min_mm:
        raise InvalidItemError(
            f"The maximum focal length ({item.focal_max_mm} mm) is shorter than "
            f"the minimum ({item.focal_min_mm} mm)."
        )


def _sync_archive(item: NamedItem, was: str) -> None:
    """Gear that has gone is archived; gear that comes back to owned is unarchived."""
    if not isinstance(item, GearItem):
        return
    if item.status != "owned":
        if item.archived_at is None:
            item.archived_at = datetime.now(UTC)
    elif was != "owned":
        item.archived_at = None


async def create_item(
    db: AsyncSession, kind: RefKind, data: dict[str, Any], actor: uuid.UUID
) -> NamedItem:
    await _check_name_free(db, kind, data["name"])
    item = MODELS[kind](**data, created_by=actor, updated_by=actor)
    _check_lens(item)
    _sync_archive(item, "owned")
    db.add(item)
    await _commit(db, kind, data["name"])
    await db.refresh(item)
    return item


async def update_item(
    db: AsyncSession,
    kind: RefKind,
    item_id: uuid.UUID,
    data: dict[str, Any],
    actor: uuid.UUID,
) -> NamedItem:
    """Apply only the fields present in `data` (a PATCH)."""
    item = await get_item(db, kind, item_id)
    if data.get("name") is not None:
        await _check_name_free(db, kind, data["name"], exclude=item.id)
    was = getattr(item, "status", "owned")
    for key, value in data.items():
        if value is None and key in _NOT_NULL:
            continue
        setattr(item, key, value)
    try:
        _check_lens(item)
    except InvalidItemError:
        await db.rollback()  # do not leave the half-applied change in the session
        raise
    _sync_archive(item, was)
    item.updated_by = actor
    await _commit(db, kind, data.get("name") or item.name)
    await db.refresh(item)
    return item


async def archive_item(
    db: AsyncSession, kind: RefKind, item_id: uuid.UUID, actor: uuid.UUID
) -> NamedItem:
    item = await get_item(db, kind, item_id)
    if item.archived_at is None:
        item.archived_at = datetime.now(UTC)
        item.updated_by = actor
        await db.commit()
        await db.refresh(item)
    return item


async def unarchive_item(
    db: AsyncSession, kind: RefKind, item_id: uuid.UUID, actor: uuid.UUID
) -> NamedItem:
    item = await get_item(db, kind, item_id)
    if isinstance(item, GearItem) and item.status != "owned":
        raise GoneItemError(
            f"'{item.name}' is marked {item.status.replace('_', ' ')}; mark it owned first."
        )
    if item.archived_at is not None:
        item.archived_at = None
        item.updated_by = actor
        await db.commit()
        await db.refresh(item)
    return item


InventoryStatus = Literal["owned", "sold", "given_away", "broken", "all"]


async def inventory(
    db: AsyncSession, status: InventoryStatus = "owned"
) -> tuple[list[Camera], list[Lens]]:
    """Cameras and lenses with the given status (archived or not), by mount then name."""

    async def of[T: GearItem](model: type[T]) -> list[T]:
        stmt = select(model).order_by(model.mount.asc().nulls_last(), model.name)
        if status != "all":
            stmt = stmt.where(model.status == status)
        return list((await db.execute(stmt)).scalars())

    return await of(Camera), await of(Lens)
