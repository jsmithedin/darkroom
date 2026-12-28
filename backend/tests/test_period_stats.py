from datetime import date

from httpx import AsyncClient
from sqlalchemy.ext.asyncio import AsyncSession

from app.services.period_stats import KINDS, get_period
from tests.support import add_roll

Gear = dict[str, str]


async def test_year_counts_to_today_against_the_same_date(
    authed: AsyncClient, gear: Gear, db_session: AsyncSession
) -> None:
    for day in ("2025-03-01", "2025-08-01", "2026-01-05", "2026-03-02", "2026-03-20"):
        await add_roll(authed, gear, day)
    stats = await get_period(db_session, "year", date(2026, 3, 10))
    assert (stats.start, stats.end) == (date(2026, 1, 1), date(2026, 3, 10))
    assert (stats.total, stats.previous_total) == (2, 1)  # 20 March is in the future
    assert [p.month for p in stats.points] == list(range(1, 13))
    assert [p.cumulative for p in stats.points] == [1, 1, 2] + [None] * 9
    assert stats.points[2].count == 1


async def test_year_to_29_february_compares_with_the_28th(
    authed: AsyncClient, gear: Gear, db_session: AsyncSession
) -> None:
    for day in ("2023-02-28", "2023-03-01", "2024-02-29"):
        await add_roll(authed, gear, day)
    stats = await get_period(db_session, "year", date(2024, 2, 29))
    assert (stats.total, stats.previous_total) == (1, 1)


async def test_last_12_months_is_365_days(
    authed: AsyncClient, gear: Gear, db_session: AsyncSession
) -> None:
    for day in ("2024-12-28", "2024-12-29", "2025-12-28", "2025-12-29", "2026-12-28"):
        await add_roll(authed, gear, day)
    stats = await get_period(db_session, "last12", date(2026, 12, 28))
    assert (stats.start, stats.end) == (date(2025, 12, 29), date(2026, 12, 28))
    assert (stats.total, stats.previous_total) == (2, 2)
    assert (stats.points[0].year, stats.points[0].month) == (2025, 12)
    assert (stats.points[-1].year, stats.points[-1].month) == (2026, 12)
    assert len(stats.points) == 13  # the first month is a part month
    assert sum(p.count for p in stats.points) == stats.total
    assert stats.points[-1].cumulative == 2


async def test_last_12_months_can_span_exactly_twelve(db_session: AsyncSession) -> None:
    stats = await get_period(db_session, "last12", date(2026, 7, 31))
    assert (stats.points[0].year, stats.points[0].month) == (2025, 8)
    assert len(stats.points) == 12


async def test_period_on_new_years_day(
    authed: AsyncClient, gear: Gear, db_session: AsyncSession
) -> None:
    await add_roll(authed, gear, "2026-12-28")
    year = await get_period(db_session, "year", date(2027, 1, 1))
    assert (year.total, year.previous_total) == (0, 0)
    assert year.breakdowns["film"] == []
    recent = await get_period(db_session, "last12", date(2027, 1, 1))
    assert recent.total == 1


async def test_period_breakdowns_ranked_with_archived_items(
    authed: AsyncClient, gear: Gear, db_session: AsyncSession
) -> None:
    for camera in ("camera", "camera", "camera2"):
        await add_roll(authed, gear, "2026-02-01", camera_id=gear[camera])
    archived = await authed.post(f"/api/cameras/{gear['camera2']}/archive")
    assert archived.status_code == 200, archived.text
    stats = await get_period(db_session, "year", date(2026, 3, 1))
    assert set(stats.breakdowns) == set(KINDS)
    assert [(r.name, r.count) for r in stats.breakdowns["camera"]] == [
        ("Nikon FM2", 2),
        ("Olympus XA", 1),
    ]
    assert str(stats.breakdowns["camera"][0].id) == gear["camera"]
    assert all(sum(r.count for r in rows) == 3 for rows in stats.breakdowns.values())
    assert stats.breakdowns["source"][0].id is None


async def test_period_endpoint(authed: AsyncClient) -> None:
    result = await authed.get("/api/stats/period")
    assert result.status_code == 200, result.text
    assert result.json()["period"] == "year"
    bad = await authed.get("/api/stats/period", params={"period": "decade"})
    assert bad.status_code == 422


async def test_period_requires_sign_in(client: AsyncClient) -> None:
    assert (await client.get("/api/stats/period")).status_code == 401
