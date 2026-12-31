"""Read-only MCP tools. Each is a thin adapter over a service and needs films:read."""

from datetime import UTC, date, datetime
from decimal import Decimal
from typing import Annotated, Any, Literal

from mcp.server.mcpserver import MCPServer
from pydantic import Field

from app.auth.identity import READ
from app.mcp.context import EngineGetter, caller, resolve_ref, tool_session
from app.models.reference import RefKind
from app.schemas import reference as ref_schemas
from app.schemas.bulk import BulkRollOut
from app.schemas.devtimes import DevTimeGroup
from app.schemas.loaded import LoadedRollOut
from app.schemas.rolls import RollOut, RollPage
from app.schemas.stats import (
    CameraIdle,
    LowStock,
    Period,
    PeriodStats,
    SpendYear,
    Stats,
    YearComparison,
)
from app.schemas.stock import FilmRef, FormatRef, MovementOut, MovementPage, StockRowOut
from app.services import bulk as bulk_svc
from app.services import devtimes as devtimes_svc
from app.services import loaded as loaded_svc
from app.services import period_stats as period_svc
from app.services import reference as ref_svc
from app.services import rolls as rolls_svc
from app.services import stats as stats_svc
from app.services import stock as stock_svc
from app.services.settings import get_settings

OUT_BY_KIND: dict[RefKind, type[ref_schemas.ItemOut]] = {
    RefKind.CAMERAS: ref_schemas.CameraOut,
    RefKind.LENSES: ref_schemas.LensOut,
    RefKind.FILMS: ref_schemas.FilmOut,
}


