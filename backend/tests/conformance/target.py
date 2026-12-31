"""Point the API tests at a running server instead of an in-process app.

Set `DARKROOM_TARGET` (where it listens) and `DARKROOM_TARGET_DB` (the database it uses).
`run.py` does that. Both backends answer `/api/_test/oidc`, `/api/_test/read` and
`/api/_test/write` when started for tests. This folder goes when the Python backend does.
"""

import os
from types import SimpleNamespace
from typing import Any

import httpx
import pytest

TARGET = os.environ.get("DARKROOM_TARGET", "")
TARGET_DB = os.environ.get("DARKROOM_TARGET_DB", "")

# Call Python functions or build their own app, so they only say something about Python.
# The Rust task that ports the code writes them again.
IN_PROCESS = {
    "auth/test_google.py",
    "auth/test_purge.py",
    "auth/test_oauth_metadata.py::test_issuer_follows_configured_base_url",
    "auth/test_allowlist.py::test_the_app_applies_the_list_on_start_up",
    "ops/test_deployer.py",
    "rolls/test_bulk_maths.py",
    "rolls/test_units.py",
    "test_compare_years.py",
    "test_health.py",
    "test_migrations.py",
    "test_period_stats.py",
    "test_python_version.py",
    "test_security.py",
    "test_skills.py",
    "test_spa.py",
}
# Fixtures and helpers that hand a database session to a Python service.
IN_PROCESS_SOURCE = ("export_table(", "get_stats(db", "camera_idle(db", "spend(db", "low_stock(db")


def in_process(item: Any) -> bool:
    path, _, test = item.nodeid.partition("::")
    path = path.removeprefix("backend/tests/")
    if path in IN_PROCESS or f"{path}::{test.split('[')[0]}" in IN_PROCESS:
        return True
    import inspect

    source = inspect.getsource(item.function)
    return any(call in source for call in (*IN_PROCESS_SOURCE, "create_app(", "monkeypatch"))


class RemoteTransport(httpx.AsyncBaseTransport):
    """Connects to the target while the request keeps the public URL's Host and cookies."""

    app = SimpleNamespace(state=SimpleNamespace())

    def __init__(self) -> None:
        self._target = httpx.URL(TARGET)
        self._inner = httpx.AsyncHTTPTransport(limits=httpx.Limits(max_connections=50))

    async def handle_async_request(self, request: httpx.Request) -> httpx.Response:
        # A new request: the caller's keeps the public URL, which its cookie jar goes by.
        url = request.url.copy_with(scheme="http", host=self._target.host, port=self._target.port)
        onward = httpx.Request(
            request.method,
            url,
            headers=request.headers,
            stream=request.stream,
            extensions=request.extensions,
        )
        return await self._inner.handle_async_request(onward)

    async def aclose(self) -> None:
        """Left open: the tests share one transport between clients."""


class RemoteOIDC:
    """The fake Google inside the target. Setting an attribute changes it there."""

    def __init__(self, identity: Any) -> None:
        self._state = {"identity": identity, "fail": False}
        self._push()

    def _push(self) -> None:
        who = self._state["identity"]
        body = {name: getattr(who, name) for name in ("sub", "email", "email_verified", "name")}
        body["fail"] = self._state["fail"]
        httpx.post(f"{TARGET}/api/_test/oidc", json=body).raise_for_status()

    def __getattr__(self, name: str) -> Any:
        return self._state[name]

    def __setattr__(self, name: str, value: Any) -> None:
        if name.startswith("_"):
            super().__setattr__(name, value)
            return
        self._state[name] = value
        self._push()


def skip_in_process(items: list[Any]) -> None:
    for item in items:
        if in_process(item):
            item.add_marker(pytest.mark.skip(reason="tests Python code directly"))
