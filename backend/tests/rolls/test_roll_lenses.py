"""Several lenses per roll (#110): ordered, distinct, replaced as a whole, archive rules."""

import uuid
from typing import Any

import pytest
from httpx import AsyncClient
from sqlalchemy import text
from sqlalchemy.ext.asyncio import AsyncEngine

from tests.support import roll_body as roll


async def lens(authed: AsyncClient, name: str) -> str:
    resp = await authed.post("/api/lenses", json={"name": name})
    assert resp.status_code == 201, resp.text
    return str(resp.json()["id"])


def names(body: dict[str, Any]) -> list[str]:
    return [item["name"] for item in body["lenses"]]


async def test_roll_keeps_several_lenses_in_order(
    authed: AsyncClient, gear: dict[str, str]
) -> None:
    tele = await lens(authed, "135mm f/2.8")
    created = await authed.post("/api/rolls", json=roll(gear, lens_ids=[tele, gear["lens"]]))
    assert created.status_code == 201, created.text
    assert names(created.json()) == ["135mm f/2.8", "50mm f/1.8"]
    fetched = (await authed.get(f"/api/rolls/{created.json()['id']}")).json()
    assert names(fetched) == ["135mm f/2.8", "50mm f/1.8"]
    listed = (await authed.get("/api/rolls")).json()["items"][0]
    assert names(listed) == ["135mm f/2.8", "50mm f/1.8"]
    last = (await authed.get(f"/api/cameras/{gear['camera']}/last-roll")).json()
    assert names(last) == ["135mm f/2.8", "50mm f/1.8"]


async def test_patch_replaces_reorders_and_clears(
    authed: AsyncClient, gear: dict[str, str]
) -> None:
    wide = await lens(authed, "28mm f/2.8")
    tele = await lens(authed, "105mm f/2.5")
    rid = (await authed.post("/api/rolls", json=roll(gear, lens_ids=[gear["lens"], wide]))).json()[
        "id"
    ]
    untouched = await authed.patch(f"/api/rolls/{rid}", json={"subject": "Leith"})
    assert names(untouched.json()) == ["50mm f/1.8", "28mm f/2.8"]

    reordered = await authed.patch(f"/api/rolls/{rid}", json={"lens_ids": [wide, gear["lens"]]})
    assert reordered.status_code == 200, reordered.text
    assert names(reordered.json()) == ["28mm f/2.8", "50mm f/1.8"]

    swapped = await authed.patch(f"/api/rolls/{rid}", json={"lens_ids": [tele, wide]})
    assert names(swapped.json()) == ["105mm f/2.5", "28mm f/2.8"]

    cleared = await authed.patch(f"/api/rolls/{rid}", json={"lens_ids": []})
    assert cleared.json()["lenses"] == []
    assert (await authed.patch(f"/api/rolls/{rid}", json={"lens_ids": None})).status_code == 422


@pytest.mark.parametrize("problem", ["twice", "too_many", "unknown"])
async def test_lens_list_validated(authed: AsyncClient, gear: dict[str, str], problem: str) -> None:
    if problem == "twice":
        ids = [gear["lens"], gear["lens"]]
    elif problem == "too_many":
        ids = [str(uuid.uuid4()) for _ in range(11)]
    else:
        ids = [gear["lens"], str(uuid.uuid4())]
    resp = await authed.post("/api/rolls", json=roll(gear, lens_ids=ids))
    assert resp.status_code == 422, resp.text


async def test_archived_lens_may_stay_but_not_be_added(
    authed: AsyncClient, gear: dict[str, str]
) -> None:
    old = await lens(authed, "Old 35mm")
    rid = (await authed.post("/api/rolls", json=roll(gear, lens_ids=[old]))).json()["id"]
    await authed.post(f"/api/lenses/{old}/archive")

    kept = await authed.patch(f"/api/rolls/{rid}", json={"lens_ids": [old, gear["lens"]]})
    assert kept.status_code == 200, kept.text
    other = await lens(authed, "Another")
    await authed.post(f"/api/lenses/{other}/archive")
    refused = await authed.patch(f"/api/rolls/{rid}", json={"lens_ids": [old, other]})
    assert refused.status_code == 422
    assert "Another" in refused.json()["detail"]
    new = await authed.post("/api/rolls", json=roll(gear, lens_ids=[old]))
    assert new.status_code == 422


async def test_deleting_a_roll_removes_its_lens_links(
    authed: AsyncClient, gear: dict[str, str], engine: AsyncEngine
) -> None:
    rid = (await authed.post("/api/rolls", json=roll(gear))).json()["id"]
    assert (await authed.delete(f"/api/rolls/{rid}")).status_code == 204
    async with engine.connect() as conn:
        left = (await conn.execute(text("select count(*) from roll_lenses"))).scalar_one()
    assert left == 0
