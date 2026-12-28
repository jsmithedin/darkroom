from datetime import date

from httpx import AsyncClient
from sqlalchemy.ext.asyncio import AsyncSession

from app.services.period_stats import compare_years
from tests.support import add_roll

Gear = dict[str, str]
MID_2026 = date(2026, 6, 30)


async def test_compares_to_the_same_date_or_whole_years(
    authed: AsyncClient, gear: Gear, db_session: AsyncSession
) -> None:
    for day in ("2025-02-01", "2025-11-01", "2026-02-01", "2026-05-01"):
        await add_roll(authed, gear, day)
    to_date = await compare_years(db_session, MID_2026)
    assert [(y.year, y.end, y.rolls) for y in to_date.years] == [
        (2026, date(2026, 6, 30), 2),
        (2025, date(2025, 6, 30), 1),
    ]
    assert to_date.years[1].monthly[5].cumulative == 1
    assert to_date.years[1].monthly[6].cumulative is None
    whole = await compare_years(db_session, MID_2026, whole_years=True)
    assert [(y.end, y.rolls) for y in whole.years] == [
        (date(2026, 6, 30), 2),
        (date(2025, 12, 31), 2),
    ]
    assert whole.years[1].monthly[11].cumulative == 2


async def test_rows_keep_items_no_longer_used(
    authed: AsyncClient, gear: Gear, db_session: AsyncSession
) -> None:
    await add_roll(authed, gear, "2025-02-01", camera_id=gear["camera2"])
    await add_roll(authed, gear, "2025-02-02", camera_id=gear["camera2"])
    await add_roll(authed, gear, "2026-02-01")
    result = await compare_years(db_session, MID_2026)
    assert [(r.name, r.counts, r.change) for r in result.breakdowns["camera"]] == [
        ("Nikon FM2", [1, 0], 1),
        ("Olympus XA", [0, 2], -2),
    ]
    assert [(y.films, y.cameras) for y in result.years] == [(1, 1), (1, 1)]


async def test_five_years_at_most_and_empty_years_are_zero(
    authed: AsyncClient, gear: Gear, db_session: AsyncSession
) -> None:
    for day in ("2020-01-01", "2022-01-01", "2026-01-01"):
        await add_roll(authed, gear, day)
    result = await compare_years(db_session, MID_2026)
    assert [(y.year, y.rolls) for y in result.years] == [
        (2026, 1),
        (2025, 0),
        (2024, 0),
        (2023, 0),
        (2022, 1),
    ]


async def test_starts_at_the_first_logged_year(
    authed: AsyncClient, gear: Gear, db_session: AsyncSession
) -> None:
    empty = await compare_years(db_session, MID_2026)
    assert [y.year for y in empty.years] == [2026]
    await add_roll(authed, gear, "2026-09-01")  # in the future: not counted
    one = await compare_years(db_session, MID_2026)
    assert [(y.year, y.rolls) for y in one.years] == [(2026, 0)]
    await add_roll(authed, gear, "2025-01-05")
    new_year = await compare_years(db_session, date(2027, 1, 1), whole_years=True)
    assert [(y.year, y.rolls) for y in new_year.years] == [(2027, 0), (2026, 1), (2025, 1)]


async def test_one_year_has_no_change(
    authed: AsyncClient, gear: Gear, db_session: AsyncSession
) -> None:
    await add_roll(authed, gear, "2026-01-01")
    result = await compare_years(db_session, MID_2026)
    assert result.breakdowns["film"][0].change is None


async def test_29_february_counts_earlier_years_to_the_28th(
    authed: AsyncClient, gear: Gear, db_session: AsyncSession
) -> None:
    for day in ("2023-02-28", "2023-03-01", "2024-02-29"):
        await add_roll(authed, gear, day)
    result = await compare_years(db_session, date(2024, 2, 29))
    assert [(y.end, y.rolls) for y in result.years] == [
        (date(2024, 2, 29), 1),
        (date(2023, 2, 28), 1),
    ]


async def test_compare_endpoint(authed: AsyncClient, gear: Gear) -> None:
    result = await authed.get("/api/stats/compare")
    assert result.status_code == 200, result.text
    assert result.json()["whole_years"] is False
    whole = await authed.get("/api/stats/compare", params={"whole_years": True})
    assert whole.json()["whole_years"] is True


async def test_compare_requires_sign_in(client: AsyncClient) -> None:
    assert (await client.get("/api/stats/compare")).status_code == 401
