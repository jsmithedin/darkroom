"""rolls loaded in cameras

Revision ID: 0014
Revises: 0013
Create Date: 2026-12-28 17:00:00

"""

from collections.abc import Sequence

import sqlalchemy as sa

from alembic import op

# revision identifiers, used by Alembic.
revision: str = "0014"
down_revision: str | Sequence[str] | None = "0013"
branch_labels: str | Sequence[str] | None = None
depends_on: str | Sequence[str] | None = None

STOCK_BEFORE = """
CREATE VIEW stock_levels AS
SELECT film_id, format_id, SUM(rolls)::int AS rolls
FROM (
    SELECT film_id, format_id, rolls FROM stock_movements
    UNION ALL
    SELECT film_id, format_id, -1 FROM rolls WHERE counts_against_stock
) AS movements
GROUP BY film_id, format_id
"""

STOCK_AFTER = """
CREATE VIEW stock_levels AS
SELECT film_id, format_id, SUM(rolls)::int AS rolls
FROM (
    SELECT film_id, format_id, rolls FROM stock_movements
    UNION ALL
    SELECT film_id, format_id, -1 FROM rolls WHERE counts_against_stock
    UNION ALL
    SELECT film_id, format_id, -1 FROM loaded_rolls WHERE counts_against_stock
) AS movements
GROUP BY film_id, format_id
"""


def _reference(column: str, table: str, ondelete: str) -> sa.ForeignKeyConstraint:
    return sa.ForeignKeyConstraint(
        [column],
        [f"{table}.id"],
        name=op.f(f"fk_loaded_rolls_{column}_{table}"),
        ondelete=ondelete,
    )


def upgrade() -> None:
    """Upgrade schema. Loaded rolls count against stock, so the view includes them."""
    op.create_table(
        "loaded_rolls",
        sa.Column("camera_id", sa.Uuid(), nullable=False),
        sa.Column("film_id", sa.Uuid(), nullable=False),
        sa.Column("format_id", sa.Uuid(), nullable=False),
        sa.Column("ei", sa.Numeric(precision=7, scale=2), nullable=False),
        sa.Column("loaded_on", sa.Date(), nullable=False),
        sa.Column("finished_on", sa.Date(), nullable=True),
        sa.Column("source", sa.String(), server_default="factory", nullable=False),
        sa.Column(
            "counts_against_stock", sa.Boolean(), server_default=sa.text("true"), nullable=False
        ),
        sa.Column("notes", sa.Text(), nullable=True),
        sa.Column("id", sa.Uuid(), server_default=sa.text("gen_random_uuid()"), nullable=False),
        sa.Column(
            "created_at",
            sa.DateTime(timezone=True),
            server_default=sa.text("now()"),
            nullable=False,
        ),
        sa.Column(
            "updated_at",
            sa.DateTime(timezone=True),
            server_default=sa.text("now()"),
            nullable=False,
        ),
        sa.Column("created_by", sa.Uuid(), nullable=True),
        sa.Column("updated_by", sa.Uuid(), nullable=True),
        sa.CheckConstraint("ei > 0", name=op.f("ck_loaded_rolls_ei_positive")),
        sa.CheckConstraint("source in ('factory', 'bulk')", name=op.f("ck_loaded_rolls_source")),
        sa.CheckConstraint(
            "finished_on IS NULL OR finished_on >= loaded_on",
            name=op.f("ck_loaded_rolls_finished_after_loaded"),
        ),
        _reference("camera_id", "cameras", "RESTRICT"),
        _reference("film_id", "films", "RESTRICT"),
        _reference("format_id", "formats", "RESTRICT"),
        _reference("created_by", "users", "SET NULL"),
        _reference("updated_by", "users", "SET NULL"),
        sa.PrimaryKeyConstraint("id", name=op.f("pk_loaded_rolls")),
    )
    op.create_index("ix_loaded_rolls_camera_id", "loaded_rolls", ["camera_id"], unique=False)
    op.create_index(
        "ix_loaded_rolls_film_format", "loaded_rolls", ["film_id", "format_id"], unique=False
    )
    op.add_column("rolls", sa.Column("loaded_on", sa.Date(), nullable=True))
    op.execute("DROP VIEW stock_levels")
    op.execute(STOCK_AFTER)


def downgrade() -> None:
    """Downgrade schema. Rolls still loaded are forgotten, which puts them back in stock."""
    op.execute("DROP VIEW stock_levels")
    op.execute(STOCK_BEFORE)
    op.drop_column("rolls", "loaded_on")
    op.drop_index("ix_loaded_rolls_film_format", table_name="loaded_rolls")
    op.drop_index("ix_loaded_rolls_camera_id", table_name="loaded_rolls")
    op.drop_table("loaded_rolls")
