"""MCP tools that change data. Each needs films:write and leaves an audit event.

There are deliberately no delete tools: removing records stays a deliberate act in the app.
"""

import uuid
from collections.abc import Awaitable, Callable
from datetime import date
from decimal import Decimal
from typing import Annotated, Any, Literal

from mcp.server.mcpserver import MCPServer
from mcp.server.mcpserver.exceptions import ToolError
from pydantic import BaseModel, Field, ValidationError
from sqlalchemy.ext.asyncio import AsyncSession

from app.auth.identity import WRITE, Principal
from app.mcp.context import EngineGetter, caller, resolve_ref, tool_session
from app.models import LoadedRoll
from app.models.reference import RefKind
from app.schemas import reference as ref_schemas
from app.schemas.bulk import BulkRollIn, BulkRollOut, BulkRollUpdate
from app.schemas.devtimes import DevTimeRefIn, DevTimeRefOut, DevTimeRefUpdate
from app.schemas.loaded import LoadedRollIn, LoadedRollOut, LoadedRollUpdate
from app.schemas.rolls import RollIn, RollOut, RollUpdate
from app.schemas.stock import (
    AdjustmentIn,
    BulkLoadIn,
    GivenAwayIn,
    MovementOut,
    PurchaseIn,
)
from app.services import bulk as bulk_svc
from app.services import devtimes as devtimes_svc
from app.services import loaded as loaded_svc
from app.services import reference as ref_svc
from app.services import rolls as rolls_svc
from app.services import stock as stock_svc
from app.services.audit import record_audit

# Everything a service can refuse with becomes a tool error the model can read and act on.
REFUSALS = (
    stock_svc.InsufficientStockError,
    stock_svc.NotFoundError,
    stock_svc.InvalidMovementError,
    rolls_svc.NotFoundError,
    rolls_svc.InvalidReferenceError,
    loaded_svc.InvalidLoadedRollError,
    bulk_svc.NotFoundError,
    bulk_svc.InvalidBulkRollError,
    bulk_svc.ConflictError,
    ref_svc.NotFoundError,
    ref_svc.DuplicateNameError,
    ref_svc.InvalidItemError,
    devtimes_svc.NotFoundError,
    devtimes_svc.InvalidRefError,
    devtimes_svc.ConflictError,
    ValidationError,
)

Name = Annotated[str, Field(description="Name (any case) or id; see list_reference_data.")]
Notes = Annotated[str | None, Field(max_length=2000)]
NO_LENS = {"none", "n/a", "na"}
FocalMm = Annotated[int | None, Field(gt=0, le=10000, description="Lenses only, in mm.")]
FocalMax = Annotated[
    int | None, Field(gt=0, le=10000, description="Lenses only: the long end of a zoom, in mm.")
]
Aperture = Annotated[
    Decimal | None,
    Field(gt=0, max_digits=4, decimal_places=1, description="Lenses only: f-number, e.g. 1.4."),
]


def _refusal_text(exc: Exception) -> str:
    if isinstance(exc, ValidationError):
        return "; ".join(f"{'.'.join(map(str, e['loc']))}: {e['msg']}" for e in exc.errors())
    return str(exc)


async def _attempt[T](call: Callable[[], Awaitable[T]]) -> T:
    try:
        return await call()
    except REFUSALS as exc:
        raise ToolError(_refusal_text(exc)) from exc


async def _audit(
    db: AsyncSession,
    who: Principal,
    tool: str,
    entity_type: str,
    result: BaseModel,
    **extra: Any,
) -> None:
    summary = result.model_dump(mode="json") | extra
    entity_id = uuid.UUID(str(summary["id"])) if "id" in summary else None
    await record_audit(db, who, tool, entity_type, entity_id, summary)


Lenses = Annotated[
    list[str] | None,
    Field(
        max_length=10,
        description="Lens names or ids in the order used (main lens first; several if the "
        "lens was changed mid-roll). [] or ['none'] for a fixed-lens camera.",
    ),
]


async def _lenses(db: AsyncSession, values: list[str]) -> list[uuid.UUID]:
    wanted = [v for v in values if v.strip().casefold() not in NO_LENS]
    return [await _need(db, RefKind.LENSES, v) for v in wanted]


