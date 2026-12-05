import enum
from datetime import datetime
from decimal import Decimal

from sqlalchemy import (
    Boolean,
    CheckConstraint,
    DateTime,
    Integer,
    Numeric,
    String,
    Text,
    false,
    true,
)
from sqlalchemy.dialects.postgresql import CITEXT
from sqlalchemy.orm import Mapped, mapped_column

from app.models.base import AuditMixin, Base


class RefKind(enum.StrEnum):
    """The six reference tables; the value is also the URL segment."""

    CAMERAS = "cameras"
    LENSES = "lenses"
    DEVELOPERS = "developers"
    FILTERS = "filters"
    FILMS = "films"
    FORMATS = "formats"


class NamedItem(AuditMixin, Base):
    __abstract__ = True

    """Common shape: a unique, case-insensitive name that can be archived but never deleted."""

    name: Mapped[str] = mapped_column(CITEXT, unique=True)
    archived_at: Mapped[datetime | None] = mapped_column(DateTime(timezone=True), default=None)


class Format(NamedItem):
    __tablename__ = "formats"


GEAR_STATUSES = ("owned", "sold", "given_away", "broken")


def _gear_checks() -> tuple[CheckConstraint, ...]:
    """A camera or lens that is no longer owned is always archived (#108)."""
    return (
        CheckConstraint("status in ('owned', 'sold', 'given_away', 'broken')", name="status"),
        CheckConstraint("status = 'owned' or archived_at is not null", name="gone_is_archived"),
    )


class GearItem(NamedItem):
    """Shared inventory fields of cameras and lenses: one row is one physical item."""

    __abstract__ = True

    status: Mapped[str] = mapped_column(String, default="owned", server_default="owned")
    mount: Mapped[str | None] = mapped_column(String, default=None)
    notes: Mapped[str | None] = mapped_column(Text, default=None)


class Camera(GearItem):
    __tablename__ = "cameras"
    __table_args__ = _gear_checks()

    fixed_lens: Mapped[bool] = mapped_column(Boolean, default=False, server_default=false())


class Lens(GearItem):
    __tablename__ = "lenses"
    __table_args__ = (
        *_gear_checks(),
        CheckConstraint("focal_min_mm > 0", name="focal_min_positive"),
        CheckConstraint(
            "focal_max_mm is null or (focal_min_mm is not null and focal_max_mm >= focal_min_mm)",
            name="focal_range",
        ),
        CheckConstraint("max_aperture > 0", name="max_aperture_positive"),
    )

    focal_min_mm: Mapped[int | None] = mapped_column(Integer, default=None)
    focal_max_mm: Mapped[int | None] = mapped_column(Integer, default=None)
    max_aperture: Mapped[Decimal | None] = mapped_column(Numeric(4, 1), default=None)


class Developer(NamedItem):
    __tablename__ = "developers"


class Filter(NamedItem):
    __tablename__ = "filters"


FILM_TYPES = ("bw", "colour", "slide")


class Film(NamedItem):
    __tablename__ = "films"
    __table_args__ = (
        CheckConstraint("type in ('bw', 'colour', 'slide')", name="type"),
        CheckConstraint("box_iso > 0", name="box_iso_positive"),
    )

    type: Mapped[str] = mapped_column(String)
    box_iso: Mapped[int] = mapped_column(Integer)


class AppSettings(AuditMixin, Base):
    """The single settings row (table `settings`). Bulk maths and the display timezone."""

    __tablename__ = "settings"
    __table_args__ = (
        CheckConstraint("singleton", name="singleton"),
        CheckConstraint("leader_mm > 0", name="leader_mm_positive"),
        CheckConstraint("frame_pitch_mm > 0", name="frame_pitch_mm_positive"),
    )

    singleton: Mapped[bool] = mapped_column(
        Boolean, default=True, server_default=true(), unique=True
    )
    leader_mm: Mapped[int] = mapped_column(Integer, default=250, server_default="250")
    frame_pitch_mm: Mapped[int] = mapped_column(Integer, default=38, server_default="38")
    timezone: Mapped[str] = mapped_column(
        String, default="Europe/London", server_default="Europe/London"
    )


MODELS: dict[RefKind, type[NamedItem]] = {
    RefKind.CAMERAS: Camera,
    RefKind.LENSES: Lens,
    RefKind.DEVELOPERS: Developer,
    RefKind.FILTERS: Filter,
    RefKind.FILMS: Film,
    RefKind.FORMATS: Format,
}
