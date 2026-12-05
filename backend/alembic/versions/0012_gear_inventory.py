"""camera and lens inventory

Revision ID: 0012
Revises: 0011
Create Date: 2026-12-05 10:00:00

"""

from collections.abc import Sequence

import sqlalchemy as sa

from alembic import op

# revision identifiers, used by Alembic.
revision: str = "0012"
down_revision: str | Sequence[str] | None = "0011"
branch_labels: str | Sequence[str] | None = None
depends_on: str | Sequence[str] | None = None

GEAR = ("cameras", "lenses")


def upgrade() -> None:
    """Upgrade schema. Existing cameras and lenses are taken to be owned."""
    for table in GEAR:
        op.add_column(
            table, sa.Column("status", sa.String(), server_default="owned", nullable=False)
        )
        op.add_column(table, sa.Column("mount", sa.String(), nullable=True))
        op.create_check_constraint(
            op.f(f"ck_{table}_status"), table, "status in ('owned', 'sold', 'given_away', 'broken')"
        )
        op.create_check_constraint(
            op.f(f"ck_{table}_gone_is_archived"),
            table,
            "status = 'owned' or archived_at is not null",
        )
    op.add_column("lenses", sa.Column("notes", sa.Text(), nullable=True))
    op.add_column("lenses", sa.Column("focal_min_mm", sa.Integer(), nullable=True))
    op.add_column("lenses", sa.Column("focal_max_mm", sa.Integer(), nullable=True))
    op.add_column("lenses", sa.Column("max_aperture", sa.Numeric(4, 1), nullable=True))
    op.create_check_constraint(op.f("ck_lenses_focal_min_positive"), "lenses", "focal_min_mm > 0")
    op.create_check_constraint(
        op.f("ck_lenses_focal_range"),
        "lenses",
        "focal_max_mm is null or (focal_min_mm is not null and focal_max_mm >= focal_min_mm)",
    )
    op.create_check_constraint(
        op.f("ck_lenses_max_aperture_positive"), "lenses", "max_aperture > 0"
    )


def downgrade() -> None:
    """Downgrade schema."""
    for name in ("max_aperture_positive", "focal_range", "focal_min_positive"):
        op.drop_constraint(op.f(f"ck_lenses_{name}"), "lenses", type_="check")
    for column in ("max_aperture", "focal_max_mm", "focal_min_mm", "notes"):
        op.drop_column("lenses", column)
    for table in GEAR:
        op.drop_constraint(op.f(f"ck_{table}_gone_is_archived"), table, type_="check")
        op.drop_constraint(op.f(f"ck_{table}_status"), table, type_="check")
        op.drop_column(table, "mount")
        op.drop_column(table, "status")
