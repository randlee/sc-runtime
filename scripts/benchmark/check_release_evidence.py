#!/usr/bin/env python3
"""Verify committed benchmark evidence without running a campaign."""

import importlib.util
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]


def verify(root: Path = ROOT) -> str:
    status = subprocess.run(
        ["git", "status", "--porcelain", "--untracked-files=no"],
        cwd=root,
        check=True,
        text=True,
        capture_output=True,
        timeout=30,
    )
    if status.stdout.strip():
        raise ValueError("tracked working tree/index must match committed HEAD")
    spec = importlib.util.spec_from_file_location(
        "benchmark_tag", root / "scripts/check_benchmark_tag.py"
    )
    if spec is None or spec.loader is None:
        raise ValueError("benchmark tag verifier is missing")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module.check(root)


def main() -> int:
    try:
        if sys.argv[1:]:
            raise ValueError("usage: check_release_evidence.py")
        print(f"benchmark evidence verified: {verify()}")
        return 0
    except Exception as exc:
        print(f"benchmark evidence: FAIL: {exc}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
