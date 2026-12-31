"""Run the API tests against a real server, or compare two backends answer by answer.

    uv run python backend/tests/conformance/run.py test python|rust [pytest args]
    uv run python backend/tests/conformance/run.py compare python rust [name prefix]

Needs a Postgres 16 it may create databases on (`TEST_DATABASE_URL`).
"""

import json
import os
import re
import socket
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
from pathlib import Path
from typing import Any

import httpx
import psycopg2

ROOT = Path(__file__).parents[3]
TESTS = ROOT / "backend/tests"
SERVER = os.environ.get(
    "TEST_DATABASE_URL", "postgresql://darkroom:darkroom@127.0.0.1:55432/darkroom"
)
SHARDS = 3
PYTHON_PATH = f"{ROOT}/backend"


def admin(sql: str) -> None:
    conn = psycopg2.connect(SERVER)
    conn.autocommit = True
    conn.cursor().execute(sql)
    conn.close()


@contextmanager
def server(backend: str, n: int):  # type: ignore[no-untyped-def]
    """A backend on its own database; yields its address and the database URL."""
    name = f"conf_{backend}_{os.getpid()}_{n}"
    admin(f"DROP DATABASE IF EXISTS {name} WITH (FORCE)")
    admin(f"CREATE DATABASE {name}")
    url = SERVER.rsplit("/", 1)[0] + f"/{name}"
    async_url = url.replace("postgresql://", "postgresql+asyncpg://")
    with socket.socket() as free:
        free.bind(("127.0.0.1", 0))
        port = free.getsockname()[1]
    env = os.environ | {
        "DATABASE_URL": async_url,
        "PUBLIC_BASE_URL": "https://film.jamielab.uk",
        "ALLOWED_EMAILS": '["me@example.com"]',
        "SESSION_SECRET": "test-secret",
        "FRONTEND_DIST": "/nonexistent",
        "PYTHONPATH": PYTHON_PATH,
        "RUST_LOG": "warn",
    }
    if backend == "python":
        migrate = [sys.executable, "-m", "alembic", "-c", "backend/alembic.ini", "upgrade", "head"]
        subprocess.run(migrate, env=env, cwd=ROOT, check=True, capture_output=True)
        app = "tests.conformance.python_app:app"
        args = ["--factory", "--port", str(port), "--log-level", "warning"]
        command = [sys.executable, "-m", "uvicorn", app, *args]
    else:
        command = [str(ROOT / "target/debug/examples/test_server"), f"127.0.0.1:{port}"]
    log = Path(tempfile.gettempdir()) / f"{name}.log"
    process = subprocess.Popen(
        command, env=env, cwd=ROOT, stdout=log.open("w"), stderr=subprocess.STDOUT
    )
    address = f"http://127.0.0.1:{port}"
    try:
        for _ in range(150):
            try:
                if httpx.get(f"{address}/api/health").status_code == 200:
                    break
            except httpx.TransportError:
                time.sleep(0.1)
        else:
            raise RuntimeError(f"the {backend} server did not start")
        yield address, async_url
    finally:
        process.terminate()
        process.wait(20)
        errors = [ln for ln in log.read_text().splitlines() if "ERROR" in ln or "panicked" in ln]
        if errors:
            print(f"{backend} server: {len(errors)} errors, first: {errors[0]}; see {log}")
        else:
            log.unlink()
        admin(f"DROP DATABASE IF EXISTS {name} WITH (FORCE)")


def shards(files: list[Path]) -> list[list[Path]]:
    """Split the files into groups of about the same size."""
    groups: list[list[Path]] = [[] for _ in range(SHARDS)]
    for file in sorted(files, key=lambda f: -f.stat().st_size):
        min(groups, key=lambda g: sum(f.stat().st_size for f in g)).append(file)
    return [g for g in groups if g]


def test(backend: str, args: list[str]) -> int:
    paths = [Path(a) for a in args if a.startswith("backend/")] or [TESTS]
    rest = [a for a in args if not a.startswith("backend/")]
    files = [f for p in paths for f in (p.rglob("test_*.py") if p.is_dir() else [p])]

    def one(n: int, group: list[Path]) -> tuple[int, str]:
        with server(backend, n) as (address, url):
            env = os.environ | {"DARKROOM_TARGET": address, "DARKROOM_TARGET_DB": url}
            command = [sys.executable, "-m", "pytest", "-q", "--tb=short", "-p", "no:cacheprovider"]
            done = subprocess.run(
                [*command, *rest, *map(str, group)],
                env=env,
                cwd=ROOT,
                capture_output=True,
                text=True,
            )
            return done.returncode, done.stdout + done.stderr

    groups = shards(files)
    with ThreadPoolExecutor(SHARDS) as pool:
        results = list(pool.map(one, range(len(groups)), groups))
    for code, output in results:
        print(output if code not in (0, 5) else output.strip().splitlines()[-1])
    counts = [re.findall(r"(\d+) (passed|failed|error)", o.splitlines()[-1]) for _, o in results]
    total: dict[str, int] = {}
    for group in counts:
        for number, what in group:
            total[what] = total.get(what, 0) + int(number)
    print("TOTAL", total)
    return max(0 if code == 5 else code for code, _ in results)


def compare(first: str, second: str, prefix: str) -> int:
    from tests.conformance.scenario import play

    def record(backend: str, n: int) -> dict[str, Any]:
        with server(backend, n) as (address, _):
            return play(address)

    with ThreadPoolExecutor(2) as pool:
        ours, theirs = pool.map(record, (first, second), (8, 9))
    if out := os.environ.get("SAVE"):
        Path(out).write_text(json.dumps(ours, indent=1))
    different = 0
    for name in ours | theirs:
        if not name.startswith(prefix) or (os.environ.get("PARTIAL") and name not in theirs):
            continue
        a, b = (json.dumps(side.get(name), indent=1, sort_keys=True) for side in (ours, theirs))
        if a != b:
            different += 1
            if different <= int(os.environ.get("SHOW", "12")):
                lines_a, lines_b = a.splitlines(), b.splitlines()
                import difflib

                print(f"\n### {name}")
                print(
                    "\n".join(list(difflib.unified_diff(lines_a, lines_b, first, second, n=2))[:40])
                )
    print(f"{len(ours)} answers from {first}, {len(theirs)} from {second}, {different} differ")
    return 1 if different else 0


if __name__ == "__main__":
    sys.path.insert(0, PYTHON_PATH)
    mode, *args = sys.argv[1:]
    if mode == "test":
        sys.exit(test(args[0], args[1:]))
    sys.exit(compare(args[0], args[1], args[2] if len(args) > 2 else ""))
