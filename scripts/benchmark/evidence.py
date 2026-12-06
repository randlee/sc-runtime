"""Prevent a new measurement until previous benchmark evidence is committed."""

import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


def require_committed_reports() -> None:
    result = subprocess.run(
        [
            "git",
            "status",
            "--porcelain",
            "--untracked-files=all",
            "--",
            "site/reports/benchmark-monty",
            "site/reports/benchmark-sqlite",
        ],
        cwd=ROOT,
        text=True,
        capture_output=True,
        check=False,
    )
    if result.returncode:
        raise RuntimeError("Cannot check benchmark evidence: " + result.stderr.strip())
    if result.stdout.strip():
        raise RuntimeError(
            "Previous benchmark evidence is uncommitted. Review and commit all JSON, HTML, raw samples and indexes in site/reports/benchmark-*; push the evidence branch before another campaign.\n"
            + result.stdout
        )