def register_read_tools(mcp: MCPServer, engine: EngineGetter) -> None:
    @mcp.tool()
    async def list_rolls(
        date_from: Annotated[date | None, Field(description="Earliest development date.")] = None,
        date_to: Annotated[date | None, Field(description="Latest development date.")] = None,
        film: Annotated[str | None, Field(description="Film name or id.")] = None,
        camera: Annotated[str | None, Field(description="Camera name or id.")] = None,
        developer: Annotated[str | None, Field(description="Developer name or id.")] = None,
        source: Annotated[
            Literal["factory", "bulk"] | None,
            Field(description="'bulk' for hand-rolled cassettes, 'factory' for boxed film."),
        ] = None,
        q: Annotated[
            str | None, Field(max_length=200, description="Text to find in subject or notes.")
        ] = None,
        limit: Annotated[int, Field(ge=1, le=200, description="Page size.")] = 50,
        offset: Annotated[int, Field(ge=0, description="Matches to skip, for later pages.")] = 0,
    ) -> RollPage:
        """List developed rolls, newest development date first, with optional filters.

        Each roll includes camera, lens, film, developer, EI, development time and the stops
        over or under the film's box ISO. `total` counts all matches, not just this page.
        """
        caller(READ)
        async with tool_session(engine) as db:
            filters = rolls_svc.RollFilters(
                date_from,
                date_to,
                await resolve_ref(db, RefKind.FILMS, film),
                await resolve_ref(db, RefKind.CAMERAS, camera),
                await resolve_ref(db, RefKind.DEVELOPERS, developer),
                source,
                q,
            )
            rows, total = await rolls_svc.list_rolls(db, filters, rolls_svc.Page(limit, offset))
            return RollPage(
                items=[RollOut.model_validate(r) for r in rows],
                total=total,
                limit=limit,
                offset=offset,
            )

    @mcp.tool()
    async def list_loaded_rolls() -> list[LoadedRollOut]:
        """Film in the cameras now, and rolls shot and waiting to be developed.

        `finished_on` is null while the roll is still in the camera. These rolls have already
        left stock and are not in list_rolls until they are developed.
        """
        caller(READ)
        async with tool_session(engine) as db:
            return [LoadedRollOut.model_validate(r) for r in await loaded_svc.list_loaded(db)]

    @mcp.tool()
    async def list_stock_movements(
        film: Annotated[str | None, Field(description="Film name or id.")] = None,
        format: Annotated[str | None, Field(description="Format name or id.")] = None,
        kind: Annotated[
            Literal["purchase", "bulk_load", "given_away", "adjustment", "opening"] | None,
            Field(description="One kind of entry; 'purchase' for what was bought."),
        ] = None,
        date_from: Annotated[date | None, Field(description="Earliest date.")] = None,
        date_to: Annotated[date | None, Field(description="Latest date.")] = None,
        limit: Annotated[int, Field(ge=1, le=200, description="Page size.")] = 50,
        offset: Annotated[int, Field(ge=0, description="Matches to skip, for later pages.")] = 0,
    ) -> MovementPage:
        """Stock history, newest first: purchases (with cost in pence and supplier), cassettes
        loaded from bulk, film given away, recounts and opening stock.

        Rolls used by development are not here; see list_rolls. `rolls` is negative when stock
        went down. `total` counts all matches, not just this page.
        """
        caller(READ)
        async with tool_session(engine) as db:
            filters = stock_svc.MovementFilters(
                await resolve_ref(db, RefKind.FILMS, film),
                await resolve_ref(db, RefKind.FORMATS, format),
                kind,
                date_from,
                date_to,
            )
            rows, total = await stock_svc.list_movements(db, filters, stock_svc.Page(limit, offset))
            return MovementPage(
                items=[MovementOut.model_validate(m) for m in rows],
                total=total,
                limit=limit,
                offset=offset,
            )

    @mcp.tool()
    async def get_stock() -> list[StockRowOut]:
        """Unexposed film in the freezer: rolls on hand per film and format.

        Only counts cassettes and boxes, not bulk film still on a spool (see get_bulk_rolls)
        or rolls already in a camera (see list_loaded_rolls).
        Rows with zero rolls are left out.
        """
        caller(READ)
        async with tool_session(engine) as db:
            rows = await stock_svc.get_stock(db, False)
            return [
                StockRowOut(
                    film=FilmRef(id=r.film_id, name=r.film_name, type=r.film_type),
                    format=FormatRef(id=r.format_id, name=r.format_name),
                    rolls=r.rolls,
                )
                for r in rows
            ]

    @mcp.tool()
    async def get_bulk_rolls() -> list[BulkRollOut]:
        """Bulk film spools with length used and left, cassettes loaded, exposures left and cost.

        Lengths are millimetres and money is pence, as exact integers.
        """
        caller(READ)
        async with tool_session(engine) as db:
            return await bulk_svc.get_bulk_rolls(db, True)

    @mcp.tool()
    async def get_stats(
        year: Annotated[
            int | None, Field(ge=1900, le=2200, description="Defaults to the current year.")
        ] = None,
    ) -> Stats:
        """Roll counts by month, year-to-date comparison and breakdowns for one year."""
        caller(READ)
        async with tool_session(engine) as db:
            settings = await get_settings(db)
            today = stats_svc.london_today(datetime.now(UTC), settings.timezone)
            return await stats_svc.get_stats(db, today.year if year is None else year, today)

    @mcp.tool()
    async def get_period_stats(
        period: Annotated[
            Period, Field(description="'year' for this year so far, 'last12' for 12 months.")
        ] = "year",
    ) -> PeriodStats:
        """Rolls developed this year or in the last 12 months, by month, with breakdowns.

        `previous_total` is the period before: the same dates last year, or the 12 months before.
        """
        caller(READ)
        async with tool_session(engine) as db:
            settings = await get_settings(db)
            today = stats_svc.london_today(datetime.now(UTC), settings.timezone)
            return await period_svc.get_period(db, period, today)

    @mcp.tool()
    async def compare_years(
        whole_years: Annotated[
            bool, Field(description="Count finished years in full, not to today's date.")
        ] = False,
    ) -> YearComparison:
        """Compare this year with up to four before it, newest first.

        Rolls, films and cameras used, months, and counts per film, camera, developer, format,
        type and source. `counts` follows the order of `years`; `change` is this year less last.
        By default every year is counted to today's date; whole_years counts finished years in full.
        """
        caller(READ)
        async with tool_session(engine) as db:
            settings = await get_settings(db)
            today = stats_svc.london_today(datetime.now(UTC), settings.timezone)
            return await period_svc.compare_years(db, today, whole_years)

    @mcp.tool()
    async def get_dev_times(
        film: Annotated[str | None, Field(description="Film name or id.")] = None,
        ei: Annotated[
            Decimal | None, Field(description="Exposure index the film was shot at.")
        ] = None,
        developer: Annotated[str | None, Field(description="Developer name or id.")] = None,
    ) -> list[DevTimeGroup]:
        """Development times used before, grouped by film, EI and developer, newest first.

        Use it to choose a time for a roll. A hand-entered reference time may be attached.
        """
        caller(READ)
        async with tool_session(engine) as db:
            return await devtimes_svc.grouped_dev_times(
                db,
                await resolve_ref(db, RefKind.FILMS, film),
                ei,
                await resolve_ref(db, RefKind.DEVELOPERS, developer),
            )

    @mcp.tool()
    async def list_reference_data(
        kind: Annotated[
            RefKind, Field(description="cameras, lenses, developers, filters, films or formats.")
        ],
        include_archived: Annotated[bool, Field(description="Include retired items.")] = False,
    ) -> list[dict[str, Any]]:
        """List the names and ids of cameras, lenses, developers, filters, films or formats."""
        caller(READ)
        out = OUT_BY_KIND.get(kind, ref_schemas.ItemOut)
        async with tool_session(engine) as db:
            items = await ref_svc.list_items(db, kind, include_archived)
            return [out.model_validate(i).model_dump(mode="json") for i in items]

    @mcp.tool()
    async def get_inventory(
        status: Annotated[
            ref_svc.InventoryStatus,
            Field(description="owned (default), sold, given_away, broken, or all."),
        ] = "owned",
    ) -> ref_schemas.InventoryOut:
        """The cameras and lenses owned (or sold, given away, broken), sorted by mount then name.

        Each item has its mount and notes; lenses also have focal_min_mm, focal_max_mm (null
        for a prime) and max_aperture (the f-number). Owned gear that is archived (not used
        for logging) is still listed as owned.
        """
        caller(READ)
        async with tool_session(engine) as db:
            cameras, lenses = await ref_svc.inventory(db, status)
            return ref_schemas.InventoryOut.model_validate({"cameras": cameras, "lenses": lenses})

    @mcp.tool()
    async def get_low_stock() -> list[LowStock]:
        """Film that is developed regularly and close to running out, with the figures behind it.

        A film appears when at least 3 rolls were developed in the last 365 days and the rolls
        left would last 90 days or less at that pace. Shows rolls left, rolls developed and
        days of stock. `on_bulk_spool` means a 35mm bulk spool of that film exists, so loading
        cassettes (record_bulk_load) may be the fix rather than buying more.
        """
        caller(READ)
        async with tool_session(engine) as db:
            settings = await get_settings(db)
            today = stats_svc.london_today(datetime.now(UTC), settings.timezone)
            return await stats_svc.low_stock(db, today)

    @mcp.tool()
    async def get_camera_idle() -> list[CameraIdle]:
        """Each camera with the date it was last used (null if never), to spot idle cameras."""
        caller(READ)
        async with tool_session(engine) as db:
            settings = await get_settings(db)
            today = stats_svc.london_today(datetime.now(UTC), settings.timezone)
            return await stats_svc.camera_idle(db, today)

    @mcp.tool()
    async def get_spend() -> list[SpendYear]:
        """Film spend per year: purchases and bulk film in pence, rolls developed and cost per roll.

        Cost per roll is that year's spend divided by that year's rolls developed.
        """
        caller(READ)
        async with tool_session(engine) as db:
            settings = await get_settings(db)
            today = stats_svc.london_today(datetime.now(UTC), settings.timezone)
            return await stats_svc.spend(db, today)
