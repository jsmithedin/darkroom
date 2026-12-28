from collections.abc import Awaitable, Callable
from typing import Any

import pytest
from httpx import AsyncClient

from tests.mcp.conftest import McpEnv, call_tool, list_tools, seed

Session = Callable[[str], Awaitable[AsyncClient]]

WRITE_TOOLS = {
    "log_roll": {
        "dev_date": "2026-11-12",
        "camera": "Nikon FM2",
        "film": "Tri-X",
        "ei": 400,
        "developer": "HC-110",
    },
    "update_roll": {"roll_id": "00000000-0000-0000-0000-000000000000", "notes": "x"},
    "load_camera": {
        "camera": "Nikon FM2",
        "film": "Tri-X",
        "ei": 1600,
        "loaded_on": "2026-11-05",
    },
    "update_loaded_roll": {
        "loaded_roll_id": "00000000-0000-0000-0000-000000000000",
        "notes": "x",
    },
    "record_purchase": {
        "film": "Tri-X",
        "occurred_on": "2026-11-12",
        "rolls": 2,
        "cost_pence": 900,
    },
    "record_bulk_load": {"bulk_roll": "Bulk 1", "occurred_on": "2026-11-12", "rolls": 1},
    "record_given_away": {"film": "Tri-X", "occurred_on": "2026-11-12", "rolls": 1},
    "record_stock_adjustment": {"film": "Tri-X", "counted": 1, "occurred_on": "2026-11-12"},
    "create_bulk_roll": {"label": "Bulk 2", "film": "Tri-X", "length_mm": 30000},
    "update_bulk_roll": {"bulk_roll": "Bulk 1", "notes": "x"},
    "add_reference_item": {"kind": "lenses", "name": "85mm"},
    "update_gear": {"kind": "lenses", "item": "50mm f/1.8", "mount": "Nikon F"},
    "add_dev_time_ref": {"film": "Tri-X", "ei": 400, "developer": "HC-110", "minutes": 9},
    "update_dev_time_ref": {"ref_id": "00000000-0000-0000-0000-000000000000", "minutes": 9},
}


@pytest.fixture
async def env(mcp_env: McpEnv) -> McpEnv:
    await seed(mcp_env)
    return mcp_env


async def audit_events(env: McpEnv) -> list[dict[str, Any]]:
    async with env.client(await env.pat("films:read")) as c:
        resp = await c.get("/api/audit-events")
        assert resp.status_code == 200
        return resp.json()["items"]  # type: ignore[no-any-return]


async def test_write_tools_listed_with_descriptions(env: McpEnv, mcp_session: Session) -> None:
    session = await mcp_session(await env.pat("films:write"))
    try:
        tools = {t["name"]: t for t in await list_tools(session)}
    finally:
        await session.aclose()
    assert set(WRITE_TOOLS) <= set(tools)
    assert all(tools[name]["description"].strip() for name in WRITE_TOOLS)


@pytest.mark.parametrize("tool", sorted(WRITE_TOOLS))
async def test_every_write_tool_refuses_read_only_token(
    env: McpEnv, mcp_session: Session, tool: str
) -> None:
    session = await mcp_session(await env.pat("films:read"))
    try:
        result = await call_tool(session, tool, WRITE_TOOLS[tool])
    finally:
        await session.aclose()
    assert result["isError"] is True
    assert "films:write" in result["content"][0]["text"]
    assert await audit_events(env) == []


async def test_write_tool_creates_audit_event_with_token_id(
    env: McpEnv, mcp_session: Session
) -> None:
    session = await mcp_session(await env.pat("films:write"))
    try:
        result = await call_tool(session, "log_roll", WRITE_TOOLS["log_roll"])
    finally:
        await session.aclose()
    assert not result.get("isError"), result
    roll = result["structuredContent"]
    assert roll["film"]["name"] == "Tri-X"
    [event] = await audit_events(env)
    assert event["tool"] == "log_roll"
    assert event["entity_type"] == "roll"
    assert event["entity_id"] == roll["id"]
    assert event["via"] == "pat"
    assert event["token_id"] is not None
    assert event["actor"] == "t"
    assert event["client_id"] is None


