import uuid
from datetime import date
from decimal import Decimal

from sqlalchemy import (
    Boolean,
    CheckConstraint,
    Date,
    ForeignKey,
    Index,
    Integer,
    Numeric,
    String,
    Text,
    UniqueConstraint,
    true,
)
from sqlalchemy.orm import Mapped, mapped_column, relationship

from app.models.base import AuditMixin, Base
from app.models.reference import Camera, Developer, Film, Filter, Format, Lens

SOURCES = ("factory", "bulk")


class Roll(AuditMixin, Base):
    """One developed roll. Year, month, film type, box ISO and stops are derived, never stored."""

    __tablename__ = "rolls"
    __table_args__ = (
        CheckConstraint("ei > 0", name="ei_positive"),
        CheckConstraint("dev_time_min IS NULL OR dev_time_min > 0", name="dev_time_positive"),
        CheckConstraint("source in ('factory', 'bulk')", name="source"),
        Index("ix_rolls_dev_date", "dev_date"),
        Index("ix_rolls_film_ei_developer", "film_id", "ei", "developer_id"),
        Index("ix_rolls_camera_dev_date", "camera_id", "dev_date"),
    )

    dev_date: Mapped[date] = mapped_column(Date)
    camera_id: Mapped[uuid.UUID] = mapped_column(ForeignKey("cameras.id", ondelete="RESTRICT"))
    format_id: Mapped[uuid.UUID] = mapped_column(ForeignKey("formats.id", ondelete="RESTRICT"))
    film_id: Mapped[uuid.UUID] = mapped_column(ForeignKey("films.id", ondelete="RESTRICT"))
    ei: Mapped[Decimal] = mapped_column(Numeric(7, 2))
    developer_id: Mapped[uuid.UUID] = mapped_column(
        ForeignKey("developers.id", ondelete="RESTRICT")
    )
    dev_time_min: Mapped[Decimal | None] = mapped_column(Numeric(5, 2), default=None)
    filter_id: Mapped[uuid.UUID | None] = mapped_column(
        ForeignKey("filters.id", ondelete="RESTRICT"), default=None
    )
    subject: Mapped[str | None] = mapped_column(Text, default=None)
    notes: Mapped[str | None] = mapped_column(Text, default=None)
    source: Mapped[str] = mapped_column(String, default="factory", server_default="factory")
    counts_against_stock: Mapped[bool] = mapped_column(Boolean, default=True, server_default=true())

    # When it went into the camera, if it was tracked from loading (#150).
    loaded_on: Mapped[date | None] = mapped_column(Date, default=None)

    camera: Mapped[Camera] = relationship(lazy="joined")
    # In the order given; the first is the main lens. Empty means N/A (fixed-lens camera).
    lens_links: Mapped[list["RollLens"]] = relationship(
        lazy="selectin",
        order_by="RollLens.position",
        cascade="all, delete-orphan",
        passive_deletes=True,
    )
    format: Mapped[Format] = relationship(lazy="joined")
    film: Mapped[Film] = relationship(lazy="joined")
    developer: Mapped[Developer] = relationship(lazy="joined")
    filter: Mapped[Filter | None] = relationship(lazy="joined")

    @property
    def lenses(self) -> list[Lens]:
        return [link.lens for link in self.lens_links]

    @property
    def lens_ids(self) -> list[uuid.UUID]:
        return [link.lens_id for link in self.lens_links]


class RollLens(Base):
    """One lens used on a roll (#110). No audit columns: the rows belong to the roll."""

    __tablename__ = "roll_lenses"
    __table_args__ = (
        UniqueConstraint("roll_id", "position"),
        CheckConstraint("position >= 0", name="position_non_negative"),
        Index("ix_roll_lenses_lens_id", "lens_id"),
    )

    roll_id: Mapped[uuid.UUID] = mapped_column(
        ForeignKey("rolls.id", ondelete="CASCADE"), primary_key=True
    )
    lens_id: Mapped[uuid.UUID] = mapped_column(
        ForeignKey("lenses.id", ondelete="RESTRICT"), primary_key=True
    )
    position: Mapped[int] = mapped_column(Integer)

    lens: Mapped[Lens] = relationship(lazy="joined")
