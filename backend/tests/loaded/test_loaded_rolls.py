"""Film loaded in a camera: it leaves stock at loading, not at development."""

import asyncio
from typing import Any

from httpx import AsyncClient

from tests.stock.test_non_negative import purchase, stock_of

URL = "/api/loaded-rolls"


def load_body(g: dict[str, str], **over: Any) -> dict[str, Any]:
    return {
        "camera_id": g["camera"],
        "film_id": g["film"],
        "format_id": g["format35"],
        "ei": 1600,
        "loaded_on": "2026-12-12",
    } | over


async def load(client: AsyncClient, g: dict[str, str], **over: Any) -> dict[str, Any]:
    resp = await client.post(URL, json=load_body(g, **over))
    assert resp.status_code == 201, resp.text
    return resp.json()  # type: ignore[no-any-return]


async def loaded(client: AsyncClient) -> list[dict[str, Any]]:
    resp = await client.get(URL)
    assert resp.status_code == 200, resp.text
    return resp.json()  # type: ignore[no-any-return]


async def by_id(client: AsyncClient) -> dict[str, dict[str, Any]]:
    return {r["id"]: r for r in await loaded(client)}


async def movements(client: AsyncClient, kind: str) -> list[dict[str, Any]]:
    resp = await client.get("/api/stock-movements", params={"kind": kind})
    return resp.json()["items"]  # type: ignore[no-any-return]


async def test_loading_takes_one_roll_from_stock(authed: AsyncClient, gear: dict[str, str]) -> None:
    await purchase(authed, gear, 2)
    roll = await load(authed, gear)
    assert roll["finished_on"] is None
    assert roll["stops_vs_box"] == "+2"
    assert (roll["camera"]["name"], roll["film"]["name"], roll["ei"]) == (
        "Nikon FM2",
        "Tri-X",
        1600,
    )
    assert await stock_of(authed, "Tri-X", "35mm") == 1
    assert (await authed.get("/api/rolls")).json()["total"] == 0  # not a developed roll


async def test_loading_without_stock_is_refused(authed: AsyncClient, gear: dict[str, str]) -> None:
    resp = await authed.post(URL, json=load_body(gear))
    assert resp.status_code == 409
    assert resp.json()["code"] == "insufficient_stock"
    assert await loaded(authed) == []


async def test_film_already_loaded_leaves_stock_alone(
    authed: AsyncClient, gear: dict[str, str]
) -> None:
    await purchase(authed, gear, 1)
    await load(authed, gear, counts_against_stock=False)
    assert await stock_of(authed, "Tri-X", "35mm") == 1


async def test_loading_again_finishes_the_previous_roll(
    authed: AsyncClient, gear: dict[str, str]
) -> None:
    await purchase(authed, gear, 3)
    first = await load(authed, gear)
    other = await load(authed, gear, camera_id=gear["camera2"])
    second = await load(authed, gear, loaded_on="2026-12-20")
    rows = await by_id(authed)
    assert rows[first["id"]]["finished_on"] == "2026-12-20"
    assert rows[second["id"]]["finished_on"] is None
    assert rows[other["id"]]["finished_on"] is None


async def test_keep_current_leaves_both_in_use(authed: AsyncClient, gear: dict[str, str]) -> None:
    await purchase(authed, gear, 2)
    await load(authed, gear)
    await load(authed, gear, loaded_on="2026-12-20", keep_current=True)
    assert [r["finished_on"] for r in await loaded(authed)] == [None, None]


async def test_backdated_load_finishes_previous_on_its_own_loading_date(
    authed: AsyncClient, gear: dict[str, str]
) -> None:
    await purchase(authed, gear, 2)
    first = await load(authed, gear)
    await load(authed, gear, loaded_on="2026-12-01")
    assert (await by_id(authed))[first["id"]]["finished_on"] == "2026-12-12"


async def test_finish_and_put_back(authed: AsyncClient, gear: dict[str, str]) -> None:
    await purchase(authed, gear, 2)
    roll = await load(authed, gear)
    for day in ("2026-12-20", None):
        resp = await authed.patch(f"{URL}/{roll['id']}", json={"finished_on": day})
        assert resp.status_code == 200, resp.text
        assert resp.json()["finished_on"] == day
        assert await stock_of(authed, "Tri-X", "35mm") == 1


async def test_finished_before_loaded_422(authed: AsyncClient, gear: dict[str, str]) -> None:
    await purchase(authed, gear, 1)
    roll = await load(authed, gear)
    resp = await authed.patch(f"{URL}/{roll['id']}", json={"finished_on": "2026-12-01"})
    assert resp.status_code == 422
    assert resp.json()["detail"] == "A roll cannot be finished before it was loaded."
    assert (await loaded(authed))[0]["finished_on"] is None


async def test_changing_the_film_moves_stock(authed: AsyncClient, gear: dict[str, str]) -> None:
    await purchase(authed, gear, 1)
    await purchase(authed, gear, 1, film="film2")
    roll = await load(authed, gear)
    resp = await authed.patch(f"{URL}/{roll['id']}", json={"film_id": gear["film2"]})
    assert resp.status_code == 200, resp.text
    assert resp.json()["film"]["name"] == "Portra"
    assert await stock_of(authed, "Tri-X", "35mm") == 1
    assert await stock_of(authed, "Portra", "35mm") == 0


