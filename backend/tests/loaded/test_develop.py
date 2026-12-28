"""Developing a loaded roll turns it into a log entry without using stock again."""

import asyncio
from typing import Any

from httpx import AsyncClient, Response

from tests.loaded.test_loaded_rolls import URL, load, loaded
from tests.stock.test_non_negative import purchase, stock_of
from tests.support import roll_body

GONE = "That roll is no longer loaded or waiting. It may already have been logged."


async def develop(client: AsyncClient, g: dict[str, str], loaded_id: str, **over: Any) -> Response:
    body = roll_body(g, dev_date="2026-12-21", ei=1600, loaded_roll_id=loaded_id, **over)
    return await client.post("/api/rolls", json=body)


async def rolls_logged(client: AsyncClient) -> int:
    return int((await client.get("/api/rolls")).json()["total"])


async def test_developing_does_not_take_a_second_roll(
    authed: AsyncClient, gear: dict[str, str]
) -> None:
    await purchase(authed, gear, 1)
    roll = await load(authed, gear)
    resp = await develop(authed, gear, roll["id"])
    assert resp.status_code == 201, resp.text
    assert resp.json()["loaded_on"] == "2026-12-12"
    assert resp.json()["counts_against_stock"] is True
    assert await stock_of(authed, "Tri-X", "35mm") == 0
    assert await loaded(authed) == []


async def test_developing_a_waiting_roll(authed: AsyncClient, gear: dict[str, str]) -> None:
    await purchase(authed, gear, 1)
    roll = await load(authed, gear)
    await authed.patch(f"{URL}/{roll['id']}", json={"finished_on": "2026-12-20"})
    assert (await develop(authed, gear, roll["id"])).status_code == 201
    assert await loaded(authed) == []


async def test_a_roll_logged_directly_has_no_loading_date(
    authed: AsyncClient, gear: dict[str, str]
) -> None:
    await purchase(authed, gear, 2)
    await load(authed, gear)
    resp = await authed.post("/api/rolls", json=roll_body(gear))
    assert resp.status_code == 201
    assert resp.json()["loaded_on"] is None
    assert len(await loaded(authed)) == 1


async def test_uncounted_loaded_roll_stays_uncounted(
    authed: AsyncClient, gear: dict[str, str]
) -> None:
    await purchase(authed, gear, 1)
    roll = await load(authed, gear, counts_against_stock=False)
    resp = await develop(authed, gear, roll["id"], counts_against_stock=True)
    assert resp.status_code == 201
    assert resp.json()["counts_against_stock"] is False
    assert await stock_of(authed, "Tri-X", "35mm") == 1


async def test_correcting_the_film_moves_stock(authed: AsyncClient, gear: dict[str, str]) -> None:
    await purchase(authed, gear, 1)
    await purchase(authed, gear, 1, film="film2")
    roll = await load(authed, gear)
    assert (await develop(authed, gear, roll["id"], film_id=gear["film2"])).status_code == 201
    assert await stock_of(authed, "Tri-X", "35mm") == 1
    assert await stock_of(authed, "Portra", "35mm") == 0


async def test_correcting_to_a_film_not_held_is_refused(
    authed: AsyncClient, gear: dict[str, str]
) -> None:
    await purchase(authed, gear, 1)
    roll = await load(authed, gear)
    assert (await develop(authed, gear, roll["id"], film_id=gear["film2"])).status_code == 409
    assert [r["id"] for r in await loaded(authed)] == [roll["id"]]
    assert await rolls_logged(authed) == 0


async def test_developing_twice_at_once_logs_one_roll(
    authed: AsyncClient, gear: dict[str, str]
) -> None:
    await purchase(authed, gear, 3)
    roll = await load(authed, gear)
    replies = await asyncio.gather(*(develop(authed, gear, roll["id"]) for _ in range(2)))
    assert sorted(r.status_code for r in replies) == [201, 404]
    assert await rolls_logged(authed) == 1
    assert await stock_of(authed, "Tri-X", "35mm") == 2


async def test_camera_archived_while_loaded_can_still_be_developed(
    authed: AsyncClient, gear: dict[str, str]
) -> None:
    await purchase(authed, gear, 1)
    roll = await load(authed, gear)
    await authed.post(f"/api/cameras/{gear['camera']}/archive")
    await authed.post(f"/api/films/{gear['film']}/archive")
    resp = await develop(authed, gear, roll["id"])
    assert resp.status_code == 201, resp.text


async def test_a_different_archived_camera_is_still_refused(
    authed: AsyncClient, gear: dict[str, str]
) -> None:
    await purchase(authed, gear, 1)
    roll = await load(authed, gear)
    await authed.post(f"/api/cameras/{gear['camera2']}/archive")
    resp = await develop(authed, gear, roll["id"], camera_id=gear["camera2"])
    assert resp.status_code == 422
    assert resp.json()["detail"] == "The camera 'Olympus XA' is archived."
    assert len(await loaded(authed)) == 1


async def test_unknown_loaded_roll_404(authed: AsyncClient, gear: dict[str, str]) -> None:
    resp = await develop(authed, gear, "00000000-0000-0000-0000-000000000000")
    assert (resp.status_code, resp.json()["detail"]) == (404, GONE)
    assert await rolls_logged(authed) == 0


async def test_deleting_the_developed_roll_returns_it_to_stock(
    authed: AsyncClient, gear: dict[str, str]
) -> None:
    await purchase(authed, gear, 1)
    roll = await load(authed, gear)
    logged = (await develop(authed, gear, roll["id"])).json()
    assert (await authed.delete(f"/api/rolls/{logged['id']}")).status_code == 204
    assert await stock_of(authed, "Tri-X", "35mm") == 1


async def test_lens_archived_while_loaded_can_still_be_logged(
    authed: AsyncClient, gear: dict[str, str]
) -> None:
    await purchase(authed, gear, 1)
    roll = await load(authed, gear)
    await authed.post(f"/api/lenses/{gear['lens']}/archive")
    resp = await develop(authed, gear, roll["id"], lens_ids=[gear["lens"]])
    assert resp.status_code == 201, resp.text
    assert [lens["id"] for lens in resp.json()["lenses"]] == [gear["lens"]]


async def test_lens_archived_before_loading_is_refused(
    authed: AsyncClient, gear: dict[str, str]
) -> None:
    await purchase(authed, gear, 1)
    await authed.post(f"/api/lenses/{gear['lens']}/archive")
    roll = await load(authed, gear, loaded_on="2099-01-01")
    resp = await develop(authed, gear, roll["id"], lens_ids=[gear["lens"]])
    assert resp.status_code == 422
    assert "is archived" in resp.json()["detail"]
    assert len(await loaded(authed)) == 1
