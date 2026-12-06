#!/usr/bin/env python3
"""Run the Monty or SQLite benchmark campaign.

Monty: scripts/benchmark/monty/campaign.py
       Documentation: .claude/skills/benchmark-run/SKILL.md
SQLite: scripts/benchmark/sqlite/run.py
        Documentation and probe build: docs/benchmarks/phase-g/sqlite-copy.md

Use `just benchmark monty --help` or `just benchmark sqlite --help` for details.
"""

import argparse
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


def main() -> int:
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    parser.add_argument("benchmark", nargs="?", choices=("monty", "sqlite"))
    args = parser.parse_args(sys.argv[1:2])
    rest = sys.argv[2:]
    if args.benchmark is None:
        parser.print_help()
        return 0
    script = {"monty": "monty/campaign.py", "sqlite": "sqlite/run.py"}[args.benchmark]
    return subprocess.call(
        [sys.executable, str(ROOT / "scripts/benchmark" / script), *rest], cwd=ROOT
    )


if __name__ == "__main__":
    raise SystemExit(main())
