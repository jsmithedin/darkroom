import uuid

from sqlalchemy import Integer, String, UniqueConstraint, Uuid
from sqlalchemy.orm import Mapped, mapped_column

from app.models.base import AuditMixin, Base


class ImportLedger(AuditMixin, Base):
    """What the one-off Google Sheet import brought in on 2026-11-23, one row per sheet row.

    The importer is gone (#139) and nothing writes here now; the table stays as a record.
    """

    __tablename__ = "import_ledger"
    __table_args__ = (UniqueConstraint("tab", "fingerprint", "occurrence"),)

    tab: Mapped[str] = mapped_column(String)
    fingerprint: Mapped[str] = mapped_column(String)
    occurrence: Mapped[int] = mapped_column(Integer)
    record_id: Mapped[uuid.UUID | None] = mapped_column(Uuid, default=None)