async def test_write_tool_creates_audit_event_with_client_id_for_oauth(
    env: McpEnv, mcp_session: Session
) -> None:
    session = await mcp_session(await env.oauth_token("films:write"))
    try:
        result = await call_tool(session, "add_reference_item", {"kind": "lenses", "name": "85mm"})
    finally:
        await session.aclose()
    assert not result.get("isError"), result
    [event] = await audit_events(env)
    assert event["via"] == "oauth"
    assert event["client_id"] == "claude"
    assert event["actor"] == "Claude"
    assert event["entity_type"] == "lenses"


async def test_failed_write_creates_no_audit_event(env: McpEnv, mcp_session: Session) -> None:
    session = await mcp_session(await env.pat("films:write"))
    try:
        result = await call_tool(
            session, "record_given_away", WRITE_TOOLS["record_given_away"] | {"rolls": 99}
        )
    finally:
        await session.aclose()
    assert result["isError"] is True
    assert await audit_events(env) == []


async def test_log_roll_without_stock_returns_tool_error_naming_film(
    env: McpEnv, mcp_session: Session
) -> None:
    session = await mcp_session(await env.pat("films:write"))
    try:
        body = WRITE_TOOLS["log_roll"] | {"format": "120"}
        result = await call_tool(session, "log_roll", body)
    finally:
        await session.aclose()
    assert result["isError"] is True
    text = result["content"][0]["text"]
    assert "Tri-X" in text
    assert "120" in text
    assert await audit_events(env) == []


async def test_unknown_name_is_a_tool_error(env: McpEnv, mcp_session: Session) -> None:
    session = await mcp_session(await env.pat("films:write"))
    try:
        result = await call_tool(session, "log_roll", WRITE_TOOLS["log_roll"] | {"camera": "Leica"})
    finally:
        await session.aclose()
    assert result["isError"] is True
    assert "Leica" in result["content"][0]["text"]


async def test_stock_and_bulk_tools_work_end_to_end(env: McpEnv, mcp_session: Session) -> None:
    session = await mcp_session(await env.pat("films:write"))
    try:
        purchase = await call_tool(session, "record_purchase", WRITE_TOOLS["record_purchase"])
        assert purchase["structuredContent"]["rolls"] == 2
        load = await call_tool(session, "record_bulk_load", WRITE_TOOLS["record_bulk_load"])
        assert not load.get("isError"), load
        given = await call_tool(session, "record_given_away", WRITE_TOOLS["record_given_away"])
        assert given["structuredContent"]["rolls"] == -1
        adj = await call_tool(
            session, "record_stock_adjustment", WRITE_TOOLS["record_stock_adjustment"]
        )
        assert adj["structuredContent"]["kind"] == "adjustment"
        spool = await call_tool(session, "create_bulk_roll", WRITE_TOOLS["create_bulk_roll"])
        assert spool["structuredContent"]["label"] == "Bulk 2"
        done = await call_tool(
            session, "update_bulk_roll", {"bulk_roll": "Bulk 2", "finished": True}
        )
        assert done["structuredContent"]["finished"] is True
        roll_id = (await call_tool(session, "log_roll", WRITE_TOOLS["log_roll"]))[
            "structuredContent"
        ]["id"]
        edited = await call_tool(
            session, "update_roll", {"roll_id": roll_id, "subject": "Docks", "lenses": ["none"]}
        )
        assert edited["structuredContent"]["subject"] == "Docks"
        assert edited["structuredContent"]["lenses"] == []
    finally:
        await session.aclose()
    assert len(await audit_events(env)) == 8


async def test_no_delete_tools_registered(env: McpEnv, mcp_session: Session) -> None:
    session = await mcp_session(await env.pat("films:write"))
    try:
        names = [t["name"] for t in await list_tools(session)]
    finally:
        await session.aclose()
    assert not [n for n in names if n.startswith("delete")]


