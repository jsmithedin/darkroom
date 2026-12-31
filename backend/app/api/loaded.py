import uuid
from datetime import UTC, datetime
from typing import Annotated

from fastapi import APIRouter, Depends, HTTPException, Response
from sqlalchemy.ext.asyncio import AsyncSession

from app.auth.principal import (
    READ,
    WRITE,
    Principal,
    require_scope,
    require_session_principal,
)
from app.db import get_session
from app.schemas.loaded import LoadedRollIn, LoadedRollOut, LoadedRollUpdate
from app.services import loaded as svc
from app.services.audit import audit_rest_write
from app.services.rolls import InvalidReferenceError, NotFoundError
from app.services.settings import get_settings
from app.services.stats import london_today

router = APIRouter(prefix="/api/loaded-rolls", tags=["loaded rolls"])

Reader = Annotated[Principal, Depends(require_scope(READ))]
Writer = Annotated[Principal, Depends(require_scope(WRITE))]
# Deletes are for the person at the app, never a token.
Browser = Annotated[Principal, Depends(require_session_principal)]
Db = Annotated[AsyncSession, Depends(get_session)]


@router.get("")
async def list_loaded(_: Reader, db: Db) -> list[LoadedRollOut]:
    return [LoadedRollOut.model_validate(r) for r in await svc.list_loaded(db)]


@router.post("", status_code=201)
async def load_camera(body: LoadedRollIn, who: Writer, db: Db) -> LoadedRollOut:
    try:
        roll = await svc.load_camera(db, who, body)
    except InvalidReferenceError as exc:
        raise HTTPException(status_code=422, detail=str(exc)) from exc
    out = LoadedRollOut.model_validate(roll)
    return await audit_rest_write(db, who, "load_camera", "loaded_roll", out)


@router.patch("/{loaded_id}")
async def update_loaded(
    loaded_id: uuid.UUID, body: LoadedRollUpdate, who: Writer, db: Db
) -> LoadedRollOut:
    try:
        roll = await svc.update_loaded(db, who, loaded_id, body)
    except NotFoundError as exc:
        raise HTTPException(status_code=404, detail=str(exc)) from exc
    except (InvalidReferenceError, svc.InvalidLoadedRollError) as exc:
        raise HTTPException(status_code=422, detail=str(exc)) from exc
    out = LoadedRollOut.model_validate(roll)
    return await audit_rest_write(db, who, "update_loaded_roll", "loaded_roll", out)


@router.delete("/{loaded_id}", status_code=204)
async def remove_loaded(
    loaded_id: uuid.UUID, outcome: svc.Outcome, who: Browser, db: Db
) -> Response:
    settings = await get_settings(db)
    today = london_today(datetime.now(UTC), settings.timezone)
    try:
        await svc.remove_loaded(db, who, loaded_id, outcome, today)
    except NotFoundError as exc:
        raise HTTPException(status_code=404, detail=str(exc)) from exc
    return Response(status_code=204)