async def test_changing_to_a_film_not_held_is_refused(
    authed: AsyncClient, gear: dict[str, str]
) -> None:
    await purchase(authed, gear, 1)
    roll = await load(authed, gear)
    resp = await authed.patch(f"{URL}/{roll['id']}", json={"film_id": gear["film2"]})
    assert resp.status_code == 409
    assert (await loaded(authed))[0]["film"]["name"] == "Tri-X"


async def test_null_only_clears_optional_fields(authed: AsyncClient, gear: dict[str, str]) -> None:
    await purchase(authed, gear, 1)
    roll = await load(authed, gear, notes="expired 2019")
    url = f"{URL}/{roll['id']}"
    assert (await authed.patch(url, json={"notes": None})).json()["notes"] is None
    assert (await authed.patch(url, json={"film_id": None})).status_code == 422


async def test_remove_back_to_stock(authed: AsyncClient, gear: dict[str, str]) -> None:
    await purchase(authed, gear, 1)
    roll = await load(authed, gear)
    resp = await authed.delete(f"{URL}/{roll['id']}", params={"outcome": "restock"})
    assert resp.status_code == 204
    assert await stock_of(authed, "Tri-X", "35mm") == 1
    assert await loaded(authed) == []


async def test_remove_as_wasted(authed: AsyncClient, gear: dict[str, str]) -> None:
    await purchase(authed, gear, 2)
    roll = await load(authed, gear)
    resp = await authed.delete(f"{URL}/{roll['id']}", params={"outcome": "wasted"})
    assert resp.status_code == 204
    assert await stock_of(authed, "Tri-X", "35mm") == 1
    assert await loaded(authed) == []
    [gone] = await movements(authed, "given_away")
    assert (gone["rolls"], gone["notes"]) == (-1, "Wasted in Nikon FM2")


async def test_wasted_uncounted_roll_records_no_movement(
    authed: AsyncClient, gear: dict[str, str]
) -> None:
    await purchase(authed, gear, 1)
    roll = await load(authed, gear, counts_against_stock=False)
    resp = await authed.delete(f"{URL}/{roll['id']}", params={"outcome": "wasted"})
    assert resp.status_code == 204
    assert await stock_of(authed, "Tri-X", "35mm") == 1
    assert await movements(authed, "given_away") == []


async def test_remove_needs_an_outcome(authed: AsyncClient, gear: dict[str, str]) -> None:
    await purchase(authed, gear, 1)
    roll = await load(authed, gear)
    assert (await authed.delete(f"{URL}/{roll['id']}")).status_code == 422
    assert len(await loaded(authed)) == 1


async def test_unknown_loaded_roll_404(authed: AsyncClient, gear: dict[str, str]) -> None:
    url = f"{URL}/00000000-0000-0000-0000-000000000000"
    resp = await authed.patch(url, json={"ei": 400})
    assert resp.status_code == 404
    assert resp.json()["detail"].startswith("That roll is no longer loaded or waiting.")
    assert (await authed.delete(url, params={"outcome": "restock"})).status_code == 404


async def test_archived_camera_422(authed: AsyncClient, gear: dict[str, str]) -> None:
    await purchase(authed, gear, 1)
    await authed.post(f"/api/cameras/{gear['camera']}/archive")
    resp = await authed.post(URL, json=load_body(gear))
    assert resp.status_code == 422
    assert resp.json()["detail"] == "The camera 'Nikon FM2' is archived."


async def test_changing_to_an_archived_camera_422(
    authed: AsyncClient, gear: dict[str, str]
) -> None:
    await purchase(authed, gear, 1)
    roll = await load(authed, gear)
    await authed.post(f"/api/cameras/{gear['camera2']}/archive")
    resp = await authed.patch(f"{URL}/{roll['id']}", json={"camera_id": gear["camera2"]})
    assert resp.status_code == 422


async def test_two_loads_of_the_last_roll(authed: AsyncClient, gear: dict[str, str]) -> None:
    await purchase(authed, gear, 1)
    replies = await asyncio.gather(
        authed.post(URL, json=load_body(gear)),
        authed.post(URL, json=load_body(gear, camera_id=gear["camera2"])),
    )
    assert sorted(r.status_code for r in replies) == [201, 409]
    assert await stock_of(authed, "Tri-X", "35mm") == 0


async def test_list_order(authed: AsyncClient, gear: dict[str, str]) -> None:
    """In cameras by name, then waiting with the longest wait first."""
    await purchase(authed, gear, 4)
    for camera, day in (
        ("camera", "2026-12-01"),
        ("camera", "2026-12-05"),
        ("camera", "2026-12-09"),
    ):
        await load(authed, gear, camera_id=gear[camera], loaded_on=day)
    await load(authed, gear, camera_id=gear["camera2"], loaded_on="2026-12-02")
    rows = [(r["camera"]["name"], r["loaded_on"], r["finished_on"]) for r in await loaded(authed)]
    assert rows == [
        ("Nikon FM2", "2026-12-09", None),
        ("Olympus XA", "2026-12-02", None),
        ("Nikon FM2", "2026-12-01", "2026-12-05"),
        ("Nikon FM2", "2026-12-05", "2026-12-09"),
    ]