async def test_gear_tools_add_lens_and_mark_it_sold(env: McpEnv, mcp_session: Session) -> None:
    session = await mcp_session(await env.pat("films:write"))
    try:
        added = await call_tool(
            session,
            "add_reference_item",
            {
                "kind": "lenses",
                "name": "Nikkor 80-200",
                "mount": "Nikon F",
                "focal_min_mm": 80,
                "focal_max_mm": 200,
                "max_aperture": 2.8,
            },
        )
        lens = added["structuredContent"]
        assert (lens["status"], lens["focal_max_mm"], lens["max_aperture"]) == ("owned", 200, 2.8)

        sold = await call_tool(
            session,
            "update_gear",
            {"kind": "lenses", "item": "nikkor 80-200", "status": "sold", "notes": "eBay"},
        )
        assert sold["structuredContent"]["status"] == "sold"
        assert sold["structuredContent"]["archived_at"] is not None
        assert sold["structuredContent"]["notes"] == "eBay"

        # Archived gear can still be found by name, to mark it owned again.
        back = await call_tool(
            session, "update_gear", {"kind": "lenses", "item": "Nikkor 80-200", "status": "owned"}
        )
        assert back["structuredContent"]["archived_at"] is None

        backwards = await call_tool(
            session, "update_gear", {"kind": "lenses", "item": "Nikkor 80-200", "focal_max_mm": 50}
        )
        assert backwards["isError"] is True
        assert "shorter" in backwards["content"][0]["text"]
        camera_focal = await call_tool(
            session, "update_gear", {"kind": "cameras", "item": "Nikon FM2", "focal_min_mm": 50}
        )
        assert camera_focal["isError"] is True
        empty = await call_tool(session, "update_gear", {"kind": "cameras", "item": "Nikon FM2"})
        assert "Nothing to change" in empty["content"][0]["text"]
    finally:
        await session.aclose()
    events = await audit_events(env)
    assert [e["tool"] for e in events].count("update_gear") == 2


async def test_log_roll_with_several_lenses(env: McpEnv, mcp_session: Session) -> None:
    session = await mcp_session(await env.pat("films:write"))
    try:
        await call_tool(session, "add_reference_item", {"kind": "lenses", "name": "135mm"})
        logged = await call_tool(
            session, "log_roll", WRITE_TOOLS["log_roll"] | {"lenses": ["50MM F/1.8", "135mm"]}
        )
        roll = logged["structuredContent"]
        assert [lens["name"] for lens in roll["lenses"]] == ["50mm f/1.8", "135mm"]
        unknown = await call_tool(
            session, "update_roll", {"roll_id": roll["id"], "lenses": ["Nope"]}
        )
        assert unknown["isError"] is True
        assert "list_reference_data" in unknown["content"][0]["text"]
    finally:
        await session.aclose()


async def test_log_roll_without_using_stock(env: McpEnv, mcp_session: Session) -> None:
    session = await mcp_session(await env.pat("films:write"))
    try:
        no_stock = WRITE_TOOLS["log_roll"] | {"format": "120"}
        refused = await call_tool(session, "log_roll", no_stock)
        assert refused["isError"] is True
        old = await call_tool(session, "log_roll", no_stock | {"counts_against_stock": False})
        assert old["structuredContent"]["counts_against_stock"] is False
        # counting it later needs stock again
        counted = await call_tool(
            session,
            "update_roll",
            {"roll_id": old["structuredContent"]["id"], "counts_against_stock": True},
        )
        assert counted["isError"] is True
    finally:
        await session.aclose()


async def test_update_roll_changes_source_and_clears_fields(
    env: McpEnv, mcp_session: Session
) -> None:
    session = await mcp_session(await env.pat("films:write"))
    try:
        await call_tool(session, "add_reference_item", {"kind": "filters", "name": "Yellow"})
        full = {"filter": "Yellow", "subject": "s", "notes": "n", "dev_time_min": 9}
        logged = await call_tool(session, "log_roll", WRITE_TOOLS["log_roll"] | full)
        roll_id = logged["structuredContent"]["id"]

        changed = await call_tool(session, "update_roll", {"roll_id": roll_id, "source": "bulk"})
        assert changed["structuredContent"]["source"] == "bulk"
        assert changed["structuredContent"]["notes"] == "n"

        cleared = await call_tool(
            session,
            "update_roll",
            {"roll_id": roll_id, "clear": ["filter", "subject", "notes", "dev_time_min"]},
        )
        roll = cleared["structuredContent"]
        assert [roll[k] for k in ("filter", "subject", "notes", "dev_time_min")] == [None] * 4
        assert roll["source"] == "bulk"

        both = await call_tool(
            session, "update_roll", {"roll_id": roll_id, "notes": "x", "clear": ["notes"]}
        )
        assert both["isError"] is True
        assert "notes" in both["content"][0]["text"]
    finally:
        await session.aclose()


