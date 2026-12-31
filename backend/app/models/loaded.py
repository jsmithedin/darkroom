import uuid
from datetime import date
from decimal import Decimal

from sqlalchemy import (
    Boolean,
    CheckConstraint,
    Date,
    ForeignKey,
    Index,
    Numeric,
    String,
    Text,
    true,
)
from sqlalchemy.orm import Mapped, mapped_column, relationship

from app.models.base import AuditMixin, Base
from app.models.reference import Camera, Film, Format


class LoadedRoll(AuditMixin, Base):
    """A roll in a camera, or shot and waiting to be developed (#150).

    It counts against stock from loading. Developing it replaces it with a `Roll`.
    """

    __tablename__ = "loaded_rolls"
    __table_args__ = (
        CheckConstraint("ei > 0", name="ei_positive"),
        CheckConstraint("source in ('factory', 'bulk')", name="source"),
        CheckConstraint(
            "finished_on IS NULL OR finished_on >= loaded_on", name="finished_after_loaded"
        ),
        Index("ix_loaded_rolls_camera_id", "camera_id"),
        Index("ix_loaded_rolls_film_format", "film_id", "format_id"),
    )

    camera_id: Mapped[uuid.UUID] = mapped_column(ForeignKey("cameras.id", ondelete="RESTRICT"))
    film_id: Mapped[uuid.UUID] = mapped_column(ForeignKey("films.id", ondelete="RESTRICT"))
    format_id: Mapped[uuid.UUID] = mapped_column(ForeignKey("formats.id", ondelete="RESTRICT"))
    ei: Mapped[Decimal] = mapped_column(Numeric(7, 2))
    loaded_on: Mapped[date] = mapped_column(Date)
    # Null while the roll is in the camera.
    finished_on: Mapped[date | None] = mapped_column(Date, default=None)
    source: Mapped[str] = mapped_column(String, default="factory", server_default="factory")
    counts_against_stock: Mapped[bool] = mapped_column(Boolean, default=True, server_default=true())
    notes: Mapped[str | None] = mapped_column(Text, default=None)

    camera: Mapped[Camera] = relationship(lazy="joined")
    film: Mapped[Film] = relationship(lazy="joined")
    format: Mapped[Format] = relationship(lazy="joined")
