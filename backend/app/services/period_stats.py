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

from sqlalchemy import func, select
from sqlalchemy.ext.asyncio import AsyncSession

from app.models import Camera, Developer, Film, Format, Roll
from app.schemas.stats import (
    BreakdownRow,
    CompareRow,
    MonthPoint,
    Period,
    PeriodPoint,
    PeriodStats,
    YearComparison,
    YearSummary,
)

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


# This year and up to four before it.
MAX_YEARS = 5


def _months(facts: list[RollFact], end: date) -> list[MonthPoint]:
    points = _points(facts, date(end.year, 1, 1), end, date(end.year, 12, 31))
    return [MonthPoint(month=p.month, count=p.count, cumulative=p.cumulative) for p in points]


async def compare_years(db: AsyncSession, today: date, whole_years: bool = False) -> YearComparison:
    """This year beside the ones before it, newest first.

    Every year is counted to today's date unless `whole_years`, which counts finished years
    in full. Years before the first logged roll are left out; a year with no rolls is zero.
    """
    first_day = await db.scalar(select(func.min(Roll.dev_date)).where(Roll.dev_date <= today))
    first_year = first_day.year if first_day else today.year
    oldest = max(first_year, today.year - MAX_YEARS + 1)
    facts = await roll_facts(db, date(oldest, 1, 1), today)

    ends = {
        year: date(year, 12, 31) if whole_years and year < today.year else same_day(today, year)
        for year in range(today.year, oldest - 1, -1)
    }
    by_year = {
        year: [fact for fact in facts if fact.day.year == year and fact.day <= end]
        for year, end in ends.items()
    }
    return YearComparison(
        whole_years=whole_years,
        today=today,
        years=[
            YearSummary(
                year=year,
                end=ends[year],
                rolls=len(rolls),
                films=len(tally(rolls, "film")),
                cameras=len(tally(rolls, "camera")),
                monthly=_months(rolls, ends[year]),
            )
            for year, rolls in by_year.items()
        ],
        breakdowns={kind: _compared(list(by_year.values()), kind) for kind in KINDS},
    )


def _compared(years: list[list[RollFact]], kind: str) -> list[CompareRow]:
    tallies = [tally(rolls, kind) for rolls in years]
    rows = [
        CompareRow(
            id=item[0],
            name=item[1],
            counts=(counts := [t[item] for t in tallies]),
            change=counts[0] - counts[1] if len(counts) > 1 else None,
        )
        for item in set().union(*tallies)
    ]
    return sorted(rows, key=lambda row: ([-count for count in row.counts], row.name.lower()))