async def test_stock_history_answers_when_it_was_bought(env: McpEnv, mcp_session: Session) -> None:
    session = await mcp_session(await env.pat("films:write"))
    try:
        bought = {"film": "Tri-X", "occurred_on": "2026-03-05", "rolls": 2, "cost_pence": 900}
        await call_tool(session, "record_purchase", bought)
        result = await call_tool(
            session, "list_stock_movements", {"film": "tri-x", "kind": "purchase"}
        )
        page = result["structuredContent"]
        assert page["total"] == 1
        assert page["items"][0]["cost_pence"] == 900
        assert page["items"][0]["occurred_on"] == "2026-03-05"
        everything = await call_tool(session, "list_stock_movements", {"limit": 1, "offset": 1})
        assert everything["structuredContent"]["total"] >= 2
        assert len(everything["structuredContent"]["items"]) == 1
    finally:
        await session.aclose()


async def test_list_rolls_pages_with_offset(env: McpEnv, mcp_session: Session) -> None:
    session = await mcp_session(await env.pat("films:read"))
    try:
        first = await call_tool(session, "list_rolls", {"limit": 1})
        second = await call_tool(session, "list_rolls", {"limit": 1, "offset": 1})
        assert second["structuredContent"]["offset"] == 1
        assert (
            first["structuredContent"]["items"][0]["id"]
            != second["structuredContent"]["items"][0]["id"]
        )
    finally:
        await session.aclose()


async def test_dev_time_reference_tools(env: McpEnv, mcp_session: Session) -> None:
    session = await mcp_session(await env.pat("films:write"))
    try:
        ref = {"film": "Tri-X", "ei": 1600, "developer": "HC-110", "minutes": 14}
        added = await call_tool(session, "add_dev_time_ref", ref)
        ref_id = added["structuredContent"]["id"]
        twice = await call_tool(session, "add_dev_time_ref", ref)
        assert twice["isError"] is True
        changed = await call_tool(
            session, "update_dev_time_ref", {"ref_id": ref_id, "minutes": 15, "notes": "20C"}
        )
        assert changed["structuredContent"]["minutes"] == 15
        nothing = await call_tool(session, "update_dev_time_ref", {"ref_id": ref_id})
        assert "Nothing to change" in nothing["content"][0]["text"]
    finally:
        await session.aclose()
    tools = sorted(e["tool"] for e in await audit_events(env))
    assert tools == ["add_dev_time_ref", "update_dev_time_ref"]


async def tri_x_left(session: AsyncClient) -> int:
    rows = (await call_tool(session, "get_stock"))["structuredContent"]["result"]
    return sum(int(r["rolls"]) for r in rows if r["film"]["name"] == "Tri-X")


async def loaded_ids(session: AsyncClient) -> list[str]:
    rows = (await call_tool(session, "list_loaded_rolls"))["structuredContent"]["result"]
    return [r["id"] for r in rows]


async def test_load_then_log_uses_one_roll(env: McpEnv, mcp_session: Session) -> None:
    session = await mcp_session(await env.pat("films:write"))
    try:
        before = await tri_x_left(session)
        loaded = await call_tool(session, "load_camera", WRITE_TOOLS["load_camera"])
        assert not loaded.get("isError"), loaded
        assert await tri_x_left(session) == before - 1
        roll_id = loaded["structuredContent"]["id"]
        logged = await call_tool(
            session, "log_roll", WRITE_TOOLS["log_roll"] | {"loaded_roll": roll_id}
        )
        assert logged["structuredContent"]["loaded_on"] == "2026-11-05"
        assert await tri_x_left(session) == before - 1
        assert await loaded_ids(session) == []
    finally:
        await session.aclose()
    assert sorted(e["tool"] for e in await audit_events(env)) == ["load_camera", "log_roll"]


