import uuid
from datetime import datetime
from decimal import Decimal
from typing import Annotated, Literal

from pydantic import BaseModel, ConfigDict, Field, PlainSerializer, StringConstraints

Name = Annotated[str, StringConstraints(strip_whitespace=True, min_length=1, max_length=100)]
FilmType = Literal["bw", "colour", "slide"]
BoxIso = Annotated[int, Field(gt=0, le=102400)]
GearStatus = Literal["owned", "sold", "given_away", "broken"]
Mount = Annotated[str, StringConstraints(strip_whitespace=True, min_length=1, max_length=100)]
Notes = Annotated[str, Field(max_length=2000)]
FocalMm = Annotated[int, Field(gt=0, le=10000)]
Aperture = Annotated[Decimal, Field(gt=0, max_digits=4, decimal_places=1)]
Number = Annotated[Decimal, PlainSerializer(lambda d: float(d), return_type=float)]


class ItemOut(BaseModel):
    model_config = ConfigDict(from_attributes=True)

    id: uuid.UUID
    name: str
    archived_at: datetime | None
    created_at: datetime
    updated_at: datetime


class NamedCreate(BaseModel):
    model_config = ConfigDict(extra="forbid")

    name: Name


class NamedUpdate(BaseModel):
    model_config = ConfigDict(extra="forbid")

    name: Name | None = None


class GearCreate(NamedCreate):
    """Inventory fields shared by cameras and lenses. A status other than owned archives."""

    status: GearStatus = "owned"
    mount: Mount | None = None
    notes: Notes | None = None


class GearUpdate(NamedUpdate):
    status: GearStatus | None = None
    mount: Mount | None = None
    notes: Notes | None = None


class GearOut(ItemOut):
    status: GearStatus
    mount: str | None
    notes: str | None


class CameraCreate(GearCreate):
    fixed_lens: bool = False


class CameraUpdate(GearUpdate):
    fixed_lens: bool | None = None


class CameraOut(GearOut):
    fixed_lens: bool


class LensCreate(GearCreate):
    """`focal_max_mm` is left empty for a prime; the service checks the range."""

    focal_min_mm: FocalMm | None = None
    focal_max_mm: FocalMm | None = None
    max_aperture: Aperture | None = None


class LensUpdate(GearUpdate):
    focal_min_mm: FocalMm | None = None
    focal_max_mm: FocalMm | None = None
    max_aperture: Aperture | None = None


class LensOut(GearOut):
    focal_min_mm: int | None
    focal_max_mm: int | None
    max_aperture: Number | None


class InventoryOut(BaseModel):
    cameras: list[CameraOut]
    lenses: list[LensOut]


class FilmCreate(NamedCreate):
    type: FilmType
    box_iso: BoxIso


class FilmUpdate(NamedUpdate):
    type: FilmType | None = None
    box_iso: BoxIso | None = None


class FilmOut(ItemOut):
    type: str
    box_iso: int
