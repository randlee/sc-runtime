"""Require clean source while allowing newly generated benchmark evidence."""

from __future__ import annotations
import subprocess
from pathlib import Path

EVIDENCE = (
    "site/reports/benchmark-hook/",
    "site/reports/benchmark-sqlite/",
    "docs/benchmarks/phase-h/",
)


def require_clean_source(root: Path) -> None:
    result = subprocess.run(
        ["git", "status", "--porcelain", "--untracked-files=all"],
        cwd=root,
        text=True,
        capture_output=True,
        check=True,
    )
    for line in result.stdout.splitlines():
        status, path = line[:2], line[3:]
        if path.startswith(EVIDENCE) and (
            status in {"??", "A "}
            or (path.endswith("/index.html") and status in {" M", "M "})
        ):
            continue
        raise ValueError(f"commit all source changes before measuring: {line}")
