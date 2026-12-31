"""Over REST a token may write but not delete, and what it writes shows in Activity."""

from collections.abc import Awaitable, Callable
from typing import Any

from httpx import AsyncClient

from tests.support import roll_body

MakeClient = Callable[..., Awaitable[AsyncClient]]


async def ok(client: AsyncClient, method: str, url: str, body: Any = None) -> dict[str, Any]:
    resp = await client.request(method, url, json=body)
    assert resp.is_success, f"{method} {url}: {resp.text}"
    return resp.json()  # type: ignore[no-any-return]


async def activity(client: AsyncClient) -> list[dict[str, Any]]:
    return (await ok(client, "GET", "/api/audit-events?limit=100"))["items"]  # type: ignore[no-any-return]


async def every_write(client: AsyncClient, gear: dict[str, str], tag: str) -> dict[str, str]:
    """One successful call of each REST write; returns the delete URL of each deletable thing."""
    bought = await ok(
        client,
        "POST",
        "/api/stock-movements",
        {
            "kind": "purchase",
            "film_id": gear["film"],
            "format_id": gear["format35"],
            "occurred_on": "2026-11-01",
            "rolls": 10,
            "cost_pence": 100,
        },
    )
    movement = f"/api/stock-movements/{bought['id']}"
    await ok(client, "PATCH", movement, {"notes": tag})
    adjusted = await ok(
        client,
        "POST",
        "/api/stock-adjustments",
        {
            "film_id": gear["film"],
            "format_id": gear["format35"],
            "occurred_on": "2026-11-02",
            "counted": 8,
        },
    )
    assert adjusted["counted_to"] == 8
    stocktake = {
        "batch_id": f"00000000-0000-0000-0000-0000000000{tag}",
        "occurred_on": "2026-11-03",
        "counts": [
            {"film_id": gear["film"], "format_id": gear["format35"], "expected": 8, "counted": 7}
        ],
    }
    await ok(client, "POST", "/api/stocktakes", stocktake)
    await ok(client, "POST", "/api/stocktakes", stocktake)  # a retry writes nothing
    roll = await ok(client, "POST", "/api/rolls", roll_body(gear))
    await ok(client, "PATCH", f"/api/rolls/{roll['id']}", {"subject": "x"})
    loaded = await ok(
        client,
        "POST",
        "/api/loaded-rolls",
        {
            "camera_id": gear["camera"],
            "film_id": gear["film"],
            "format_id": gear["format35"],
            "ei": 400,
            "loaded_on": "2026-11-04",
        },
    )
    await ok(client, "PATCH", f"/api/loaded-rolls/{loaded['id']}", {"finished_on": "2026-11-05"})
    spool = await ok(
        client,
        "POST",
        "/api/bulk-rolls",
        {"label": f"Spool {tag}", "film_id": gear["film"], "length_mm": 30000},
    )
    await ok(client, "PATCH", f"/api/bulk-rolls/{spool['id']}", {"label": f"Renamed {tag}"})
    ref = await ok(
        client,
        "POST",
        "/api/dev-time-refs",
        {"film_id": gear["film"], "developer_id": gear["developer"], "ei": int(tag), "minutes": 9},
    )
    await ok(client, "PATCH", f"/api/dev-time-refs/{ref['id']}", {"minutes": 10})
    lens = await ok(client, "POST", "/api/lenses", {"name": f"Lens {tag}"})
    await ok(client, "PATCH", f"/api/lenses/{lens['id']}", {"notes": "n"})
    await ok(client, "POST", f"/api/lenses/{lens['id']}/archive")
    await ok(client, "POST", f"/api/lenses/{lens['id']}/unarchive")
    await ok(client, "PATCH", "/api/settings", {"leader_mm": 260})
    return {
        "roll": f"/api/rolls/{roll['id']}",
        "loaded": f"/api/loaded-rolls/{loaded['id']}?outcome=restock",
        "movement": movement,
        "spool": f"/api/bulk-rolls/{spool['id']}",
        "ref": f"/api/dev-time-refs/{ref['id']}",
    }


EXPECTED = [
    "record_purchase",
    "update_stock_movement",
    "record_stock_adjustment",
    "record_stocktake",
    "log_roll",
    "update_roll",
    "load_camera",
    "update_loaded_roll",
    "create_bulk_roll",
    "update_bulk_roll",
    "add_dev_time_ref",
    "update_dev_time_ref",
    "add_reference_item",
    "update_reference_item",
    "archive_reference_item",
    "unarchive_reference_item",
    "update_settings",
]


async def test_token_writes_are_recorded(
    authed: AsyncClient, bearer_client: MakeClient, gear: dict[str, str]
) -> None:
    assert await activity(authed) == []  # the browser's own writes (the gear) are not
    async with await bearer_client("films:write") as token:
        await every_write(token, gear, "11")
    events = await activity(authed)
    assert sorted(e["tool"] for e in events) == sorted(EXPECTED)
    assert {e["via"] for e in events} == {"pat"} and {e["actor"] for e in events} == {"t"}


async def test_browser_writes_are_not_recorded(authed: AsyncClient, gear: dict[str, str]) -> None:
    await every_write(authed, gear, "12")
    assert await activity(authed) == []


async def test_only_a_browser_session_can_delete(
    authed: AsyncClient, bearer_client: MakeClient, gear: dict[str, str]
) -> None:
    urls = await every_write(authed, gear, "13")
    # a purchase nothing has used yet, so removing it cannot take stock below zero
    spare = await ok(
        authed,
        "POST",
        "/api/stock-movements",
        {
            "kind": "purchase",
            "film_id": gear["film2"],
            "format_id": gear["format35"],
            "occurred_on": "2026-11-01",
            "rolls": 1,
            "cost_pence": 1,
        },
    )
    urls["movement"] = f"/api/stock-movements/{spare['id']}"
    async with await bearer_client("films:write") as token:
        for url in urls.values():
            resp = await token.delete(url)
            assert resp.status_code == 403, f"{url}: {resp.status_code}"
    for url in urls.values():  # the roll first, so nothing is still referenced
        assert (await authed.delete(url)).status_code == 204, url