async def _loaded_roll(db: AsyncSession, wanted: str | None, body: RollIn) -> LoadedRoll | None:
    """The loaded roll being logged. A likely match must be confirmed or ruled out by name, so a
    roll that left stock when it was loaded is not taken from stock again."""
    if wanted is None:
        match = await loaded_svc.find_match(db, body.camera_id, body.film_id, body.format_id)
        if match is None:
            return None
        raise ToolError(
            f"This looks like the {match.film.name} loaded in the {match.camera.name} on "
            f"{match.loaded_on} (id {match.id}). Pass loaded_roll with that id, or "
            "loaded_roll='none' if it is a different roll."
        )
    if wanted.strip().casefold() == "none":
        return None
    try:
        return await rolls_svc.get_loaded_roll(db, uuid.UUID(wanted.strip()))
    except ValueError as exc:
        raise ToolError("loaded_roll must be an id from list_loaded_rolls, or 'none'.") from exc


def register_write_tools(mcp: MCPServer, engine: EngineGetter) -> None:
    @mcp.tool()
    async def log_roll(
        dev_date: Annotated[date, Field(description="Date the roll was developed.")],
        camera: Name,
        film: Name,
        ei: Annotated[Decimal, Field(gt=0, description="Exposure index it was shot at.")],
        developer: Name,
        format: Annotated[str, Field(description="Format name or id.")] = "35mm",
        lenses: Lenses = None,
        dev_time_min: Annotated[Decimal | None, Field(gt=0, description="Minutes.")] = None,
        filter: Annotated[str | None, Field(description="Filter name or id.")] = None,
        subject: Annotated[str | None, Field(max_length=5000)] = None,
        notes: Annotated[str | None, Field(max_length=5000)] = None,
        source: Annotated[
            Literal["factory", "bulk"] | None,
            Field(description="'bulk' if hand-rolled. Defaults to the loaded roll's, or factory."),
        ] = None,
        counts_against_stock: Annotated[
            bool,
            Field(
                description="False for an old roll that must not be taken from stock. A loaded "
                "roll keeps the choice made when it was loaded."
            ),
        ] = True,
        loaded_roll: Annotated[
            str | None,
            Field(
                description="Id from list_loaded_rolls when this roll was loaded in Darkroom, or "
                "'none' for a different roll that happens to match one."
            ),
        ] = None,
    ) -> RollOut:
        """Log a developed roll. Uses one roll of stock, and fails if none is recorded.

        Check list_loaded_rolls first. A roll that was loaded has already left stock: pass its
        id as loaded_roll, which also brings its notes, and it leaves the loaded list.

        If it fails for stock, tell the user and offer record_purchase or
        record_stock_adjustment rather than guessing.
        """
        who = caller(WRITE)
        async with tool_session(engine) as db:

            async def run() -> RollOut:
                body = RollIn(
                    dev_date=dev_date,
                    camera_id=await _need(db, RefKind.CAMERAS, camera),
                    lens_ids=await _lenses(db, lenses or []),
                    format_id=await _need(db, RefKind.FORMATS, format),
                    film_id=await _need(db, RefKind.FILMS, film),
                    ei=ei,
                    developer_id=await _need(db, RefKind.DEVELOPERS, developer),
                    dev_time_min=dev_time_min,
                    filter_id=await resolve_ref(db, RefKind.FILTERS, filter),
                    subject=subject,
                    notes=notes,
                    source=source or "factory",
                    counts_against_stock=counts_against_stock,
                )
                if loaded := await _loaded_roll(db, loaded_roll, body):
                    body = RollIn.model_validate(
                        body.model_dump()
                        | {
                            "loaded_roll_id": loaded.id,
                            "source": source or loaded.source,
                            "notes": loaded.notes if notes is None else notes,
                        }
                    )
                return RollOut.model_validate(await rolls_svc.create_roll(db, who, body))

            roll = await _attempt(run)
            await _audit(db, who, "log_roll", "roll", roll)
            return roll

    @mcp.tool()
    async def load_camera(
        camera: Name,
        film: Name,
        ei: Annotated[Decimal, Field(gt=0, description="Exposure index it will be shot at.")],
        loaded_on: Annotated[date, Field(description="Date it went into the camera.")],
        format: Annotated[str, Field(description="Format name or id.")] = "35mm",
        source: Annotated[
            Literal["factory", "bulk"], Field(description="'bulk' if hand-rolled.")
        ] = "factory",
        counts_against_stock: Annotated[
            bool,
            Field(description="False for film that was already out of the recorded stock."),
        ] = True,
        keep_current: Annotated[
            bool,
            Field(
                description="True to keep the roll already in the camera in use (a second back)."
            ),
        ] = False,
        notes: Annotated[str | None, Field(max_length=5000)] = None,
    ) -> LoadedRollOut:
        """Record a roll of film going into a camera. Takes one roll from stock, and fails if
        none is recorded.

        Any roll already in that camera is marked finished and waits to be developed, unless
        keep_current is true. This is not for winding cassettes from a bulk spool: use
        record_bulk_load for that.
        """
        who = caller(WRITE)
        async with tool_session(engine) as db:

            async def run() -> LoadedRollOut:
                body = LoadedRollIn(
                    camera_id=await _need(db, RefKind.CAMERAS, camera),
                    film_id=await _need(db, RefKind.FILMS, film),
                    format_id=await _need(db, RefKind.FORMATS, format),
                    ei=ei,
                    loaded_on=loaded_on,
                    source=source,
                    counts_against_stock=counts_against_stock,
                    keep_current=keep_current,
                    notes=notes,
                )
                return LoadedRollOut.model_validate(await loaded_svc.load_camera(db, who, body))

            roll = await _attempt(run)
            await _audit(db, who, "load_camera", "loaded_roll", roll)
            return roll

    @mcp.tool()
    async def update_loaded_roll(
        loaded_roll_id: Annotated[uuid.UUID, Field(description="From list_loaded_rolls.")],
        camera: Name | None = None,
        film: Name | None = None,
        format: str | None = None,
        ei: Annotated[Decimal | None, Field(gt=0)] = None,
        loaded_on: date | None = None,
        finished_on: Annotated[
            date | None, Field(description="Date it came out of the camera, shot.")
        ] = None,
        source: Literal["factory", "bulk"] | None = None,
        counts_against_stock: Annotated[
            bool | None, Field(description="Whether this roll is taken from stock.")
        ] = None,
        notes: Annotated[str | None, Field(max_length=5000)] = None,
        clear: Annotated[
            list[Literal["finished_on", "notes"]] | None,
            Field(description="Fields to empty. Clearing finished_on puts it back in the camera."),
        ] = None,
    ) -> LoadedRollOut:
        """Change a loaded roll, or mark it finished. Only the fields you pass change.

        To record its development use log_roll with loaded_roll. Removing one is done in the app.
        """
        who = caller(WRITE)
        async with tool_session(engine) as db:

            async def run() -> LoadedRollOut:
                changes: dict[str, Any] = {}
                for key, kind, value in (
                    ("camera_id", RefKind.CAMERAS, camera),
                    ("film_id", RefKind.FILMS, film),
                    ("format_id", RefKind.FORMATS, format),
                ):
                    if value is not None:
                        changes[key] = await _need(db, kind, value)
                for key, plain in (
                    ("ei", ei),
                    ("loaded_on", loaded_on),
                    ("finished_on", finished_on),
                    ("source", source),
                    ("counts_against_stock", counts_against_stock),
                    ("notes", notes),
                ):
                    if plain is not None:
                        changes[key] = plain
                for field in clear or []:
                    if field in changes:
                        raise ToolError(f"{field} is both set and cleared: pick one.")
                    changes[field] = None
                if not changes:
                    raise ToolError("Nothing to change: pass at least one field.")
                body = LoadedRollUpdate(**changes)
                updated = await loaded_svc.update_loaded(db, who, loaded_roll_id, body)
                return LoadedRollOut.model_validate(updated)

            roll = await _attempt(run)
            await _audit(db, who, "update_loaded_roll", "loaded_roll", roll)
            return roll

    @mcp.tool()
    async def update_roll(
        roll_id: uuid.UUID,
        dev_date: date | None = None,
        camera: Name | None = None,
        film: Name | None = None,
        ei: Annotated[Decimal | None, Field(gt=0)] = None,
        developer: Name | None = None,
        format: str | None = None,
        lenses: Lenses = None,
        dev_time_min: Annotated[Decimal | None, Field(gt=0)] = None,
        filter: str | None = None,
        subject: Annotated[str | None, Field(max_length=5000)] = None,
        notes: Annotated[str | None, Field(max_length=5000)] = None,
        source: Literal["factory", "bulk"] | None = None,
        counts_against_stock: Annotated[
            bool | None,
            Field(description="Whether this roll is taken from stock."),
        ] = None,
        clear: Annotated[
            list[Literal["filter", "subject", "notes", "dev_time_min"]] | None,
            Field(description="Fields to empty. Lenses are cleared with lenses: []."),
        ] = None,
    ) -> RollOut:
        """Change fields of a logged roll. Only the fields you pass change.

        A field left out (or null) is unchanged; to empty one, name it in `clear`.
        """
        who = caller(WRITE)
        async with tool_session(engine) as db:

            async def run() -> RollOut:
                changes: dict[str, Any] = {}
                for key, kind, value in (
                    ("camera_id", RefKind.CAMERAS, camera),
                    ("film_id", RefKind.FILMS, film),
                    ("developer_id", RefKind.DEVELOPERS, developer),
                    ("format_id", RefKind.FORMATS, format),
                    ("filter_id", RefKind.FILTERS, filter),
                ):
                    if value is not None:
                        changes[key] = await _need(db, kind, value)
                if lenses is not None:  # replaces the whole list
                    changes["lens_ids"] = await _lenses(db, lenses)
                for key, plain in (
                    ("dev_date", dev_date),
                    ("ei", ei),
                    ("dev_time_min", dev_time_min),
                    ("subject", subject),
                    ("notes", notes),
                    ("source", source),
                    ("counts_against_stock", counts_against_stock),
                ):
                    if plain is not None:
                        changes[key] = plain
                for field in clear or []:
                    key = "filter_id" if field == "filter" else field
                    if key in changes:
                        raise ToolError(f"{field} is both set and cleared: pick one.")
                    changes[key] = None
                if not changes:
                    raise ToolError("Nothing to change: pass at least one field.")
                updated = await rolls_svc.update_roll(db, who, roll_id, RollUpdate(**changes))
                return RollOut.model_validate(updated)

            roll = await _attempt(run)
            await _audit(db, who, "update_roll", "roll", roll)
            return roll

    @mcp.tool()
    async def add_dev_time_ref(
        film: Name,
        ei: Annotated[Decimal, Field(gt=0, description="Exposure index it applies to.")],
        developer: Name,
        minutes: Annotated[Decimal, Field(gt=0, description="Development time in minutes.")],
        notes: Notes = None,
    ) -> DevTimeRefOut:
        """Save a reference development time (from a datasheet or a chart) for a film, EI and
        developer. One per combination: use update_dev_time_ref to change it.

        Times from logged rolls are kept automatically; do not add those here.
        """
        who = caller(WRITE)
        async with tool_session(engine) as db:

            async def run() -> DevTimeRefOut:
                body = DevTimeRefIn(
                    film_id=await _need(db, RefKind.FILMS, film),
                    ei=ei,
                    developer_id=await _need(db, RefKind.DEVELOPERS, developer),
                    minutes=minutes,
                    notes=notes,
                )
                return await devtimes_svc.create_ref(db, who, body)

            ref = await _attempt(run)
            await _audit(db, who, "add_dev_time_ref", "dev_time_ref", ref)
            return ref

    @mcp.tool()
    async def update_dev_time_ref(
        ref_id: Annotated[uuid.UUID, Field(description="reference.id from get_dev_times.")],
        minutes: Annotated[Decimal | None, Field(gt=0)] = None,
        notes: Notes = None,
    ) -> DevTimeRefOut:
        """Change the minutes or notes of a saved reference time."""
        who = caller(WRITE)
        async with tool_session(engine) as db:

            async def run() -> DevTimeRefOut:
                changes: dict[str, Any] = {
                    k: v for k, v in {"minutes": minutes, "notes": notes}.items() if v is not None
                }
                if not changes:
                    raise ToolError("Nothing to change: pass minutes or notes.")
                return await devtimes_svc.update_ref(db, who, ref_id, DevTimeRefUpdate(**changes))

            ref = await _attempt(run)
            await _audit(db, who, "update_dev_time_ref", "dev_time_ref", ref)
            return ref

    @mcp.tool()
    async def record_purchase(
        film: Name,
        occurred_on: date,
        rolls: Annotated[int, Field(gt=0, le=10_000)],
        cost_pence: Annotated[int, Field(ge=0, description="Receipt total in pence.")],
        format: Annotated[str, Field(description="Format name or id.")] = "35mm",
        supplier: Annotated[str | None, Field(max_length=200)] = None,
        notes: Notes = None,
    ) -> MovementOut:
        """Record film bought: adds rolls to stock. Money is whole pence (£12.50 is 1250)."""
        who = caller(WRITE)
        async with tool_session(engine) as db:

            async def run() -> MovementOut:
                body = PurchaseIn(
                    kind="purchase",
                    film_id=await _need(db, RefKind.FILMS, film),
                    format_id=await _need(db, RefKind.FORMATS, format),
                    occurred_on=occurred_on,
                    rolls=rolls,
                    cost_pence=cost_pence,
                    supplier=supplier,
                    notes=notes,
                )
                return MovementOut.model_validate(await stock_svc.record_purchase(db, who, body))

            movement = await _attempt(run)
            await _audit(db, who, "record_purchase", "stock_movement", movement)
            return movement

    @mcp.tool()
    async def record_bulk_load(
        bulk_roll: Annotated[str, Field(description="Spool label or id; see get_bulk_rolls.")],
        occurred_on: date,
        rolls: Annotated[int, Field(gt=0, le=1_000, description="Cassettes loaded.")],
        exposures_per_cassette: Annotated[int, Field(gt=0, le=100)] = 36,
        notes: Notes = None,
    ) -> MovementOut:
        """Record cassettes loaded from a bulk spool: uses spool length and adds 35mm stock."""
        who = caller(WRITE)
        async with tool_session(engine) as db:

            async def run() -> MovementOut:
                body = BulkLoadIn(
                    kind="bulk_load",
                    bulk_roll_id=await _bulk_id(db, bulk_roll),
                    occurred_on=occurred_on,
                    rolls=rolls,
                    exposures_per_cassette=exposures_per_cassette,
                    notes=notes,
                )
                return MovementOut.model_validate(await stock_svc.record_bulk_load(db, who, body))

            movement = await _attempt(run)
            await _audit(db, who, "record_bulk_load", "stock_movement", movement)
            return movement

    @mcp.tool()
    async def record_given_away(
        film: Name,
        occurred_on: date,
        rolls: Annotated[int, Field(gt=0, le=10_000, description="How many rolls, positive.")],
        format: Annotated[str, Field(description="Format name or id.")] = "35mm",
        notes: Notes = None,
    ) -> MovementOut:
        """Record rolls given away or lost: removes them from stock. Fails if there are too few."""
        who = caller(WRITE)
        async with tool_session(engine) as db:

            async def run() -> MovementOut:
                body = GivenAwayIn(
                    kind="given_away",
                    film_id=await _need(db, RefKind.FILMS, film),
                    format_id=await _need(db, RefKind.FORMATS, format),
                    occurred_on=occurred_on,
                    rolls=-rolls,
                    notes=notes,
                )
                return MovementOut.model_validate(await stock_svc.record_given_away(db, who, body))

            movement = await _attempt(run)
            await _audit(db, who, "record_given_away", "stock_movement", movement)
            return movement

    @mcp.tool()
    async def record_stock_adjustment(
        film: Name,
        counted: Annotated[int, Field(ge=0, le=100_000, description="Rolls actually counted.")],
        occurred_on: date,
        format: Annotated[str, Field(description="Format name or id.")] = "35mm",
        notes: Notes = None,
    ) -> MovementOut:
        """Set stock for one film and format to a counted figure (a recount).

        The server works out the difference. Refused if the count equals the recorded stock.
        """
        who = caller(WRITE)
        async with tool_session(engine) as db:

            async def run() -> MovementOut:
                body = AdjustmentIn(
                    film_id=await _need(db, RefKind.FILMS, film),
                    format_id=await _need(db, RefKind.FORMATS, format),
                    counted=counted,
                    occurred_on=occurred_on,
                    notes=notes,
                )
                return MovementOut.model_validate(await stock_svc.record_adjustment(db, who, body))

            movement = await _attempt(run)
            await _audit(db, who, "record_stock_adjustment", "stock_movement", movement)
            return movement

    @mcp.tool()
    async def create_bulk_roll(
        label: Annotated[str, Field(min_length=1, max_length=100)],
        film: Name,
        length_mm: Annotated[int, Field(gt=0, le=1_000_000, description="Millimetres.")],
        cost_pence: Annotated[int | None, Field(ge=0)] = None,
        supplier: Annotated[str | None, Field(max_length=2000)] = None,
        bought_on: date | None = None,
        used_before_mm: Annotated[int, Field(ge=0, description="Used before tracking.")] = 0,
        notes: Notes = None,
    ) -> BulkRollOut:
        """Add a bulk film spool. Lengths are millimetres (30.5 m is 30500), money is pence."""
        who = caller(WRITE)
        async with tool_session(engine) as db:

            async def run() -> BulkRollOut:
                body = BulkRollIn(
                    label=label,
                    film_id=await _need(db, RefKind.FILMS, film),
                    length_mm=length_mm,
                    cost_pence=cost_pence,
                    supplier=supplier,
                    bought_on=bought_on,
                    used_before_mm=used_before_mm,
                    notes=notes,
                )
                return await bulk_svc.create_bulk_roll(db, who, body)

            spool = await _attempt(run)
            await _audit(db, who, "create_bulk_roll", "bulk_roll", spool)
            return spool

    @mcp.tool()
    async def update_bulk_roll(
        bulk_roll: Annotated[str, Field(description="Spool label or id.")],
        label: Annotated[str | None, Field(min_length=1, max_length=100)] = None,
        length_mm: Annotated[int | None, Field(gt=0, le=1_000_000)] = None,
        cost_pence: Annotated[int | None, Field(ge=0)] = None,
        supplier: Annotated[str | None, Field(max_length=2000)] = None,
        bought_on: date | None = None,
        used_before_mm: Annotated[int | None, Field(ge=0)] = None,
        finished: Annotated[bool | None, Field(description="Mark the spool used up.")] = None,
        notes: Notes = None,
    ) -> BulkRollOut:
        """Change a bulk spool. Only the fields you pass change."""
        who = caller(WRITE)
        async with tool_session(engine) as db:

            async def run() -> BulkRollOut:
                given = {
                    "label": label,
                    "length_mm": length_mm,
                    "cost_pence": cost_pence,
                    "supplier": supplier,
                    "bought_on": bought_on,
                    "used_before_mm": used_before_mm,
                    "finished": finished,
                    "notes": notes,
                }
                changes = {k: v for k, v in given.items() if v is not None}
                if not changes:
                    raise ToolError("Nothing to change: pass at least one field.")
                return await bulk_svc.update_bulk_roll(
                    db, who, await _bulk_id(db, bulk_roll), BulkRollUpdate(**changes)
                )

            spool = await _attempt(run)
            await _audit(db, who, "update_bulk_roll", "bulk_roll", spool)
            return spool

    @mcp.tool()
    async def add_reference_item(
        kind: Annotated[RefKind, Field(description="What to add.")],
        name: Annotated[str, Field(min_length=1, max_length=100)],
        film_type: Annotated[
            Literal["bw", "colour", "slide"] | None, Field(description="Films only.")
        ] = None,
        box_iso: Annotated[int | None, Field(gt=0, description="Films only.")] = None,
        fixed_lens: Annotated[bool, Field(description="Cameras only.")] = False,
        mount: Annotated[
            str | None, Field(max_length=100, description="Cameras and lenses: the lens mount.")
        ] = None,
        notes: Annotated[
            str | None, Field(max_length=2000, description="Cameras and lenses only.")
        ] = None,
        focal_min_mm: FocalMm = None,
        focal_max_mm: FocalMax = None,
        max_aperture: Aperture = None,
    ) -> dict[str, Any]:
        """Add a camera, lens, developer, filter, film or format to the lists.

        Films need film_type and box_iso. Cameras and lenses are added as owned; a lens can
        have its focal length (a zoom gives both ends) and maximum aperture. Items can be
        archived in the app but never deleted.
        """
        who = caller(WRITE)
        async with tool_session(engine) as db:

            async def run() -> dict[str, Any]:
                data: BaseModel
                out: type[ref_schemas.ItemOut] = ref_schemas.ItemOut
                if kind is RefKind.FILMS:
                    if film_type is None or box_iso is None:
                        raise ToolError("A film needs film_type (bw, colour, slide) and box_iso.")
                    data = ref_schemas.FilmCreate(name=name, type=film_type, box_iso=box_iso)
                    out = ref_schemas.FilmOut
                elif kind is RefKind.CAMERAS:
                    data = ref_schemas.CameraCreate(
                        name=name, fixed_lens=fixed_lens, mount=mount, notes=notes
                    )
                    out = ref_schemas.CameraOut
                elif kind is RefKind.LENSES:
                    data = ref_schemas.LensCreate(
                        name=name,
                        mount=mount,
                        notes=notes,
                        focal_min_mm=focal_min_mm,
                        focal_max_mm=focal_max_mm,
                        max_aperture=max_aperture,
                    )
                    out = ref_schemas.LensOut
                else:
                    data = ref_schemas.NamedCreate(name=name)
                item = await ref_svc.create_item(db, kind, data.model_dump(), who.user_id)
                return out.model_validate(item).model_dump(mode="json")

            created = await _attempt(run)
            await record_audit(
                db, who, "add_reference_item", kind.value, uuid.UUID(created["id"]), created
            )
            return created

    @mcp.tool()
    async def update_gear(
        kind: Annotated[Literal["cameras", "lenses"], Field(description="cameras or lenses.")],
        item: Annotated[str, Field(description="Name (any case) or id; see get_inventory.")],
        status: Annotated[
            Literal["owned", "sold", "given_away", "broken"] | None,
            Field(description="Ownership. Anything but owned also archives the item."),
        ] = None,
        name: Annotated[str | None, Field(min_length=1, max_length=100)] = None,
        mount: Annotated[str | None, Field(max_length=100)] = None,
        notes: Notes = None,
        focal_min_mm: FocalMm = None,
        focal_max_mm: FocalMax = None,
        max_aperture: Aperture = None,
    ) -> dict[str, Any]:
        """Change a camera or lens in the inventory: mark it sold, given away, broken or owned
        again, or set its mount, notes or (lenses) focal length and maximum aperture.

        Pass only what changes; a field left out (or null) is unchanged, so clearing a field
        is done in the app. Marking an item anything but owned archives it, so it no longer
        appears when logging rolls; old rolls keep it. Marking it owned again unarchives it.
        """
        who = caller(WRITE)
        ref_kind = RefKind(kind)
        async with tool_session(engine) as db:

            async def run() -> dict[str, Any]:
                fields: dict[str, Any] = {
                    "status": status,
                    "name": name,
                    "mount": mount,
                    "notes": notes,
                }
                schema: type[BaseModel] = ref_schemas.CameraUpdate
                out: type[ref_schemas.ItemOut] = ref_schemas.CameraOut
                if ref_kind is RefKind.LENSES:
                    fields |= {
                        "focal_min_mm": focal_min_mm,
                        "focal_max_mm": focal_max_mm,
                        "max_aperture": max_aperture,
                    }
                    schema, out = ref_schemas.LensUpdate, ref_schemas.LensOut
                elif any(v is not None for v in (focal_min_mm, focal_max_mm, max_aperture)):
                    raise ToolError("Focal length and aperture apply to lenses only.")
                changes = {k: v for k, v in fields.items() if v is not None}
                if not changes:
                    raise ToolError("Nothing to change: pass at least one field.")
                data = schema(**changes).model_dump(exclude_unset=True)
                item_id = await _need(db, ref_kind, item)
                updated = await ref_svc.update_item(db, ref_kind, item_id, data, who.user_id)
                return out.model_validate(updated).model_dump(mode="json")

            changed = await _attempt(run)
            await record_audit(
                db, who, "update_gear", ref_kind.value, uuid.UUID(changed["id"]), changed
            )
            return changed


async def _need(db: AsyncSession, kind: RefKind, value: str) -> uuid.UUID:
    found = await resolve_ref(db, kind, value)
    if found is None:
        raise ToolError(f"A {kind.value.rstrip('s')} is required.")
    return found


async def _bulk_id(db: AsyncSession, value: str) -> uuid.UUID:
    try:
        return uuid.UUID(value)
    except ValueError:
        pass
    wanted = value.strip().casefold()
    for spool in await bulk_svc.get_bulk_rolls(db, True):
        if spool.label.casefold() == wanted:
            return spool.id
    raise ToolError(f"No bulk spool labelled '{value}'. Use get_bulk_rolls.")
