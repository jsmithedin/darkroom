"""Tests must run on the Python that ships: three files name it and they have to agree."""

import re
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


def test_python_version_is_the_same_everywhere() -> None:
    pinned = (ROOT / ".python-version").read_text().strip()
    image = re.findall(r"^FROM python:(\d+\.\d+)-", (ROOT / "Dockerfile").read_text(), re.M)
    mypy = tomllib.loads((ROOT / "pyproject.toml").read_text())["tool"]["mypy"]["python_version"]
    assert image == [pinned]
    assert mypy == pinned
    assert f"{sys.version_info.major}.{sys.version_info.minor}" == pinned
