"""Configured benchmark floors and ceilings."""

from pathlib import Path
import tomllib


def load_thresholds(root=None):
    path = (
        root or Path(__file__).resolve().parents[2]
    ) / "release/benchmark-thresholds.toml"
    return tomllib.loads(path.read_text(encoding="utf-8"))
