import uuid
from datetime import date

from pydantic import BaseModel, ConfigDict, computed_field, model_validator

from app.schemas.rolls import Ei, FilmRefOut, Number, RefOut, Source, Text
from app.services.units import format_stops, stops_vs_box


class LoadedRollIn(BaseModel):
    model_config = ConfigDict(extra="forbid")

    camera_id: uuid.UUID
    film_id: uuid.UUID
    format_id: uuid.UUID
    ei: Ei
    loaded_on: date
    source: Source = "factory"
    counts_against_stock: bool = True
    notes: Text | None = None
    # The roll already in the camera is finished unless this is set (a second film back).
    keep_current: bool = False


class LoadedRollUpdate(BaseModel):
    """Every field optional; only the ones sent change. `finished_on: null` puts it back."""

    model_config = ConfigDict(extra="forbid")

    camera_id: uuid.UUID | None = None
    film_id: uuid.UUID | None = None
    format_id: uuid.UUID | None = None
    ei: Ei | None = None
    loaded_on: date | None = None
    finished_on: date | None = None
    source: Source | None = None
    counts_against_stock: bool | None = None
    notes: Text | None = None

    @model_validator(mode="after")
    def no_null_required(self) -> "LoadedRollUpdate":
        for name in self.model_fields_set - {"finished_on", "notes"}:
            if getattr(self, name) is None:
                raise ValueError(f"{name} cannot be null")
        return self


class LoadedRollOut(BaseModel):
    model_config = ConfigDict(from_attributes=True)

    id: uuid.UUID
    camera: RefOut
    film: FilmRefOut
    format: RefOut
    ei: Number
    loaded_on: date
    finished_on: date | None
    source: str
    counts_against_stock: bool
    notes: str | None

    @computed_field  # type: ignore[prop-decorator]
    @property
    def stops_vs_box(self) -> str:
        return format_stops(stops_vs_box(self.ei, self.film.box_iso))