async def test_log_roll_asks_when_a_loaded_roll_matches(env: McpEnv, mcp_session: Session) -> None:
    session = await mcp_session(await env.pat("films:write"))
    try:
        loaded = await call_tool(session, "load_camera", WRITE_TOOLS["load_camera"])
        roll_id = loaded["structuredContent"]["id"]
        before = await tri_x_left(session)
        refused = await call_tool(session, "log_roll", WRITE_TOOLS["log_roll"])
        assert refused["isError"] is True
        assert (
            f"This looks like the Tri-X loaded in the Nikon FM2 on 2026-11-05 (id {roll_id}). "
            "Pass loaded_roll with that id, or loaded_roll='none' if it is a different roll."
        ) in refused["content"][0]["text"]
        assert await tri_x_left(session) == before
        assert await loaded_ids(session) == [roll_id]
    finally:
        await session.aclose()


async def test_log_roll_none_logs_a_different_roll(env: McpEnv, mcp_session: Session) -> None:
    session = await mcp_session(await env.pat("films:write"))
    try:
        loaded = await call_tool(session, "load_camera", WRITE_TOOLS["load_camera"])
        before = await tri_x_left(session)
        logged = await call_tool(
            session, "log_roll", WRITE_TOOLS["log_roll"] | {"loaded_roll": "none"}
        )
        assert not logged.get("isError"), logged
        assert logged["structuredContent"]["loaded_on"] is None
        assert logged["structuredContent"]["source"] == "factory"
        assert await tri_x_left(session) == before - 1
        assert await loaded_ids(session) == [loaded["structuredContent"]["id"]]
        wrong = await call_tool(
            session, "log_roll", WRITE_TOOLS["log_roll"] | {"loaded_roll": "the FM2 one"}
        )
        assert wrong["isError"] is True
        assert "list_loaded_rolls" in wrong["content"][0]["text"]
    finally:
        await session.aclose()


async def test_logging_keeps_the_loaded_rolls_source_and_notes(
    env: McpEnv, mcp_session: Session
) -> None:
    session = await mcp_session(await env.pat("films:write"))
    extra = {"source": "bulk", "notes": "expired 2019"}
    try:
        for given, expected in (({}, "expired 2019"), ({"notes": "fogged"}, "fogged")):
            loaded = await call_tool(session, "load_camera", WRITE_TOOLS["load_camera"] | extra)
            body = {"loaded_roll": loaded["structuredContent"]["id"]} | given
            logged = await call_tool(session, "log_roll", WRITE_TOOLS["log_roll"] | body)
            roll = logged["structuredContent"]
            assert (roll["source"], roll["notes"]) == ("bulk", expected)
    finally:
        await session.aclose()


async def test_finish_and_put_back_with_clear(env: McpEnv, mcp_session: Session) -> None:
    session = await mcp_session(await env.pat("films:write"))
    try:
        loaded = await call_tool(session, "load_camera", WRITE_TOOLS["load_camera"])
        target = {"loaded_roll_id": loaded["structuredContent"]["id"]}
        done = await call_tool(
            session, "update_loaded_roll", target | {"finished_on": "2026-11-09"}
        )
        assert done["structuredContent"]["finished_on"] == "2026-11-09"
        early = await call_tool(
            session, "update_loaded_roll", target | {"finished_on": "2026-11-01"}
        )
        assert early["isError"] is True
        assert "before it was loaded" in early["content"][0]["text"]
        back = await call_tool(session, "update_loaded_roll", target | {"clear": ["finished_on"]})
        assert back["structuredContent"]["finished_on"] is None
        both = await call_tool(
            session, "update_loaded_roll", target | {"notes": "x", "clear": ["notes"]}
        )
        assert both["isError"] is True
        nothing = await call_tool(session, "update_loaded_roll", target)
        assert nothing["isError"] is True
    finally:
        await session.aclose()


async def test_keep_current_keeps_the_other_back(env: McpEnv, mcp_session: Session) -> None:
    session = await mcp_session(await env.pat("films:write"))
    try:
        await call_tool(session, "load_camera", WRITE_TOOLS["load_camera"])
        await call_tool(session, "load_camera", WRITE_TOOLS["load_camera"] | {"keep_current": True})
        rows = (await call_tool(session, "list_loaded_rolls"))["structuredContent"]["result"]
        assert [r["finished_on"] for r in rows] == [None, None]
    finally:
        await session.aclose()
