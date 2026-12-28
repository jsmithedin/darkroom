from datetime import UTC, datetime
from typing import Annotated

from fastapi import APIRouter, Depends, Query
from sqlalchemy.ext.asyncio import AsyncSession

from app.auth.principal import READ, Principal, require_scope
from app.db import get_session
from app.schemas.stats import (
    CameraIdle,
    LowStock,
    Period,
    PeriodStats,
    SpendYear,
    Stats,
    YearComparison,
)
from app.services import period_stats as period_svc
from app.services import stats as svc
from app.services.settings import get_settings

router = APIRouter(prefix="/api/stats", tags=["stats"])

Reader = Annotated[Principal, Depends(require_scope(READ))]
Db = Annotated[AsyncSession, Depends(get_session)]


@router.get("")
async def read_stats(
    _: Reader, db: Db, year: Annotated[int | None, Query(ge=1900, le=2200)] = None
) -> Stats:
    settings = await get_settings(db)
    today = svc.london_today(datetime.now(UTC), settings.timezone)
    return await svc.get_stats(db, today.year if year is None else year, today)


@router.get("/period")
async def read_period(_: Reader, db: Db, period: Period = "year") -> PeriodStats:
    settings = await get_settings(db)
    today = svc.london_today(datetime.now(UTC), settings.timezone)
    return await period_svc.get_period(db, period, today)


@router.get("/compare")
async def read_comparison(_: Reader, db: Db, whole_years: bool = False) -> YearComparison:
    settings = await get_settings(db)
    today = svc.london_today(datetime.now(UTC), settings.timezone)
    return await period_svc.compare_years(db, today, whole_years)


@router.get("/camera-idle")
async def read_camera_idle(_: Reader, db: Db) -> list[CameraIdle]:
    settings = await get_settings(db)
    today = svc.london_today(datetime.now(UTC), settings.timezone)
    return await svc.camera_idle(db, today)


@router.get("/spend")
async def read_spend(_: Reader, db: Db) -> list[SpendYear]:
    settings = await get_settings(db)
    today = svc.london_today(datetime.now(UTC), settings.timezone)
    return await svc.spend(db, today)


@router.get("/low-stock")
async def read_low_stock(_: Reader, db: Db) -> list[LowStock]:
    settings = await get_settings(db)
    today = svc.london_today(datetime.now(UTC), settings.timezone)
    return await svc.low_stock(db, today)
