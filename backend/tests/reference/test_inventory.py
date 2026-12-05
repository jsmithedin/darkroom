"""Camera and lens inventory (#108): ownership status, mount, lens details, archiving."""

import pytest
from httpx import AsyncClient
from sqlalchemy import text
from sqlalchemy.exc import IntegrityError
from sqlalchemy.ext.asyncio import AsyncEngine

GEAR = ["cameras", "lenses"]


@pytest.mark.parametrize("kind", GEAR)
async def test_new_gear_is_owned_with_optional_mount(authed: AsyncClient, kind: str) -> None:
    body = (await authed.post(f"/api/{kind}", json={"name": "Thing"})).json()
    assert body["status"] == "owned"
    assert body["mount"] is None
    assert body["notes"] is None

    patched = await authed.patch(
        f"/api/{kind}/{body['id']}", json={"mount": "Nikon F", "notes": "Bought in Leith"}
    )
    assert patched.status_code == 200, patched.text
    assert patched.json()["mount"] == "Nikon F"
    assert patched.json()["notes"] == "Bought in Leith"


async def test_lens_details_roundtrip(authed: AsyncClient) -> None:
    resp = await authed.post(
        "/api/lenses",
        json={
            "name": "Nikkor 28-85",
            "mount": "Nikon F",
            "focal_min_mm": 28,
            "focal_max_mm": 85,
            "max_aperture": 3.5,
        },
    )
    assert resp.status_code == 201, resp.text
    body = resp.json()
    assert (body["focal_min_mm"], body["focal_max_mm"], body["max_aperture"]) == (28, 85, 3.5)

    prime = (
        await authed.post(
            "/api/lenses", json={"name": "50/1.4", "focal_min_mm": 50, "max_aperture": 1.4}
        )
    ).json()
    assert prime["focal_max_mm"] is None
    assert prime["max_aperture"] == 1.4


@pytest.mark.parametrize(
    "fields",
    [
        {"focal_min_mm": 0},
        {"focal_min_mm": 50, "focal_max_mm": 35},
        {"focal_max_mm": 85},  # a maximum needs a minimum
        {"max_aperture": 0},
        {"max_aperture": 1.234},
    ],
)
async def test_lens_details_validated(authed: AsyncClient, fields: dict[str, object]) -> None:
    resp = await authed.post("/api/lenses", json={"name": "Bad", **fields})
    assert resp.status_code == 422, fields


async def test_lens_focal_checked_against_stored_values_on_patch(authed: AsyncClient) -> None:
    lens = (
        await authed.post(
            "/api/lenses", json={"name": "Zoom", "focal_min_mm": 70, "focal_max_mm": 210}
        )
    ).json()
    resp = await authed.patch(f"/api/lenses/{lens['id']}", json={"focal_max_mm": 50})
    assert resp.status_code == 422
    assert "focal" in resp.json()["detail"]
    cleared = await authed.patch(
        f"/api/lenses/{lens['id']}", json={"focal_min_mm": None, "focal_max_mm": None}
    )
    assert cleared.status_code == 200
    assert cleared.json()["focal_min_mm"] is None


async def test_lens_fields_not_accepted_on_cameras(authed: AsyncClient) -> None:
    resp = await authed.post("/api/cameras", json={"name": "F2", "focal_min_mm": 50})
    assert resp.status_code == 422


@pytest.mark.parametrize("status", ["sold", "given_away", "broken"])
async def test_status_other_than_owned_archives(authed: AsyncClient, status: str) -> None:
    cam = (await authed.post("/api/cameras", json={"name": "Pentax MX"})).json()
    gone = (await authed.patch(f"/api/cameras/{cam['id']}", json={"status": status})).json()
    assert gone["status"] == status
    assert gone["archived_at"] is not None
    assert cam["id"] not in [c["id"] for c in (await authed.get("/api/cameras")).json()]

    back = (await authed.patch(f"/api/cameras/{cam['id']}", json={"status": "owned"})).json()
    assert back["status"] == "owned"
    assert back["archived_at"] is None


async def test_created_as_sold_is_archived(authed: AsyncClient) -> None:
    lens = (await authed.post("/api/lenses", json={"name": "Old", "status": "sold"})).json()
    assert lens["archived_at"] is not None


async def test_owned_item_can_still_be_archived_by_hand(authed: AsyncClient) -> None:
    cam = (await authed.post("/api/cameras", json={"name": "Shelf queen"})).json()
    archived = (await authed.post(f"/api/cameras/{cam['id']}/archive")).json()
    assert archived["status"] == "owned"
    assert archived["archived_at"] is not None
    # A status change between gone states keeps the original archive time.
    sold = (await authed.patch(f"/api/cameras/{cam['id']}", json={"status": "sold"})).json()
    assert sold["archived_at"] == archived["archived_at"]


async def test_unarchive_of_gone_item_refused(authed: AsyncClient) -> None:
    lens = (await authed.post("/api/lenses", json={"name": "Sold one", "status": "sold"})).json()
    resp = await authed.post(f"/api/lenses/{lens['id']}/unarchive")
    assert resp.status_code == 409
    assert "owned" in resp.json()["detail"]


@pytest.mark.parametrize("bad", ["lost", None])
async def test_status_validated(authed: AsyncClient, bad: object) -> None:
    cam = (await authed.post("/api/cameras", json={"name": "C"})).json()
    resp = await authed.patch(f"/api/cameras/{cam['id']}", json={"status": bad})
    if bad is None:  # null means unchanged, as for the other non-nullable columns
        assert resp.json()["status"] == "owned"
    else:
        assert resp.status_code == 422


async def test_status_not_accepted_on_other_kinds(authed: AsyncClient) -> None:
    resp = await authed.post("/api/developers", json={"name": "D-76", "status": "owned"})
    assert resp.status_code == 422


async def test_database_enforces_gone_means_archived(
    authed: AsyncClient, engine: AsyncEngine
) -> None:
    cam = (await authed.post("/api/cameras", json={"name": "Check"})).json()
    async with engine.connect() as conn:
        with pytest.raises(IntegrityError):
            await conn.execute(
                text("update cameras set status = 'sold' where id = :id"), {"id": cam["id"]}
            )


async def test_inventory_lists_owned_by_default_sorted_by_mount(authed: AsyncClient) -> None:
    await authed.post("/api/cameras", json={"name": "Nikon FM2", "mount": "Nikon F"})
    await authed.post("/api/cameras", json={"name": "Mamiya 645", "mount": "Mamiya 645"})
    await authed.post("/api/cameras", json={"name": "XA", "status": "sold"})
    shelved = (await authed.post("/api/cameras", json={"name": "Shelved"})).json()
    await authed.post(f"/api/cameras/{shelved['id']}/archive")
    await authed.post("/api/lenses", json={"name": "50/1.8", "mount": "Nikon F"})

    owned = (await authed.get("/api/inventory")).json()
    # Archived-but-owned gear is still owned; no mount sorts last.
    assert [c["name"] for c in owned["cameras"]] == ["Mamiya 645", "Nikon FM2", "Shelved"]
    assert [lens["name"] for lens in owned["lenses"]] == ["50/1.8"]

    sold = (await authed.get("/api/inventory", params={"status": "sold"})).json()
    assert [c["name"] for c in sold["cameras"]] == ["XA"]
    everything = (await authed.get("/api/inventory", params={"status": "all"})).json()
    assert len(everything["cameras"]) == 4
    assert (await authed.get("/api/inventory", params={"status": "lost"})).status_code == 422


async def test_inventory_needs_read_scope(client: AsyncClient) -> None:
    assert (await client.get("/api/inventory")).status_code == 401
