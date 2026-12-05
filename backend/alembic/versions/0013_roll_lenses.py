"""several lenses per roll

Revision ID: 0013
Revises: 0012
Create Date: 2026-12-05 17:00:00

"""

from collections.abc import Sequence

import sqlalchemy as sa

from alembic import op

# revision identifiers, used by Alembic.
revision: str = "0013"
down_revision: str | Sequence[str] | None = "0012"
branch_labels: str | Sequence[str] | None = None
depends_on: str | Sequence[str] | None = None


def upgrade() -> None:
    """Move each roll's single lens into roll_lenses (position 0), then drop rolls.lens_id."""
    op.create_table(
        "roll_lenses",
        sa.Column("roll_id", sa.Uuid(), nullable=False),
        sa.Column("lens_id", sa.Uuid(), nullable=False),
        sa.Column("position", sa.Integer(), nullable=False),
        sa.CheckConstraint("position >= 0", name=op.f("ck_roll_lenses_position_non_negative")),
        sa.ForeignKeyConstraint(
            ["lens_id"],
            ["lenses.id"],
            name=op.f("fk_roll_lenses_lens_id_lenses"),
            ondelete="RESTRICT",
        ),
        sa.ForeignKeyConstraint(
            ["roll_id"],
            ["rolls.id"],
            name=op.f("fk_roll_lenses_roll_id_rolls"),
            ondelete="CASCADE",
        ),
        sa.PrimaryKeyConstraint("roll_id", "lens_id", name=op.f("pk_roll_lenses")),
        sa.UniqueConstraint("roll_id", "position", name=op.f("uq_roll_lenses_roll_id")),
    )
    op.create_index("ix_roll_lenses_lens_id", "roll_lenses", ["lens_id"], unique=False)
    op.execute(
        "insert into roll_lenses (roll_id, lens_id, position) "
        "select id, lens_id, 0 from rolls where lens_id is not null"
    )
    op.drop_constraint(op.f("fk_rolls_lens_id_lenses"), "rolls", type_="foreignkey")
    op.drop_column("rolls", "lens_id")


def downgrade() -> None:
    """Keep only the first lens of each roll."""
    op.add_column("rolls", sa.Column("lens_id", sa.Uuid(), nullable=True))
    op.create_foreign_key(
        op.f("fk_rolls_lens_id_lenses"),
        "rolls",
        "lenses",
        ["lens_id"],
        ["id"],
        ondelete="RESTRICT",
    )
    op.execute(
        "update rolls set lens_id = rl.lens_id from roll_lenses rl "
        "where rl.roll_id = rolls.id and rl.position = 0"
    )
    op.drop_index("ix_roll_lenses_lens_id", table_name="roll_lenses")
    op.drop_table("roll_lenses")
