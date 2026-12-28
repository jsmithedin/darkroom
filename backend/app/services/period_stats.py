"""Tallies of developed rolls over a period, counted in Python from one query.

A single user logs tens of rolls a year, so fetching them and counting is simpler than one
aggregate per breakdown, and every figure comes from the same snapshot.
"""

from calendar import monthrange
from collections import Counter
from collections.abc import Iterable
from dataclasses import dataclass
from datetime import date, timedelta
from uuid import UUID

from sqlalchemy import select
from sqlalchemy.ext.asyncio import AsyncSession

from app.models import Camera, Developer, Film, Format, Roll
from app.schemas.stats import BreakdownRow, Period, PeriodPoint, PeriodStats

KINDS = ("camera", "film", "developer", "format", "type", "source")
YEAR_DAYS = 365

Item = tuple[UUID | None, str]


@dataclass(frozen=True)
class RollFact:
    day: date
    items: dict[str, Item]  # kind -> (id, name); type and source have no id


async def roll_facts(db: AsyncSession, start: date, end: date) -> list[RollFact]:
    rows = await db.execute(
        select(
            Roll.dev_date,
            Camera.id,
            Camera.name,
            Film.id,
            Film.name,
            Film.type,
            Developer.id,
            Developer.name,
            Format.id,
            Format.name,
            Roll.source,
        )
        .join(Camera, Camera.id == Roll.camera_id)
        .join(Film, Film.id == Roll.film_id)
        .join(Developer, Developer.id == Roll.developer_id)
        .join(Format, Format.id == Roll.format_id)
        .where(Roll.dev_date.between(start, end))
    )
    return [
        RollFact(
            day,
            {
                "camera": (camera_id, camera),
                "film": (film_id, film),
                "developer": (developer_id, developer),
                "format": (format_id, fmt),
                "type": (None, film_type),
                "source": (None, source),
            },
        )
        for (
            day,
            camera_id,
            camera,
            film_id,
            film,
            film_type,
            developer_id,
            developer,
            format_id,
            fmt,
            source,
        ) in rows
    ]


def same_day(day: date, year: int) -> date:
    """The same date in another year; 29 February becomes the 28th in a common year."""
    return date(year, day.month, min(day.day, monthrange(year, day.month)[1]))


def tally(facts: Iterable[RollFact], kind: str) -> Counter[Item]:
    return Counter(fact.items[kind] for fact in facts)


def _ranked(facts: list[RollFact], kind: str) -> list[BreakdownRow]:
    counts = tally(facts, kind)
    ordered = sorted(counts.items(), key=lambda row: (-row[1], row[0][1].lower()))
    return [BreakdownRow(id=item_id, name=name, count=count) for (item_id, name), count in ordered]


def _points(facts: list[RollFact], start: date, end: date, last: date) -> list[PeriodPoint]:
    """One point per calendar month from `start` to `last`; no running total after `end`."""
    counts = Counter((fact.day.year, fact.day.month) for fact in facts)
    points = []
    cumulative = 0
    year, month = start.year, start.month
    while (year, month) <= (last.year, last.month):
        count = counts[year, month]
        cumulative += count
        past = (year, month) <= (end.year, end.month)
        points.append(
            PeriodPoint(
                year=year, month=month, count=count, cumulative=cumulative if past else None
            )
        )
        year, month = (year + 1, 1) if month == 12 else (year, month + 1)
    return points


async def get_period(db: AsyncSession, period: Period, today: date) -> PeriodStats:
    """Rolls developed this year or in the last 12 months, and the total for the one before."""
    if period == "year":
        start, last = date(today.year, 1, 1), date(today.year, 12, 31)
        previous_start = date(today.year - 1, 1, 1)
        previous_end = same_day(today, today.year - 1)
    else:
        start, last = today - timedelta(days=YEAR_DAYS - 1), today
        previous_start = start - timedelta(days=YEAR_DAYS)
        previous_end = start - timedelta(days=1)
    facts = await roll_facts(db, previous_start, today)
    current = [fact for fact in facts if fact.day >= start]
    return PeriodStats(
        period=period,
        start=start,
        end=today,
        total=len(current),
        previous_total=sum(fact.day <= previous_end for fact in facts),
        points=_points(current, start, today, last),
        breakdowns={kind: _ranked(current, kind) for kind in KINDS},
    )
