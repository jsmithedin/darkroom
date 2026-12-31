from httpx import AsyncClient

from tests.mcp.conftest import HEADERS, INIT, McpEnv


async def test_wrong_host_rejected(mcp_env: McpEnv) -> None:
    token = await mcp_env.pat()
    async with AsyncClient(
        transport=mcp_env.client()._transport,  # type: ignore[attr-defined]
        base_url="https://evil.example",
        headers={"Authorization": f"Bearer {token}"},
    ) as c:
        resp = await c.post("/mcp", headers=HEADERS, json=INIT)
        assert resp.status_code == 421
