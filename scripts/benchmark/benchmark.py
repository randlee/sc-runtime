#!/usr/bin/env python3
"""Run the Monty or SQLite benchmark campaign.

Monty: scripts/benchmark/monty/campaign.py
       Documentation: .claude/skills/benchmark-run/SKILL.md
SQLite: scripts/benchmark/sqlite/run.py
        Documentation and probe build: docs/benchmarks/phase-g/sqlite-copy.md
Use `just benchmark sqlite --build` to build the SQLite probes, or
`just benchmark monty --remote` for the optional SSH producer.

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
    if rest and rest[0] == "--build" and args.benchmark == "sqlite":
        script, rest = "sqlite/build.py", rest[1:]
    elif rest and rest[0] == "--remote" and args.benchmark == "monty":
        if rest[1:] in (["--help"], ["-h"]):
            print(
                "Run the existing Monty campaign over SSH using scripts/benchmark/run_remote_gate.py; see .claude/skills/benchmark-run/SKILL.md."
            )
            return 0
        script, rest = "run_remote_gate.py", rest[1:]
    return subprocess.call(
        [sys.executable, str(ROOT / "scripts/benchmark" / script), *rest], cwd=ROOT
    )


if __name__ == "__main__":
    raise SystemExit(main())
