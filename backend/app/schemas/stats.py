from datetime import date
from typing import Literal
from uuid import UUID

from pydantic import BaseModel


class MonthPoint(BaseModel):
    month: int
    count: int
    cumulative: int | None


class YtdCompare(BaseModel):
    this_year: int
    last_year_to_date: int


class BreakdownRow(BaseModel):
    id: UUID | None = None
    name: str
    count: int


class Stats(BaseModel):
    year: int
    monthly: list[MonthPoint]
    previous_monthly: list[MonthPoint]
    ytd: YtdCompare
    breakdowns: dict[str, list[BreakdownRow]]


Period = Literal["year", "last12"]


class PeriodPoint(BaseModel):
    year: int
    month: int
    count: int
    cumulative: int | None  # null for months still to come


class PeriodStats(BaseModel):
    """Rolls developed this year or in the last 12 months, up to `end` (today)."""

    period: Period
    start: date
    end: date
    total: int
    previous_total: int  # the same dates last year, or the 12 months before
    points: list[PeriodPoint]
    breakdowns: dict[str, list[BreakdownRow]]


class YearSummary(BaseModel):
    year: int
    end: date  # the last day counted
    rolls: int
    films: int  # different films
    cameras: int
    monthly: list[MonthPoint]  # twelve; cumulative is null after the month of `end`


class CompareRow(BaseModel):
    id: UUID | None = None
    name: str
    counts: list[int]  # one per year, in the order of `years`
    change: int | None  # this year less last year; null with one year


class YearComparison(BaseModel):
    whole_years: bool
    today: date
    years: list[YearSummary]  # newest first
    breakdowns: dict[str, list[CompareRow]]


class CameraIdle(BaseModel):
    camera_id: UUID
    name: str
    last_used: date | None


class SpendYear(BaseModel):
    year: int
    purchases_pence: int
    bulk_pence: int
    rolls: int
    cost_per_roll_pence: int | None


class LowStockFilm(BaseModel):
    id: UUID
    name: str
    type: str


class LowStockFormat(BaseModel):
    id: UUID
    name: str


class LowStock(BaseModel):
    """Film regularly developed and close to running out, with the figures behind the call."""

    film: LowStockFilm
    format: LowStockFormat
    rolls_remaining: int
    rolls_developed: int
    window_days: int
    days_of_stock: int  # rounded down
    # 35mm only: an unfinished bulk spool of this film exists, so loading cassettes may be the fix.
    on_bulk_spool: bool = False
