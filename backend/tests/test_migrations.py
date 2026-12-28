import asyncio

import pytest
from alembic.config import Config
from sqlalchemy import text
from sqlalchemy.exc import IntegrityError
from sqlalchemy.ext.asyncio import AsyncEngine, AsyncSession

from alembic import command
from app.models import User
from tests.helpers import alembic_config


async def run_alembic(fn, cfg: Config, *args: str) -> None:  # type: ignore[no-untyped-def]
    # env.py calls asyncio.run, so it must run off the test's event loop.
    await asyncio.to_thread(fn, cfg, *args)


async def table_names(engine: AsyncEngine) -> set[str]:
    async with engine.connect() as conn:
        rows = await conn.execute(
            text("select tablename from pg_tables where schemaname = 'public'")
        )
        return {r[0] for r in rows}


@pytest.fixture
async def migrated(postgres_url: str) -> str:
    cfg = alembic_config(postgres_url)
    await run_alembic(command.upgrade, cfg, "head")
    return postgres_url


async def test_upgrade_head_then_downgrade_base(postgres_url: str, engine: AsyncEngine) -> None:
    cfg = alembic_config(postgres_url)
    await run_alembic(command.upgrade, cfg, "head")
    assert {"users", "oauth_clients", "oauth_codes", "oauth_tokens"} <= await table_names(engine)
    await run_alembic(command.downgrade, cfg, "base")
    assert await table_names(engine) <= {"alembic_version"}
    await run_alembic(command.upgrade, cfg, "head")  # leave migrated for other tests


async def test_user_email_case_insensitive_unique(migrated: str, db_session: AsyncSession) -> None:
    db_session.add(User(email="Me@Example.com", name="Me", google_sub="sub-1"))
    await db_session.flush()
    db_session.add(User(email="me@example.COM", name="Me again", google_sub="sub-2"))
    with pytest.raises(IntegrityError):
        await db_session.flush()


async def test_models_match_migrations(migrated: str) -> None:
    """`alembic check` fails if the models drift from the migrations."""
    await run_alembic(command.check, alembic_config(migrated))


async def test_roll_lens_moves_into_roll_lenses_and_back(
    migrated: str, engine: AsyncEngine
) -> None:
    """0013 copies each roll's single lens to position 0; its downgrade keeps the first."""
    cfg = alembic_config(migrated)
    await run_alembic(command.downgrade, cfg, "0012")
    try:
        async with engine.begin() as conn:
            for table in ("rolls", "cameras", "lenses", "films", "developers"):
                await conn.execute(text(f"delete from {table}"))
            ids = {}
            for table, extra in (
                ("cameras", ""),
                ("lenses", ""),
                ("developers", ""),
                ("films", ", type, box_iso"),
            ):
                values = ", 'bw', 400" if extra else ""
                ids[table] = (
                    await conn.execute(
                        text(f"insert into {table} (name{extra}) values ('m'{values}) returning id")
                    )
                ).scalar_one()
            fmt = (await conn.execute(text("select id from formats limit 1"))).scalar_one()
            for lens_id in (ids["lenses"], None):
                await conn.execute(
                    text(
                        "insert into rolls (dev_date, camera_id, lens_id, format_id, film_id, ei,"
                        " developer_id) values ('2026-01-01', :c, :l, :f, :fi, 400, :d)"
                    ),
                    {
                        "c": ids["cameras"],
                        "l": lens_id,
                        "f": fmt,
                        "fi": ids["films"],
                        "d": ids["developers"],
                    },
                )
        await run_alembic(command.upgrade, cfg, "0013")
        async with engine.connect() as conn:
            rows = (await conn.execute(text("select lens_id, position from roll_lenses"))).all()
        assert [tuple(r) for r in rows] == [(ids["lenses"], 0)]

        await run_alembic(command.downgrade, cfg, "0012")
        async with engine.connect() as conn:
            kept = (await conn.execute(text("select lens_id from rolls order by lens_id"))).all()
        assert sorted(str(r[0]) for r in kept) == sorted([str(ids["lenses"]), "None"])
    finally:
        await run_alembic(command.upgrade, cfg, "head")
        async with engine.begin() as conn:
            for table in ("rolls", "cameras", "lenses", "films", "developers"):
                await conn.execute(text(f"delete from {table}"))


async def test_0014_downgrade_restores_the_stock_view(migrated: str, engine: AsyncEngine) -> None:
    """A rolled-back release must leave stock readable, without the loaded rolls."""
    cfg = alembic_config(migrated)
    tables = ("loaded_rolls", "cameras", "films")
    async with engine.begin() as conn:
        await conn.execute(text("delete from loaded_rolls"))
        ids = [
            (await conn.execute(text(f"insert into {sql} returning id"))).scalar_one()
            for sql in (
                "cameras (name) values ('m14')",
                "films (name, type, box_iso) values ('m14', 'bw', 400)",
            )
        ]
        await conn.execute(
            text(
                "insert into loaded_rolls (camera_id, film_id, format_id, ei, loaded_on)"
                " values (:c, :fi, (select id from formats limit 1), 400, '2026-12-01')"
            ),
            {"c": ids[0], "fi": ids[1]},
        )
    stock = text("select rolls from stock_levels where film_id = :f")
    try:
        async with engine.connect() as conn:
            assert (await conn.execute(stock, {"f": ids[1]})).scalar_one() == -1
        await run_alembic(command.downgrade, cfg, "0013")
        assert "loaded_rolls" not in await table_names(engine)
        async with engine.connect() as conn:
            assert (await conn.execute(stock, {"f": ids[1]})).scalar_one_or_none() is None
    finally:
        await run_alembic(command.upgrade, cfg, "head")
        async with engine.begin() as conn:
            for table in tables:
                await conn.execute(text(f"delete from {table}"))
